//! The log each run of raptaboard keeps, in `~/.raptaboard/logs/`, so there's
//! something to look at after a problem: what started, what connected, which
//! plugin stopped and why, and how the run ended. Nothing is sent anywhere;
//! `crate::problem_report` puts the logs in a file if the user asks for one.
//!
//! A run's files share a name, its start and its process id:
//!
//! - `<name>.log`: the log.
//! - `<name>.running`: there while it runs, and locked. One that's left with
//!   nobody holding the lock is a run that never got to its end: it crashed,
//!   froze and was closed by force, or lost power. [`start`] finds those.
//! - `<name>.crash.txt`: what a crash said (`crate::crash`).
//!
//! What goes in a log: nothing typed by people in checklists, and the home
//! folder as `~`, as its name is often the user's ([`tidy`]).
//!
//! Before [`start`], and in tests and the command-line tools, [`note`] only
//! prints to the terminal.
//!
//! Written by Claude.

use std::fmt::Display;
use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local};

/// The folder in `~/.raptaboard` the logs are kept in.
pub const DIR_NAME: &str = "logs";
/// How many runs' logs are kept.
const MOST_RUNS: usize = 20;
/// How big a log gets, in bytes. The rest of that run isn't kept.
const MOST_BYTES: usize = 1_000_000;
/// How many lines from plugins a run keeps, as one could write every frame.
const MOST_PLUGIN_LINES: usize = 1000;
/// The longest line kept, in characters.
const MOST_CHARS: usize = 2000;
/// The endings of a run's files.
const LOG: &str = "log";
const RUNNING: &str = "running";
const CRASH: &str = "crash.txt";

/// Which window a run's program is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The dashboard.
    Main,
    /// A tab or the checklists in a window of its own.
    Window,
}

/// An earlier run that never got to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutShort {
    /// What it was.
    pub kind: Kind,
    /// What the crash said, in a line. `None` if it left nothing: it froze and
    /// was closed by force, lost power, or crashed outside raptaboard's own
    /// code, such as in a graphics driver.
    pub crash: Option<String>,
}

/// A run's log, open.
struct RunLog {
    /// The folder and the files' name, without an ending.
    stem: PathBuf,
    out: Mutex<Out>,
}

/// What's written to.
struct Out {
    file: File,
    bytes: usize,
    plugin_lines: usize,
    /// Held locked while running.
    running: Option<File>,
    crashed: bool,
}

static LOG_NOW: OnceLock<RunLog> = OnceLock::new();

/// Start this run's log in `dir`. Returns the earlier runs that were cut
/// short, each only once: the next start doesn't say it again. Old logs are
/// deleted. With a folder that can't be written there's no log.
pub fn start(dir: &Path, kind: Kind) -> Vec<CutShort> {
    let log = match RunLog::open(dir, kind) {
        Ok(log) => log,
        Err(why) => {
            note(format!("no log in {}: {why}", dir.display()));
            return Vec::new();
        }
    };
    // A window's start says nothing: the main window's does.
    let cut_short = match kind {
        Kind::Main => cut_short(dir, started_at()),
        Kind::Window => Vec::new(),
    };
    delete_old(dir);
    if LOG_NOW.set(log).is_ok() {
        note(about_this_program());
        for run in &cut_short {
            let how = run.crash.as_deref().unwrap_or("it never got to its end");
            note(format!("an earlier run was cut short: {how}"));
        }
    }
    cut_short
}

/// Print a line to the terminal, and keep it in the log.
pub fn note(line: impl Display) {
    let line = line.to_string();
    print("raptaboard: ", &line);
    if let Some(log) = LOG_NOW.get() {
        log.write(&line, false);
    }
}

/// The same for a line a plugin logged.
pub fn plugin_note(plugin: &str, line: &str) {
    let line = format!("plugin {plugin}: {line}");
    print("", &line);
    if let Some(log) = LOG_NOW.get() {
        log.write(&line, true);
    }
}

/// Not `eprintln!`, which panics when the terminal is gone.
fn print(before: &str, line: &str) {
    let _ = writeln!(std::io::stderr(), "{before}{line}");
}

/// The run got to its end. More than once does nothing.
pub fn end() {
    if let Some(log) = LOG_NOW.get() {
        log.end();
    }
}

