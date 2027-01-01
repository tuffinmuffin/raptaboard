//! raptaboard's side of the checklists: it keeps the robot's lists, the run and
//! what goes in its report, so a checklist goes on while the robot is off
//! (`docs/checklists.md`, "raptaboard keeps the run").
//!
//! Only the main window has a [`Desk`]. It fills in the [`Board`] the screen
//! shows, does what the operator taps ([`Desk::act`]), and gives the robot
//! its copy of the run ([`Desk::for_robot`]). The run is only in memory:
//! closing raptaboard ends it. No egui here.
//!
//! Written by Claude.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local};
use serde_json::{Map, Value as Json};

use crate::checklist_runs::{Before, KeptLists, Runs, Saving};
use crate::types::checklist_run::Run;
use crate::types::from_robot::{About, Answered, Board, FormatFit, FromRobot, KeptFrom};

/// The most names kept to pick from.
const MOST_NAMES: usize = 8;
/// How long after a file couldn't be written to try again.
const TRY_AGAIN: Duration = Duration::from_secs(2);

/// The run, and what goes in its report.
struct Going {
    run: Run,
    about: About,
    started: DateTime<Local>,
}

/// What the main window keeps for checklists.
pub struct Desk {
    /// End a run when the fingerprint of one of its lists changes. The ⚙
    /// Settings window turns it off, for lists with text that changes.
    pub check_fingerprint: bool,
    began: Instant,
    going: Option<Going>,
    before: Before,
    /// The folder the lists and names were read from.
    loaded: Option<Option<PathBuf>>,
    /// The robot is connected, and its checklists are of a kind this knows.
    there: bool,
    /// Its lists are here too, so it's known to have the run's.
    checked: bool,
    /// Where the robot is, or was the last time.
    address: String,
    /// [`FromRobot::changes`] when its lists were last looked at.
    looked: Option<u64>,
    /// Goes up when [`Board::lists`] changes.
    lists_changed: u64,
    unsaved: Option<Instant>,
}

impl Default for Desk {
    fn default() -> Self {
        Desk {
            check_fingerprint: true,
            began: Instant::now(),
            going: None,
            before: Before::default(),
            loaded: None,
            there: false,
            checked: false,
            address: String::new(),
            looked: None,
            lists_changed: 0,
            unsaved: None,
        }
    }
}

impl Desk {
    /// Names used before, for tests.
    #[cfg(test)]
    pub(crate) fn knows(&mut self, names: &[&str]) {
        self.before.names = names.iter().map(|n| (*n).to_owned()).collect();
    }

    /// Goes up when the board's lists change.
    pub fn lists_changed(&self) -> u64 {
        self.lists_changed
    }

    /// Whether a run is going on, which closing raptaboard would end.
    pub fn going(&self) -> bool {
        let going = self.going.as_ref();
        going.is_some_and(|g| g.run.state().going())
    }

    /// Whether the robot has something to do on the open step, so what it
    /// says should be looked at often.
    pub fn waits_for_robot(&self) -> bool {
        let going = self.going.as_ref();
        going.is_some_and(|g| g.run.needs_robot())
    }

    /// The run as the robot should have it, while the robot is there to read
    /// it: also one that ended while it was off, for its log. Not before its
    /// lists are here: new code must not start a check of an old run.
    pub fn for_robot(&self) -> Option<String> {
        let going = self.going.as_ref().filter(|_| self.checked)?;
        Some(going.run.for_robot().to_string())
    }

