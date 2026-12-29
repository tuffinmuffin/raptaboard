//! The checklist runs saved on this computer: a file for each, in
//! `~/.raptaboard/checkouts/`, and a web page made from one to print or send.
//!
//! [`Runs::record`] follows what the robot says ([`Checkout`]) and writes a
//! run's file as it goes, from its first result on, so a laptop that's closed
//! early still has what it saw. A file holds the robot's own JSON: its lists
//! and its results, with this computer's date. It's only for reading. Nothing
//! here goes back to the robot, which has its own log.
//!
//! Only the main window saves runs. The checklists' own window, a program of
//! its own, lists the same folder ([`Runs::read_only`]), and can make the web
//! pages and delete runs there. No egui here;
//! `ui/checkout_view.rs` shows the runs.
//!
//! Written by Claude.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, TimeDelta};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::types::checkout::{Checkout, LAST_RUN_TOPIC, LISTS, List, Outcome, STATE_TOPIC, State};
use crate::types::checkout_report::{Line, Report, report};

/// The folder in `~/.raptaboard` the runs are kept in.
pub const DIR_NAME: &str = "checkouts";
/// The page of many runs, in that folder.
const INDEX: &str = "index.html";
/// The runs deleted, a line for each, so the robot's last run isn't saved
/// again. No names or notes are in it.
const DELETED: &str = "deleted.txt";
/// What was entered before the last run started here: see [`About`].
const NEXT_RUN: &str = "next-run.txt";
/// The most of those kept: far more than robots still showing them.
const MOST_DELETED: usize = 500;
/// The version of the files' format.
const FORMAT: u32 = 1;
/// The most runs listed; older ones are still in the folder.
const MOST_LISTED: usize = 200;
/// How long after a run's file last changed the run can still go on in it,
/// in case the robot's run numbers did start over.
const GOES_ON_WITHIN: TimeDelta = TimeDelta::hours(24);
/// How long after a file couldn't be written to try again.
const TRY_AGAIN: Duration = Duration::from_secs(2);

/// What a run is for, as entered before it starts. The robot isn't told: it
/// has no use for it, so any robot code will do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    /// Where it is, such as "Utah Regional".
    pub event: String,
    /// The match it goes with, such as "Q42".
    #[serde(rename = "match")]
    pub match_name: String,
    /// Anything to know about the whole run.
    pub notes: String,
}

/// What's in [`NEXT_RUN`].
#[derive(Debug, Serialize, Deserialize)]
struct NextRun {
    about: About,
    /// The run it was entered for: its number, its list, and when.
    run: u64,
    list: String,
    at: String,
}

/// A run's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RunFile {
    format: u32,
    /// Where the robot (or simulator) was.
    #[serde(default)]
    robot: String,
    /// When this computer saw it start, and saw its last result (RFC 3339).
    started: String,
    updated: String,
    /// It was over before this computer saw it, so the dates are later than
    /// the run.
    #[serde(default)]
    late: bool,
    #[serde(default)]
    about: About,
    /// The lists it used, by id, as the robot sent them, without the widgets.
    lists: BTreeMap<String, Json>,
    /// The robot's state, only what's about this run.
    state: Json,
}

impl RunFile {
    fn finished(&self) -> bool {
        self.state.get("result").is_some()
    }

    fn results(&self) -> &[Json] {
        self.state["results"].as_array().map_or(&[], Vec::as_slice)
    }

    /// What tells this run from others, from its first result on.
    fn identity(&self) -> String {
        let first = self.results().first().map(result_key);
        json!([self.state["run"], self.state["path"], first]).to_string()
    }

    /// Whether `new` is this run, seen again or further on.
    fn goes_on_as(&self, new: &RunFile) -> bool {
        let same = |key: &str| self.state[key] == new.state[key];
        let (old, now) = (self.results(), new.results());
        let starts = old.len() <= now.len()
            && old
                .iter()
                .zip(now)
                .all(|(a, b)| result_key(a) == result_key(b));
        let more = !self.finished() || (new.finished() && old.len() == now.len());
        same("run") && same("path") && starts && more
    }
}

/// What a try can't change any more. The rest may be the robot's wording,
/// which newer code may say differently.
fn result_key(r: &Json) -> [Json; 5] {
    ["path", "step", "try", "result", "seconds"].map(|k| r[k].clone())
}

/// Following the robot's runs, and the folder they're saved in.
#[derive(Debug, Default)]
pub struct Runs {
    /// `None`: nothing is saved or listed, as in tests.
    dir: Option<PathBuf>,
    /// The folder is another window's to write in.
    only_reads: bool,
    /// The run being followed, as last written.
    current: Option<(PathBuf, RunFile)>,
    /// The run going on, and when this computer first saw it.
    seen: Option<(Json, Json, DateTime<Local>)>,
    /// [`Checkout::changes`] when it was last looked at.
    looked: u64,
    try_again: Option<Instant>,
    /// Why the last run couldn't be saved.
    pub problem: Option<String>,
}

impl Runs {
    /// Runs saved in `dir`.
    pub fn new(dir: PathBuf) -> Runs {
        Runs {
            dir: Some(dir),
            ..Runs::default()
        }
    }

