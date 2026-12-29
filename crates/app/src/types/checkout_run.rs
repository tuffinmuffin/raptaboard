//! One time through a checklist: which step is next, what counts as an
//! answer, and every result so far.
//!
//! raptaboard has the run, so a checklist goes on while the robot is off,
//! such as to read the battery's voltage (`docs/checklists.md`, "raptaboard
//! keeps the run"). The robot does what only it can: it looks at the sensors
//! and runs the motors of the step that's open, and says how that went
//! ([`StepNow`]). Nothing here can start a motor.
//!
//! No NetworkTables, no clock and no egui: times come in as seconds.
//!
//! Written by Claude.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use super::checkout::{Kind, List, Outcome, Phase, State, Step, StepResult, Verdict, rows};

/// The most letters a name can have.
const NAME_LENGTH: usize = 64;
/// Said on a step that needs the robot, while it isn't there.
pub const ROBOT_NEEDED: &str = "Turn the robot on and connect to it";

/// What the robot says about the step that's open, as robot code publishes it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StepNow {
    /// The run's id ([`Run::id`]) and turn ([`Run::turn`]) it's about.
    /// Anything about an earlier turn is late, and doesn't count.
    pub run: String,
    /// See [`StepNow::run`].
    pub turn: u64,
    /// How far the check is.
    pub phase: CheckPhase,
    /// What the operator should do now.
    pub message: String,
    /// Once done: whether the robot is content.
    pub passed: bool,
    /// Once done: what it measured.
    pub measured: String,
    /// Once done: why it failed.
    pub reason: String,
    /// What the check's sensor reads now, such as `12.4 V`.
    pub reads: String,
}

/// How far the robot is with a step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckPhase {
    /// It needs the operator's answer to go on, such as with their hand still
    /// in the beam.
    Asking,
    /// Its motors can't run now; the message says why.
    Blocked,
    /// Its motors wait for their button.
    Ready,
    /// Its motors run.
    Running,
    /// It's finished.
    Done,
    /// It's looking.
    #[default]
    #[serde(other)]
    Waiting,
}

/// One step in the row of all steps.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    path: Vec<String>,
    step: Step,
    /// The places of the `list` steps it's in, the outermost first.
    parents: Vec<usize>,
}

/// What the robot's check found.
#[derive(Debug, Clone, PartialEq)]
struct Found {
    passed: bool,
    measured: String,
    reason: String,
}

/// One time through a checklist.
#[derive(Debug, Clone)]
pub struct Run {
    /// What the robot tells runs apart by: different for every run.
    pub id: String,
    /// Its number on this computer.
    pub number: u64,
    /// Who is doing it now.
    pub by: String,
    /// The lists as they were when it started: the robot's may change.
    pub lists: BTreeMap<String, List>,
    /// Goes up each time a step is opened, also again. The robot starts its
    /// check over when this changes.
    pub turn: u64,
    row: Vec<Place>,
    at: usize,
    phase: Phase,
    message: String,
    results: Vec<StepResult>,
    note: String,
    result: Option<Outcome>,
    /// When the step was opened.
    began: f64,
    found: Option<Found>,
    reads: String,
    /// The operator said yes, in the middle of the check or after it.
    answered: bool,
    /// Nothing more was needed since that yes.
    just_answered: bool,
}

type Answer = Result<(), String>;

fn refuse(why: &str) -> Answer {
    Err(why.to_owned())
}

fn words<'a>(request: &'a Map<String, Json>, key: &str) -> Option<&'a str> {
    let text = request.get(key)?.as_str()?.trim();
    Some(text).filter(|t| !t.is_empty())
}

impl Run {
    /// Start the checklist `list` of `lists` at `now`. `None` if there's
    /// nothing in it.
    pub fn new(
        id: String,
        number: u64,
        lists: &BTreeMap<String, List>,
        list: &str,
        by: &str,
        now: f64,
    ) -> Option<Run> {
        let mut row: Vec<Place> = Vec::new();
        // The `list` steps around the row being added.
        let mut open: Vec<usize> = Vec::new();
        for (i, line) in rows(lists, list).into_iter().enumerate() {
            open.truncate(line.path.len() - 1);
            row.push(Place {
                path: line.path,
                step: line.step.clone(),
                parents: open.clone(),
            });
            if line.step.kind == Kind::List {
                open.push(i);
            }
        }
        if row.is_empty() {
            return None;
        }
        let used = |id: &String| row.iter().any(|p| p.path.contains(id));
        let mut run = Run {
            id,
            number,
            by: String::new(),
            lists: BTreeMap::new(),
            turn: 0,
            at: 0,
            phase: Phase::Waiting,
            message: String::new(),
            results: Vec::new(),
            note: String::new(),
            result: None,
            began: now,
            found: None,
            reads: String::new(),
            answered: false,
            just_answered: false,
            row: Vec::new(),
        };
        let kept = lists.iter().filter(|(id, _)| used(id));
        run.lists = kept.map(|(id, l)| (id.clone(), l.clone())).collect();
        run.row = row;
        run.name(by);
        run.open_step(now);
        Some(run)
    }

