//! A checklist run in words: what didn't pass and why, then what did. The
//! results screen, the runs saved on this computer and their web page
//! ([`crate::checklist_runs`]) all show this. No egui here.
//!
//! Nothing is worked out about how the run went: the robot did that, and its
//! results are only put in order.
//!
//! Written by Claude.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use super::from_robot::{List, Outcome, Row, State, StepResult, rows};

/// One step's line, or a list's that was skipped whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The lists inside the run's that it's in, then the step:
    /// "Feeder > Block the beam".
    pub place: String,
    /// How its last try ended. `None` if the run never got to it.
    pub result: Option<Outcome>,
    /// What was entered or measured, why, and the note.
    pub details: String,
    /// Who did it, if they gave a name.
    pub by: String,
    /// How the tries before the last ended, in words.
    pub earlier: Vec<String>,
}

impl Line {
    /// The result in words. For a step that passed, only the details.
    pub fn text(&self) -> String {
        match self.result {
            Some(result) => in_words(result, &self.details),
            None => "Not reached".into(),
        }
    }
}

/// How a run went.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The checklist's title, the same for all its versions.
    pub title: String,
    /// Its title with its version, if it has one: `After match (v1)`.
    pub name: String,
    /// How the whole run ended. `None` if it hasn't, as far as is known.
    pub result: Option<Outcome>,
    /// What the run said at the end.
    pub message: String,
    /// What to look at: failed, skipped, stopped or never reached.
    pub wrong: Vec<Line>,
    /// What passed.
    pub right: Vec<Line>,
    /// The checklist's [`versions`], and those of the lists in it.
    pub version: String,
    /// Which robot code the checklist came from, if known.
    pub code: String,
    /// Everyone who did a step, in the order they started.
    pub people: Vec<String>,
}

impl Report {
    /// How the run ended, in words.
    pub fn ended(&self) -> &'static str {
        self.result.map_or("Not finished", Outcome::run_label)
    }
}

/// The report on `state`'s run of the robot's `lists`.
pub fn report(lists: &BTreeMap<String, List>, state: &State) -> Report {
    let top = state.path.first().cloned().unwrap_or_default();
    let title = |id: &String| {
        let list = lists.get(id).filter(|l| !l.title.is_empty());
        list.map_or_else(|| id.clone(), |l| l.title.clone())
    };
    let line = |path: &[String], step: &str, name: &str, unit: &str| {
        let mut tries: Vec<&StepResult> = state
            .results
            .iter()
            .filter(|r| r.path == path && r.step == step)
            .collect();
        let last = tries.pop();
        let inside = path.iter().skip(1).map(title);
        let place: Vec<String> = inside.chain([name.to_owned()]).collect();
        Line {
            place: place.join(" > "),
            result: last.map(|r| r.result),
            details: last.map(|r| details(r, unit)).unwrap_or_default(),
            by: last.map(|r| r.by.clone()).unwrap_or_default(),
            earlier: tries
                .iter()
                .map(|r| match (r.result, details(r, unit)) {
                    (Outcome::Pass, d) if d.is_empty() => Outcome::Pass.label().to_owned(),
                    (Outcome::Pass, d) => format!("{}: {d}", Outcome::Pass.label()),
                    (result, d) => in_words(result, &d),
                })
                .collect(),
        }
    };
    let all = rows(lists, &top);
    let mut lines = Vec::new();
    for row in &all {
        // A heading counts only if the whole list was skipped at once.
        if row.is_heading() && !skipped_whole(state, &all, row) {
            continue;
        }
        let line = line(&row.path, &row.step.id, &row.step.title, &row.step.unit);
        if line.result.is_some() || !inside_skipped(state, &all, row) {
            lines.push(line);
        }
    }
    // A step the robot's lists don't have any more still has its result.
    let mut unknown: Vec<(&[String], &str)> = Vec::new();
    for r in &state.results {
        let known = all.iter().any(|a| a.path == r.path && a.step.id == r.step);
        if !known && !unknown.contains(&(&r.path, &r.step)) {
            unknown.push((&r.path, &r.step));
            lines.push(line(&r.path, &r.step, &r.step, ""));
        }
    }
    let (right, wrong) = lines
        .into_iter()
        .partition(|l| l.result == Some(Outcome::Pass));
    let mut people: Vec<String> = Vec::new();
    for r in &state.results {
        if !r.by.is_empty() && !people.contains(&r.by) {
            people.push(r.by.clone());
        }
    }
    let own = lists.get(&top);
    Report {
        title: title(&top),
        name: own
            .filter(|l| !l.title.is_empty())
            .map_or_else(|| title(&top), List::name),
        version: versions(lists, &top),
        code: own.map(|l| l.code.clone()).unwrap_or_default(),
        result: state.result,
        message: state.message.clone(),
        wrong,
        right,
        people,
    }
}

