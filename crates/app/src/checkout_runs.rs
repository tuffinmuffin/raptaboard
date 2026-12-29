//! The checklist runs saved on this computer: a file for each, in
//! `~/.raptaboard/checkouts/`, and a web page made from one to print or send.
//!
//! [`Runs::record`] writes the run's file as it goes
//! ([`crate::checkout_desk`]), from its first result on. It's only for
//! reading: no run is carried on from one. So a run in a file with no end,
//! that isn't the one going on, was cut off, and is shown as aborted.
//!
//! Two more files are for the next run: the robot's lists, so one can start
//! with the robot off ([`KeptLists`]), and the last event and names
//! ([`Before`]).
//!
//! Only the main window writes. The checklists' own window, a program of its
//! own, lists the same folder ([`Runs::read_only`]), and can make the web
//! pages and delete runs there. No egui here; `ui/checkout_view.rs` shows the
//! runs.
//!
//! Written by Claude.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

pub use crate::types::checkout::About;
use crate::types::checkout::{List, Outcome, State};
use crate::types::checkout_report::{Line, Report, report};
use crate::types::checkout_run::Run;

/// The folder in `~/.raptaboard` the runs are kept in.
pub const DIR_NAME: &str = "checkouts";
/// The page of many runs, in that folder.
const INDEX: &str = "index.html";
/// See [`Before`].
const NEXT_RUN: &str = "next-run.txt";
/// See [`KeptLists`]. Not `.json`, as every run is.
const LISTS: &str = "robot-lists.txt";
/// The version of the files' format.
const FORMAT: u32 = 1;
/// Said about a run in a file with no end.
const CUT_OFF: &str = "raptaboard was closed before it ended";
/// The most runs listed; older ones are still in the folder.
const MOST_LISTED: usize = 200;
/// What the next run starts with: what was entered for the last one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    /// The event. The match and notes were about that run only.
    pub about: About,
    /// The names used, the last one first.
    pub names: Vec<String>,
    /// The last run's number.
    pub run: u64,
}

/// The robot's lists, as they were when it was last connected.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptLists {
    /// Where it was.
    pub address: String,
    /// When (RFC 3339).
    pub at: String,
    /// The lists, by id.
    pub lists: BTreeMap<String, List>,
}

impl KeptLists {
    /// When it was, for people.
    pub fn when(&self) -> String {
        date(&self.at).map(for_people).unwrap_or_default()
    }
}

/// A run's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RunFile {
    format: u32,
    /// Where the robot (or simulator) was.
    #[serde(default)]
    robot: String,
    /// When it started, and when it last changed (RFC 3339).
    started: String,
    updated: String,
    #[serde(default)]
    about: About,
    /// The lists it used, by id, without the widgets.
    lists: BTreeMap<String, Json>,
    /// Its number, its results, and how it ended if it did.
    state: Json,
}

/// A run, and what's saved with it.
pub struct Saving<'a> {
    /// The run.
    pub run: &'a Run,
    /// What it's for.
    pub about: &'a About,
    /// When it started.
    pub started: DateTime<Local>,
    /// Where the robot is, or was the last time.
    pub robot: &'a str,
}

/// The folder runs are saved in.
#[derive(Debug, Default)]
pub struct Runs {
    /// `None`: nothing is saved or listed, as in tests.
    dir: Option<PathBuf>,
    /// The folder is another window's to write in.
    only_reads: bool,
    /// The id of the run going on, empty for none. Any other without an end
    /// was cut off.
    pub going: String,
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

    fn dir_path(&self) -> &Path {
        self.dir.as_deref().unwrap_or(Path::new(""))
    }

    /// Write `content` to `name` in the folder, if this window may.
    fn keep(&self, name: &str, content: &impl Serialize) -> std::io::Result<()> {
        let Some(dir) = self.dir().filter(|_| !self.only_reads) else {
            return Ok(());
        };
        std::fs::create_dir_all(dir)?;
        write(&dir.join(name), &serde_json::to_string_pretty(content)?)
    }