    /// Only list what another window saves.
    pub fn read_only(&mut self) {
        self.only_reads = true;
    }

    /// The folder, if there is one.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Once a frame: save what's new about the robot's run. `address` is
    /// where the robot is. Cheap while nothing changes.
    pub fn record(&mut self, robot: &Checkout, address: &str, now: DateTime<Local>) {
        if self.dir.is_none() || self.only_reads {
            return;
        }
        let again = self.try_again.is_some_and(|t| Instant::now() >= t);
        if self.looked == robot.changes() && !again {
            return;
        }
        self.looked = robot.changes();
        self.try_again = None;
        // The run going on, or the one before it if this computer missed its
        // end. They're the same one just after a run.
        let state = parse(robot, STATE_TOPIC);
        let last = parse(robot, LAST_RUN_TOPIC).filter(|l| {
            let run = state.as_ref().map(|s| &s["run"]);
            run != Some(&l["run"])
        });
        let mut wrote = Ok(());
        for (state, going_on) in [(last, false), (state, true)] {
            let Some(state) = state else { continue };
            if going_on && state.get("result").is_none() {
                let which = (state["run"].clone(), state["path"][0].clone());
                let known = self.seen.as_ref();
                if known.is_none_or(|(run, list, _)| (run, list) != (&which.0, &which.1)) {
                    self.seen = Some((which.0, which.1, now));
                }
            }
            if let Some(new) = self.file_for(robot, &state, address, now) {
                wrote = wrote.and(self.save(new, now));
            }
        }
        self.problem = wrote.err().map(|why| {
            self.try_again = Some(Instant::now() + TRY_AGAIN);
            format!("The run couldn't be saved on this computer: {why}")
        });
    }

    /// The file for `state`'s run. `None` with nothing to save yet.
    fn file_for(
        &self,
        robot: &Checkout,
        state: &Json,
        address: &str,
        now: DateTime<Local>,
    ) -> Option<RunFile> {
        let top = state["path"][0].as_str()?;
        state["run"].as_u64()?;
        state["results"].as_array().filter(|r| !r.is_empty())?;
        let mut keep = json!({"run": state["run"], "path": [top], "results": state["results"]});
        if state.get("result").is_some() {
            for key in ["result", "message"] {
                if let Some(value) = state.get(key) {
                    keep[key] = value.clone();
                }
            }
        }
        let seen = self.seen.as_ref();
        let seen = seen.filter(|(run, list, _)| *run == state["run"] && *list == *top);
        Some(RunFile {
            format: FORMAT,
            robot: address.to_owned(),
            started: seen.map_or(now, |s| s.2).to_rfc3339(),
            updated: now.to_rfc3339(),
            late: seen.is_none(),
            about: About::default(),
            lists: lists_in(robot, top)?,
            state: keep,
        })
    }

    /// Write `new`, in the file its run has already if there is one.
    fn save(&mut self, mut new: RunFile, now: DateTime<Local>) -> std::io::Result<()> {
        let known = self.current.take().filter(|(_, old)| old.goes_on_as(&new));
        let known = known.or_else(|| self.find(&new, now));
        let path = match known {
            Some((path, old)) => {
                (new.started, new.late) = (old.started.clone(), old.late);
                new.about = old.about.clone();
                // Over, or nothing new: also when robot code has restarted
                // with other lists, which this run didn't use.
                let same = old.state == new.state && old.lists == new.lists;
                if old.finished() || same {
                    self.current = Some((path, old));
                    return Ok(());
                }
                path
            }
            // Deleted here, and the robot still shows it.
            None if new.finished() && self.deleted().contains(&new.identity()) => return Ok(()),
            None => {
                new.about = self.entered_for(&new, now);
                let started = date(&new.started).unwrap_or(now);
                let name = started.format("%Y-%m-%d_%H-%M-%S");
                self.dir_path().join(format!("{name}{}", ending(&new)))
            }
        };
        std::fs::create_dir_all(self.dir_path())?;
        write(&path, &serde_json::to_string_pretty(&new)?)?;
        self.current = Some((path, new));
        Ok(())
    }

    fn dir_path(&self) -> &Path {
        self.dir.as_deref().unwrap_or(Path::new(""))
    }

    /// The file that has `new`'s run already, such as from before raptaboard
    /// was started again.
    fn find(&self, new: &RunFile, now: DateTime<Local>) -> Option<(PathBuf, RunFile)> {
        let ending = ending(new);
        let mut names = names(self.dir_path());
        names.retain(|name| name.ends_with(&ending));
        names.into_iter().rev().find_map(|name| {
            let path = self.dir_path().join(name);
            let file = read(&path)?;
            let recent = date(&file.updated).is_some_and(|at| now - at < GOES_ON_WITHIN);
            ((file.finished() || recent) && file.goes_on_as(new)).then_some((path, file))
        })
    }