    fn here(&self) -> &Place {
        &self.row[self.at]
    }

    /// Whether it's over.
    pub fn finished(&self) -> bool {
        self.phase == Phase::Finished
    }

    /// Why the run can't go on with a robot that has the lists `robots`: new
    /// code may check something else under the same names. `None` if it can.
    ///
    /// The lists come one by one, so one that isn't there may only be late,
    /// unless the others are from different code. With `fingerprints` off,
    /// only the version and the code count.
    pub fn changed(&self, robots: &BTreeMap<String, List>, fingerprints: bool) -> Option<String> {
        let named = |code: &str| if code.is_empty() { "not known" } else { code }.to_owned();
        let codes = |old: &List, new: &List| {
            format!(
                "The robot's code changed during this run. It was {}. Now it's {}",
                named(&old.code),
                named(&new.code)
            )
        };
        self.lists
            .iter()
            .find_map(|(id, old)| match robots.get(id) {
                Some(new) if new.code != old.code => Some(codes(old, new)),
                Some(new) if new.version.trim() != old.version.trim() => Some(format!(
                    "The robot's checklist changed during this run, from {} to {}",
                    old.name(),
                    new.name()
                )),
                Some(new) if !fingerprints || new.fingerprint() == old.fingerprint() => None,
                // The version wasn't changed with it.
                Some(new) => Some(format!(
                    "The robot's checklist {} changed during this run. Its fingerprint was {}. Now it's {}",
                    old.name(),
                    old.fingerprint(),
                    new.fingerprint()
                )),
                None => {
                    let other = |l: &&List| {
                        !l.code.is_empty() && !old.code.is_empty() && l.code != old.code
                    };
                    robots.values().find(other).map(|new| codes(old, new))
                }
            })
    }

    /// Whether the robot has something to do now: a check or motors, not
    /// decided yet.
    pub fn needs_robot(&self) -> bool {
        matches!(self.here().step.kind, Kind::Watch | Kind::Run)
            && self.found.is_none()
            && !matches!(self.phase, Phase::Failed | Phase::Finished)
    }

    /// Whether the step has passed and only waits for the operator to go on.
    fn waits_for_next(&self) -> bool {
        let step = &self.here().step;
        self.phase == Phase::Judging
            && self.found.is_some()
            && step.acknowledge
            && (step.verdict == Verdict::Robot || self.answered)
    }

    /// The run as the screen shows it, and as it's saved.
    pub fn state(&self) -> State {
        let here = self.here();
        let done = self.count(&here.path, &here.step.id);
        let over = matches!(self.phase, Phase::Failed | Phase::Finished);
        State {
            id: self.id.clone(),
            run: Some(self.number),
            by: self.by.clone(),
            path: here.path.clone(),
            step: here.step.id.clone(),
            tries: if over && done > 0 { done } else { done + 1 },
            phase: self.phase,
            passed: self.waits_for_next(),
            message: self.message.clone(),
            result: self.result,
            results: self.results.clone(),
        }
    }

    /// The run as the robot gets it (`schemas/checkout/run.schema.json`).
    /// `open` is whether the robot has something to do: also once its check is
    /// done, until the step is decided, for what its sensor reads.
    pub fn for_robot(&self) -> Json {
        let here = self.here();
        let its = matches!(here.step.kind, Kind::Watch | Kind::Run);
        let over = matches!(self.phase, Phase::Failed | Phase::Finished);
        let mut run = json!({
            "id": self.id, "number": self.number, "list": self.row[0].path[0],
            "path": here.path, "step": here.step.id, "turn": self.turn,
            "open": its && !over, "answered": self.answered,
            "by": self.by, "results": self.results,
        });
        if let Some(result) = self.result {
            run["result"] = json!(result);
        }
        run
    }

    fn count(&self, path: &[String], step: &str) -> u64 {
        let same = |r: &&StepResult| r.path == path && r.step == step;
        self.results.iter().filter(same).count() as u64
    }

    fn last(&self, path: &[String], step: &str) -> Option<&StepResult> {
        let mut found = self.results.iter().rev();
        found.find(|r| r.path == path && r.step == step)
    }

