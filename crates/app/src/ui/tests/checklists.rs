//! The checklist screen, against a scripted robot that answers for one step:
//! what it shows, what each tap does, and a robot that comes and goes.

// Tests written by Claude.

use super::pop_out::{PipeLaunch, pump, window_harness};
use super::robot_page::wait_until;
use super::*;
use crate::checklist_runs::{Before, Runs};
use crate::types::from_robot::{
    About, FORMAT, FORMAT_TOPIC, Kind, LISTS, OFFER_TOPIC, OLDEST_FORMAT, Outcome, PAGES,
    RUN_TOPIC, STEP_TOPIC, State,
};
use serde_json::Value as Json;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A robot with two checklists that says what the test tells it to.
struct ScriptedRobot {
    robot: Robot,
    /// What it says about the open step, and the list it suggests.
    step: Publisher<String>,
    offer: Publisher<String>,
    /// The run, as raptaboard gives it.
    runs: nt4::Subscriber<String>,
    /// The Driver Station's state, as WPILib 2026 publishes it.
    control: Publisher<i64>,
    /// The list "after", for new code to change.
    after: (Publisher<String>, Json),
    _kept: (Vec<Publisher<String>>, Publisher<i64>),
}

const DISABLED: i64 = 0x20;
const TELEOP: i64 = 0x21;

impl ScriptedRobot {
    fn start() -> ScriptedRobot {
        let robot = Robot::start();
        let server = &robot._server;
        let text = |topic: &str, json: Json| {
            let p = server.publish::<String>(topic);
            p.set(json.to_string());
            p
        };
        let format = server.publish::<i64>(FORMAT_TOPIC);
        format.set(2);
        let after = json!({"id": "after", "title": "After match", "when": "match",
            "text": "Robot on blocks.", "skip_reasons": ["Not enough time", "Checked by hand"],
            "steps": [
                {"id": "look", "kind": "confirm", "title": "Nothing loose", "text": "Walk round it.",
                    "live": ["/Test/number", "/Test/nowhere"]},
                {"id": "volts", "kind": "enter", "title": "Battery voltage", "value": "number",
                    "unit": "V", "min": 0, "max": 15},
                {"id": "feeder", "kind": "list", "title": "Feeder", "list": "feeder"},
                {"id": "who", "kind": "enter", "title": "Which battery?", "value": "choice",
                    "choices": ["Red 1", "Blue 2"]}]});
        let feeder = json!({"id": "feeder", "title": "Feeder", "when": "repair",
            "text": "Both its sensors.",
            "skip_reasons": ["Part isn't installed"],
            "steps": [
                {"id": "beam", "kind": "watch", "title": "Block the beam", "verdict": "both",
                    "ask": "Is your hand in it?"},
                {"id": "belt", "kind": "confirm", "title": "Belt is tight", "widgets": [
                    {"title": "Beam", "x": 0.0, "y": 0.0, "width": 256.0, "height": 128.0,
                        "type": "Boolean Box", "properties": {"topic": "/Test/flag", "show_text": true,
                            "true_text": "broken", "false_text": "clear"}},
                    {"title": "Enabled", "x": 256.0, "y": 0.0, "width": 256.0, "height": 128.0,
                        "type": "Toggle Switch", "properties": {"topic": "/Test/enabled"}},
                    {"title": "Speed", "x": 0.0, "y": 128.0, "width": 768.0, "height": 384.0,
                        "type": "Graph", "properties": {"topic": "/Test/number"}}]}]});
        let after = (text(&format!("{LISTS}after"), after.clone()), after);
        let kept = vec![text(&format!("{LISTS}feeder"), feeder)];
        let ty = server.publish::<String>("/FMSInfo/.type");
        ty.set("FMSInfo".into());
        let control = server.publish::<i64>("/FMSInfo/FMSControlData");
        control.set(DISABLED);
        let step = server.publish::<String>(STEP_TOPIC);
        step.set("{}".into());
        let offer = server.publish::<String>(OFFER_TOPIC);
        let runs = server.subscribe::<String>(RUN_TOPIC, Default::default());
        ScriptedRobot {
            step,
            offer,
            runs,
            control,
            after,
            _kept: (kept.into_iter().chain([ty]).collect(), format),
            robot,
        }
    }

    /// The run as the robot has it, once `done` with it.
    fn run(&self, harness: &mut Harness, done: impl Fn(&Json) -> bool) -> Json {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut last = Json::Null;
        loop {
            if let Some(text) = self.runs.get() {
                last = serde_json::from_str(&text).unwrap();
                if done(&last) {
                    return last;
                }
            }
            assert!(Instant::now() < deadline, "the robot has {last}");
            settle(harness);
        }
    }

    /// The robot is at `phase` of the check or motors of the open step, and
    /// says `message`; `more` is the rest of what it says.
    fn says(&self, harness: &mut Harness, phase: &str, message: &str, more: Json) {
        settle(harness);
        let now = state(harness);
        let run = self.run(harness, |run| {
            run["id"] == *now.id && run["step"] == *now.step && run["open"] == true
        });
        let mut says = json!({"run": run["id"], "turn": run["turn"], "phase": phase,
            "message": message});
        for (key, value) in more.as_object().unwrap() {
            says[key] = value.clone();
        }
        self.step.set(says.to_string());
    }
}

/// The run on the screen.
fn state(harness: &Harness) -> State {
    harness.state().checklists.board.now.state.clone()
}

/// The last result: its step, how it went and the reason.
fn last_result(harness: &Harness) -> (String, Outcome, String) {
    let state = state(harness);
    let last = state.results.last().expect("a result");
    (last.step.clone(), last.result, last.reason.clone())
}

/// Start `list` as Sam, in the main window.
fn begin(harness: &mut Harness, list: &str) {
    let begin = json!({"action": "begin", "list": list, "by": "Sam"});
    let app = harness.state_mut();
    app.checklist_request(begin.as_object().unwrap());
    let refused = &app.checklists.board.now.answered.as_ref().unwrap().refused;
    assert_eq!(*refused, None);
}

/// Go to `step`, starting `list` if no run is going on, and skipping what's
/// on the way.
fn go(harness: &mut Harness, list: &str, step: &str) {
    if !state(harness).going() {
        begin(harness, list);
    }
    while state(harness).step != step {
        assert!(state(harness).going(), "{step} never came");
        let inside = harness.state().checklists.board.step().unwrap().1.kind == Kind::List;
        let action = if inside { "start" } else { "skip" };
        let mut request = state(harness).request(action);
        request.insert("reason".into(), json!("Not enough time"));
        harness.state_mut().checklist_request(&request);
    }
    settle(harness);
}

/// The app with an empty tab, once it has the robot's checklists.
fn screen_harness(robot: &ScriptedRobot) -> Harness {
    let mut harness = harness_for(&robot.robot);
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: ["Teleop", "Pit"].map(Tab::new).to_vec(),
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.checklists.desk.knows(&["Sam", "Alex"]);
    app.checklists.board.now.names = vec!["Sam".into(), "Alex".into()];
    wait_until(&mut harness, |h| {
        let lists = &h.state().checklists.board.lists;
        lists.all.len() >= 2 && lists.kept.is_none()
    });
    wait_for(&mut harness, "Checklists");
    harness
}

/// Wait until `label` is drawn.
fn wait_for(harness: &mut Harness, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.query_all_by_label(label).next().is_none() {
        assert!(Instant::now() < deadline, "never showed {label:?}");
        settle(harness);
    }
}

fn shows(harness: &Harness, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

/// Wait until the button `label` can be tapped, and tap it.
fn tap(harness: &mut Harness, label: &str) {
    use egui_kittest::kittest::NodeT;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let found = harness.query_all_by_label(label).find(|n| {
            let node = n.accesskit_node();
            node.role() == egui::accesskit::Role::Button && !node.is_disabled()
        });
        if let Some(button) = found {
            button.click();
            break;
        }
        assert!(Instant::now() < deadline, "never could tap {label:?}");
        settle(harness);
    }
    settle(harness);
}