/// Which version of the list `top` it is, then of those inside it: what the
/// team calls it, and its fingerprint, `1 (3f2a1b), Feeder 0 (9c01de)`.
/// Empty if there's no such list.
pub fn versions(lists: &BTreeMap<String, List>, top: &str) -> String {
    let mut ids = vec![top.to_owned()];
    for row in rows(lists, top) {
        for id in row.path {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let each = ids.iter().filter_map(|id| lists.get(id)).map(|list| {
        let version = list.version.trim();
        let words = match (list.id == top, version) {
            (true, "") => "none".to_owned(),
            (true, _) => version.to_owned(),
            (false, _) => format!("{} {version}", list.title).trim().to_owned(),
        };
        format!("{words} ({})", list.fingerprint())
    });
    each.collect::<Vec<_>>().join(", ")
}

/// Whether the list `heading` heads was skipped in one go: the robot skipped
/// it, and some of its steps have no result. (A list that was gone through
/// gets a result too, once every step has one.)
fn skipped_whole(state: &State, all: &[Row], heading: &Row) -> bool {
    let last = state.last(&heading.path, &heading.step.id);
    last.is_some_and(|r| r.result == Outcome::Skip)
        && all.iter().any(|r| {
            r.path.split_last() == Some((&heading.step.list, &heading.path))
                && state.last(&r.path, &r.step.id).is_none()
        })
}

/// Whether `row` is in a list that was skipped in one go, so having no
/// result is right.
fn inside_skipped(state: &State, all: &[Row], row: &Row) -> bool {
    all.iter().filter(|r| r.is_heading()).any(|heading| {
        row.path.starts_with(&heading.path)
            && row.path.get(heading.path.len()) == Some(&heading.step.list)
            && skipped_whole(state, all, heading)
    })
}

/// A result and its details in words.
fn in_words(result: Outcome, details: &str) -> String {
    match (result, details.is_empty()) {
        (Outcome::Pass, _) => details.to_owned(),
        (result, true) => result.label().to_owned(),
        (result, false) => format!("{}: {details}", result.label()),
    }
}

/// What was entered or measured, why it ended so, and the note.
fn details(r: &StepResult, unit: &str) -> String {
    let mut parts = Vec::new();
    if let Some(value) = &r.value {
        let value = match value {
            Json::String(text) => text.clone(),
            // Battery 7, not 7.0.
            Json::Number(n) => super::format_number(n.as_f64().unwrap_or(f64::NAN)),
            other => other.to_string(),
        };
        parts.push(format!("{value} {unit}").trim_end().to_owned());
    }
    for text in [&r.measured, &r.reason] {
        if !text.is_empty() {
            parts.push(text.clone());
        }
    }
    // Two checks that didn't agree: worth knowing which said what.
    if let (Some(robot), Some(operator)) = (r.robot, r.operator)
        && robot != operator
    {
        let says = |o: Outcome| if o == Outcome::Pass { "yes" } else { "no" };
        parts.push(format!(
            "The robot's check said {}, the operator {}",
            says(robot),
            says(operator)
        ));
    }
    if !r.note.is_empty() {
        parts.push(format!("Note: {}", r.note));
    }
    parts.join("; ")
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use serde_json::json;

    fn lists() -> BTreeMap<String, List> {
        let list = |json: Json| {
            let list: List = serde_json::from_value(json).unwrap();
            (list.id.clone(), list)
        };
        BTreeMap::from([
            list(json!({"id": "after", "title": "After", "steps": [
                {"id": "volts", "kind": "enter", "title": "Voltage", "unit": "V"},
                {"id": "arm", "kind": "list", "title": "The arm", "list": "arm"},
                {"id": "end", "kind": "confirm", "title": "End"}]})),
            list(json!({"id": "arm", "title": "Arm", "steps": [
                {"id": "turn", "kind": "watch", "title": "Turn it"},
                {"id": "stop", "kind": "watch", "title": "Hard stop"}]})),
        ])
    }

    fn run(results: Json) -> Report {
        let state = json!({"run": 3, "path": ["after"], "results": results});
        report(&lists(), &serde_json::from_value(state).unwrap())
    }

    #[test]
    fn what_did_not_pass_comes_first_with_every_try() {
        let turn = |n: u64, result: &str, reason: &str, by: &str| {
            json!({"path": ["after", "arm"], "step": "turn", "try": n, "result": result,
                "reason": reason, "by": by, "robot": "pass", "operator": result})
        };
        let report = run(json!([
            {"path": ["after"], "step": "volts", "try": 1, "result": "fail", "value": 11, "by": "Sam"},
            {"path": ["after"], "step": "volts", "try": 2, "result": "pass", "value": 12.6, "by": "Sam"},
            turn(1, "fail", "It slips", "Alex"),
        ]));
        assert_eq!(report.ended(), "Not finished");
        assert_eq!(report.people, ["Sam", "Alex"]);
        let texts = |lines: &[Line]| -> Vec<(String, String)> {
            lines.iter().map(|l| (l.place.clone(), l.text())).collect()
        };
        let line = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            texts(&report.wrong),
            [
                line(
                    "Arm > Turn it",
                    "Failed: It slips; The robot's check said yes, the operator no"
                ),
                line("Arm > Hard stop", "Not reached"),
                line("End", "Not reached"),
            ]
        );
        assert_eq!(texts(&report.right), [line("Voltage", "12.6 V")]);
        assert_eq!(report.right[0].earlier, ["Failed: 11 V"]);
    }

    #[test]
    fn a_list_skipped_whole_is_one_line() {
        let report = run(json!([
            {"path": ["after"], "step": "arm", "try": 1, "result": "skip", "reason": "No arm"}]));
        let places: Vec<&str> = report.wrong.iter().map(|l| l.place.as_str()).collect();
        assert_eq!(places, ["Voltage", "The arm", "End"]);
    }

    #[test]
    fn a_step_that_is_gone_keeps_its_result() {
        let report = run(json!([
            {"path": ["after"], "step": "old", "try": 1, "result": "fail", "reason": "Loose"}]));
        let old = report.wrong.last().unwrap();
        assert_eq!((old.place.as_str(), &*old.text()), ("old", "Failed: Loose"));
    }
}