    fn open_step(&mut self, now: f64) {
        self.turn += 1;
        self.began = now;
        self.found = None;
        self.reads.clear();
        self.note.clear();
        (self.answered, self.just_answered) = (false, false);
        self.rest(Phase::Waiting, "");
    }

    fn rest(&mut self, phase: Phase, message: &str) {
        self.phase = phase;
        self.message = message.to_owned();
    }

    // What the robot says

    /// Take in what the robot says about the step: `None` while it isn't
    /// connected. Call it whenever that may have changed.
    pub fn robot(&mut self, says: Option<&StepNow>, now: f64) {
        let Some(says) = says else {
            if self.needs_robot() && self.phase != Phase::Blocked {
                // Its check is lost, and so is what it was told.
                self.turn += 1;
                (self.answered, self.just_answered) = (false, false);
            }
            if self.needs_robot() {
                self.rest(Phase::Blocked, ROBOT_NEEDED);
            }
            return;
        };
        if says.run != self.id || says.turn != self.turn {
            if self.needs_robot() && self.message == ROBOT_NEEDED {
                self.rest(Phase::Waiting, "");
            }
            return;
        }
        self.reads.clone_from(&says.reads);
        if !self.needs_robot() {
            return;
        }
        let phase = match says.phase {
            CheckPhase::Done => {
                let found = Found {
                    passed: says.passed,
                    measured: says.measured.clone(),
                    reason: says.reason.clone(),
                };
                return self.decide(found, now);
            }
            // It hasn't seen the yes yet.
            CheckPhase::Asking if self.answered => return,
            CheckPhase::Asking => Phase::Judging,
            CheckPhase::Waiting => {
                self.just_answered = false;
                Phase::Waiting
            }
            CheckPhase::Blocked => Phase::Blocked,
            CheckPhase::Ready => Phase::Ready,
            CheckPhase::Running => Phase::Running,
        };
        self.rest(phase, &says.message);
    }

    /// The robot's check is finished: ask the operator too, or that's the
    /// result.
    fn decide(&mut self, found: Found, now: f64) {
        let step = &self.here().step;
        let (verdict, acknowledge) = (step.verdict, step.acknowledge);
        let settled = verdict == Verdict::Robot || self.answered;
        let look = found.passed && settled && acknowledge && !self.just_answered;
        let robots_no = verdict == Verdict::Both && !found.passed;
        let passed = found.passed;
        let measured = found.measured.clone();
        self.found = Some(found);
        if !look && (verdict == Verdict::Robot || robots_no) {
            // They may have said yes before the check failed.
            self.finish_step(passed, self.answered.then_some(true), now);
        } else if !look && self.answered {
            self.finish_step(true, Some(true), now);
        } else {
            self.rest(Phase::Judging, &measured);
        }
    }

    // Results

    fn finish_step(&mut self, passed: bool, operator: Option<bool>, now: f64) {
        let outcome = |ok: bool| if ok { Outcome::Pass } else { Outcome::Fail };
        let both = self.here().step.verdict == Verdict::Both;
        let mut result = self.result_here(outcome(passed), now);
        result.measured = self.measured();
        if both {
            // Asked in the middle of the check, it was fine until then.
            result.robot = Some(outcome(self.found.as_ref().is_none_or(|f| f.passed)));
            result.operator = operator.map(outcome);
        }
        if !passed {
            result.reason = match (operator, self.waits_for_next()) {
                (Some(false), true) => "The operator said it doesn't work".into(),
                (Some(false), false) => "The operator said no".into(),
                _ => self
                    .found
                    .as_ref()
                    .map_or(String::new(), |f| f.reason.clone()),
            };
        }
        self.settle(result, now);
    }

    /// Keep `result`, and go on if it passed.
    fn settle(&mut self, result: StepResult, now: f64) {
        let (passed, reason) = (result.result == Outcome::Pass, result.reason.clone());
        self.results.push(result);
        if passed {
            self.pass_by(self.at, now);
        } else {
            self.rest(Phase::Failed, &reason);
        }
    }

    /// What the check found, and what it reads as the operator goes on, if
    /// that's different by then.
    fn measured(&self) -> String {
        let Some(found) = &self.found else {
            return String::new();
        };
        let same = format!(" {} ", found.measured).contains(&format!(" {} ", self.reads));
        if !self.waits_for_next() || self.reads.is_empty() || same {
            return found.measured.clone();
        }
        format!("{}, {} at the end", found.measured, self.reads)
    }

    fn result_at(&self, path: &[String], step: &str, result: Outcome) -> StepResult {
        StepResult {
            path: path.to_vec(),
            step: step.to_owned(),
            tries: self.count(path, step) + 1,
            result,
            reason: String::new(),
            measured: String::new(),
            value: None,
            note: String::new(),
            by: self.by.clone(),
            robot: None,
            operator: None,
            seconds: None,
        }
    }