#[test]
fn a_run_from_the_menu_to_its_results() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    for shown in [
        "After a match",
        "After match",
        "5 steps",
        "One part alone",
        "Feeder",
    ] {
        assert!(shows(&harness, shown), "{shown}");
    }
    tap(&mut harness, "After match");
    assert!(shows(&harness, "Robot on blocks."));
    // The last name used is picked already.
    tap(&mut harness, "Start");
    let run = robot.run(&mut harness, |run| run["step"] == "look");
    assert_eq!(
        (&run["list"], &run["by"], &run["open"]),
        (&json!("after"), &json!("Sam"), &json!(false)),
        "the robot has nothing to do yet"
    );
    // A look round: its live values, and Pass.
    for shown in [
        "Walk round it.",
        "Step 1 of 5",
        "by Sam",
        "Test/number",
        "Test/nowhere",
        "not published",
        "0.25",
    ] {
        wait_for(&mut harness, shown);
    }
    assert!(shows(&harness, "Checklist 1/5"), "in the top bar");
    tap(&mut harness, "Pass");
    // A number, tapped in.
    wait_for(&mut harness, "From 0 to 15 V");
    for key in ["1", "2", ".", ".", "6"] {
        tap(&mut harness, key);
    }
    tap(&mut harness, "Save 12.6 V");
    tap(&mut harness, "Start");
    // The robot watches, then asks.
    robot.says(&mut harness, "waiting", "Block it now", json!({}));
    wait_for(&mut harness, "Block it now");
    assert!(shows(&harness, "After match > Feeder"));
    assert!(!shows(&harness, "Pass"), "the robot decides this one");
    robot.says(&mut harness, "asking", "Keep it there", json!({}));
    wait_for(&mut harness, "Is your hand in it?");
    tap(&mut harness, "No");
    wait_for(&mut harness, "Failed: The operator said no");
    tap(&mut harness, "Go on");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "Part isn't installed");
    tap(&mut harness, "Red 1");
    // The end.
    wait_for(&mut harness, "After match: Failed");
    for shown in [
        "Feeder > Block the beam",
        "Failed: The operator said no; The robot's check said yes, the operator no",
        "Skipped: Part isn't installed",
        "12.6 V",
        "Red 1",
    ] {
        assert!(shows(&harness, shown), "{shown}");
    }
    assert!(
        !shows(&harness, "Feeder"),
        "a list gone through isn't a line of its own"
    );
    // The robot is told too, for its log.
    let run = robot.run(&mut harness, |run| run["result"] == "fail");
    assert_eq!(run["results"].as_array().unwrap().len(), 6);
    tap(&mut harness, "Done");
    assert!(shows(&harness, "See the results"));
    assert!(!harness.state().unsaved(), "nothing goes in the layout");
}

#[test]
fn skipping_asks_why_and_can_skip_a_whole_list() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    go(&mut harness, "after", "beam");
    tap(&mut harness, "Checklist 3/5");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "Part isn't installed");
    wait_for(&mut harness, "Belt is tight");
    let skipped = (
        "beam".to_owned(),
        Outcome::Skip,
        "Part isn't installed".to_owned(),
    );
    assert_eq!(last_result(&harness), skipped);
    // Back to it. The robot's check may move along while a reason is picked.
    tap(&mut harness, "Back");
    wait_for(&mut harness, "Block the beam");
    tap(&mut harness, "Skip…");
    robot.says(&mut harness, "asking", "Keep it there", json!({}));
    wait_for(&mut harness, "Keep it there");
    assert!(shows(&harness, "Pick a reason to skip it:"), "still open");
    // The whole list, by someone else, in their own words.
    tap(&mut harness, "The rest of \"Feeder\"");
    tap(&mut harness, "Change");
    tap(&mut harness, "Alex");
    assert!(shows(&harness, "By Alex"));
    tap(&mut harness, "Other…");
    for key in ["B", "e", "l", "t", "Space", "o", "f", "f", "f", "Delete"] {
        tap(&mut harness, key);
    }
    assert!(shows(&harness, "Why is it skipped?"));
    tap(&mut harness, "Skip");
    wait_for(&mut harness, "Red 1");
    let skipped = ("feeder".to_owned(), Outcome::Skip, "Belt off".to_owned());
    assert_eq!(last_result(&harness), skipped);
    assert_eq!(state(&harness).by, "Alex");
    assert_eq!(
        harness.state().checklists.board.now.names,
        ["Alex", "Sam"],
        "the last one goes first"
    );
}

#[test]
fn what_doesnt_count_is_refused_and_a_pop_up_goes_with_its_step() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    go(&mut harness, "after", "look");
    tap(&mut harness, "Checklist 1/5");
    tap(&mut harness, "Skip…");
    assert!(shows(&harness, "Pick a reason to skip it:"));
    go(&mut harness, "after", "volts");
    wait_for(&mut harness, "From 0 to 15 V");
    assert!(!shows(&harness, "Pick a reason to skip it:"));
    // Out of its range: it says why, and the step stays.
    tap(&mut harness, "9");
    tap(&mut harness, "9");
    tap(&mut harness, "Save 99 V");
    let answered = harness.state().checklists.board.now.answered.clone();
    let why = answered.unwrap().refused.expect("refused");
    wait_for(&mut harness, &why);
    assert_eq!(state(&harness).step, "volts");
}

#[test]
fn a_list_inside_says_what_it_is_before_its_first_step() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    go(&mut harness, "after", "feeder");
    tap(&mut harness, "Checklist 3/5");
    // What it's for and what's in it, with nothing to pass or note.
    for shown in ["Both its sensors.", "• Block the beam", "• Belt is tight"] {
        wait_for(&mut harness, shown);
    }
    for hidden in ["Pass", "Fail", "Skip…", "Add a note…"] {
        assert!(!shows(&harness, hidden), "{hidden}");
    }
    tap(&mut harness, "Start");
    wait_for(&mut harness, "Block the beam");
    // Or none of it.
    tap(&mut harness, "Back");
    tap(&mut harness, "Skip all of it…");
    assert!(!shows(&harness, "The rest of \"Feeder\""));
    tap(&mut harness, "Not enough time");
    wait_for(&mut harness, "Red 1");
}

#[test]
fn a_step_that_passed_waits_for_next() {
    let robot = ScriptedRobot::start();
    let turn = robot
        .robot
        ._server
        .publish::<String>(&format!("{LISTS}turn"));
    turn.set(
        json!({"id": "turn", "title": "Turning", "when": "repair", "steps": [
            {"id": "wheel", "kind": "watch", "title": "Turn the wheel", "acknowledge": true},
            {"id": "beam", "kind": "watch", "title": "Block the beam", "acknowledge": true,
                "verdict": "both", "ask": "Does it show broken?"}]})
        .to_string(),
    );
    let mut harness = screen_harness(&robot);
    wait_until(&mut harness, |h| {
        h.state().checklists.board.lists.all.contains_key("turn")
    });
    begin(&mut harness, "turn");
    wait_for(&mut harness, "Checklist 1/2");
    tap(&mut harness, "Checklist 1/2");
    robot.says(&mut harness, "waiting", "Move it", json!({}));
    wait_for(&mut harness, "Move it");
    assert!(!shows(&harness, "Next"), "nothing to look at yet");
    let moved = json!({"passed": true, "measured": "moved 1.0 turns"});
    for button in ["It doesn't work", "Start over", "Next"] {
        robot.says(&mut harness, "done", "", moved.clone());
        wait_for(&mut harness, "Passed: moved 1.0 turns");
        assert!(!shows(&harness, "Yes"), "there's no question");
        tap(&mut harness, button);
        if button == "It doesn't work" {
            tap(&mut harness, "Try again");
        }
        // An old answer isn't taken for a new one.
        settle(&mut harness);
        assert!(!shows(&harness, "Passed: moved 1.0 turns"), "{button}");
    }
    // With a question: first that, and Next once it's answered and passed.
    robot.says(&mut harness, "asking", "Keep the beam blocked", json!({}));
    wait_for(&mut harness, "Does it show broken?");
    assert!(!shows(&harness, "Next"));
    tap(&mut harness, "Yes");
    robot.run(&mut harness, |run| run["answered"] == true);
    robot.says(&mut harness, "waiting", "Clear it", json!({}));
    wait_for(&mut harness, "Clear it");
    let broken = "broken for 1.0 s, then clear";
    robot.says(
        &mut harness,
        "done",
        "",
        json!({"passed": true, "measured": broken}),
    );
    wait_for(&mut harness, &format!("Passed: {broken}"));
    assert!(!shows(&harness, "Yes") && !shows(&harness, "Does it show broken?"));
    tap(&mut harness, "Next");
    let state = state(&harness);
    assert_eq!(state.result, Some(Outcome::Pass));
    assert_eq!(state.results.last().unwrap().measured, broken);
}