    fn next_run(&self) -> Option<NextRun> {
        let text = std::fs::read_to_string(self.dir()?.join(NEXT_RUN)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// The event and match entered last, for the next run to start with. The
    /// notes were about that run only.
    pub fn last_about(&self) -> About {
        let last = self.next_run().map(|n| n.about).unwrap_or_default();
        About {
            notes: String::new(),
            ..last
        }
    }

    /// Keep what was entered for the run `run` of `list`, which is about to
    /// start. In a file, as the checklists' own window starts runs and the
    /// main one saves them.
    pub fn starts(
        &self,
        about: &About,
        run: u64,
        list: &str,
        now: DateTime<Local>,
    ) -> std::io::Result<()> {
        let Some(dir) = self.dir() else { return Ok(()) };
        let next = NextRun {
            about: about.clone(),
            run,
            list: list.to_owned(),
            at: now.to_rfc3339(),
        };
        std::fs::create_dir_all(dir)?;
        write(&dir.join(NEXT_RUN), &serde_json::to_string_pretty(&next)?)
    }

    /// What was entered for `new`, if it was started on this computer.
    fn entered_for(&self, new: &RunFile, now: DateTime<Local>) -> About {
        let its = |n: &NextRun| {
            let recent = date(&n.at).is_some_and(|at| now - at < GOES_ON_WITHIN);
            recent && new.state["run"] == n.run && new.state["path"][0] == *n.list
        };
        let next = self.next_run().filter(its);
        next.map(|n| n.about).unwrap_or_default()
    }

    /// Whether any run is saved.
    pub fn any(&self) -> bool {
        self.dir().is_some_and(|dir| !names(dir).is_empty())
    }

    /// The runs saved, the newest first, and how many older ones are left
    /// out. A file that can't be read is left out too.
    pub fn saved(&self) -> (Vec<SavedRun>, usize) {
        let names = self.dir().map(names).unwrap_or_default();
        let older = names.len().saturating_sub(MOST_LISTED);
        let newest = names.iter().rev().take(MOST_LISTED);
        let runs = newest
            .filter_map(|name| SavedRun::open(self.dir_path().join(name)))
            .collect();
        (runs, older)
    }

    fn deleted(&self) -> Vec<String> {
        let lines = std::fs::read_to_string(self.dir_path().join(DELETED)).unwrap_or_default();
        lines.lines().map(str::to_owned).collect()
    }

    /// The files of `only`, or of every run if it's empty.
    fn files(&self, only: &[PathBuf]) -> Vec<PathBuf> {
        if !only.is_empty() {
            return only.to_vec();
        }
        let names = names(self.dir_path()).into_iter().rev();
        names.map(|name| self.dir_path().join(name)).collect()
    }

    /// Write one web page with the runs in the files `only`, or all of them
    /// if it's empty, and say where it is. It replaces the last one.
    pub fn export(&self, only: &[PathBuf]) -> std::io::Result<PathBuf> {
        let runs: Vec<SavedRun> = self
            .files(only)
            .into_iter()
            .filter_map(SavedRun::open)
            .collect();
        let path = self.dir_path().join(INDEX);
        write(&path, &index_page(&runs))?;
        Ok(path)
    }

    /// Delete the runs in the files `only`, or all of them if it's empty,
    /// with their web pages and the page of many, which may have them. A run
    /// `robot` is still in is kept. Says how many were deleted.
    pub fn delete(
        &self,
        only: &[PathBuf],
        robot: &Checkout,
        now: DateTime<Local>,
    ) -> std::io::Result<usize> {
        let going = parse(robot, STATE_TOPIC).filter(|s| s.get("result").is_none());
        let going = going.and_then(|s| self.find(&self.file_for(robot, &s, "", now)?, now));
        let mut files = self.files(only);
        files.retain(|path| going.as_ref().is_none_or(|(kept, _)| kept != path));
        let mut deleted = self.deleted();
        deleted.extend(files.iter().filter_map(|p| Some(read(p)?.identity())));
        let from = deleted.len().saturating_sub(MOST_DELETED);
        // First, so none comes back if this stops halfway.
        write(&self.dir_path().join(DELETED), &deleted[from..].join("\n"))?;
        let gone = |path: &Path| match std::fs::remove_file(path) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        };
        gone(&self.dir_path().join(INDEX))?;
        for path in &files {
            gone(&path.with_extension("html"))?;
            gone(path)?;
        }
        Ok(files.len())
    }

    /// The saved file of the run the robot shows now, once it has one.
    pub fn of_now(&self, robot: &Checkout, now: DateTime<Local>) -> Option<SavedRun> {
        self.dir()?;
        let state = parse(robot, STATE_TOPIC)?;
        let (path, _) = self.find(&self.file_for(robot, &state, "", now)?, now)?;
        SavedRun::open(path)
    }
}

/// A run saved on this computer.
#[derive(Debug, Clone)]
pub struct SavedRun {
    /// Its file.
    pub path: PathBuf,
    /// When this computer saw it start.
    pub started: DateTime<Local>,
    /// The run was over before this computer saw it.
    pub late: bool,
    /// Where the robot (or simulator) was.
    pub robot: String,
    /// The robot's number for it.
    pub run: u64,
    /// What it was for.
    pub about: About,
    /// How it went.
    pub report: Report,
}

impl SavedRun {
    fn open(path: PathBuf) -> Option<SavedRun> {
        let file = read(&path)?;
        let state: State = serde_json::from_value(file.state).ok()?;
        let read = |(id, list): (String, Json)| Some((id, serde_json::from_value(list).ok()?));
        let lists: BTreeMap<String, List> = file.lists.into_iter().filter_map(read).collect();
        Some(SavedRun {
            path,
            started: date(&file.started)?,
            late: file.late,
            robot: file.robot,
            run: state.run?,
            about: file.about,
            report: report(&lists, &state),
        })
    }