    /// A result of the step it's at, with its note.
    fn result_here(&mut self, result: Outcome, now: f64) -> StepResult {
        let here = self.here();
        let mut made = self.result_at(&here.path, &here.step.id, result);
        if here.step.kind != Kind::List {
            made.seconds = Some(((now - self.began) * 10.0).round() / 10.0);
            made.note = std::mem::take(&mut self.note);
        }
        made
    }

    /// To the step after the one at `place`, past every step in it if it's a
    /// list, closing the lists that end here.
    fn pass_by(&mut self, place: usize, now: f64) {
        let mut inside = self.row[place].parents.clone();
        inside.push(place);
        let mut to = self.at + 1;
        while self
            .row
            .get(to)
            .is_some_and(|p| p.parents.starts_with(&inside))
        {
            to += 1;
        }
        let here = self.row[place].clone();
        let after = self.row.get(to).map_or(&[][..], |p| &p.parents);
        let staying = after
            .iter()
            .zip(&here.parents)
            .take_while(|(a, b)| a == b)
            .count();
        for depth in (staying..here.parents.len()).rev() {
            let result = self.list_result(&here.path[..depth + 2]);
            let holder = self.row[here.parents[depth]].step.id.clone();
            let mut line = self.result_at(&here.path[..=depth], &holder, result);
            line.reason = match result {
                Outcome::Skip => "Some steps were skipped".into(),
                Outcome::Stopped => "Some steps were stopped".into(),
                _ => String::new(),
            };
            self.results.push(line);
        }
        if to < self.row.len() {
            self.at = to;
            self.open_step(now);
        } else {
            self.result = Some(self.list_result(&here.path[..1]));
            self.rest(Phase::Finished, "");
        }
    }

    /// A list's result from its steps' last tries: the worst of them.
    fn list_result(&self, path: &[String]) -> Outcome {
        let worst = |a: Outcome, b: Outcome| {
            let order = [Outcome::Stopped, Outcome::Fail, Outcome::Skip];
            let found = order.into_iter().find(|o| a == *o || b == *o);
            found.unwrap_or(Outcome::Pass)
        };
        let steps = path.last().and_then(|id| self.lists.get(id));
        let steps = steps.map_or(&[][..], |l| &l.steps);
        let mut all = Outcome::Pass;
        for step in steps {
            let result = self.last(path, &step.id).map(|r| r.result);
            all = worst(all, result.unwrap_or(Outcome::Skip));
            // Skipping the rest of a list doesn't hide what failed in it.
            let looped = path.contains(&step.list);
            if step.kind == Kind::List && result == Some(Outcome::Skip) && !looped {
                let inner: Vec<String> = path.iter().chain([&step.list]).cloned().collect();
                all = worst(all, self.list_result(&inner));
            }
        }
        all
    }

    // What the operator does

    /// Do what the operator asked, as [`State::request`] writes it.
    ///
    /// # Errors
    /// Why it doesn't count now, for the operator.
    pub fn answer(&mut self, request: &Map<String, Json>, now: f64) -> Answer {
        let action = request.get("action").and_then(Json::as_str).unwrap_or("");
        if self.finished() || request.get("run").and_then(Json::as_u64) != Some(self.number) {
            return refuse("That run is over");
        }
        if action == "end" {
            self.name(words(request, "by").unwrap_or(""));
            self.stop(words(request, "reason").unwrap_or("Ended early"), now);
            return Ok(());
        }
        let path: Vec<&str> = request
            .get("path")
            .and_then(Json::as_array)
            .map(|p| p.iter().filter_map(Json::as_str).collect())
            .unwrap_or_default();
        let step = request.get("step").and_then(Json::as_str).unwrap_or("");
        let tries = request.get("try").and_then(Json::as_u64);
        // The whole list a skip is for, if it's one the run is in.
        let mut whole = None;
        if action == "skip" {
            let around = self.here().parents.iter().copied();
            whole = around
                .into_iter()
                .find(|p| self.row[*p].path == path && self.row[*p].step.id == step);
        }
        let expected = match whole {
            Some(place) => {
                let list = &self.row[place];
                Some(self.count(&list.path, &list.step.id) + 1)
            }
            None if self.here().path == path && self.here().step.id == step => {
                Some(self.state().tries)
            }
            None => None,
        };
        if expected.is_none() || tries != expected {
            return refuse("That was for an earlier step");
        }
        let before = (self.by.clone(), self.note.clone());
        self.name(words(request, "by").unwrap_or(""));
        if action != "note"
            && let Some(note) = words(request, "note")
        {
            self.note = note.to_owned();
        }
        let done = match (action, whole) {
            ("skip", Some(place)) => self.skip(place, request, now),
            ("skip", None) => self.skip(self.at, request, now),
            ("pass", _) => self.pass(now),
            ("fail", _) => self.fail(now),
            ("start", _) => self.start_list(now),
            ("enter", _) => self.enter(request, now),
            ("note", _) => self.add_note(request),
            ("retry", _) => self.retry(now),
            ("next", _) => self.next(now),
            ("back", _) => self.back(now),
            _ => Err(format!("raptaboard doesn't know {action:?}")),
        };
        if done.is_err() {
            (self.by, self.note) = before;
        }
        done
    }