/// Keep what a crash said in a file of its own, and its first line in the log.
/// Returns the file.
pub(crate) fn crashed(first_line: &str, text: &str) -> Option<PathBuf> {
    LOG_NOW.get()?.crash(first_line, text)
}

/// This run's log file, if it has one.
pub fn path() -> Option<PathBuf> {
    Some(with_ending(&LOG_NOW.get()?.stem, LOG))
}

/// raptaboard's version and the system's, in a line.
///
/// ```
/// assert!(raptaboard::run_log::about_this_program().starts_with("raptaboard "));
/// ```
pub fn about_this_program() -> String {
    let built = match option_env!("GITHUB_SHA") {
        Some(commit) => commit.get(..9).unwrap_or(commit),
        None => "built here",
    };
    let debug = if cfg!(debug_assertions) {
        ", debug"
    } else {
        ""
    };
    let system = sysinfo::System::long_os_version();
    format!(
        "raptaboard {} ({built}{debug}) on {} ({})",
        env!("CARGO_PKG_VERSION"),
        system.unwrap_or_else(|_| std::env::consts::OS.to_owned()),
        std::env::consts::ARCH,
    )
}

/// `text` with the home folder as `~`, however it's written: in JSON a
/// Windows path has two backslashes for each.
pub fn tidy(text: &str) -> String {
    static HOME: OnceLock<Option<String>> = OnceLock::new();
    let home = HOME.get_or_init(|| Some(std::env::home_dir()?.to_string_lossy().into_owned()));
    match home {
        Some(home) => without_home(text, home),
        None => text.to_owned(),
    }
}

fn without_home(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return text.to_owned();
    }
    text.replace(&home.replace('\\', "\\\\"), "~")
        .replace(home, "~")
        .replace(&home.replace('\\', "/"), "~")
}

/// When the computer was started; long ago if it can't say.
fn started_at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(sysinfo::System::boot_time().unwrap_or(0))
}

fn with_ending(stem: &Path, ending: &str) -> PathBuf {
    let mut path = stem.as_os_str().to_owned();
    path.push(".");
    path.push(ending);
    path.into()
}

/// The names of the runs in `dir` with a file ending in `ending`, oldest first.
fn runs(dir: &Path, ending: &str) -> Vec<PathBuf> {
    let end = format!(".{ending}");
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut stems: Vec<PathBuf> = files
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            Some(dir.join(name.strip_suffix(&end)?))
        })
        .collect();
    stems.sort();
    stems
}

/// The newest `most` logs in `dir` and their crash files, newest first.
pub fn newest(dir: &Path, most: usize) -> Vec<PathBuf> {
    let newest = runs(dir, LOG).into_iter().rev().take(most);
    newest
        .flat_map(|stem| [with_ending(&stem, LOG), with_ending(&stem, CRASH)])
        .filter(|path| path.exists())
        .collect()
}

/// Finds the runs in `dir` that ended without saying so, and marks them told.
/// The computer was started at `boot`.
fn cut_short(dir: &Path, boot: SystemTime) -> Vec<CutShort> {
    let mut found = Vec::new();
    for stem in runs(dir, RUNNING) {
        let marker = with_ending(&stem, RUNNING);
        let Ok(file) = File::options().write(true).open(&marker) else {
            continue;
        };
        // Locked: it's still running. Can't tell: leave it.
        if file.try_lock().is_err() {
            continue;
        }
        let since = file.metadata().and_then(|m| m.modified());
        drop(file);
        if std::fs::remove_file(&marker).is_err() {
            // It would be said at every start.
            continue;
        }
        let crash = std::fs::read_to_string(with_ending(&stem, CRASH)).ok();
        let crash = crash.map(|text| text.lines().next().unwrap_or_default().to_owned());
        // The computer was turned off with raptaboard open: nothing wrong
        // with raptaboard.
        if crash.is_none() && since.is_ok_and(|at| at < boot) {
            continue;
        }
        let window = stem.to_string_lossy().ends_with("_window");
        found.push(CutShort {
            kind: if window { Kind::Window } else { Kind::Main },
            crash,
        });
    }
    found
}