#[test]
fn a_motor_step_says_which_button_to_hold() {
    let robot = ScriptedRobot::start();
    let spin = robot
        .robot
        ._server
        .publish::<String>(&format!("{LISTS}spin"));
    let button = json!({"port": 1, "button": "face_down", "label": "Cross"});
    spin.set(
        json!({"id": "spin", "title": "Spinning", "when": "repair", "steps": [
            {"id": "low", "kind": "run", "title": "Spin it", "limit_s": 5, "control": "hold",
                "controller": button, "verdict": "both", "ask": "Did it settle?"},
            {"id": "other", "kind": "run", "title": "Without a button", "limit_s": 5}]})
        .to_string(),
    );
    let mut harness = screen_harness(&robot);
    wait_until(&mut harness, |h| {
        h.state().checklists.board.lists.all.contains_key("spin")
    });
    let cant = "This raptaboard can't do this kind of step yet. Skip it, or update raptaboard.";
    begin(&mut harness, "spin");
    wait_for(&mut harness, "Checklist 1/2");
    tap(&mut harness, "Checklist 1/2");
    for (phase, message) in [
        ("blocked", "Enable it"),
        ("ready", "Hold Cross on controller 1 to start"),
        ("running", "Keep holding Cross on controller 1"),
        (
            "running",
            "Keep holding Cross on controller 1 and look:\nDid it settle?\nLet go to answer",
        ),
    ] {
        robot.says(&mut harness, phase, message, json!({}));
        wait_for(&mut harness, message);
        let lit = if phase == "running" { ", lit" } else { "" };
        let picture = format!("Cross on controller 1{lit}");
        assert!(shows(&harness, &picture), "{picture}");
        assert!(!shows(&harness, cant));
        assert!(!shows(&harness, "Yes"), "only once the motors have stopped");
    }
    // The dashboard can stop it for good, but never start it.
    tap(&mut harness, "It doesn't work");
    let run = robot.run(&mut harness, |run| run["open"] == false);
    assert_eq!(run["step"], "low");
    tap(&mut harness, "Try again");
    let spun = json!({"passed": true, "measured": "2010 rpm for 1.0 s"});
    robot.says(&mut harness, "done", "", spun);
    wait_for(&mut harness, "Did it settle?");
    assert!(shows(&harness, "Yes") && !shows(&harness, "Cross on controller 1"));
    tap(&mut harness, "Yes");
    // One that doesn't say its button needs something newer.
    robot.says(&mut harness, "ready", "Hold it", json!({}));
    wait_for(&mut harness, cant);
}

#[test]
fn a_second_tap_does_not_answer_the_next_step() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    begin(&mut harness, "feeder");
    go(&mut harness, "feeder", "belt");
    tap(&mut harness, "Checklist 2/2");
    wait_for(&mut harness, "Belt is tight");
    tap(&mut harness, "Back");
    // Tapped again as soon as the step is there.
    go(&mut harness, "feeder", "beam");
    let mut skip = state(&harness).request("skip");
    skip.insert("reason".into(), json!("Not enough time"));
    harness.state_mut().checklist_request(&skip);
    harness.step();
    harness.step();
    harness.get_by_label("Pass").click();
    harness.step();
    harness.step();
    assert!(state(&harness).going(), "too soon");
    tap(&mut harness, "Pass");
    assert!(!state(&harness).going());
}

#[test]
fn space_and_enter_press_nothing_and_typing_stops_when_enabled() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    go(&mut harness, "after", "look");
    tap(&mut harness, "Checklist 1/5");
    settle(&mut harness);
    // Every button in turn, with the keys that would press it.
    let before = harness.state().checklists.board.now.clone();
    for _ in 0..12 {
        press(&mut harness, Key::Tab);
        press(&mut harness, Key::Enter);
        press(&mut harness, Key::Space);
    }
    assert!(harness.state().checklists.board.now == before);
    assert!(harness.state().checklists.open);
    go(&mut harness, "after", "volts");
    wait_for(&mut harness, "Tap the keys, or type");
    harness.event(Event::Text("9".into()));
    settle(&mut harness);
    wait_for(&mut harness, "Save 9 V");
    // Enabled: the Driver Station has the keyboard.
    robot.control.set(TELEOP);
    wait_for(&mut harness, "Robot enabled: use the keys on the screen");
    harness.event(Event::Text("8".into()));
    settle(&mut harness);
    assert!(shows(&harness, "Save 9 V"));
    tap(&mut harness, "7");
    assert!(shows(&harness, "Save 97 V"), "the screen's keys still work");
}

#[test]
fn a_run_starts_only_while_disabled_and_is_only_offered() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    robot.control.set(TELEOP);
    settle(&mut harness);
    robot.offer.set("after".into());
    settle(&mut harness);
    settle(&mut harness);
    assert!(
        !shows(&harness, "Checklist: After match?"),
        "not while enabled"
    );
    robot.control.set(DISABLED);
    wait_for(&mut harness, "Checklist: After match?");
    assert!(!harness.state().checklists.open, "never by itself");
    tap(&mut harness, "Not now");
    assert!(!shows(&harness, "Checklist: After match?"));
    // After another run it can be offered again.
    begin(&mut harness, "feeder");
    settle(&mut harness);
    assert!(!shows(&harness, "Checklist: After match?"), "one at a time");
    end_run(&mut harness);
    wait_for(&mut harness, "Checklist: After match?");
    tap(&mut harness, "Open it");
    wait_for(&mut harness, "Who is doing it?");
    robot.control.set(TELEOP);
    wait_for(
        &mut harness,
        "The robot is enabled. Disable it to start a checklist.",
    );
    use egui_kittest::kittest::NodeT;
    assert!(harness.get_by_label("Start").accesskit_node().is_disabled());
    // A tab takes the screen's place; the button brings it back.
    harness.get_by_label("Pit").click();
    settle(&mut harness);
    let app = harness.state();
    assert!(!app.checklists.open && app.current_tab == 1);
}

/// Point the app at a port with nothing on it, as when the robot is off.
fn robot_off(harness: &mut Harness) {
    harness.state_mut().address.port = 1;
    wait_until(harness, |h| !h.state().nt_connected());
}

#[test]
fn a_checklist_goes_on_while_the_robot_is_off() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let there = robot.robot.port;
    // Seen once, then turned off: its lists are still there to start.
    robot_off(&mut harness);
    tap(&mut harness, "Checklists");
    assert!(
        harness
            .query_by_label_contains("Robot not connected")
            .is_some()
    );
    tap(&mut harness, "After match");
    tap(&mut harness, "Start");
    tap(&mut harness, "Pass");
    for key in ["1", "2"] {
        tap(&mut harness, key);
    }
    tap(&mut harness, "Save 12 V");
    tap(&mut harness, "Start");
    // This one needs it.
    let needed = crate::types::checklist_run::ROBOT_NEEDED;
    wait_for(&mut harness, needed);
    harness.state_mut().address.port = there;
    let run = robot.run(&mut harness, |run| run["open"] == true);
    assert_eq!(run["results"].as_array().unwrap().len(), 2, "all so far");
    robot.says(&mut harness, "waiting", "Block it now", json!({}));
    wait_for(&mut harness, "Block it now");
    // Gone halfway: the check starts over when it's back.
    robot_off(&mut harness);
    wait_for(&mut harness, needed);
    harness.state_mut().address.port = there;
    let again = robot.run(&mut harness, |r| r["turn"].as_u64() > run["turn"].as_u64());
    assert_eq!(again["step"], "beam");
    settle(&mut harness);
    assert!(!shows(&harness, "Block it now"), "that was before");
    robot.says(&mut harness, "asking", "Keep it there", json!({}));
    tap(&mut harness, "Yes");
    robot.says(&mut harness, "done", "", json!({"passed": true}));
    // The robot can be off for the rest, too.
    // Not by the step's name: the list of steps shows that from the start. Off
    // before its result is here, the robot would have to check again.
    wait_until(&mut harness, |h| state(h).step == "belt");
    robot_off(&mut harness);
    tap(&mut harness, "Pass");
    tap(&mut harness, "Red 1");
    wait_for(&mut harness, "After match: Passed");
}

#[test]
fn a_format_that_doesnt_fit_says_what_to_update() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    wait_for(&mut harness, "After match");
    let newer = "This robot's checklists need a newer raptaboard. Update raptaboard to use them.";
    let older = "The robot's code has a raptaboard library too old for this raptaboard. Update the library in the robot's code to use its checklists.";
    assert!(!shows(&harness, newer) && !shows(&harness, older));
    robot._kept.1.set(FORMAT + 1);
    wait_for(&mut harness, newer);
    robot._kept.1.set(OLDEST_FORMAT - 1);
    wait_for(&mut harness, older);
    assert!(!shows(&harness, newer));
}