    fn name(&mut self, by: &str) {
        if !by.trim().is_empty() {
            self.by = by.trim().chars().take(NAME_LENGTH).collect();
        }
    }

    fn pass(&mut self, now: f64) -> Answer {
        let kind = self.here().step.kind;
        if self.phase == Phase::Judging {
            if self.found.is_some() {
                self.finish_step(true, Some(true), now);
            } else {
                // Asked in the middle of the check: it carries on from here.
                (self.answered, self.just_answered) = (true, true);
                self.rest(Phase::Waiting, "");
            }
            return Ok(());
        }
        match kind {
            Kind::Confirm if self.phase == Phase::Waiting => {
                let result = self.result_here(Outcome::Pass, now);
                self.settle(result, now);
                Ok(())
            }
            Kind::Watch => refuse("The robot decides this step"),
            Kind::List => refuse("Start this list, or skip it"),
            _ => refuse("This step can't be passed now"),
        }
    }

    fn fail(&mut self, now: f64) -> Answer {
        if self.phase == Phase::Failed {
            return refuse("It has already failed");
        }
        if self.here().step.kind == Kind::List {
            return refuse("Start this list, or skip it");
        }
        if self.phase == Phase::Judging {
            self.finish_step(false, Some(false), now);
        } else {
            // Before the robot decided: what it would have found isn't known.
            let mut result = self.result_here(Outcome::Fail, now);
            result.reason = "The operator said it doesn't work".into();
            self.results.push(result);
            self.rest(Phase::Failed, "");
        }
        Ok(())
    }

    /// Skip the step at `place`: this one, or a list the run is in.
    fn skip(&mut self, place: usize, request: &Map<String, Json>, now: f64) -> Answer {
        let Some(reason) = words(request, "reason") else {
            return refuse("Skipping needs a reason");
        };
        let mut result = if place == self.at {
            if self.phase == Phase::Failed {
                return refuse("It has already failed");
            }
            self.result_here(Outcome::Skip, now)
        } else {
            let list = &self.row[place];
            self.result_at(&list.path, &list.step.id, Outcome::Skip)
        };
        result.reason = reason.to_owned();
        self.results.push(result);
        self.pass_by(place, now);
        Ok(())
    }

    fn start_list(&mut self, now: f64) -> Answer {
        if self.here().step.kind != Kind::List {
            return refuse("There is no list to start now");
        }
        let inside = |p: &Place| p.parents.last() == Some(&self.at);
        if !self.row.get(self.at + 1).is_some_and(inside) {
            return refuse("There is nothing in this list: skip it");
        }
        self.at += 1;
        self.open_step(now);
        Ok(())
    }

    fn enter(&mut self, request: &Map<String, Json>, now: f64) -> Answer {
        let step = &self.here().step;
        if step.kind != Kind::Enter || self.phase != Phase::Waiting {
            return refuse("There is nothing to enter now");
        }
        let value = request.get("value").cloned().unwrap_or_default();
        if step.value == "number" {
            let Some(number) = value.as_f64() else {
                return refuse("It has to be a number");
            };
            let says = |most: &str, limit: f64| {
                let text = format!("It has to be at {most} {limit} {}", step.unit);
                Err(text.trim_end().to_owned())
            };
            if let Some(low) = step.min.filter(|low| number < *low) {
                return says("least", low);
            }
            if let Some(high) = step.max.filter(|high| number > *high) {
                return says("most", high);
            }
        } else {
            let text = value.as_str().unwrap_or("").trim();
            if text.is_empty() {
                return refuse("It can't be empty");
            }
            if step.value == "choice" && !step.choices.iter().any(|c| c == text) {
                return Err(format!("{text:?} isn't one of the choices"));
            }
        }
        let mut result = self.result_here(Outcome::Pass, now);
        result.value = Some(value);
        self.settle(result, now);
        Ok(())
    }