/// Deletes all but the newest runs' files, and none of a run going on.
fn delete_old(dir: &Path) {
    let logs = runs(dir, LOG);
    let old = logs.len().saturating_sub(MOST_RUNS);
    for stem in &logs[..old] {
        if !with_ending(stem, RUNNING).exists() {
            let _ = std::fs::remove_file(with_ending(stem, CRASH));
            let _ = std::fs::remove_file(with_ending(stem, LOG));
        }
    }
}

impl RunLog {
    fn open(dir: &Path, kind: Kind) -> std::io::Result<RunLog> {
        std::fs::create_dir_all(dir)?;
        let now = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let window = match kind {
            Kind::Main => "",
            Kind::Window => "_window",
        };
        let stem = dir.join(format!("{now}_{}{window}", std::process::id()));
        // Locked before it has its name, so no other start finds it unlocked.
        let starting = with_ending(&stem, "starting");
        let running = File::create(&starting)?;
        let running = match running.try_lock() {
            Ok(()) => {
                std::fs::rename(&starting, with_ending(&stem, RUNNING))?;
                Some(running)
            }
            // A disk that can't lock files: then it can't be told how a run
            // ended.
            Err(TryLockError::Error(_) | TryLockError::WouldBlock) => {
                let _ = std::fs::remove_file(&starting);
                None
            }
        };
        Ok(RunLog {
            out: Mutex::new(Out {
                file: File::create(with_ending(&stem, LOG))?,
                bytes: 0,
                plugin_lines: 0,
                running,
                crashed: false,
            }),
            stem,
        })
    }

    fn out(&self) -> std::sync::MutexGuard<'_, Out> {
        self.out.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, line: &str, from_plugin: bool) {
        self.out().write(line, from_plugin, Local::now());
    }

    fn end(&self) {
        let mut out = self.out();
        // A crash is told at the next start, also when only a part of
        // raptaboard crashed and the rest went on to its end.
        if out.running.is_none() || out.crashed {
            return;
        }
        out.write("ended", false, Local::now());
        // Closed, so unlocked, before it's deleted.
        out.running = None;
        let _ = std::fs::remove_file(with_ending(&self.stem, RUNNING));
    }

    fn crash(&self, first_line: &str, text: &str) -> Option<PathBuf> {
        // The crash may have come while a line was being written, on this
        // same thread: never wait for it.
        if let Ok(mut out) = self.out.try_lock() {
            out.crashed = true;
            out.bytes = 0;
            out.write(first_line, false, Local::now());
        }
        let path = with_ending(&self.stem, CRASH);
        // The first crash is the one that matters; others can follow from it.
        let mut file = File::options().append(true).create(true).open(&path).ok()?;
        file.write_all(tidy(text).as_bytes()).ok()?;
        Some(path)
    }
}