    /// Each frame: take in what `robot` says (`connected` or not, at
    /// `address`), and save what's new.
    pub fn follow(
        &mut self,
        board: &mut Board,
        runs: &mut Runs,
        robot: &FromRobot,
        connected: bool,
        address: &str,
        now: DateTime<Local>,
    ) {
        self.load(board, runs);
        self.there = connected && robot.format_fit() == Some(FormatFit::Fits);
        if self.there {
            if !address.is_empty() && self.address != address {
                address.clone_into(&mut self.address);
            }
            self.take_lists(board, runs, robot, now);
        } else if board.lists.kept.is_none() && !board.lists.all.is_empty() {
            self.looked = None;
            board.lists.kept = Some(KeptFrom {
                address: self.address.clone(),
                when: crate::checklist_runs::for_people(now),
            });
            self.lists_changed += 1;
        }
        if board.now.offer != robot.offer {
            board.now.offer.clone_from(&robot.offer);
        }
        self.checked = self.there && !robot.lists.is_empty();
        let at = self.began.elapsed().as_secs_f64();
        if let Some(going) = &mut self.going {
            let changed = going.run.changed(&robot.lists, self.check_fingerprint);
            if let Some(why) = changed.filter(|_| self.checked) {
                // Does nothing to a run that's over.
                going.run.stop(&why, at);
            }
            going.run.robot(self.checked.then_some(&robot.step), at);
        }
        self.show(board, runs, now);
    }

    /// Do what the operator asked, as [`State::request`] writes it, or with
    /// the action `begin`: a `list` to start, `by` whom, and what the run is
    /// for (`about`).
    ///
    /// [`State::request`]: crate::types::from_robot::State::request
    pub fn act(
        &mut self,
        board: &mut Board,
        runs: &mut Runs,
        request: &Map<String, Json>,
        now: DateTime<Local>,
    ) {
        let words = |key: &str| request.get(key).and_then(Json::as_str).unwrap_or("");
        let at = self.began.elapsed().as_secs_f64();
        let done = match (words("action"), &mut self.going) {
            ("begin", _) => self.begin(board, runs, request, now),
            (_, Some(going)) => going.run.answer(request, at),
            (_, None) => Err("No checklist is going on".to_owned()),
        };
        board.now.answered = Some(Answered {
            id: words("id").to_owned(),
            refused: done.err(),
        });
        self.keep_name(board, runs);
        self.show(board, runs, now);
    }

    fn begin(
        &mut self,
        board: &mut Board,
        runs: &Runs,
        request: &Map<String, Json>,
        now: DateTime<Local>,
    ) -> Result<(), String> {
        if self.going.as_ref().is_some_and(|g| !g.run.finished()) {
            return Err("Finish or end the run that's going on first".into());
        }
        let words = |key: &str| request.get(key).and_then(Json::as_str).unwrap_or("");
        let about: About = request
            .get("about")
            .and_then(|a| serde_json::from_value(a.clone()).ok())
            .unwrap_or_default();
        // Another raptaboard on this computer may have had one since.
        let number = self.before.run.max(runs.before().run) + 1;
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let id = format!("{ms:x}-{number}");
        let at = self.began.elapsed().as_secs_f64();
        let run = Run::new(id, number, &board.lists.all, words("list"), words("by"), at);
        let run = run.ok_or("There is nothing in that list any more")?;
        board.lists.run.clone_from(&run.lists);
        self.lists_changed += 1;
        self.before.run = number;
        self.before.about = about.for_next_run();
        self.going = Some(Going {
            run,
            about,
            started: now,
        });
        self.keep_before(board, runs);
        Ok(())
    }

    /// Who does it now goes first among the names to pick from.
    fn keep_name(&mut self, board: &mut Board, runs: &Runs) {
        let Some(by) = self.going.as_ref().map(|g| g.run.by.clone()) else {
            return;
        };
        if by.is_empty() || self.before.names.first() == Some(&by) {
            return;
        }
        self.before.names.retain(|n| *n != by);
        self.before.names.insert(0, by);
        self.before.names.truncate(MOST_NAMES);
        self.keep_before(board, runs);
    }

    fn keep_before(&mut self, board: &mut Board, runs: &Runs) {
        board.now.names.clone_from(&self.before.names);
        board.now.about.clone_from(&self.before.about);
        if let Err(why) = runs.keep_before(&self.before) {
            board.now.problem = Some(format!("The names couldn't be saved: {why}"));
        }
    }