    fn add_note(&mut self, request: &Map<String, Json>) -> Answer {
        if self.here().step.kind == Kind::List {
            return refuse("Start this list first: notes go with its steps");
        }
        let Some(note) = words(request, "note") else {
            return refuse("The note is empty");
        };
        match self.results.last_mut() {
            Some(last) if self.phase == Phase::Failed => last.note = note.to_owned(),
            _ => self.note = note.to_owned(),
        }
        Ok(())
    }

    fn retry(&mut self, now: f64) -> Answer {
        if self.phase == Phase::Judging && !self.waits_for_next() {
            return refuse("Answer the question first");
        }
        self.open_step(now);
        Ok(())
    }

    fn next(&mut self, now: f64) -> Answer {
        // Also after going back to a step that was done: its result stays.
        let here = self.here();
        if self.phase != Phase::Failed && self.last(&here.path, &here.step.id).is_none() {
            return refuse("This step isn't done");
        }
        self.pass_by(self.at, now);
        Ok(())
    }

    fn back(&mut self, now: f64) -> Answer {
        if self.at == 0 {
            return refuse("This is the first step");
        }
        self.at -= 1;
        self.open_step(now);
        Ok(())
    }

    /// End the run here, for `reason`. The step it's at is logged as stopped.
    pub fn stop(&mut self, reason: &str, now: f64) {
        if self.finished() {
            return;
        }
        if self.phase != Phase::Failed {
            let mut result = self.result_here(Outcome::Stopped, now);
            result.reason = reason.to_owned();
            self.results.push(result);
        }
        self.result = Some(Outcome::Stopped);
        self.rest(Phase::Finished, reason);
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    /// A made-up robot's lists: the battery is read with the robot off.
    fn lists() -> BTreeMap<String, List> {
        let after = json!({"id": "after", "title": "After match", "steps": [
            {"id": "volts", "kind": "enter", "value": "number", "unit": "V", "min": 0, "max": 15},
            {"id": "on", "kind": "watch"},
            {"id": "feeder", "kind": "list", "list": "feeder"},
            {"id": "spin", "kind": "run", "ask": "Did it settle?", "verdict": "both"},
            {"id": "off", "kind": "confirm"}]});
        let feeder = json!({"id": "feeder", "title": "Feeder", "steps": [
            {"id": "beam", "kind": "watch", "ask": "Broken?", "verdict": "both", "acknowledge": true},
            {"id": "turn", "kind": "watch", "acknowledge": true}]});
        let read = |l: Json| {
            (
                l["id"].as_str().unwrap().to_owned(),
                serde_json::from_value(l).unwrap(),
            )
        };
        [after, feeder].map(read).into()
    }

    struct Bench {
        run: Run,
        now: f64,
    }

    impl Bench {
        fn new() -> Bench {
            let run = Run::new("r1".into(), 7, &lists(), "after", " Sam ", 0.0).unwrap();
            Bench { run, now: 0.0 }
        }

        /// At `step`, with what comes before it skipped.
        fn at(step: &str) -> Bench {
            let mut bench = Bench::new();
            while bench.run.here().step.id != step {
                if bench.run.here().step.kind == Kind::List {
                    bench.tap("start", json!({})).unwrap();
                } else {
                    bench.tap("skip", json!({"reason": "x"})).unwrap();
                }
            }
            bench
        }

        fn tap(&mut self, action: &str, more: Json) -> Answer {
            self.now += 1.0;
            let mut request = self.run.state().request(action);
            request.extend(more.as_object().unwrap().clone());
            self.run.answer(&request, self.now)
        }

        fn says(&mut self, more: Json) {
            self.now += 1.0;
            let mut says = json!({"run": "r1", "turn": self.run.turn});
            says.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let says: StepNow = serde_json::from_value(says).unwrap();
            self.run.robot(Some(&says), self.now);
        }

        fn off(&mut self) {
            self.run.robot(None, self.now);
        }

        fn is_at(&self) -> (&str, Phase) {
            (&self.run.here().step.id, self.run.phase)
        }

        fn results(&self) -> Vec<(String, Outcome)> {
            let all = self.run.results.iter();
            all.map(|r| (r.step.clone(), r.result)).collect()
        }
    }

    #[test]
    fn the_robot_can_be_off_at_the_start_and_the_end() {
        let mut b = Bench::new();
        b.off();
        assert_eq!(b.is_at(), ("volts", Phase::Waiting));
        b.tap("enter", json!({"value": 12.7})).unwrap();
        b.off();
        assert_eq!(b.is_at(), ("on", Phase::Blocked));
        assert_eq!(b.run.state().message, ROBOT_NEEDED);
        // It's back, and starts its check.
        b.run.robot(Some(&StepNow::default()), b.now);
        assert_eq!(b.is_at(), ("on", Phase::Waiting));
        b.says(json!({"phase": "done", "passed": true, "measured": "connected"}));
        b.tap("skip", json!({"reason": "Not today"})).unwrap();
        b.says(json!({"phase": "running", "message": "Keep holding A"}));
        assert_eq!(b.is_at(), ("spin", Phase::Running));
        b.says(json!({"phase": "done", "passed": true, "measured": "2000 rpm"}));
        // The robot's part is over, so losing it changes nothing.
        b.off();
        assert_eq!(b.is_at(), ("spin", Phase::Judging));
        b.tap("pass", json!({})).unwrap();
        b.off();
        b.tap("pass", json!({})).unwrap();
        assert!(b.run.finished());
        assert_eq!(b.run.state().result, Some(Outcome::Skip));
        let spin = b.run.last(&["after".into()], "spin").unwrap();
        assert_eq!(
            (spin.robot, spin.operator),
            (Some(Outcome::Pass), Some(Outcome::Pass))
        );
        assert_eq!((&*spin.measured, &*spin.by), ("2000 rpm", "Sam"));
    }

    #[test]
    fn losing_the_robot_during_a_check_starts_it_over() {
        let mut b = Bench::at("beam");
        b.says(json!({"phase": "asking", "message": "Saw it break"}));
        assert_eq!(b.is_at(), ("beam", Phase::Judging));
        b.tap("pass", json!({})).unwrap();
        assert_eq!(b.run.for_robot()["answered"], true);
        let turn = b.run.turn;
        b.off();
        b.off();
        assert_eq!(b.run.turn, turn + 1, "once");
        assert_eq!(
            b.run.for_robot()["answered"],
            false,
            "that was about the lost check"
        );
        // What it said before it went away doesn't count.
        let old = StepNow {
            run: "r1".into(),
            turn,
            phase: CheckPhase::Done,
            passed: true,
            ..StepNow::default()
        };
        b.run.robot(Some(&old), b.now);
        assert_eq!(b.is_at(), ("beam", Phase::Waiting));
        let other = StepNow {
            run: "another".into(),
            turn: turn + 1,
            ..old
        };
        b.run.robot(Some(&other), b.now);
        assert_eq!(b.is_at(), ("beam", Phase::Waiting));
    }

    #[test]
    fn a_question_in_the_middle_of_a_check() {
        let mut b = Bench::at("beam");
        b.says(json!({"phase": "asking"}));
        b.tap("pass", json!({})).unwrap();
        // The robot hasn't seen the yes yet: it isn't asked again.
        b.says(json!({"phase": "asking"}));
        assert_eq!(b.is_at(), ("beam", Phase::Waiting));
        b.says(json!({"phase": "waiting", "message": "Take your hand out"}));
        b.says(json!({"phase": "done", "passed": true}));
        // There was more to do after the yes, so it waits to be seen.
        assert!(b.run.state().passed);
        b.tap("pass", json!({})).unwrap();
        assert_eq!(b.is_at(), ("turn", Phase::Waiting));
        // With nothing more to do, the yes is the last tap.
        let mut b = Bench::at("beam");
        b.says(json!({"phase": "asking"}));
        b.tap("pass", json!({})).unwrap();
        b.says(json!({"phase": "done", "passed": true}));
        assert_eq!(b.is_at(), ("turn", Phase::Waiting));
        // A no fails it, though the robot was content until then.
        let mut b = Bench::at("beam");
        b.says(json!({"phase": "asking"}));
        b.tap("fail", json!({})).unwrap();
        let last = b.run.results.last().unwrap();
        assert_eq!(
            (last.robot, last.operator),
            (Some(Outcome::Pass), Some(Outcome::Fail))
        );
        assert_eq!(last.reason, "The operator said no");
    }

    #[test]
    fn a_step_that_passed_waits_to_be_seen() {
        let mut b = Bench::at("turn");
        b.says(json!({"phase": "done", "passed": true, "measured": "moved 0.6 turns"}));
        assert!(b.run.state().passed && b.is_at().1 == Phase::Judging);
        // Start over is a new turn for the robot, though the same try.
        let (turn, tries) = (b.run.turn, b.run.state().tries);
        b.tap("retry", json!({})).unwrap();
        assert_eq!((b.run.turn, b.run.state().tries), (turn + 1, tries));
        b.says(json!({"phase": "done", "passed": true, "measured": "moved 0.6 turns"}));
        b.says(json!({"phase": "done", "passed": true, "reads": "1.2 turns"}));
        b.tap("pass", json!({})).unwrap();
        let turned = b.run.last(&["after".into(), "feeder".into()], "turn");
        assert_eq!(
            turned.unwrap().measured,
            "moved 0.6 turns, 1.2 turns at the end"
        );
    }

    #[test]
    fn a_failed_step_waits_and_every_try_is_kept() {
        let mut b = Bench::at("on");
        b.says(json!({"phase": "done", "reason": "Nothing came"}));
        assert_eq!(b.is_at(), ("on", Phase::Failed));
        assert!(b.tap("skip", json!({"reason": "x"})).is_err());
        b.tap("note", json!({"note": "Loose plug"})).unwrap();
        b.tap("retry", json!({})).unwrap();
        assert_eq!(b.run.state().tries, 2);
        b.says(json!({"phase": "done", "reason": "Still nothing"}));
        b.tap("next", json!({})).unwrap();
        let tries: Vec<_> = b.run.results[1..]
            .iter()
            .map(|r| (r.tries, &*r.reason, &*r.note))
            .collect();
        assert_eq!(
            tries,
            [(1, "Nothing came", "Loose plug"), (2, "Still nothing", "")]
        );
    }

    #[test]
    fn a_whole_list_can_be_skipped_without_hiding_a_failure() {
        let mut b = Bench::at("beam");
        b.says(json!({"phase": "done", "reason": "Stuck"}));
        let mut skip = b.run.state().skip_list(&b.run.lists, 1).unwrap();
        assert!(b.run.answer(&skip, 9.0).is_err(), "it needs a reason");
        skip.insert("reason".into(), json!("Waiting for a repair"));
        b.run.answer(&skip, 9.0).unwrap();
        assert_eq!(b.is_at(), ("spin", Phase::Waiting));
        b.tap("skip", json!({"reason": "x"})).unwrap();
        b.tap("pass", json!({})).unwrap();
        assert_eq!(b.run.state().result, Some(Outcome::Fail));
    }

    #[test]
    fn a_list_inside_is_a_stop_and_gets_a_result() {
        let mut b = Bench::at("feeder");
        assert!(b.tap("pass", json!({})).is_err());
        b.tap("start", json!({})).unwrap();
        b.tap("back", json!({})).unwrap();
        assert_eq!(b.is_at(), ("feeder", Phase::Waiting));
        b.tap("start", json!({})).unwrap();
        b.tap("skip", json!({"reason": "x"})).unwrap();
        b.says(json!({"phase": "done", "passed": true}));
        b.tap("pass", json!({})).unwrap();
        let results = b.results();
        assert_eq!(
            results.last().unwrap(),
            &("feeder".to_owned(), Outcome::Skip)
        );
        // Going back over what's done keeps it.
        b.tap("back", json!({})).unwrap();
        assert_eq!(b.is_at().0, "turn");
        b.tap("next", json!({})).unwrap();
        assert_eq!(b.is_at().0, "spin");
    }

    #[test]
    fn what_doesnt_count_changes_nothing() {
        let mut b = Bench::new();
        let late = b.run.state().request("skip");
        for (more, says) in [
            (json!({"value": "x"}), "It has to be a number"),
            (json!({"value": -1}), "It has to be at least 0 V"),
            (
                json!({"value": 16, "by": "Alex"}),
                "It has to be at most 15 V",
            ),
        ] {
            assert_eq!(b.tap("enter", more).unwrap_err(), says);
        }
        assert_eq!(b.run.by, "Sam");
        assert!(b.tap("back", json!({})).is_err() && b.tap("next", json!({})).is_err());
        b.tap("enter", json!({"value": 12, "by": "Alex"})).unwrap();
        assert_eq!(
            b.run.answer(&late, 9.0).unwrap_err(),
            "That was for an earlier step"
        );
        assert!(b.tap("pass", json!({})).is_err(), "the robot decides");
        assert_eq!(b.results(), [("volts".to_owned(), Outcome::Pass)]);
        assert_eq!(b.run.results[0].by, "Alex");
    }

    #[test]
    fn ending_early_keeps_what_was_done() {
        let mut b = Bench::at("on");
        b.tap("end", json!({})).unwrap();
        assert_eq!(b.run.state().result, Some(Outcome::Stopped));
        assert_eq!(
            b.results().last().unwrap(),
            &("on".to_owned(), Outcome::Stopped)
        );
        assert!(b.tap("back", json!({})).is_err());
        // As it's saved, it reads back the same.
        let state = b.run.state();
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<State>(&json).unwrap(), state);
    }

    #[test]
    fn an_empty_list_cant_be_started() {
        let mut lists = lists();
        lists.get_mut("feeder").unwrap().steps.clear();
        assert!(Run::new("r".into(), 1, &lists, "feeder", "", 0.0).is_none());
        assert!(Run::new("r".into(), 1, &lists, "nowhere", "", 0.0).is_none());
    }
}