    /// When it was, for people: this computer's date and time.
    pub fn when(&self) -> String {
        let at = self.started.format("%b %-d, %Y %H:%M");
        if self.late {
            format!("before {at}")
        } else {
            at.to_string()
        }
    }

    /// Write its web page beside its file, and say where that is.
    pub fn save_web_page(&self) -> std::io::Result<PathBuf> {
        let path = self.path.with_extension("html");
        write(&path, &self.web_page())?;
        Ok(path)
    }

    /// The run as one web page that needs nothing else, not even the
    /// internet: to look at, print or send.
    pub fn web_page(&self) -> String {
        let report = &self.report;
        let title = text(&report.title);
        let mut facts = vec![("When", self.when())];
        for (name, value) in [
            ("Event", &self.about.event),
            ("Match", &self.about.match_name),
            ("Notes", &self.about.notes),
        ] {
            if !value.is_empty() {
                facts.push((name, value.clone()));
            }
        }
        if !report.people.is_empty() {
            facts.push(("Who", report.people.join(", ")));
        }
        for (name, value) in self.made_of() {
            facts.push((name, value.to_owned()));
        }
        facts.push(("Run", self.run.to_string()));
        if !self.robot.is_empty() {
            facts.push(("Robot's address", self.robot.clone()));
        }
        if !report.message.is_empty() {
            facts.push(("The robot said", report.message.clone()));
        }
        let mut page = head(&format!("{title}, {}", text(&self.when())));
        let _ = write!(
            page,
            "<h1>{title}: <span class=\"{}\">{}</span></h1>\n<dl>\n",
            class(report.result),
            report.ended(),
        );
        for (name, value) in facts {
            let _ = writeln!(page, "<dt>{name}</dt><dd>{}</dd>", text(&value));
        }
        page.push_str("</dl>\n");
        tables(&mut page, report);
        page + &foot("")
    }

    /// Which checklist it was: its version and the robot code, where known.
    pub fn made_of(&self) -> Vec<(&'static str, &str)> {
        let report = &self.report;
        let mut all = vec![
            ("Checklist version", &*report.version),
            ("Robot code", &*report.code),
        ];
        all.retain(|(_, value)| !value.is_empty());
        all
    }