#[test]
fn a_robot_back_with_different_code_ends_the_run() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let there = robot.robot.port;
    robot_off(&mut harness);
    tap(&mut harness, "Checklists");
    tap(&mut harness, "After match");
    tap(&mut harness, "Start");
    tap(&mut harness, "Pass");
    wait_for(&mut harness, "Battery voltage");
    // New code while it was off, then on again.
    let mut new = robot.after.1.clone();
    new["version"] = json!("2");
    robot.after.0.set(new.to_string());
    harness.state_mut().address.port = there;
    wait_for(&mut harness, "After match: Aborted");
    let why = "The robot's checklist changed during this run, from After match to After match (v2)";
    assert!(shows(&harness, why));
    let run = robot.run(&mut harness, |run| run["result"] == "stopped");
    assert_eq!(run["open"], false);
    // The next one is of the new list.
    tap(&mut harness, "Do it again");
    wait_for(&mut harness, "After match (v2)");
    tap(&mut harness, "Start");
    wait_for(&mut harness, "Nothing loose");
    assert!(state(&harness).going());
}

/// Whether the window asked to close, or not to after all, in the frames
/// after the close button's click.
fn close_window(harness: &mut Harness) -> (bool, bool) {
    let id = egui::ViewportId::ROOT;
    let input = harness.input_mut();
    let window = input.viewports.entry(id).or_default();
    window.events.push(egui::ViewportEvent::Close);
    harness.step();
    after_close(harness)
}

/// The window's `Close` and `CancelClose` commands from the last frame.
fn after_close(harness: &Harness) -> (bool, bool) {
    let windows = harness.output().viewport_output.values();
    let commands: Vec<_> = windows.flat_map(|w| &w.commands).collect();
    let has = |c: egui::ViewportCommand| commands.iter().any(|x| **x == c);
    (
        has(egui::ViewportCommand::Close),
        has(egui::ViewportCommand::CancelClose),
    )
}

#[test]
fn closing_during_a_run_asks_first() {
    const ASKS: &str = "Close during a checklist?";
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    // Nothing going on: it closes.
    assert_eq!(close_window(&mut harness), (false, false));
    begin(&mut harness, "feeder");
    settle(&mut harness);
    assert_eq!(close_window(&mut harness), (false, true));
    settle(&mut harness);
    harness.get_by_label(ASKS);
    harness.get_by_label("Keep going").click();
    settle(&mut harness);
    assert!(harness.query_by_label(ASKS).is_none());
    assert!(state(&harness).going());
    // Asked again the next time.
    assert_eq!(close_window(&mut harness), (false, true));
    settle(&mut harness);
    harness.get_by_label("End it and close").click();
    let mut closes = false;
    for _ in 0..5 {
        harness.step();
        closes |= after_close(&harness).0;
    }
    assert!(closes);
    // That close goes through, unless the layout has changes to save.
    assert_eq!(close_window(&mut harness), (false, false));
    harness.state_mut().file.end_run = true;
    harness.state_mut().layout.tabs.pop();
    assert_eq!(close_window(&mut harness), (false, true));
    settle(&mut harness);
    harness.get_by_label_contains("Save changes to");
    assert!(harness.query_by_label(ASKS).is_none());
}

#[test]
fn the_fingerprint_check_is_turned_off_in_the_settings_window() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let kept = |h: &Harness| h.state().current_settings(None).checklist_fingerprint;
    assert_eq!(kept(&harness), Some(true));
    tap(&mut harness, "⚙");
    tap(&mut harness, "Robot code");
    tap_box(
        &mut harness,
        "End a run when the checklist's fingerprint changes",
    );
    assert_eq!(kept(&harness), Some(false));
    // The next time raptaboard starts.
    let app = DashboardApp::new(StartupOptions {
        checklist_fingerprint: false,
        ..StartupOptions::default()
    });
    assert!(!app.expect("app starts").checklists.desk.check_fingerprint);
}

#[test]
fn the_menu_says_which_version_and_code_the_lists_are() {
    let robot = ScriptedRobot::start();
    let arm = robot
        .robot
        ._server
        .publish::<String>(&format!("{LISTS}arm"));
    arm.set(
        json!({"id": "arm", "title": "Arm", "version": "0", "code": "main @ 4a40603 (uncommitted code 3f2a1b)",
            "steps": [{"id": "look", "kind": "confirm", "title": "Look"}]})
        .to_string(),
    );
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    let code = "main @ 4a40603 (uncommitted code 3f2a1b)";
    for shown in [
        "Arm (v0)",
        "From the robot now",
        code,
        "127.0.0.1 (this computer)",
    ] {
        wait_for(&mut harness, shown);
    }
    robot_off(&mut harness);
    for shown in ["Robot not connected: saved lists", "Saved", code] {
        wait_for(&mut harness, shown);
    }
    tap(&mut harness, "Arm (v0)");
    for shown in ["1 step", "Robot not connected: saved lists", code] {
        assert!(shows(&harness, shown), "{shown}");
    }
}

#[test]
fn the_robots_lists_are_there_the_next_time_without_it() {
    let robot = ScriptedRobot::start();
    let (dir, runs) = runs_with_names("kept-lists");
    let mut harness = screen_harness(&robot);
    harness.state_mut().checklists.runs = runs;
    wait_until(&mut harness, |h| {
        let runs = &h.state().checklists.runs;
        runs.lists().is_some_and(|kept| kept.lists.len() == 2)
    });
    // raptaboard started again, at home.
    let mut home = harness_for(&robot.robot);
    robot_off(&mut home);
    let app = home.state_mut();
    app.checklists = Default::default();
    app.checklists.runs = Runs::new(dir.clone());
    tap(&mut home, "Checklists");
    assert!(
        home.query_by_label_contains("Robot not connected")
            .is_some()
    );
    tap(&mut home, "After match");
    assert!(shows(&home, "Sam"), "the names too");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where `text` was last painted on the screen, if it was.
pub(super) fn painted(harness: &Harness, text: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect()),
            egui::Shape::Vec(all) => all.iter().find_map(|s| find(s, text)),
            _ => None,
        }
    }
    let shapes = &harness.output().shapes;
    shapes.iter().find_map(|s| find(&s.shape, text))
}

/// Wait until `text` is painted, and say where.
fn wait_painted(harness: &mut Harness, text: &str) -> egui::Rect {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(at) = painted(harness, text) {
            return at;
        }
        assert!(Instant::now() < deadline, "never painted {text:?}");
        settle(harness);
    }
}

/// Click where something on a step was painted: its label's place doesn't
/// count the step's scale.
fn click_at(harness: &mut Harness, pos: egui::Pos2) {
    for pressed in [true, false] {
        harness.event(egui::Event::PointerMoved(pos));
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        settle(harness);
    }
}

#[test]
fn a_steps_widgets_are_drawn_live_and_only_to_look_at() {
    let robot = ScriptedRobot::start();
    let flag = &robot.robot.flag;
    flag.set(false);
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    go(&mut harness, "after", "belt");
    wait_painted(&mut harness, "clear");
    flag.set(true);
    let full = wait_painted(&mut harness, "broken");
    // The graph records its line while the step is up.
    let key = crate::traces::SeriesKey {
        topic: "/Test/number".into(),
        field: None,
    };
    let recorded = |h: &Harness| h.state().traces.points(&key).count();
    assert!(recorded(&harness) > 0);
    // A tap on the switch changes nothing on the robot.
    let switch = wait_painted(&mut harness, "Enabled").center() + egui::vec2(0.0, 50.0);
    let before = robot.robot.seen_enabled.get();
    click_at(&mut harness, switch);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(robot.robot.seen_enabled.get(), before);
    // In a small window they shrink, and the buttons stay on it.
    harness.set_size(egui::vec2(1000.0, 680.0));
    settle(&mut harness);
    settle(&mut harness);
    let small = wait_painted(&mut harness, "broken");
    assert!(small.height() < full.height() * 0.9, "{small} of {full}");
    for button in ["Pass", "Skip…"] {
        let end = harness.get_by_label(button).rect().bottom();
        assert!(end <= 680.0, "{button} ends at {end}");
    }
    // The next step has none, and the graph's history goes.
    tap(&mut harness, "Back");
    wait_for(&mut harness, "Block the beam");
    settle(&mut harness);
    assert!(painted(&harness, "broken").is_none());
    assert_eq!(recorded(&harness), 0);
    assert!(!harness.state().unsaved(), "nothing goes in the layout");
}