    /// The first time, take the lists and names from the last time.
    fn load(&mut self, board: &mut Board, runs: &Runs) {
        let dir = runs.dir().map(PathBuf::from);
        if self.loaded.as_ref() == Some(&dir) {
            return;
        }
        self.loaded = Some(dir);
        self.before = runs.before();
        self.before.about = self.before.about.for_next_run();
        board.now.names.clone_from(&self.before.names);
        board.now.about.clone_from(&self.before.about);
        self.looked = None;
        if let Some(kept) = runs.lists().filter(|_| board.lists.all.is_empty()) {
            self.address.clone_from(&kept.address);
            board.lists.kept = Some(KeptFrom {
                when: kept.when(),
                address: kept.address,
            });
            board.lists.all = kept.lists;
            self.lists_changed += 1;
        }
    }

    /// Take the robot's lists, and keep them for when it's off.
    fn take_lists(
        &mut self,
        board: &mut Board,
        runs: &Runs,
        robot: &FromRobot,
        now: DateTime<Local>,
    ) {
        // They come one by one as it connects: until the first, the old ones.
        if self.looked == Some(robot.changes()) || robot.lists.is_empty() {
            return;
        }
        let first = self.looked.is_none();
        self.looked = Some(robot.changes());
        if !first && board.lists.all == robot.lists {
            return;
        }
        board.lists.all.clone_from(&robot.lists);
        board.lists.kept = None;
        self.lists_changed += 1;
        let kept = KeptLists {
            address: self.address.clone(),
            at: now.to_rfc3339(),
            lists: robot.lists.clone(),
        };
        if let Err(why) = runs.keep_lists(&kept) {
            board.now.problem = Some(format!("The robot's lists couldn't be saved: {why}"));
        }
    }

    /// Put the run on the board, and save it if there's something new.
    fn show(&mut self, board: &mut Board, runs: &mut Runs, now: DateTime<Local>) {
        let Some(going) = &self.going else { return };
        let state = going.run.state();
        let old = &board.now.state;
        let new = (&old.id, &old.results, old.result) != (&state.id, &state.results, state.result);
        if *old != state {
            board.now.state = state;
        }
        board.now.state.going_id().clone_into(&mut runs.going);
        if !new && self.unsaved.is_none_or(|t| t.elapsed() < TRY_AGAIN) {
            return;
        }
        let what = Saving {
            run: &going.run,
            about: &going.about,
            started: going.started,
            robot: &self.address,
        };
        let saved = runs.record(&what, now);
        self.unsaved = saved.is_err().then(Instant::now);
        board.now.problem = saved
            .err()
            .map(|why| format!("The run couldn't be saved on this computer: {why}"));
    }
}