    /// Its rows in the page of many runs.
    fn index_rows(&self) -> String {
        let report = &self.report;
        let who = text(&report.people.join(", "));
        let [title, event, match_name] =
            [&report.title, &self.about.event, &self.about.match_name].map(|t| text(t));
        let ended = report.ended();
        let mut rows = format!(
            "<tbody data-when=\"{}\" data-list=\"{title}\" data-event=\"{event}\" \
             data-match=\"{match_name}\" data-result=\"{ended}\" data-who=\"{who}\">\n\
             <tr><td>{}</td><td>{title}</td><td>{event}</td><td>{match_name}</td>\
             <td class=\"{}\">{ended}</td><td>{who}</td></tr>\n<tr class=\"more\"><td colspan=\"6\">",
            self.started.timestamp(),
            text(&self.when()),
            class(report.result),
        );
        if !self.about.notes.is_empty() {
            let _ = write!(rows, "<p>{}</p>", text(&self.about.notes));
        }
        for (name, value) in self.made_of() {
            let _ = write!(rows, "<p class=\"try\">{name}: {}</p>", text(value));
        }
        let _ = writeln!(
            rows,
            "<details><summary>{} to look at, {} passed</summary>",
            report.wrong.len(),
            report.right.len()
        );
        tables(&mut rows, report);
        rows + "</details></td></tr>\n</tbody>\n"
    }
}

/// One page with every one of `runs`, to sort and filter. Like a run's own
/// page it needs nothing else: a browser doesn't let a page read the files
/// beside it.
fn index_page(runs: &[SavedRun]) -> String {
    let mut page = head("Checklist runs");
    page.push_str(
        "<h1>Checklist runs</h1>\n<div class=\"tools\" hidden>\n\
         <label>Search <input id=\"search\" type=\"search\"></label>\n",
    );
    for (name, label) in [
        ("list", "Checklist"),
        ("event", "Event"),
        ("result", "Result"),
    ] {
        let _ = writeln!(
            page,
            "<fieldset name=\"{name}\"><legend>{label}</legend></fieldset>"
        );
    }
    page.push_str(
        "<button id=\"details\" type=\"button\">Open all details</button>\n\
         <span id=\"count\" role=\"status\"></span>\n</div>\n<table class=\"runs\">\n<thead><tr>",
    );
    for (name, label) in [
        ("when", "When"),
        ("list", "Checklist"),
        ("event", "Event"),
        ("match", "Match"),
        ("result", "Result"),
        ("who", "Who"),
    ] {
        // The newest first, as they come.
        let sorted = match name {
            "when" => " aria-sort=\"descending\"",
            _ => "",
        };
        let _ = write!(
            page,
            "<th{sorted}><button type=\"button\" name=\"{name}\">{label}</button></th>"
        );
    }
    page.push_str("</tr></thead>\n");
    for run in runs {
        page.push_str(&run.index_rows());
    }
    page.push_str("</table>\n");
    page + &foot(concat!(
        "<script>\n",
        include_str!("checkout_index.js"),
        "</script>\n"
    ))
}

/// A page's start. `title` is safe already.
fn head(title: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n\
         <title>{title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n"
    )
}

fn foot(script: &str) -> String {
    format!(
        "<footer>Made by raptaboard {} from what the robot reported. Times are from the computer \
         that saved it.</footer>\n{script}</body>\n</html>\n",
        env!("CARGO_PKG_VERSION")
    )
}

fn tables(page: &mut String, report: &Report) {
    for (heading, lines) in [("Look at these", &report.wrong), ("Passed", &report.right)] {
        if !lines.is_empty() {
            table(page, heading, lines, report.people.len() > 1);
        }
    }
}

const STYLE: &str = "
body { font: 16px/1.4 system-ui, sans-serif; max-width: 60em; margin: 2em auto; padding: 0 1em; color: #111; background: #fff; }
h1 { font-size: 1.6em; } h2 { font-size: 1.2em; margin-top: 1.6em; }
dl { display: grid; grid-template-columns: max-content 1fr; gap: 0.2em 1em; }
dt { color: #555; } dd { margin: 0; white-space: pre-wrap; }
table { border-collapse: collapse; width: 100%; }
th, td { text-align: left; vertical-align: top; padding: 0.4em 0.6em; border-bottom: 1px solid #ccc; overflow-wrap: break-word; }
th { color: #555; font-weight: normal; } tr { break-inside: avoid; }
.pass { color: #1b6e20; } .fail { color: #b71c1c; } .skip, .stopped, .none { color: #8a4b00; }
.steps td:first-child { font-weight: bold; white-space: nowrap; }
.tools { display: flex; flex-wrap: wrap; gap: 0.6em 1.2em; align-items: center; margin-bottom: 1em; }
.tools label { white-space: nowrap; margin-right: 0.8em; }
fieldset { border: 1px solid #ccc; border-radius: 0.4em; padding: 0.2em 0.6em 0.4em; margin: 0; min-width: 0; } legend { color: #555; }
.tools[hidden], tbody[hidden] { display: none; }
.runs > tbody > tr:first-child > td { border-bottom: none; }
.runs > thead button { font: inherit; color: inherit; background: none; border: none; padding: 0; cursor: pointer; }
.runs > thead [aria-sort=ascending] button::after { content: ' ↑'; }
.runs > thead [aria-sort=descending] button::after { content: ' ↓'; }
.more > td { padding-top: 0; } .more p { margin: 0 0 0.3em; white-space: pre-wrap; } summary { cursor: pointer; color: #555; }
.try { color: #555; } footer { margin-top: 2em; color: #555; font-size: 0.85em; }
@media print { body { margin: 0; max-width: none; } .tools { display: none; } }
";

/// `who`: say who did each step, for a run that changed hands. Otherwise the
/// run's own name says it.
fn table(page: &mut String, heading: &str, lines: &[Line], who: bool) {
    let head = if who { "<th>Who</th>" } else { "" };
    let _ = writeln!(
        page,
        "<h2>{heading}</h2>\n<table class=\"steps\">\n<tr><th>Result</th><th>Step</th><th>Details</th>{head}</tr>"
    );
    for line in lines {
        let result = line.result.map_or("Not reached", Outcome::label);
        let mut details = text(&line.details);
        for (n, earlier) in line.earlier.iter().enumerate() {
            let gap = if details.is_empty() { "" } else { "<br>" };
            let _ = write!(
                details,
                "{gap}<span class=\"try\">Try {}: {}</span>",
                n + 1,
                text(earlier)
            );
        }
        let by = if who {
            format!("<td>{}</td>", text(&line.by))
        } else {
            String::new()
        };
        let _ = writeln!(
            page,
            "<tr><td class=\"{}\">{result}</td><td>{}</td><td>{details}</td>{by}</tr>",
            class(line.result),
            text(&line.place),
        );
    }
    page.push_str("</table>\n");
}

fn class(result: Option<Outcome>) -> &'static str {
    match result {
        Some(Outcome::Pass) => "pass",
        Some(Outcome::Fail) => "fail",
        Some(Outcome::Skip) => "skip",
        Some(Outcome::Stopped) => "stopped",
        None => "none",
    }
}

/// `words` as text in a web page: whatever robot code or a person wrote, it
/// can't be anything else.
fn text(words: &str) -> String {
    let mut safe = String::with_capacity(words.len());
    for c in words.chars() {
        match c {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#39;"),
            c => safe.push(c),
        }
    }
    safe
}

fn parse(robot: &Checkout, topic: &str) -> Option<Json> {
    serde_json::from_str(robot.text(topic)?).ok()
}

/// The list `top` and every list in it, as the robot sent them, without the
/// widgets, which say nothing about a result. `None` until `top` has come.
fn lists_in(robot: &Checkout, top: &str) -> Option<BTreeMap<String, Json>> {
    let mut lists = BTreeMap::new();
    let mut asked = BTreeSet::from([top.to_owned()]);
    let mut left = vec![top.to_owned()];
    while let Some(id) = left.pop() {
        let Some(mut list) = parse(robot, &format!("{LISTS}{id}")) else {
            continue;
        };
        for step in list["steps"].as_array_mut().into_iter().flatten() {
            if let Some(step) = step.as_object_mut() {
                step.remove("widgets");
            }
            if let Some(inner) = step["list"].as_str()
                && asked.insert(inner.to_owned())
            {
                left.push(inner.to_owned());
            }
        }
        lists.insert(id, list);
    }
    lists.contains_key(top).then_some(lists)
}

/// The end of a run's file name, after its date: its list and number.
fn ending(file: &RunFile) -> String {
    let list = file.state["path"][0].as_str().unwrap_or_default();
    // An id has nothing else in it, but it comes from outside.
    let safe = |c: &char| c.is_ascii_alphanumeric() || *c == '-';
    let list: String = list.chars().filter(safe).take(64).collect();
    format!("_{list}_run-{}.json", file.state["run"])
}

/// The runs' files in `dir`, the oldest first, as their names start with the
/// date.
fn names(dir: &Path) -> Vec<String> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = files
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    names
}

fn read(path: &Path) -> Option<RunFile> {
    let file: RunFile = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    (file.format == FORMAT).then_some(file)
}

fn date(written: &str) -> Option<DateTime<Local>> {
    let at = DateTime::parse_from_rfc3339(written).ok()?;
    Some(at.with_timezone(&Local))
}

/// Write a whole file or none of it, also with two raptaboards at once.
fn write(path: &Path, content: &str) -> std::io::Result<()> {
    let temp = path.with_extension(format!("{}.saving", std::process::id()));
    std::fs::write(&temp, content)
        .and_then(|()| std::fs::rename(&temp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use std::collections::HashMap;

    use nt4::Value;

    use super::*;

    /// A folder of the test's own, empty.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("raptaboard-runs-{}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// What the robot has published, changed by each test as it goes.
    struct Robot {
        topics: HashMap<String, Value>,
        checkout: Checkout,
    }

    impl Robot {
        fn new() -> Robot {
            let mut robot = Robot {
                topics: HashMap::new(),
                checkout: Checkout::default(),
            };
            robot.says(
                "/Checkout/Lists/after",
                json!({"id": "after", "title": "After <b>match</b>", "version": "3",
                    "code": "main @ 4a40603, changed", "steps": [
                    {"id": "look", "kind": "confirm", "title": "Look", "widgets": [1]},
                    {"id": "arm", "kind": "list", "title": "Arm", "list": "arm"}]}),
            );
            robot.says(
                "/Checkout/Lists/arm",
                json!({"id": "arm", "title": "Arm", "steps": [
                    {"id": "turn", "kind": "watch", "title": "Turn"}]}),
            );
            robot.says(
                "/Checkout/Lists/other",
                json!({"id": "other", "title": "Other", "steps": []}),
            );
            robot
        }

        fn says(&mut self, topic: &str, json: Json) {
            let value = Value::String(json.to_string());
            self.topics.insert(topic.to_owned(), value);
            let values = self.topics.iter().map(|(t, v)| (t.as_str(), v)).collect();
            self.checkout.update(&values);
        }

        fn state(&mut self, run: u64, results: Json, more: Json) {
            self.says(STATE_TOPIC, state(run, results, more));
        }
    }

    fn state(run: u64, results: Json, more: Json) -> Json {
        let mut state = json!({"run": run, "path": ["after"], "step": "look", "phase": "waiting",
            "names": ["Sam", "Somebody else"], "results": results});
        for (key, value) in more.as_object().unwrap() {
            state[key] = value.clone();
        }
        state
    }

    fn look(result: &str) -> Json {
        json!({"path": ["after"], "step": "look", "try": 1, "result": result, "by": "Sam",
            "reason": "x", "seconds": 2.5})
    }

    fn turn() -> Json {
        json!({"path": ["after", "arm"], "step": "turn", "try": 1, "result": "pass", "by": "Alex"})
    }

    fn at(hour: i64) -> DateTime<Local> {
        date("2027-01-09T12:00:00Z").unwrap() + TimeDelta::hours(hour)
    }

    fn over() -> Json {
        json!({"phase": "finished", "result": "fail"})
    }

    #[test]
    fn a_run_is_saved_as_it_goes_in_one_file() {
        let dir = folder("as-it-goes");
        let (mut robot, mut runs) = (Robot::new(), Runs::new(dir.clone()));
        robot.state(7, json!([]), json!({}));
        runs.record(&robot.checkout, "10.32.0.2", at(0));
        assert!(!runs.any(), "nothing to keep yet");
        robot.state(7, json!([look("fail")]), json!({}));
        runs.record(&robot.checkout, "10.32.0.2", at(1));
        let (saved, older) = runs.saved();
        assert_eq!((saved.len(), older), (1, 0));
        assert_eq!(saved[0].started, at(0), "when it began");
        assert_eq!(saved[0].report.ended(), "Not finished");
        robot.state(7, json!([look("fail"), turn()]), over());
        runs.record(&robot.checkout, "10.32.0.2", at(2));
        // Robot code again, with other lists: the run keeps those it used.
        robot.says(
            "/Checkout/Lists/after",
            json!({"id": "after", "title": "New", "steps": []}),
        );
        runs.record(&robot.checkout, "10.32.0.2", at(3));
        let (saved, _) = runs.saved();
        assert_eq!(saved.len(), 1);
        let run = &saved[0];
        assert_eq!((run.run, run.late, &*run.robot), (7, false, "10.32.0.2"));
        assert_eq!(run.report.title, "After <b>match</b>");
        assert_eq!(run.report.ended(), "Failed");
        assert_eq!(run.report.people, ["Sam", "Alex"]);
        let page = run.web_page();
        assert!(page.contains("<th>Who</th>") && page.contains("<td>Alex</td>"));
        assert!(page.contains("<dt>Checklist version</dt><dd>3</dd>"));
        assert!(page.contains("<dt>Robot code</dt><dd>main @ 4a40603, changed</dd>"));
        let text = std::fs::read_to_string(&run.path).unwrap();
        for not_kept in ["Somebody else", "widgets", "Other"] {
            assert!(!text.contains(not_kept), "{not_kept}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn a_run_goes_on_in_its_file_after_a_restart() {
        let dir = folder("restart");
        let mut robot = Robot::new();
        robot.state(7, json!([look("pass")]), json!({}));
        Runs::new(dir.clone()).record(&robot.checkout, "", at(0));
        robot.state(7, json!([look("pass"), turn()]), json!({}));
        Runs::new(dir.clone()).record(&robot.checkout, "", at(1));
        robot.state(7, json!([look("pass"), turn()]), over());
        Runs::new(dir.clone()).record(&robot.checkout, "", at(2));
        // It's still what the robot shows the next month.
        Runs::new(dir.clone()).record(&robot.checkout, "", at(700));
        let runs = Runs::new(dir.clone());
        assert_eq!(runs.saved().0.len(), 1);
        assert_eq!(runs.saved().0[0].started, at(0));
        assert!(runs.of_now(&robot.checkout, at(700)).is_some());
        // Another robot's run with the same number isn't this one.
        robot.state(7, json!([look("skip")]), json!({}));
        assert!(runs.of_now(&robot.checkout, at(701)).is_none());
        Runs::new(dir).record(&robot.checkout, "", at(701));
        assert_eq!(runs.saved().0.len(), 2);
    }

    #[test]
    fn a_run_this_computer_missed_is_saved_once() {
        let dir = folder("missed");
        let mut robot = Robot::new();
        robot.says(LAST_RUN_TOPIC, state(4, json!([look("fail")]), over()));
        robot.state(5, json!([look("pass")]), json!({}));
        let mut runs = Runs::new(dir.clone());
        runs.record(&robot.checkout, "", at(0));
        robot.state(5, json!([look("pass"), turn()]), json!({}));
        runs.record(&robot.checkout, "", at(1));
        let (saved, _) = runs.saved();
        let mut found: Vec<(u64, bool)> = saved.iter().map(|r| (r.run, r.late)).collect();
        found.sort();
        assert_eq!(found, [(4, true), (5, false)]);
        let missed = saved.iter().find(|r| r.run == 4).unwrap();
        assert!(missed.when().starts_with("before "));
    }

    #[test]
    fn only_the_main_window_writes_and_a_bad_file_is_left_out() {
        let dir = folder("reads");
        let mut robot = Robot::new();
        robot.state(7, json!([look("pass")]), json!({}));
        let mut window = Runs::new(dir.clone());
        window.read_only();
        window.record(&robot.checkout, "", at(0));
        assert!(!window.any());
        Runs::default().record(&robot.checkout, "", at(0));
        Runs::new(dir.clone()).record(&robot.checkout, "", at(0));
        std::fs::write(dir.join("2027-notes.json"), "{}").unwrap();
        assert_eq!(window.saved().0.len(), 1);
    }

    #[test]
    fn deleted_runs_stay_deleted_and_the_one_going_on_stays() {
        let dir = folder("deleted");
        let mut robot = Robot::new();
        let mut runs = Runs::new(dir.clone());
        robot.state(7, json!([look("pass")]), over());
        runs.record(&robot.checkout, "", at(0));
        robot.says(LAST_RUN_TOPIC, state(7, json!([look("pass")]), over()));
        robot.state(8, json!([look("fail")]), json!({}));
        runs.record(&robot.checkout, "", at(1));
        let first = runs.saved().0.into_iter().find(|r| r.run == 7).unwrap();
        let pages = [first.save_web_page().unwrap(), runs.export(&[]).unwrap()];
        assert_eq!(runs.delete(&[], &robot.checkout, at(1)).unwrap(), 1);
        assert!(pages.iter().all(|p| !p.exists()), "they had it too");
        // The robot still says how it went, also to raptaboard started again.
        robot.state(8, json!([look("fail"), turn()]), over());
        runs.record(&robot.checkout, "", at(2));
        Runs::new(dir.clone()).record(&robot.checkout, "", at(3));
        let left: Vec<u64> = runs.saved().0.iter().map(|r| r.run).collect();
        assert_eq!(left, [8]);
        let list = std::fs::read_to_string(dir.join(DELETED)).unwrap();
        assert!(!list.contains("Sam"), "{list}");
        let last = runs.saved().0[0].path.clone();
        assert_eq!(runs.delete(&[last], &robot.checkout, at(3)).unwrap(), 1);
        Runs::new(dir).record(&robot.checkout, "", at(4));
        assert!(!runs.any());
    }

    #[test]
    fn what_a_run_is_for_stays_with_it() {
        let dir = folder("about");
        let mut robot = Robot::new();
        // As the checklists' own window does it: it starts runs, but the
        // main window saves them.
        let mut window = Runs::new(dir.clone());
        window.read_only();
        assert_eq!(window.last_about(), About::default());
        let about = About {
            event: "Utah".into(),
            match_name: "Q2".into(),
            notes: "Hit hard".into(),
        };
        window.starts(&about, 7, "after", at(0)).unwrap();
        let next = window.last_about();
        assert_eq!((&*next.event, &*next.match_name), ("Utah", "Q2"));
        assert_eq!(next.notes, "", "only for that run");
        robot.state(7, json!([look("pass")]), json!({}));
        Runs::new(dir.clone()).record(&robot.checkout, "", at(1));
        // The next one is entered before raptaboard sees the end of this one.
        window.starts(&next, 8, "after", at(2)).unwrap();
        robot.state(7, json!([look("pass"), turn()]), over());
        Runs::new(dir.clone()).record(&robot.checkout, "", at(2));
        assert_eq!(window.saved().0[0].about, about);
        // One started on another computer isn't what was entered here.
        robot.state(9, json!([look("pass")]), over());
        Runs::new(dir.clone()).record(&robot.checkout, "", at(3));
        assert_eq!(window.saved().0[0].about, About::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_page_of_many_has_only_those_picked() {
        let dir = folder("many");
        let mut robot = Robot::new();
        let mut runs = Runs::new(dir);
        for run in 1..=3 {
            let about = About {
                event: "Utah \"R\"".into(),
                match_name: format!("Q{run}"),
                notes: "<i>Hit hard</i>".into(),
            };
            runs.starts(&about, run, "after", at(run as i64)).unwrap();
            robot.state(run, json!([look("fail")]), over());
            runs.record(&robot.checkout, "", at(run as i64));
        }
        let (saved, _) = runs.saved();
        assert_eq!(saved[0].about.match_name, "Q3");
        assert!(saved[0].web_page().contains("<dd>Utah &quot;R&quot;</dd>"));
        let read = |only: &[PathBuf]| std::fs::read_to_string(runs.export(only).unwrap()).unwrap();
        let all = read(&[]);
        assert_eq!(all.matches("<tbody").count(), 3);
        for has in [
            "data-event=\"Utah &quot;R&quot;\" data-match=\"Q2\"",
            "<p>&lt;i&gt;Hit hard&lt;/i&gt;</p>",
        ] {
            assert!(all.contains(has), "{has} in {all}");
        }
        assert!(all.contains("Robot code: main @ 4a40603"));
        assert!(!all.contains("http"), "it needs no internet");
        assert!(!all.contains("<th>Who</th>"), "one person did each run");
        let one = read(&[saved[1].path.clone()]);
        assert!(one.contains("data-match=\"Q2\"") && !one.contains("Q3"));
        assert_eq!(runs.saved().0.len(), 3, "the page isn't taken for a run");
    }

    #[test]
    fn a_folder_that_cannot_be_written_says_so_and_is_tried_again() {
        let dir = folder("blocked");
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        std::fs::write(&dir, "a file in the way").unwrap();
        let mut robot = Robot::new();
        robot.state(7, json!([look("pass")]), over());
        let mut runs = Runs::new(dir.clone());
        runs.record(&robot.checkout, "", at(0));
        assert!(runs.problem.as_ref().unwrap().contains("couldn't be saved"));
        std::fs::remove_file(&dir).unwrap();
        runs.record(&robot.checkout, "", at(0));
        assert!(runs.problem.is_some(), "not at every frame");
        runs.try_again = Some(Instant::now());
        runs.record(&robot.checkout, "", at(0));
        assert_eq!((runs.problem.as_ref(), runs.saved().0.len()), (None, 1));
    }

    #[test]
    fn the_web_page_has_everything_and_only_as_text() {
        let dir = folder("page");
        let mut robot = Robot::new();
        let mut bad = look("fail");
        bad["reason"] = json!("<script>alert(\"x\")</script> & more");
        robot.state(7, json!([bad, turn()]), over());
        let mut runs = Runs::new(dir);
        runs.record(&robot.checkout, "10.32.0.2", at(0));
        let run = runs.of_now(&robot.checkout, at(0)).unwrap();
        let page = std::fs::read_to_string(run.save_web_page().unwrap()).unwrap();
        for has in [
            "After &lt;b&gt;match&lt;/b&gt;: <span class=\"fail\">Failed</span>",
            "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; more",
            "<td>Arm &gt; Turn</td>",
            "<dd>Sam, Alex</dd>",
            "<dd>10.32.0.2</dd>",
        ] {
            assert!(page.contains(has), "{has} in {page}");
        }
        for not in ["<script", "http", "<b>"] {
            assert!(!page.contains(not), "{not}");
        }
        assert_eq!(runs.saved().0.len(), 1, "the page isn't taken for a run");
    }
}