impl Out {
    fn write(&mut self, line: &str, from_plugin: bool, now: DateTime<Local>) {
        if self.bytes >= MOST_BYTES || (from_plugin && self.plugin_lines >= MOST_PLUGIN_LINES) {
            return;
        }
        let kept: String = tidy(line).chars().take(MOST_CHARS).collect();
        let at = now.format("%Y-%m-%d %H:%M:%S%.3f");
        let mut text = format!("{at} {}\n", kept.trim_end().replace('\n', "\n    "));
        self.plugin_lines += usize::from(from_plugin);
        if from_plugin && self.plugin_lines == MOST_PLUGIN_LINES {
            text += "(more lines from plugins aren't kept)\n";
        }
        self.bytes += text.len();
        if self.bytes >= MOST_BYTES {
            text += "(the log is full: the rest isn't kept)\n";
        }
        // Not buffered, so it's there after a crash.
        let _ = self.file.write_all(text.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("raptaboard-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A time before any file here was made.
    const LONG_AGO: SystemTime = SystemTime::UNIX_EPOCH;

    #[test]
    fn a_run_that_ended_is_not_told_and_one_going_on_is_not_either() {
        let dir = folder("ended");
        let log = RunLog::open(&dir, Kind::Main).unwrap();
        log.write("connected\nto the robot", false);
        assert_eq!(cut_short(&dir, LONG_AGO), []);
        assert_eq!(runs(&dir, RUNNING).len(), 1, "still running");
        log.end();
        log.end();
        assert_eq!(cut_short(&dir, LONG_AGO), []);
        assert!(runs(&dir, RUNNING).is_empty());
        let text = std::fs::read_to_string(with_ending(&log.stem, LOG)).unwrap();
        assert!(text.contains(" connected\n    to the robot\n"), "{text}");
        assert!(text.ends_with(" ended\n"), "{text}");
        assert_eq!(text.matches("ended").count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_cut_short_is_told_once() {
        let dir = folder("cut");
        drop(RunLog::open(&dir, Kind::Window).unwrap());
        let told = CutShort {
            kind: Kind::Window,
            crash: None,
        };
        assert_eq!(cut_short(&dir, LONG_AGO), [told]);
        assert_eq!(cut_short(&dir, LONG_AGO), []);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn turning_the_computer_off_is_not_a_crash_but_a_crash_before_it_is() {
        let dir = folder("off");
        let later = SystemTime::now() + Duration::from_secs(60);
        drop(RunLog::open(&dir, Kind::Main).unwrap());
        assert_eq!(cut_short(&dir, later), []);
        let log = RunLog::open(&dir, Kind::Main).unwrap();
        log.crash("crashed: no", "no at grid.rs:1\nmore\n").unwrap();
        // A part of it crashed; the window went on and was closed.
        log.end();
        drop(log);
        let told = cut_short(&dir, later);
        assert_eq!(told[0].crash.as_deref(), Some("no at grid.rs:1"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_logs_are_deleted_but_not_of_a_run_going_on() {
        let dir = folder("old");
        std::fs::create_dir_all(&dir).unwrap();
        let stem = |n: usize| dir.join(format!("2026-01-01_00-00-{n:02}_1"));
        for n in 0..MOST_RUNS + 3 {
            std::fs::write(with_ending(&stem(n), LOG), "x").unwrap();
            std::fs::write(with_ending(&stem(n), CRASH), "x").unwrap();
        }
        std::fs::write(with_ending(&stem(1), RUNNING), "").unwrap();
        std::fs::write(dir.join("mine.txt"), "").unwrap();
        delete_old(&dir);
        let left = runs(&dir, LOG);
        assert_eq!(left.len(), MOST_RUNS + 1);
        assert_eq!(left[0], stem(1));
        assert_eq!(runs(&dir, CRASH), left);
        assert!(dir.join("mine.txt").exists());
        let newest = newest(&dir, 1);
        assert_eq!(newest[0], with_ending(&stem(MOST_RUNS + 2), LOG));
        assert_eq!(newest.len(), 2, "its crash file too");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_log_does_not_grow_without_end() {
        let dir = folder("full");
        let log = RunLog::open(&dir, Kind::Main).unwrap();
        for _ in 0..MOST_PLUGIN_LINES + 50 {
            log.write("chatty", true);
        }
        let read = || std::fs::read_to_string(with_ending(&log.stem, LOG)).unwrap();
        assert_eq!(read().matches("chatty").count(), MOST_PLUGIN_LINES);
        assert!(read().contains("more lines from plugins"));
        for _ in 0..1000 {
            log.write(&"x".repeat(5000), false);
        }
        let len = read().len();
        assert!((MOST_BYTES..MOST_BYTES + 3000).contains(&len), "{len}");
        // A crash still fits.
        log.crash("crashed: at last", "at last").unwrap();
        assert!(read().ends_with(" crashed: at last\n"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_home_folder_is_not_named() {
        let mac = "opened /Users/sam/a.json";
        assert_eq!(without_home(mac, "/Users/sam/"), "opened ~/a.json");
        let windows = r#"C:\Users\Sam B\a "C:\\Users\\Sam B\\b" C:/Users/Sam B/c"#;
        let tidied = without_home(windows, r"C:\Users\Sam B");
        assert_eq!(tidied, r#"~\a "~\\b" ~/c"#);
        assert_eq!(without_home("/a", "/"), "/a");
    }

    #[test]
    fn the_computer_was_started_before_now() {
        let at = started_at();
        assert!(at > LONG_AGO && at < SystemTime::now(), "{at:?}");
    }
}