#[test]
fn a_steps_graph_can_be_paused_to_review_it() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    go(&mut harness, "after", "belt");
    wait_for(&mut harness, "⏸");
    let pause = wait_painted(&mut harness, "⏸").center();
    click_at(&mut harness, pause);
    wait_for(&mut harness, "▶");
    // It stays as it was once the step has failed.
    tap(&mut harness, "Fail");
    for _ in 0..4 {
        settle(&mut harness);
    }
    assert!(shows(&harness, "▶"));
    // The next try starts live.
    tap(&mut harness, "Try again");
    wait_for(&mut harness, "⏸");
    assert!(!shows(&harness, "▶"));
}

#[test]
fn a_plugin_works_on_a_step_though_its_not_in_the_layout() {
    let plugin = super::plugins::load("topic-test");
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let publish = &robot.robot._server;
    let list = publish.publish::<String>(&format!("{LISTS}arm"));
    list.set(
        json!({"id": "arm", "title": "Arm", "steps": [{"id": "look", "kind": "confirm",
            "title": "Look", "widgets": [{"title": "Angle", "type": plugin, "x": 0.0, "y": 0.0,
                "width": 256.0, "height": 128.0, "properties": {"topic": "/Test/number"}}]}]})
        .to_string(),
    );
    tap(&mut harness, "Checklists");
    wait_until(&mut harness, |h| {
        h.state().checklists.board.lists.all.contains_key("arm")
    });
    begin(&mut harness, "arm");
    wait_painted(&mut harness, "0.25");
    // It keeps running, rather than starting again each frame.
    for _ in 0..5 {
        settle(&mut harness);
        assert!(painted(&harness, "0.25").is_some());
    }
}

#[test]
fn a_steps_widgets_show_in_the_checklists_own_window() {
    let robot = ScriptedRobot::start();
    let (mut main, launch) = main_harness(&robot);
    tap(&mut main, "Checklists");
    let (mut window, _) = window_harness(&launch);
    go(&mut main, "after", "belt");
    both_until(&mut main, &mut window, "Belt is tight");
    wait_painted(&mut window, "Beam");
    robot.robot.flag.set(true);
    wait_painted(&mut window, "broken");
    robot.robot.flag.set(false);
    wait_painted(&mut window, "clear");
    assert!(
        painted(&main, "clear").is_none(),
        "the dashboard has its tab"
    );
}

/// End the run early, as from its pop-up.
fn end_run(harness: &mut Harness) {
    let mut end = state(harness).request("end");
    end.insert("reason".into(), json!("Match soon"));
    harness.state_mut().checklist_request(&end);
    settle(harness);
}