    fn kept<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = std::fs::read_to_string(self.dir()?.join(name)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Save the run as it is now. Nothing is, before its first result.
    pub fn record(&self, what: &Saving, now: DateTime<Local>) -> std::io::Result<()> {
        let state = what.run.state();
        let Some(top) = state.path.first().filter(|_| !state.results.is_empty()) else {
            return Ok(());
        };
        let mut kept =
            json!({"id": state.id, "run": state.run, "path": [top], "results": state.results});
        if let Some(result) = state.result {
            kept["result"] = json!(result);
            kept["message"] = json!(state.message);
        }
        let bare = |list: &List| {
            // They say nothing about a result.
            let mut list = list.clone();
            for step in &mut list.steps {
                step.widgets.clear();
            }
            json!(list)
        };
        let lists = what.run.lists.iter();
        let file = RunFile {
            format: FORMAT,
            robot: what.robot.to_owned(),
            started: what.started.to_rfc3339(),
            updated: now.to_rfc3339(),
            about: what.about.clone(),
            lists: lists.map(|(id, list)| (id.clone(), bare(list))).collect(),
            state: kept,
        };
        let name = what.started.format("%Y-%m-%d_%H-%M-%S");
        // An id has nothing else in it, but it comes from outside.
        let safe = |c: &char| c.is_ascii_alphanumeric() || *c == '-';
        let list: String = top.chars().filter(safe).take(64).collect();
        self.keep(
            &format!("{name}_{list}_run-{}.json", what.run.number),
            &file,
        )
    }

    /// What the next run starts with.
    pub fn before(&self) -> Before {
        self.kept(NEXT_RUN).unwrap_or_default()
    }

    /// Keep that, for after raptaboard was closed too.
    pub fn keep_before(&self, before: &Before) -> std::io::Result<()> {
        self.keep(NEXT_RUN, before)
    }

    /// The robot's lists, from the last time it was connected.
    pub fn lists(&self) -> Option<KeptLists> {
        self.kept(LISTS)
    }

    /// Keep those.
    pub fn keep_lists(&self, lists: &KeptLists) -> std::io::Result<()> {
        self.keep(LISTS, lists)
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
            .filter_map(|name| self.open(self.dir_path().join(name)))
            .collect();
        (runs, older)
    }

    fn open(&self, path: PathBuf) -> Option<SavedRun> {
        let file = read(&path)?;
        let mut state: State = serde_json::from_value(file.state).ok()?;
        if state.result.is_none() && (state.id.is_empty() || state.id != self.going) {
            state.result = Some(Outcome::Stopped);
            state.message = CUT_OFF.to_owned();
        }
        let read = |(id, list): (String, Json)| Some((id, serde_json::from_value(list).ok()?));
        let lists: BTreeMap<String, List> = file.lists.into_iter().filter_map(read).collect();
        Some(SavedRun {
            path,
            started: date(&file.started)?,
            robot: file.robot,
            run: state.run?,
            about: file.about,
            report: report(&lists, &state),
        })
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
        let files = self.files(only).into_iter();
        let runs: Vec<SavedRun> = files.filter_map(|path| self.open(path)).collect();
        let path = self.dir_path().join(INDEX);
        write(&path, &index_page(&runs))?;
        Ok(path)
    }

    /// Delete the runs in the files `only`, or all of them if it's empty,
    /// with their web pages and the page of many, which may have them. The
    /// one going on is kept. Says how many were deleted.
    pub fn delete(&self, only: &[PathBuf]) -> std::io::Result<usize> {
        let mut files = self.files(only);
        files.retain(|path| {
            let id = read(path).map(|f| f.state["id"].clone());
            self.going.is_empty() || id != Some(json!(self.going))
        });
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

    /// The saved run with the id `id`, one of the newest.
    pub fn with_id(&self, id: &str) -> Option<SavedRun> {
        let names = self.dir().map(names)?;
        let mut newest = names.iter().rev().take(MOST_LISTED);
        newest.find_map(|name| {
            let path = self.dir_path().join(name);
            let its = read(&path)?.state["id"] == *id;
            its.then(|| self.open(path)).flatten()
        })
    }
}

/// A run saved on this computer.
#[derive(Debug, Clone)]
pub struct SavedRun {
    /// Its file.
    pub path: PathBuf,
    /// When it started.
    pub started: DateTime<Local>,
    /// Where the robot (or simulator) was. Empty if it was never connected.
    pub robot: String,
    /// Its number on this computer.
    pub run: u64,
    /// What it was for.
    pub about: About,
    /// How it went.
    pub report: Report,
}

impl SavedRun {
    /// When it was, for people.
    pub fn when(&self) -> String {
        for_people(self.started)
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
        let title = text(&report.name);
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
            facts.push(("Why it ended", report.message.clone()));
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
        let name = text(&report.name);
        let ended = report.ended();
        let mut rows = format!(
            "<tbody data-when=\"{}\" data-list=\"{title}\" data-event=\"{event}\" \
             data-match=\"{match_name}\" data-result=\"{ended}\" data-who=\"{who}\">\n\
             <tr><td>{}</td><td>{name}</td><td>{event}</td><td>{match_name}</td>\
             <td class=\"{}\">{ended}</td><td>{who}</td></tr>\n<tr class=\"more\"><td colspan=\"6\">",
            self.started.timestamp(),
            text(&self.when()),
            class(report.result),
        );
        if !self.about.notes.is_empty() {
            let _ = write!(rows, "<p>{}</p>", text(&self.about.notes));
        }
        let _ = writeln!(
            rows,
            "<details><summary>{} to look at, {} passed</summary>",
            report.wrong.len(),
            report.right.len()
        );
        for (name, value) in self.made_of() {
            let _ = write!(rows, "<p class=\"try\">{name}: {}</p>", text(value));
        }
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
        "<footer>Made by raptaboard {} from the checklist's answers and what the robot measured. \
         Times are from the computer that saved it.</footer>\n{script}</body>\n</html>\n",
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

pub(crate) fn for_people(at: DateTime<Local>) -> String {
    at.format("%b %-d, %Y %H:%M").to_string()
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
    use chrono::TimeDelta;

    use super::*;
    use crate::types::checkout_report::versions;

    /// A folder of the test's own, empty.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("raptaboard-runs-{}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn lists() -> BTreeMap<String, List> {
        let widget = json!({"title": "Beam", "type": "Boolean Box", "x": 0.0, "y": 0.0,
            "width": 128.0, "height": 128.0, "properties": {"topic": "/Beam"}});
        [
            json!({"id": "after", "title": "After <b>match</b>", "version": "3",
                "code": "main @ 4a40603 (uncommitted code)", "steps": [
                {"id": "look", "kind": "confirm", "title": "Look", "widgets": [widget]},
                {"id": "arm", "kind": "list", "title": "Arm", "list": "arm"}]}),
            json!({"id": "arm", "title": "Arm", "steps": [
                {"id": "turn", "kind": "confirm", "title": "Turn"}]}),
            json!({"id": "other", "title": "Other", "steps": []}),
        ]
        .map(|l| {
            let list: List = serde_json::from_value(l).unwrap();
            (list.id.clone(), list)
        })
        .into()
    }

    /// Run `number`, started at that hour, and saved after each `action`.
    struct Bench {
        run: Run,
        about: About,
        started: DateTime<Local>,
    }

    impl Bench {
        fn new(number: u64) -> Bench {
            let run = Run::new(format!("r{number}"), number, &lists(), "after", "Sam", 0.0);
            Bench {
                run: run.unwrap(),
                about: About {
                    event: "Utah \"R\"".into(),
                    match_name: format!("Q{number}"),
                    notes: "<i>Hit hard</i>".into(),
                },
                started: at(number as i64),
            }
        }

        fn save(&self, runs: &Runs) -> std::io::Result<()> {
            let what = Saving {
                run: &self.run,
                about: &self.about,
                started: self.started,
                robot: "10.32.0.2",
            };
            runs.record(&what, at(0))
        }

        fn tap(&mut self, runs: &Runs, action: &str, more: Json) {
            let mut request = self.run.state().request(action);
            request.extend(more.as_object().unwrap().clone());
            self.run.answer(&request, 2.5).unwrap();
            self.save(runs).unwrap();
        }

        /// The first step doesn't work, for `reason`, and the rest is skipped.
        fn fail(&mut self, runs: &Runs, reason: &str) {
            self.tap(runs, "fail", json!({"note": reason}));
            self.tap(runs, "next", json!({}));
            self.tap(runs, "start", json!({"by": "Alex"}));
            self.tap(runs, "pass", json!({}));
        }
    }

    fn at(hour: i64) -> DateTime<Local> {
        date("2027-01-09T12:00:00Z").unwrap() + TimeDelta::hours(hour)
    }

    #[test]
    fn a_run_is_saved_as_it_goes_in_one_file() {
        let dir = folder("as-it-goes");
        let mut runs = Runs::new(dir.clone());
        let mut bench = Bench::new(7);
        runs.going = "r7".into();
        bench.save(&runs).unwrap();
        assert!(!runs.any(), "nothing to keep yet");
        bench.tap(&runs, "fail", json!({}));
        let (saved, older) = runs.saved();
        assert_eq!((saved.len(), older), (1, 0));
        assert_eq!(saved[0].started, at(7));
        assert_eq!(saved[0].report.ended(), "Not finished");
        // raptaboard closed now, and opened again.
        let cut_off = &Runs::new(dir.clone()).saved().0[0].report;
        assert_eq!((cut_off.ended(), &*cut_off.message), ("Aborted", CUT_OFF));
        bench.tap(&runs, "retry", json!({}));
        bench.fail(&runs, "");
        let (saved, _) = runs.saved();
        assert_eq!(saved.len(), 1);
        let run = &saved[0];
        assert_eq!((run.run, &*run.robot), (7, "10.32.0.2"));
        assert_eq!(run.report.title, "After <b>match</b>");
        assert_eq!(run.report.ended(), "Failed");
        assert_eq!(run.report.people, ["Sam", "Alex"]);
        let page = run.web_page();
        assert!(page.contains("<th>Who</th>") && page.contains("<td>Alex</td>"));
        // Saved without the widgets, and still the same checklist.
        assert!(
            lists()
                .values()
                .any(|l| l.steps.iter().any(|s| !s.widgets.is_empty()))
        );
        assert_eq!(run.report.version, versions(&lists(), "after"));
        assert!(page.contains("<dt>Checklist version</dt><dd>3 ("));
        assert!(page.contains("<dt>Robot code</dt><dd>main @ 4a40603 (uncommitted code)</dd>"));
        let text = std::fs::read_to_string(&run.path).unwrap();
        for not_kept in ["Boolean Box", "Other"] {
            assert!(!text.contains(not_kept), "{not_kept}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(runs.with_id("r7").unwrap().run, 7);
        assert!(runs.with_id("r8").is_none());
    }

    #[test]
    fn only_the_main_window_writes_and_a_bad_file_is_left_out() {
        let dir = folder("reads");
        let mut window = Runs::new(dir.clone());
        window.read_only();
        Bench::new(7).fail(&window, "");
        window.keep_before(&Before::default()).unwrap();
        assert!(!dir.exists());
        Bench::new(7).fail(&Runs::default(), "");
        Bench::new(7).fail(&Runs::new(dir.clone()), "");
        std::fs::write(dir.join("2027-notes.json"), "{}").unwrap();
        assert_eq!(window.saved().0.len(), 1);
    }

    #[test]
    fn deleting_leaves_the_one_going_on() {
        let mut runs = Runs::new(folder("deleted"));
        Bench::new(7).fail(&runs, "");
        runs.going = "r8".into();
        Bench::new(8).tap(&runs, "fail", json!({}));
        let first = runs.with_id("r7").unwrap();
        let pages = [first.save_web_page().unwrap(), runs.export(&[]).unwrap()];
        assert_eq!(runs.delete(&[]).unwrap(), 1);
        assert!(pages.iter().all(|p| !p.exists()), "they had it too");
        let left = runs.saved().0;
        assert_eq!((left.len(), left[0].run), (1, 8));
        runs.going.clear();
        assert_eq!(runs.delete(&[left[0].path.clone()]).unwrap(), 1);
        assert!(!runs.any());
    }

    #[test]
    fn what_the_next_run_starts_with_is_kept() {
        let runs = Runs::new(folder("before"));
        assert_eq!((runs.before(), runs.lists()), (Before::default(), None));
        let mut before = Before {
            names: vec!["Alex".into(), "Sam".into()],
            run: 7,
            ..Before::default()
        };
        before.about.event = "Utah".into();
        runs.keep_before(&before).unwrap();
        assert_eq!(runs.before(), before);
        let kept = KeptLists {
            address: "10.32.0.2".into(),
            at: at(0).to_rfc3339(),
            lists: lists(),
        };
        runs.keep_lists(&kept).unwrap();
        assert_eq!(runs.lists(), Some(kept), "their widgets too");
        assert!(!runs.any(), "they aren't runs");
        // Written by an earlier raptaboard.
        let old = r#"{"about": {"event": "Pit"}, "run": 3, "list": "a", "at": "x"}"#;
        std::fs::write(runs.dir_path().join(NEXT_RUN), old).unwrap();
        assert_eq!((&*runs.before().about.event, runs.before().run), ("Pit", 3));
    }

    #[test]
    fn the_page_of_many_has_only_those_picked() {
        let runs = Runs::new(folder("many"));
        for run in 1..=3 {
            let mut bench = Bench::new(run);
            bench.tap(&runs, "fail", json!({}));
            bench.tap(&runs, "end", json!({}));
        }
        let (saved, _) = runs.saved();
        assert_eq!(saved[0].about.match_name, "Q3");
        assert!(saved[0].web_page().contains("<dd>Utah &quot;R&quot;</dd>"));
        let read = |only: &[PathBuf]| std::fs::read_to_string(runs.export(only).unwrap()).unwrap();
        let all = read(&[]);
        assert_eq!(all.matches("<tbody").count(), 3);
        for has in [
            "data-event=\"Utah &quot;R&quot;\" data-match=\"Q2\" data-result=\"Aborted\"",
            "<p>&lt;i&gt;Hit hard&lt;/i&gt;</p>",
        ] {
            assert!(all.contains(has), "{has} in {all}");
        }
        // Which code it was is only seen with the details open.
        let details = all.split("<details>").nth(1).unwrap();
        let details = details.split("</details>").next().unwrap();
        assert!(details.contains("Robot code: main @ 4a40603"), "{details}");
        assert_eq!(all.matches("Robot code: ").count(), 3);
        // The version is with the name, and the filter still has one box per list.
        assert!(all.contains("<td>After &lt;b&gt;match&lt;/b&gt; (v3)</td>"));
        assert!(all.contains("data-list=\"After &lt;b&gt;match&lt;/b&gt;\""));
        assert!(!all.contains("http"), "it needs no internet");
        assert!(!all.contains("<th>Who</th>"), "one person did each run");
        let one = read(&[saved[1].path.clone()]);
        assert!(one.contains("data-match=\"Q2\"") && !one.contains("Q3"));
        assert_eq!(runs.saved().0.len(), 3, "the page isn't taken for a run");
    }

    #[test]
    fn the_web_page_has_everything_and_only_as_text() {
        let runs = Runs::new(folder("page"));
        Bench::new(7).fail(&runs, "<script>alert(\"x\")</script> & more");
        let run = runs.with_id("r7").unwrap();
        let page = std::fs::read_to_string(run.save_web_page().unwrap()).unwrap();
        for has in [
            "After &lt;b&gt;match&lt;/b&gt; (v3): <span class=\"fail\">Failed</span>",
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