// Tests written by Claude.
#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use nt4::Value;
    use serde_json::json;

    use super::*;
    use crate::types::checklist_run::ROBOT_NEEDED;
    use crate::types::from_robot::{FORMAT, FORMAT_TOPIC, LISTS, OLDEST_FORMAT, Phase, STEP_TOPIC};

    /// The main window's side, with a robot that can be there or not.
    struct Pit {
        desk: Desk,
        board: Board,
        runs: Runs,
        robot: FromRobot,
    }

    impl Pit {
        fn new(runs: Runs) -> Pit {
            Pit {
                desk: Desk::default(),
                board: Board::default(),
                runs,
                robot: FromRobot::default(),
            }
        }

        /// The robot is there with `format`, and says `step`.
        fn robot(&mut self, format: i64, step: Json) {
            self.robot_with(format, step, &[pit_list()]);
        }

        fn robot_with(&mut self, format: i64, step: Json, lists: &[Json]) {
            let mut values = vec![
                (FORMAT_TOPIC.to_owned(), Value::Int(format)),
                (STEP_TOPIC.to_owned(), Value::String(step.to_string())),
            ];
            for list in lists {
                let topic = format!("{LISTS}{}", list["id"].as_str().unwrap());
                values.push((topic, Value::String(list.to_string())));
            }
            let values: HashMap<&str, &Value> = values.iter().map(|(k, v)| (&**k, v)).collect();
            self.robot.update(&values);
            self.frame(true);
        }

        fn off(&mut self) {
            self.robot.update(&HashMap::new());
            self.frame(false);
        }

        fn frame(&mut self, connected: bool) {
            let (board, runs) = (&mut self.board, &mut self.runs);
            let now = Local::now();
            self.desk
                .follow(board, runs, &self.robot, connected, "10.32.0.2", now);
        }

        /// Ask for something; why it was refused, if it was.
        fn ask(&mut self, action: &str, more: Json) -> Option<String> {
            let mut request = self.board.now.state.request(action);
            request.extend(more.as_object().unwrap().clone());
            let (board, runs) = (&mut self.board, &mut self.runs);
            self.desk.act(board, runs, &request, Local::now());
            self.board.now.answered.clone().unwrap().refused
        }

        fn for_robot(&self) -> Option<Json> {
            let text = self.desk.for_robot()?;
            Some(serde_json::from_str(&text).unwrap())
        }
    }

    fn pit_list() -> Json {
        json!({"id": "pit", "title": "Pit", "version": "1", "code": "main @ aaa", "steps": [
            {"id": "look", "kind": "confirm", "title": "Look"},
            {"id": "volts", "kind": "enter", "title": "Volts", "value": "number", "min": 11.8, "max": 13.2},
            {"id": "beam", "kind": "watch", "title": "Block it"}]})
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("raptaboard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_robot_can_be_away_at_any_step() {
        let mut pit = Pit::new(Runs::default());
        pit.robot(FORMAT, json!({}));
        assert!(pit.board.lists.kept.is_none());
        pit.off();
        let kept = pit.board.lists.kept.clone().expect("said to be kept");
        assert_eq!(kept.address, "10.32.0.2");
        assert_eq!(pit.ask("begin", json!({"list": "pit", "by": "Sam"})), None);
        assert_eq!(pit.ask("pass", json!({})), None);
        assert_eq!(pit.ask("enter", json!({"value": 12.7})), None);
        pit.off();
        assert_eq!(pit.board.now.state.phase, Phase::Blocked);
        assert_eq!(pit.board.now.state.message, ROBOT_NEEDED);
        assert_eq!(pit.for_robot(), None, "nobody to tell");
        // Back: it gets all of it, and answers.
        pit.robot(FORMAT, json!({}));
        assert!(pit.board.lists.kept.is_none() && pit.desk.waits_for_robot());
        let run = pit.for_robot().unwrap();
        assert_eq!((&run["step"], &run["open"]), (&json!("beam"), &json!(true)));
        assert_eq!(run["results"][0]["step"], "look");
        let done = json!({"run": run["id"], "turn": run["turn"], "phase": "done", "passed": true});
        pit.robot(FORMAT, done);
        assert!(!pit.board.now.state.going() && !pit.desk.waits_for_robot());
        // Also told how it ended when it was off by then.
        pit.off();
        pit.robot(FORMAT, json!({}));
        assert_eq!(pit.for_robot().unwrap()["result"], "pass");
    }

    #[test]
    fn a_run_from_saved_lists_goes_on_only_with_the_same_code() {
        let with = |key: &str, value: Json| {
            let mut list = pit_list();
            list[key] = value;
            list
        };
        let mut limit = pit_list();
        limit["steps"][1]["min"] = json!(12.2);
        let print = |list: &Json| {
            let list: crate::types::from_robot::List =
                serde_json::from_value(list.clone()).unwrap();
            list.fingerprint()
        };
        let edited = format!(
            "The robot's checklist Pit (v1) changed during this run. \
             Its fingerprint was {}. Now it's {}",
            print(&pit_list()),
            print(&limit)
        );
        let other = json!({"id": "arm", "title": "Arm", "code": "main @ bbb", "steps": []});
        let late = json!({"id": "arm", "title": "Arm", "code": "main @ aaa", "steps": []});
        let code =
            "The robot's code changed during this run. It was main @ aaa. Now it's main @ bbb";
        let dirty = "The robot's code changed during this run. It was main @ aaa. \
                     Now it's main @ aaa (uncommitted code)";
        let cases = [
            ("same", pit_list(), None),
            ("late", late, None),
            ("code", with("code", json!("main @ bbb")), Some(code)),
            (
                "dirty",
                with("code", json!("main @ aaa (uncommitted code)")),
                Some(dirty),
            ),
            ("gone", other, Some(code)),
            (
                "version",
                with("version", json!("2")),
                Some("The robot's checklist changed during this run, from Pit (v1) to Pit (v2)"),
            ),
            ("limit", limit, Some(&*edited)),
        ];
        for (name, list, why) in cases {
            let dir = folder(&format!("desk-changed-{name}"));
            Pit::new(Runs::new(dir.clone())).robot(FORMAT, json!({}));
            // raptaboard started again, with the robot off.
            let mut pit = Pit::new(Runs::new(dir.clone()));
            pit.off();
            assert_eq!(pit.ask("begin", json!({"list": "pit", "by": "Sam"})), None);
            assert_eq!(pit.ask("pass", json!({})), None);
            assert_eq!(pit.ask("enter", json!({"value": 12.7})), None);
            // Connected, but no lists yet: new code isn't given the old run.
            pit.robot_with(FORMAT, json!({}), &[]);
            assert_eq!(pit.for_robot(), None, "{name}");
            assert!(pit.board.now.state.going(), "{name}");
            pit.robot_with(FORMAT, json!({}), &[list]);
            let run = pit.for_robot().unwrap();
            let report = pit.runs.saved().0.remove(0).report;
            assert_eq!(report.right.len(), 2, "{name}: what was done is kept");
            assert_eq!(report.code, "main @ aaa", "{name}: what it was a run of");
            if let Some(why) = why {
                assert_eq!(report.ended(), "Aborted", "{name}");
                assert_eq!(report.message, why, "{name}");
                assert_eq!(run["open"], false, "{name}: nothing for the robot to do");
                assert_eq!(
                    pit.ask("begin", json!({"list": "pit"})).is_some(),
                    name == "gone"
                );
            } else {
                assert_eq!(report.ended(), "Not finished", "{name}");
                assert_eq!(run["open"], true, "{name}");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn text_that_changes_can_be_let_be() {
        let mut texts = pit_list();
        texts["title"] = json!("Pit, 12:47");
        texts["steps"][0]["title"] = json!("Look, 12:47");
        let mut version = texts.clone();
        version["version"] = json!("2");
        let mut code = texts.clone();
        code["code"] = json!("main @ bbb");
        for (check, list, ends) in [
            (true, &texts, true),
            (false, &texts, false),
            // These still count.
            (false, &version, true),
            (false, &code, true),
        ] {
            let mut pit = Pit::new(Runs::default());
            pit.desk.check_fingerprint = check;
            pit.robot(FORMAT, json!({}));
            assert_eq!(pit.ask("begin", json!({"list": "pit"})), None);
            pit.robot_with(FORMAT, json!({}), std::slice::from_ref(list));
            assert_eq!(!pit.board.now.state.going(), ends, "{check}: {list}");
        }
    }

    #[test]
    fn a_finished_run_stays_as_it_ended() {
        let mut pit = Pit::new(Runs::default());
        pit.robot(FORMAT, json!({}));
        assert_eq!(pit.ask("begin", json!({"list": "pit"})), None);
        assert_eq!(pit.ask("end", json!({"reason": "Match soon"})), None);
        pit.off();
        let mut new = pit_list();
        new["code"] = json!("main @ bbb");
        pit.robot_with(FORMAT, json!({}), &[new]);
        assert_eq!(pit.board.now.state.message, "Match soon");
    }

    #[test]
    fn a_robot_whose_format_doesnt_fit_is_left_alone() {
        for other in [OLDEST_FORMAT - 1, FORMAT + 1] {
            let mut pit = Pit::new(Runs::default());
            pit.robot(FORMAT, json!({}));
            assert_eq!(pit.ask("begin", json!({"list": "pit"})), None);
            pit.robot(other, json!({}));
            assert_eq!(pit.for_robot(), None, "{other}");
            assert!(pit.board.lists.kept.is_some());
            assert_eq!(pit.ask("pass", json!({})), None, "the run goes on");
        }
    }

    #[test]
    fn every_format_from_the_oldest_on_runs() {
        for format in OLDEST_FORMAT..=FORMAT {
            let mut pit = Pit::new(Runs::default());
            pit.robot(format, json!({}));
            assert_eq!(pit.ask("begin", json!({"list": "pit"})), None, "{format}");
            assert!(pit.for_robot().is_some(), "{format}");
        }
    }

    #[test]
    fn what_a_newer_library_adds_stops_nothing() {
        let mut list = pit_list();
        list["mood"] = json!("cheerful");
        list["steps"][0]["sparkle"] = json!(true);
        let mut pit = Pit::new(Runs::default());
        pit.robot_with(FORMAT, json!({"later": 1}), &[list]);
        assert!(pit.robot.unreadable.is_empty());
        assert_eq!(pit.ask("begin", json!({"list": "pit"})), None);
        assert!(pit.for_robot().is_some());
    }

    #[test]
    fn what_cant_start_is_refused() {
        let mut pit = Pit::new(Runs::default());
        assert!(pit.ask("pass", json!({})).is_some(), "no run");
        assert!(pit.ask("begin", json!({"list": "pit"})).is_some());
        pit.robot(FORMAT, json!({}));
        assert!(pit.ask("begin", json!({"list": "gone"})).is_some());
        assert_eq!(pit.ask("begin", json!({"list": "pit"})), None);
        let first = pit.board.now.state.id.clone();
        assert!(pit.ask("begin", json!({"list": "pit"})).is_some());
        assert_eq!(pit.board.now.state.id, first, "one at a time");
    }

    #[test]
    fn names_and_numbers_go_on_the_next_time() {
        let dir = folder("desk-names");
        let mut pit = Pit::new(Runs::new(dir.clone()));
        pit.robot(FORMAT, json!({}));
        for who in ["Sam", "Alex", "Sam"] {
            let begin = json!({"list": "pit", "by": who, "about": {"event": "Utah", "match": "Q1", "notes": "Hi"}});
            assert_eq!(pit.ask("begin", begin), None);
            assert_eq!(pit.ask("end", json!({"reason": "Match soon"})), None);
        }
        assert_eq!(pit.board.now.names, ["Sam", "Alex"]);
        let mut next = Pit::new(Runs::new(dir.clone()));
        next.off();
        let now = next.board.now.clone();
        assert_eq!(now.names, ["Sam", "Alex"]);
        let only_event = About {
            event: "Utah".into(),
            ..About::default()
        };
        assert_eq!(now.about, only_event, "another match, nothing to note");
        assert!(next.board.lists.all.contains_key("pit"), "its lists too");
        assert_eq!(next.ask("begin", json!({"list": "pit"})), None);
        assert_eq!(next.board.now.state.run, Some(4));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_run_that_cant_be_saved_says_so_and_goes_on() {
        // A file where the folder should be.
        let dir = folder("desk-full");
        std::fs::write(&dir, "in the way").unwrap();
        let mut pit = Pit::new(Runs::new(dir.clone()));
        pit.robot(FORMAT, json!({}));
        assert_eq!(pit.ask("begin", json!({"list": "pit"})), None);
        assert_eq!(pit.ask("pass", json!({})), None);
        let problem = pit.board.now.problem.clone().expect("said");
        assert!(problem.contains("couldn't be saved"), "{problem}");
        // Once there's room it's all saved, with nothing new to say.
        std::fs::remove_file(&dir).unwrap();
        pit.desk.unsaved = Instant::now().checked_sub(TRY_AGAIN);
        pit.frame(true);
        assert_eq!(pit.board.now.problem, None);
        assert_eq!(pit.runs.saved().0.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