/// A folder for runs, of the test's own and empty.
fn runs_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("raptaboard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// [`runs_folder`], where Sam and Alex did runs before.
fn runs_with_names(name: &str) -> (PathBuf, Runs) {
    let dir = runs_folder(name);
    let runs = Runs::new(dir.clone());
    let before = Before {
        names: vec!["Sam".into(), "Alex".into()],
        ..Before::default()
    };
    runs.keep_before(&before).unwrap();
    (dir, runs)
}

/// A whole run of the list "after", with some of it skipped.
fn finish_a_run(harness: &mut Harness, about: &About) {
    let mut asked =
        json!({"action": "begin", "list": "after", "by": "Sam", "about": about}).to_owned();
    for (action, reason, value) in [
        ("begin", "", ""),
        ("pass", "", ""),
        ("skip", "No beak", ""),
        ("skip", "Part isn't installed", ""),
        ("enter", "", "Red 1"),
    ] {
        if action != "begin" {
            asked = json!(state(harness).request(action));
        }
        asked["reason"] = json!(reason);
        asked["value"] = json!(value);
        let app = harness.state_mut();
        app.checklist_request(asked.as_object().unwrap());
        let answered = app.checklists.board.now.answered.as_ref();
        assert_eq!(answered.unwrap().refused, None, "{action}");
        // Seen by the screen, as each step of a real one is.
        harness.step();
    }
    assert_eq!(state(harness).result, Some(Outcome::Skip));
    settle(harness);
}

#[test]
fn runs_are_saved_and_can_be_looked_at_without_the_robot() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("past-runs");
    harness.state_mut().checklists.runs = Runs::new(dir.clone());
    tap(&mut harness, "Checklists");
    tap(&mut harness, "Past runs");
    assert!(shows(&harness, "No runs are saved on this computer yet."));
    tap(&mut harness, "Back");
    finish_a_run(&mut harness, &About::default());
    wait_for(&mut harness, "After match: Some steps skipped");
    let page = opened_by(&mut harness, "Open as web page");
    assert!(page.contains("No beak"), "{page}");
    let files = || {
        let names = std::fs::read_dir(&dir).unwrap();
        let name = |f: std::io::Result<std::fs::DirEntry>| f.unwrap().file_name();
        names.map(name).collect::<Vec<_>>()
    };
    // The run and its page, and what's kept for the next one.
    assert_eq!(files().len(), 4, "{:?}", files());
    tap(&mut harness, "Done");
    // At home, with no robot: from the menu under raptaboard's name.
    harness.state_mut().checklists.open = false;
    harness.state_mut().address.mode = AddressMode::Custom;
    harness.state_mut().address.custom = "127.0.0.1:1".into();
    settle(&mut harness);
    tap(&mut harness, "raptaboard");
    tap(&mut harness, "Checklist runs…");
    wait_for(&mut harness, "Skipped: No beak");
    let run = harness.state().checklists.runs.saved().0.remove(0);
    tap(&mut harness, &format!("After match, {}", run.when()));
    for shown in [
        "After match: Some steps skipped",
        "Look at these",
        "Skipped: Part isn't installed",
        "Nothing loose",
    ] {
        assert!(shows(&harness, shown), "{shown}");
    }
    tap(&mut harness, "Back");
    assert!(shows(&harness, "Past runs"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Tap `label`, and give the web page it opens.
fn opened_by(harness: &mut Harness, label: &str) -> String {
    harness.get_by_label(label).click();
    harness.step();
    let asked = harness.output().platform_output.commands.iter();
    let mut opened = asked.filter_map(|c| match c {
        egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
        _ => None,
    });
    std::fs::read_to_string(opened.next().expect("a page is opened")).unwrap()
}

#[test]
fn event_match_and_notes_go_with_the_run() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("about");
    let runs = Runs::new(dir.clone());
    let about = About {
        event: "Utah".into(),
        ..About::default()
    };
    let names = vec!["Sam".into()];
    runs.keep_before(&Before {
        about,
        names,
        run: 4,
    })
    .unwrap();
    harness.state_mut().checklists.runs = runs;
    settle(&mut harness);
    tap(&mut harness, "Checklists");
    tap(&mut harness, "After match");
    // The last event is there already. A match, no event, and a note.
    wait_for(&mut harness, "Event: Utah");
    tap(&mut harness, "Match…");
    for key in ["Q", "1", "2"] {
        tap(&mut harness, key);
    }
    tap(&mut harness, "Save");
    assert!(shows(&harness, "Match: Q12"));
    tap(&mut harness, "Event: Utah");
    tap(&mut harness, "Clear");
    tap(&mut harness, "Save");
    tap(&mut harness, "Notes…");
    tap(&mut harness, "H");
    tap(&mut harness, "i");
    tap(&mut harness, "Save");
    assert!(shows(&harness, "Event…") && shows(&harness, "Notes: Hi"));
    tap(&mut harness, "Start");
    // The robot isn't told: they're raptaboard's.
    let run = robot.run(&mut harness, |run| run["number"] == 5);
    assert!(!run.to_string().contains("Q12"), "{run}");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "Not enough time");
    wait_until(&mut harness, |h| h.state().checklists.runs.any());
    let saved = harness.state().checklists.runs.saved().0.remove(0);
    assert_eq!(
        (
            &*saved.about.event,
            &*saved.about.match_name,
            &*saved.about.notes
        ),
        ("", "Q12", "Hi")
    );
    // The next run is another match, with nothing to note yet.
    end_run(&mut harness);
    tap(&mut harness, "Done");
    tap(&mut harness, "After match");
    assert!(shows(&harness, "Match…") && shows(&harness, "Notes…"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn past_runs_are_exported_and_deleted_together() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("many-runs");
    harness.state_mut().checklists.runs = Runs::new(dir.clone());
    for run in 1..=3 {
        let about = About {
            event: "Utah".into(),
            match_name: format!("Q{run}"),
            notes: "Hit hard".into(),
        };
        finish_a_run(&mut harness, &about);
        wait_until(&mut harness, |h| {
            h.state().checklists.runs.saved().0.len() == run
        });
        // Their files' names, and so their order, are by the second.
        std::thread::sleep(Duration::from_millis(1100));
    }
    tap(&mut harness, "Checklists");
    tap(&mut harness, "Done");
    tap(&mut harness, "Past runs");
    assert!(shows(&harness, "Utah, Q3, Hit hard"));
    let page = opened_by(&mut harness, "Export all");
    assert_eq!(page.matches("<tbody").count(), 3);
    let newest = harness.state().checklists.runs.saved().0.remove(0);
    tap_box(
        &mut harness,
        &format!("Pick After match, {}", newest.when()),
    );
    let page = opened_by(&mut harness, "Export 1 ticked");
    let has = |name: &str| page.contains(&format!("data-match=\"{name}\""));
    assert!(has("Q3") && !has("Q2"));
    tap(&mut harness, "Delete 1 ticked…");
    tap(&mut harness, "Keep them");
    tap(&mut harness, "Delete 1 ticked…");
    assert!(shows(&harness, "Delete 1 run from this computer?"));
    tap(&mut harness, "Delete");
    assert!(!shows(&harness, "Utah, Q3, Hit hard"));
    assert!(shows(&harness, "Utah, Q2, Hit hard"));
    tap(&mut harness, "Delete all…");
    assert!(shows(&harness, "Delete all 2 runs from this computer?"));
    tap(&mut harness, "Delete");
    assert!(shows(&harness, "No runs are saved on this computer yet."));
    assert!(!shows(&harness, "Export all"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Tick the first box called `label`.
fn tap_box(harness: &mut Harness, label: &str) {
    harness
        .query_all_by_label(label)
        .next()
        .expect("the box")
        .click();
    settle(harness);
}

#[test]
fn a_run_going_on_takes_the_place_of_old_ones() {
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("going-on");
    harness.state_mut().checklists.runs = Runs::new(dir);
    tap(&mut harness, "Checklists");
    tap(&mut harness, "Past runs");
    go(&mut harness, "after", "look");
    wait_for(&mut harness, "Walk round it.");
}

#[test]
fn the_main_window_saves_runs_and_the_checklists_own_shows_them() {
    let robot = ScriptedRobot::start();
    let (mut main, launch) = main_harness(&robot);
    let dir = runs_folder("own-window");
    main.state_mut().checklists.runs = Runs::new(dir.clone());
    finish_a_run(&mut main, &About::default());
    wait_until(&mut main, |h| h.state().checklists.runs.any());
    tap(&mut main, "raptaboard");
    tap(&mut main, "Checklist runs…");
    assert_eq!(launch.started(), vec!["Checklists".to_owned()]);
    let (mut window, _gone) = window_harness(&launch);
    let mut runs = Runs::new(dir.clone());
    runs.read_only();
    window.state_mut().checklists.runs = runs;
    wait_for(&mut window, "Past runs");
    assert!(!main.state().checklists.open);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Frames of both windows until the checklists' own shows `label`.
fn both_until(main: &mut Harness, window: &mut Harness, label: &str) {
    pump(main, window, |_, w| shows(w, label));
}

/// [`screen_harness`], with the checklists opening in a window of their own.
fn main_harness(robot: &ScriptedRobot) -> (Harness, PipeLaunch) {
    let mut harness = screen_harness(robot);
    let launch = PipeLaunch::default();
    harness
        .state_mut()
        .launch_windows_with(Box::new(launch.clone()));
    (harness, launch)
}

#[test]
fn checklists_open_in_a_window_of_their_own_beside_the_dashboard() {
    let robot = ScriptedRobot::start();
    let (mut main, launch) = main_harness(&robot);
    tap(&mut main, "Checklists");
    assert_eq!(launch.started(), vec!["Checklists".to_owned()]);
    let (mut window, main_gone) = window_harness(&launch);
    both_until(&mut main, &mut window, "127.0.0.1 (this computer)");
    // The dashboard stays, and its tabs can be used.
    assert!(!main.state().checklists.open);
    main.get_by_label("Pit").click();
    settle(&mut main);
    assert_eq!(main.state().current_tab, 1);
    assert!(main.state().checklist_window.is_open());
    // A run in the window; the main window's button follows it.
    both_until(&mut main, &mut window, "After match");
    tap(&mut window, "After match");
    tap(&mut window, "Start");
    both_until(&mut main, &mut window, "Walk round it.");
    wait_for(&mut window, "0.25");
    wait_for(&mut main, "Checklist 1/5");
    // Space and Enter press nothing there either.
    for _ in 0..8 {
        press(&mut window, Key::Tab);
        press(&mut window, Key::Enter);
        press(&mut window, Key::Space);
    }
    assert!(!window.state().checklists.waits_for_answer());
    // The main window has the run. While it doesn't answer, the window says
    // so, and can be tapped again.
    tap(&mut window, "Pass");
    assert!(window.state().checklists.waits_for_answer());
    wait_for(
        &mut window,
        "raptaboard's main window didn't answer. Try again.",
    );
    both_until(&mut main, &mut window, "From 0 to 15 V");
    tap(&mut window, "Back");
    both_until(&mut main, &mut window, "Walk round it.");
    // The button again brings it to the front rather than opening another.
    tap(&mut main, "Checklist 1/5");
    assert!(launch.started().is_empty(), "no second window");
    assert!(!main.state().checklists.open);
    // Closed: the run is still there, and opens again where it was.
    tap(&mut window, "×");
    pump(&mut main, &mut window, |m, _| {
        !m.state().checklist_window.is_open()
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while !main_gone.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the window's input never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
    tap(&mut main, "Checklist 1/5");
    let (mut window, _) = window_harness(&launch);
    both_until(&mut main, &mut window, "Walk round it.");
    assert!(!main.state().unsaved(), "nothing goes in the layout");
}

#[test]
fn the_checklists_move_between_their_window_and_the_main_one() {
    let robot = ScriptedRobot::start();
    let (mut main, launch) = main_harness(&robot);
    go(&mut main, "after", "look");
    wait_for(&mut main, "Checklist 1/5");
    tap(&mut main, "Checklist 1/5");
    let (mut window, _) = window_harness(&launch);
    main.state_mut().checklist_window.place = Some(crate::settings::Window {
        width: 900.0,
        height: 600.0,
        x: Some(5000.0),
        y: Some(40.0),
    });
    tap(&mut window, "Main window");
    pump(&mut main, &mut window, |m, _| m.state().checklists.open);
    wait_for(&mut main, "Walk round it.");
    let app = main.state();
    assert!(!app.checklist_window.is_open());
    // Kept for the next time; the size too, but not the place, in case it
    // was on a screen that's gone.
    let kept = app.current_settings(None);
    assert_eq!(kept.checklists_in_window, Some(false));
    let place = kept.checklist_window.unwrap();
    assert_eq!((place.width, place.x), (900.0, None));
    tap(&mut main, "Checklist 1/5");
    tap(&mut main, "Checklist 1/5");
    assert!(
        main.state().checklists.open,
        "in the main window, as chosen"
    );
    // And back out.
    tap(&mut main, "Own window");
    assert_eq!(launch.started(), vec!["Checklists".to_owned()]);
    let (mut window, _) = window_harness(&launch);
    both_until(&mut main, &mut window, "Walk round it.");
    let app = main.state();
    assert!(!app.checklists.open && app.checklist_window.own);
    // The button's menu does the same.
    main.get_by_label("Checklist 1/5").click_secondary();
    settle(&mut main);
    main.get_by_label("In a window of their own").click();
    settle(&mut main);
    let app = main.state();
    assert!(app.checklists.open && !app.checklist_window.is_open());
}

#[test]
fn a_suggested_list_opens_in_the_window() {
    let robot = ScriptedRobot::start();
    let (mut main, launch) = main_harness(&robot);
    robot.offer.set("after".into());
    wait_for(&mut main, "Checklist: After match?");
    assert!(launch.started().is_empty(), "never by itself");
    tap(&mut main, "Open it");
    assert!(!shows(&main, "Checklist: After match?"), "answered");
    let (mut window, _) = window_harness(&launch);
    both_until(&mut main, &mut window, "Who is doing it?");
    assert!(shows(&window, "Robot on blocks."));
}

#[test]
fn without_a_window_the_checklists_show_in_the_main_one() {
    // The harness starts no windows.
    let robot = ScriptedRobot::start();
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    let app = harness.state();
    assert!(app.checklists.open && app.checklist_window.own);
    assert!(app.status.contains("didn't open"), "{}", app.status);
    tap(&mut harness, "Checklists");
    assert!(!harness.state().checklists.open);
}

/// The robot's page `id`, called `title`, with a number on it.
fn publish_page(robot: &ScriptedRobot, id: &str, title: &str) -> Publisher<String> {
    let number = json!({"title": "Speed", "type": "Text Display", "x": 0.0, "y": 0.0,
        "width": 256.0, "height": 128.0, "properties": {"topic": "/Test/number"}});
    let p = robot
        .robot
        ._server
        .publish::<String>(&format!("{PAGES}{id}"));
    p.set(
        json!({"id": id, "title": title,
            "tab": {"name": title, "grid_layout": {"layouts": [], "containers": [number]}}})
        .to_string(),
    );
    p
}

/// A list "arm" whose page is "arm", with a step that has its own, "motor".
fn publish_arm(robot: &ScriptedRobot) -> Publisher<String> {
    let p = robot
        .robot
        ._server
        .publish::<String>(&format!("{LISTS}arm"));
    p.set(
        json!({"id": "arm", "title": "Arm", "page": "arm", "steps": [
            {"id": "turn", "kind": "confirm", "title": "Turn it"},
            {"id": "spin", "kind": "confirm", "title": "Spin it", "page": "motor"}]})
        .to_string(),
    );
    p
}

#[test]
fn a_steps_page_opens_when_its_button_is_tapped() {
    let robot = ScriptedRobot::start();
    let _arm = publish_arm(&robot);
    let _arm_page = publish_page(&robot, "arm", "Arm angles");
    let mut harness = screen_harness(&robot);
    harness.state_mut().checklist_window.own = false;
    tap(&mut harness, "Checklists");
    wait_until(&mut harness, |h| {
        h.state().checklists.board.lists.all.contains_key("arm")
    });
    begin(&mut harness, "arm");
    // The list's page, as the step has none.
    wait_for(&mut harness, "Open page: Arm angles");
    assert!(!harness.state().page_shown(), "never by itself");
    // The next step's page isn't there until the robot has it.
    tap(&mut harness, "Pass");
    wait_for(&mut harness, "Spin it");
    settle(&mut harness);
    assert!(!shows(&harness, "Open page: Arm angles"));
    let _motor = publish_page(&robot, "motor", "Arm motor");
    tap(&mut harness, "Open page: Arm motor");
    settle(&mut harness);
    let app = harness.state();
    assert!(app.page_shown() && !app.checklists.open);
    assert!(!app.pages.on, "only this page has a tab");
    wait_painted(&mut harness, "Speed");
    // The checklist is a tap away, where it was.
    tap(&mut harness, "Checklist 2/2");
    wait_for(&mut harness, "Open page: Arm motor");
}

#[test]
fn a_steps_page_opens_in_the_main_window_from_the_checklists_own() {
    let robot = ScriptedRobot::start();
    let _arm = publish_arm(&robot);
    let _page = publish_page(&robot, "arm", "Arm angles");
    let (mut main, launch) = main_harness(&robot);
    tap(&mut main, "Checklists");
    let (mut window, _) = window_harness(&launch);
    wait_until(&mut main, |h| {
        h.state().checklists.board.lists.all.contains_key("arm")
    });
    begin(&mut main, "arm");
    both_until(&mut main, &mut window, "Open page: Arm angles");
    tap(&mut window, "Open page: Arm angles");
    pump(&mut main, &mut window, |m, _| m.state().page_shown());
    assert!(window.state().checklists.open, "the checklist stays");
    assert!(main.state().checklist_window.is_open());
    wait_painted(&mut main, "Speed");
}

#[test]
fn a_robot_without_checklists_has_no_button() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    settle(&mut harness);
    assert!(!shows(&harness, "Checklists"));
}

/// Goes through robot-2027's sample checklist with the real Python library
/// at the other end, and takes the book's pictures on the way.
#[test]
#[ignore = "makes the book's checklist pictures: needs a GPU and robot-2027's \
            examples/dashboard-test running on this computer (RAPTABOARD_SIM_PORT for its port), \
            and someone to enable it in Utility mode and hold A for the flywheel; \
            run with --ignored"]
fn record_checklist_pictures() {
    // The main window keeps the run, on a thread of its own; the pictures are
    // of the checklists' window.
    let dir = runs_folder("pictures");
    let (launch, over) = (PipeLaunch::default(), Arc::new(AtomicBool::new(false)));
    let off = Arc::new(AtomicBool::new(false));
    let main = {
        let (launch, over, dir) = (launch.clone(), over.clone(), dir.clone());
        let off = off.clone();
        std::thread::spawn(move || {
            let mut app = DashboardApp::new(StartupOptions::default()).expect("app starts");
            app.sound = crate::sound::Sound::silent();
            app.address.mode = AddressMode::Custom;
            app.address.custom = "127.0.0.1".into();
            app.address.port = super::clips::sim_port();
            app.address.systemcore_alerts = false;
            app.checklists.runs = Runs::new(dir);
            app.launch_windows_with(Box::new(launch));
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(1800.0, 1300.0))
                .allow_missing_glyphs()
                .build_ui_state(|ui, app: &mut DashboardApp| app.show(ui), app);
            wait_until(&mut harness, |h| {
                !h.state().checklists.board.lists.all.is_empty()
            });
            tap(&mut harness, "Checklists");
            while !over.load(Ordering::SeqCst) {
                if off.load(Ordering::SeqCst) {
                    harness.state_mut().address.port = 1;
                }
                harness.step();
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while launch.0.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "no window started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (mut app, _) = super::pop_out::window_app(&launch);
    let mut runs = Runs::new(dir.clone());
    runs.read_only();
    app.checklists.runs = runs;
    let mut harness = super::clips::drawn_harness(app, egui::vec2(1000.0, 680.0), 1.0);
    let picture = |harness: &mut Harness, name: &str| {
        // Past the moment after a step changes when taps don't count.
        for _ in 0..6 {
            settle(harness);
        }
        let image = harness.render().expect("render");
        super::clips::save_png(&image, &format!("book/src/images/window/{name}.png"));
    };
    wait_for(&mut harness, "After match (sample) (v1)");
    picture(&mut harness, "checklists");
    tap(&mut harness, "After match (sample) (v1)");
    if !shows(&harness, "Sam") {
        tap(&mut harness, "Someone else…");
        for key in ["S", "a", "m"] {
            tap(&mut harness, key);
        }
        tap(&mut harness, "Use this name");
    }
    for (what, keys) in [
        ("Event…", "Utah"),
        ("Match…", "Q12"),
        ("Notes…", "Hit hard on the left"),
    ] {
        tap(&mut harness, what);
        for key in keys.chars() {
            let key = match key {
                ' ' => "Space".to_owned(),
                key => key.to_string(),
            };
            tap(&mut harness, &key);
        }
        tap(&mut harness, "Save");
    }
    picture(&mut harness, "checklist-start");
    tap(&mut harness, "Start");
    wait_for(&mut harness, "Nothing loose or bent");
    tap(&mut harness, "Pass");
    wait_for(&mut harness, "From 0 to 15 V");
    for key in ["1", "2", ".", "7"] {
        tap(&mut harness, key);
    }
    picture(&mut harness, "checklist-number");
    tap(&mut harness, "Save 12.7 V");
    // The robot sees the Driver Station connect and goes on by itself. Its
    // battery's voltage waits to be looked at, before the first list inside.
    tap(&mut harness, "Next");
    wait_for(&mut harness, "Skip all of it…");
    picture(&mut harness, "checklist-list");
    tap(&mut harness, "Start");
    tap(&mut harness, "Yes");
    // Once the hand is out of the beam.
    tap(&mut harness, "Next");
    // The loose wire, then again with a good one.
    tap(&mut harness, "Try again");
    wait_for(&mut harness, "Yes");
    picture(&mut harness, "checklist-question");
    tap(&mut harness, "Yes");
    tap(&mut harness, "Next");
    wait_for(
        &mut harness,
        "Did the light say pressed only while you pressed it?",
    );
    tap(&mut harness, "Skip…");
    picture(&mut harness, "checklist-skip");
    tap(&mut harness, "Not enough time");
    // The intake's sensor reads blocked at once, and isn't fixed.
    tap(&mut harness, "Start");
    tap(&mut harness, "Go on");
    // The pretend hands turn the wheel only on the second try.
    wait_for(&mut harness, "Turn the intake's wheel by hand");
    tap(&mut harness, "It doesn't work");
    tap(&mut harness, "Try again");
    wait_for(&mut harness, "Next");
    // Until they've stopped, a bit past a turn.
    let stopped = Instant::now() + Duration::from_secs(1);
    while Instant::now() < stopped {
        settle(&mut harness);
    }
    picture(&mut harness, "checklist-next");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "The rest of \"Intake\"");
    tap(&mut harness, "Waiting for a repair");
    // The flywheel, with a controller 0 held as it asks: someone at the sim
    // enables it in Utility mode, and holds A.
    tap(&mut harness, "Start");
    wait_for(&mut harness, "Hold A on controller 0 to start");
    picture(&mut harness, "checklist-motor");
    // The robot is content, and it runs on to be looked at.
    let deadline = Instant::now() + Duration::from_secs(20);
    while !harness
        .state()
        .checklists
        .board
        .now
        .state
        .message
        .contains("Let go to answer")
    {
        assert!(Instant::now() < deadline, "the flywheel never got there");
        settle(&mut harness);
    }
    let looked = Instant::now() + Duration::from_secs(1);
    while Instant::now() < looked {
        settle(&mut harness);
    }
    picture(&mut harness, "checklist-motor-look");
    wait_for(
        &mut harness,
        "Did the graph settle at 2000 rpm without swinging?",
    );
    tap(&mut harness, "Yes");
    wait_for(&mut harness, "Listen to it at 1000 rpm");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "Not enough time");
    // It goes on once the robot is disabled.
    wait_for(&mut harness, "Anything for the next match?");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "Nothing to add");
    wait_for(&mut harness, "From 1 to 99");
    tap(&mut harness, "7");
    tap(&mut harness, "Save 7");
    // The last step is done with the robot off.
    wait_for(&mut harness, "Turn the robot off and change the battery");
    picture(&mut harness, "checklist-robot-off");
    tap(&mut harness, "Pass");
    wait_for(&mut harness, "Done");
    picture(&mut harness, "checklist-results");
    // Older runs beside it: this one, with only what passed.
    let saved = harness.state().checklists.runs.saved().0.remove(0);
    let new: Json = serde_json::from_str(&std::fs::read_to_string(saved.path).unwrap()).unwrap();
    for (hours, event, name) in [(1, "Utah", "Q10"), (2, "Utah", "Q2"), (30, "Pit", "")] {
        let mut old = new.clone();
        let results = old["state"]["results"].as_array_mut().unwrap();
        for result in results.iter_mut() {
            if result["result"] == "fail" || name.is_empty() {
                result["result"] = json!("pass");
            }
        }
        old["state"]["result"] = json!(if name.is_empty() { "pass" } else { "skip" });
        old["about"] = json!({"event": event, "match": name});
        let at = chrono::Local::now() - chrono::TimeDelta::hours(hours);
        old["started"] = json!(at.to_rfc3339());
        let file = format!("2000-01-01_{:02}.json", 99 - hours);
        std::fs::write(dir.join(file), old.to_string()).unwrap();
    }
    tap(&mut harness, "Open as web page");
    tap(&mut harness, "Done");
    tap(&mut harness, "Past runs");
    picture(&mut harness, "checklist-past-runs");
    // To look at in a browser.
    tap(&mut harness, "Export all");
    // The lists as they are without the robot.
    tap(&mut harness, "Back");
    off.store(true, Ordering::SeqCst);
    harness.state_mut().address.port = 1;
    wait_for(&mut harness, "Robot not connected: saved lists");
    picture(&mut harness, "checklists-saved");
    over.store(true, Ordering::SeqCst);
    main.join().unwrap();
}

/// Everything robot code sends comes from outside: bad text, broken JSON
/// and absurd numbers may lose a list or a page, never the dashboard.
#[test]
fn nothing_robot_code_sends_crashes_the_window() {
    // A list and a page with `text`, already in quotes, everywhere and these widgets.
    let list = |text: &str, widgets: &Json| {
        format!(
            r#"{{"id": "after", "title": {text}, "text": {text}, "version": {text}, "code": {text},
                "skip_reasons": [{text}], "steps": [{{"id": "look", "kind": "confirm",
                "title": {text}, "text": {text}, "live": [{text}], "widgets": {widgets}}}]}}"#
        )
    };
    let page = |text: &str, widgets: &Json| {
        format!(
            r#"{{"id": "p", "title": {text}, "tab": {{"name": {text},
                "grid_layout": {{"layouts": [], "containers": {widgets}}}}}}}"#
        )
    };
    let quoted = |text: &str| json!(text).to_string();
    let deep = format!("{}{}", "[".repeat(50_000), "]".repeat(50_000));
    let accents = format!("Z{}", "\u{301}\u{327}".repeat(500));
    let mut cases: Vec<(String, Json)> = [
        // Not valid JSON: half of a surrogate pair, no such escape, a bare
        // control character, too deep, cut off.
        r#""\ud800""#,
        r#""\udc00\ud800""#,
        r#""\uZZZZ""#,
        "\"a\u{1}b\"",
        &deep,
        "\"",
        // Valid, and nasty to draw: control characters, those that turn
        // the direction round, noncharacters, a pile of accents.
        r#""a\u0000\u0007\u001b[31m""#,
        &quoted("\u{202e}abc\u{2066}\u{200f}\u{feff}\u{200d}\u{2028}"),
        &quoted("\u{fffd}\u{fffe}\u{ffff}\u{10ffff}👩‍👩‍👧‍👦"),
        &quoted(&accents),
    ]
    .map(|text| (text.to_owned(), json!([])))
    .to_vec();
    // Every widget with every setting it has at the same absurd value.
    let catalog = crate::widgets::catalog::catalog();
    for value in [
        json!(-1),
        json!(0),
        json!(1e300),
        json!(-1e300),
        json!("\u{0}"),
        json!([[]]),
    ] {
        let mut widgets = Vec::new();
        for (i, ty) in catalog["widgets"].as_array().unwrap().iter().enumerate() {
            let keys =
                [&ty["settings"], &catalog["common_settings"]].map(|k| k.as_array().unwrap());
            let mut settings = serde_json::Map::new();
            for key in keys.into_iter().flatten() {
                settings.insert(key.as_str().unwrap().into(), value.clone());
            }
            settings.insert("topic".into(), json!("/Test/number"));
            settings.remove("struct_meta");
            settings.remove("hidden");
            widgets.push(json!({"title": "W", "type": ty["name"], "properties": settings,
                "x": (i % 8) as f64 * 256.0, "y": (i / 8) as f64 * 256.0, "width": 256, "height": 256}));
        }
        cases.push((r#""T""#.into(), json!(widgets)));
    }
    // And places that make no sense.
    for at in [-5.0, 0.0, 1e300, 1e-9] {
        let w = json!([{"title": "W", "type": "Graph", "x": at, "y": at, "width": at, "height": at,
            "properties": {"topic": "/Test/number"}}]);
        cases.push((r#""T""#.into(), w));
    }

    let robot = ScriptedRobot::start();
    let pages = robot.robot._server.publish::<String>(&format!("{PAGES}p"));
    let mut harness = screen_harness(&robot);
    let good = robot.after.1.to_string();
    for (text, widgets) in &cases {
        let (list, page) = (list(text, widgets), page(text, widgets));
        eprintln!(
            "trying {} {}",
            text.chars().take(20).collect::<String>().escape_debug(),
            widgets.to_string().chars().take(300).collect::<String>()
        );
        robot.after.0.set(list.clone());
        pages.set(page.clone());
        let topic = format!("{PAGES}p");
        wait_until(&mut harness, |h| {
            h.state().checklists.robot.text(&topic) == Some(page.as_str())
        });
        settle(&mut harness);
        begin(&mut harness, "after");
        harness.state_mut().checklists.open = true;
        settle(&mut harness);
        // Shown, unless its JSON can't be read.
        harness.state_mut().open_page("p");
        settle(&mut harness);
        assert_eq!(
            harness.state().page_shown(),
            serde_json::from_str::<Json>(&page).is_ok(),
            "{text:.20}"
        );
        let end = state(&harness).request("end");
        harness.state_mut().checklist_request(&end);
        robot.after.0.set(good.clone());
        wait_until(&mut harness, |h| {
            h.state().checklists.board.lists.all["after"].title == "After match"
        });
    }
}
