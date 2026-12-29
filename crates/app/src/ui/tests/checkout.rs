//! The checklist screen, against a scripted robot: what it shows for each
//! state, and what each tap sends.

// Tests written by Claude.

use super::pop_out::{PipeLaunch, pump, window_harness};
use super::robot_page::wait_until;
use super::*;
use crate::checkout_runs::About;
use crate::types::checkout::{FORMAT_TOPIC, LISTS, PAGES, REQUEST_TOPIC, STATE_TOPIC};
use serde_json::Value as Json;
use std::path::PathBuf;

/// A robot with two checklists that says what the test tells it to.
struct Checkouts {
    robot: Robot,
    state: Publisher<String>,
    requests: nt4::Subscriber<String>,
    /// The Driver Station's state, as WPILib 2026 publishes it.
    control: Publisher<i64>,
    _kept: (Vec<Publisher<String>>, Publisher<i64>),
}

const DISABLED: i64 = 0x20;
const TELEOP: i64 = 0x21;

impl Checkouts {
    fn start() -> Checkouts {
        let robot = Robot::start();
        let server = &robot._server;
        let text = |topic: &str, json: Json| {
            let p = server.publish::<String>(topic);
            p.set(json.to_string());
            p
        };
        let format = server.publish::<i64>(FORMAT_TOPIC);
        format.set(1);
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
        let kept = vec![
            text(&format!("{LISTS}after"), after),
            text(&format!("{LISTS}feeder"), feeder),
        ];
        let ty = server.publish::<String>("/FMSInfo/.type");
        ty.set("FMSInfo".into());
        let control = server.publish::<i64>("/FMSInfo/FMSControlData");
        control.set(DISABLED);
        let state = server.publish::<String>(STATE_TOPIC);
        state.set(json!({"next_run": 5, "names": ["Sam", "Alex"]}).to_string());
        let requests = server.subscribe::<String>(REQUEST_TOPIC, Default::default());
        Checkouts {
            state,
            requests,
            control,
            _kept: (kept.into_iter().chain([ty]).collect(), format),
            robot,
        }
    }

    /// The robot is at `step` of `path`, in `phase`; `more` is the rest of
    /// its state.
    fn at(&self, path: &[&str], step: &str, phase: &str, more: Json) {
        let mut state = json!({"run": 5, "path": path, "step": step, "try": 1, "phase": phase,
            "names": ["Sam", "Alex"], "results": []});
        for (key, value) in more.as_object().unwrap() {
            state[key] = value.clone();
        }
        self.state.set(state.to_string());
    }

    /// The next request the dashboard sends, without its id, which is
    /// different each time.
    fn request(&self, harness: &mut Harness, last: &mut String) -> Json {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(text) = self.requests.get() {
                let mut json: Json = serde_json::from_str(&text).unwrap();
                let id = json["id"].as_str().unwrap().to_owned();
                if id != *last {
                    *last = id;
                    json.as_object_mut().unwrap().remove("id");
                    return json;
                }
            }
            assert!(Instant::now() < deadline, "no request came");
            settle(harness);
        }
    }
}

/// The app with an empty tab, once it has the robot's checklists.
fn screen_harness(robot: &Checkouts) -> Harness {
    let mut harness = harness_for(&robot.robot);
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: ["Teleop", "Pit"].map(Tab::new).to_vec(),
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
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
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let last = &mut String::new();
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
    assert_eq!(
        robot.request(&mut harness, last),
        json!({"action": "begin", "list": "after", "run": 5, "by": "Sam"})
    );
    // A look round: its live values, and Pass.
    robot.at(
        &["after"],
        "look",
        "waiting",
        json!({"answered": {"id": last}}),
    );
    wait_for(&mut harness, "Walk round it.");
    for shown in [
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
    let here = |path: Json, step: &str, action: &str| json!({"action": action, "run": 5, "path": path, "step": step, "try": 1, "by": "Sam"});
    assert_eq!(
        robot.request(&mut harness, last),
        here(json!(["after"]), "look", "pass")
    );
    // A number, tapped in.
    robot.at(
        &["after"],
        "volts",
        "waiting",
        json!({"answered": {"id": last}}),
    );
    wait_for(&mut harness, "From 0 to 15 V");
    for key in ["1", "2", ".", ".", "6"] {
        tap(&mut harness, key);
    }
    tap(&mut harness, "Save 12.6 V");
    let mut entered = here(json!(["after"]), "volts", "enter");
    entered["value"] = json!(12.6);
    assert_eq!(robot.request(&mut harness, last), entered);
    // The robot watches, then asks.
    let feeder = ["after", "feeder"];
    robot.at(
        &feeder,
        "beam",
        "waiting",
        json!({"message": "Block it now"}),
    );
    wait_for(&mut harness, "Block it now");
    assert!(shows(&harness, "After match > Feeder"));
    assert!(!shows(&harness, "Pass"), "the robot decides this one");
    robot.at(
        &feeder,
        "beam",
        "judging",
        json!({"message": "Keep it there"}),
    );
    wait_for(&mut harness, "Is your hand in it?");
    tap(&mut harness, "No");
    assert_eq!(
        robot.request(&mut harness, last),
        here(json!(feeder), "beam", "fail")
    );
    robot.at(
        &feeder,
        "beam",
        "failed",
        json!({"message": "The operator said no",
        "results": [{"path": feeder, "step": "beam", "try": 1, "result": "fail"}]}),
    );
    wait_for(&mut harness, "Failed: The operator said no");
    tap(&mut harness, "Go on");
    assert_eq!(
        robot.request(&mut harness, last),
        here(json!(feeder), "beam", "next")
    );
    // The end.
    let done = |path: Json, step: &str, result: &str, reason: &str| json!({"path": path, "step": step, "try": 1, "result": result, "reason": reason});
    let mut volts = done(json!(["after"]), "volts", "pass", "");
    volts["value"] = json!(12.6);
    let mut who = done(json!(["after"]), "who", "pass", "");
    who["value"] = json!(7.0);
    robot.at(
        &["after"],
        "who",
        "finished",
        json!({"result": "fail", "next_run": 6, "results": [
            done(json!(["after"]), "look", "pass", ""),
            volts,
            done(json!(feeder), "beam", "fail", "The operator said no"),
            done(json!(feeder), "belt", "skip", "Checked by hand"),
            done(json!(["after"]), "feeder", "fail", ""),
            who]}),
    );
    wait_for(&mut harness, "After match: Failed");
    for shown in [
        "Feeder > Block the beam",
        "Failed: The operator said no",
        "Skipped: Checked by hand",
        "12.6 V",
        "7",
    ] {
        assert!(shows(&harness, shown), "{shown}");
    }
    assert!(
        !shows(&harness, "Feeder"),
        "a list gone through isn't a line of its own"
    );
    tap(&mut harness, "Done");
    assert!(shows(&harness, "See the results"));
    assert!(!harness.state().unsaved(), "nothing goes in the layout");
}

#[test]
fn skipping_asks_why_and_can_skip_a_whole_list() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let last = &mut String::new();
    let feeder = ["after", "feeder"];
    robot.at(&feeder, "belt", "waiting", json!({}));
    wait_for(&mut harness, "Checklist 4/5");
    tap(&mut harness, "Checklist 4/5");
    tap(&mut harness, "Skip…");
    tap(&mut harness, "Part isn't installed");
    // Nobody was picked here, so the robot keeps the name it has.
    assert_eq!(
        robot.request(&mut harness, last),
        json!({"action": "skip", "run": 5, "path": feeder, "step": "belt", "try": 1,
            "reason": "Part isn't installed"})
    );
    // Not taken: it says why, and the step stays.
    robot.at(
        &feeder,
        "belt",
        "waiting",
        json!({"answered": {"id": last, "refused": "Not that one"}}),
    );
    wait_for(&mut harness, "Not that one");
    // The whole list, by someone else, in their own words. The robot's check
    // may move along meanwhile.
    tap(&mut harness, "Skip…");
    robot.at(&feeder, "belt", "judging", json!({"message": "Seen"}));
    wait_for(&mut harness, "Passed: Seen");
    assert!(shows(&harness, "Pick a reason to skip it:"), "still open");
    tap(&mut harness, "The rest of \"Feeder\"");
    tap(&mut harness, "Change");
    tap(&mut harness, "Alex");
    assert!(shows(&harness, "By Alex"));
    tap(&mut harness, "Other…");
    for key in ["B", "e", "l", "t", "Space", "o", "f", "f", "f", "Delete"] {
        tap(&mut harness, key);
    }
    let popup = "Why is it skipped?";
    assert!(shows(&harness, popup));
    tap(&mut harness, "Skip");
    assert_eq!(
        robot.request(&mut harness, last),
        json!({"action": "skip", "run": 5, "path": ["after"], "step": "feeder", "try": 1,
            "reason": "Belt off", "by": "Alex"})
    );
    // A pop-up about a step that's over goes away.
    robot.at(&["after"], "who", "waiting", json!({}));
    wait_for(&mut harness, "Red 1");
    tap(&mut harness, "Skip…");
    assert!(shows(&harness, "Pick a reason to skip it:"));
    robot.at(&["after"], "look", "waiting", json!({}));
    wait_for(&mut harness, "Walk round it.");
    assert!(!shows(&harness, "Pick a reason to skip it:"));
}

#[test]
fn a_list_inside_says_what_it_is_before_its_first_step() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let last = &mut String::new();
    robot.at(&["after"], "feeder", "waiting", json!({}));
    wait_for(&mut harness, "Checklist 3/5");
    tap(&mut harness, "Checklist 3/5");
    // What it's for and what's in it, with nothing to pass or note.
    for shown in ["Both its sensors.", "• Block the beam", "• Belt is tight"] {
        wait_for(&mut harness, shown);
    }
    for hidden in ["Pass", "Fail", "Skip…", "Add a note…"] {
        assert!(!shows(&harness, hidden), "{hidden}");
    }
    tap(&mut harness, "Start");
    let here = |action: &str| json!({"action": action, "run": 5, "path": ["after"], "step": "feeder", "try": 1});
    assert_eq!(robot.request(&mut harness, last), here("start"));
    robot.at(
        &["after"],
        "feeder",
        "waiting",
        json!({"answered": {"id": last}}),
    );
    // Or none of it.
    tap(&mut harness, "Skip all of it…");
    assert!(!shows(&harness, "The rest of \"Feeder\""));
    tap(&mut harness, "Not enough time");
    let mut skip = here("skip");
    skip["reason"] = json!("Not enough time");
    assert_eq!(robot.request(&mut harness, last), skip);
}

#[test]
fn a_step_that_passed_waits_for_next() {
    let robot = Checkouts::start();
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
    let last = &mut String::new();
    robot.at(&["turn"], "wheel", "waiting", json!({"message": "Move it"}));
    wait_for(&mut harness, "Checklist 1/2");
    tap(&mut harness, "Checklist 1/2");
    wait_for(&mut harness, "Move it");
    assert!(!shows(&harness, "Next"), "nothing to look at yet");
    for (button, action) in [
        ("It doesn't work", "fail"),
        ("Start over", "retry"),
        ("Next", "pass"),
    ] {
        robot.at(
            &["turn"],
            "wheel",
            "judging",
            json!({"message": "moved 1.0 turns", "answered": {"id": last}}),
        );
        wait_for(&mut harness, "Passed: moved 1.0 turns");
        assert!(!shows(&harness, "Yes"), "there's no question");
        tap(&mut harness, button);
        assert_eq!(robot.request(&mut harness, last)["action"], action);
    }
    // With a question: first that, and Next once it's answered and passed.
    robot.at(
        &["turn"],
        "beam",
        "judging",
        json!({"message": "Keep the beam blocked", "answered": {"id": last}}),
    );
    wait_for(&mut harness, "Does it show broken?");
    assert!(!shows(&harness, "Next"));
    tap(&mut harness, "Yes");
    assert_eq!(robot.request(&mut harness, last)["action"], "pass");
    robot.at(
        &["turn"],
        "beam",
        "judging",
        json!({"message": "broken for 1.0 s, then clear", "passed": true, "answered": {"id": last}}),
    );
    wait_for(&mut harness, "Passed: broken for 1.0 s, then clear");
    assert!(!shows(&harness, "Yes") && !shows(&harness, "Does it show broken?"));
    tap(&mut harness, "Next");
    assert_eq!(robot.request(&mut harness, last)["action"], "pass");
}

#[test]
fn a_motor_step_says_which_button_to_hold() {
    let robot = Checkouts::start();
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
    let last = &mut String::new();
    let cant = "This raptaboard can't do this kind of step yet. Skip it, or update raptaboard.";
    robot.at(&["spin"], "low", "blocked", json!({"message": "Enable it"}));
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
        robot.at(&["spin"], "low", phase, json!({"message": message}));
        wait_for(&mut harness, message);
        let lit = if phase == "running" { ", lit" } else { "" };
        let picture = format!("Cross on controller 1{lit}");
        assert!(shows(&harness, &picture), "{picture}");
        assert!(!shows(&harness, cant));
        assert!(!shows(&harness, "Yes"), "only once the motors have stopped");
    }
    // The dashboard can stop it for good, but never start it.
    tap(&mut harness, "It doesn't work");
    assert_eq!(robot.request(&mut harness, last)["action"], "fail");
    robot.at(
        &["spin"],
        "low",
        "judging",
        json!({"message": "2010 rpm for 1.0 s", "answered": {"id": last}}),
    );
    wait_for(&mut harness, "Did it settle?");
    assert!(shows(&harness, "Yes") && !shows(&harness, "Cross on controller 1"));
    // One that doesn't say its button needs something newer.
    robot.at(&["spin"], "other", "ready", json!({"message": "Hold it"}));
    wait_for(&mut harness, cant);
}

#[test]
fn a_second_tap_does_not_answer_the_next_step() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let last = &mut String::new();
    robot.at(&["after"], "look", "waiting", json!({}));
    wait_for(&mut harness, "Checklist 1/5");
    tap(&mut harness, "Checklist 1/5");
    tap(&mut harness, "Pass");
    robot.request(&mut harness, last);
    // Waiting for the robot: no more taps until it has answered.
    assert!(harness.state().checklists.waits_for_answer());
    robot.at(
        &["after", "feeder"],
        "belt",
        "waiting",
        json!({"answered": {"id": last}}),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !shows(&harness, "After match > Feeder") {
        assert!(Instant::now() < deadline);
        harness.step();
    }
    harness.get_by_label("Pass").click();
    harness.step();
    harness.step();
    assert!(!harness.state().checklists.waits_for_answer(), "too soon");
    tap(&mut harness, "Pass");
    assert_eq!(robot.request(&mut harness, last)["step"], "belt");
    // A robot that never answers: it says so, and can be tapped again.
    wait_for(&mut harness, "The robot didn't answer. Try again.");
    tap(&mut harness, "Pass");
    robot.request(&mut harness, last);
}

#[test]
fn space_and_enter_press_nothing_and_typing_stops_when_enabled() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    robot.at(&["after"], "look", "waiting", json!({}));
    wait_for(&mut harness, "Checklist 1/5");
    tap(&mut harness, "Checklist 1/5");
    settle(&mut harness);
    // Every button in turn, with the keys that would press it.
    for _ in 0..12 {
        press(&mut harness, Key::Tab);
        press(&mut harness, Key::Enter);
        press(&mut harness, Key::Space);
    }
    assert!(robot.requests.get().is_none(), "no key pressed anything");
    assert!(harness.state().checklists.open);
    robot.at(&["after"], "volts", "waiting", json!({}));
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
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let offer = json!({"next_run": 5, "offer": {"list": "after"}}).to_string();
    robot.control.set(TELEOP);
    settle(&mut harness);
    robot.state.set(offer);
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
    robot
        .state
        .set(json!({"next_run": 6, "offer": {"list": "after"}}).to_string());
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
    let robot = Checkouts::start();
    let flag = &robot.robot.flag;
    flag.set(false);
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    robot.at(&["after", "feeder"], "belt", "waiting", json!({}));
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
    robot.at(&["after", "feeder"], "beam", "waiting", json!({}));
    wait_for(&mut harness, "Block the beam");
    settle(&mut harness);
    assert!(painted(&harness, "broken").is_none());
    assert_eq!(recorded(&harness), 0);
    assert!(!harness.state().unsaved(), "nothing goes in the layout");
}

#[test]
fn a_steps_graph_can_be_paused_to_review_it() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    robot.at(&["after", "feeder"], "belt", "running", json!({"try": 1}));
    wait_for(&mut harness, "⏸");
    let pause = wait_painted(&mut harness, "⏸").center();
    click_at(&mut harness, pause);
    wait_for(&mut harness, "▶");
    // It stays as it was for the question.
    robot.at(&["after", "feeder"], "belt", "judging", json!({"try": 1}));
    for _ in 0..4 {
        settle(&mut harness);
    }
    assert!(shows(&harness, "▶"));
    // The next try starts live.
    robot.at(&["after", "feeder"], "belt", "waiting", json!({"try": 2}));
    wait_for(&mut harness, "⏸");
    assert!(!shows(&harness, "▶"));
}

#[test]
fn a_plugin_works_on_a_step_though_its_not_in_the_layout() {
    let plugin = super::plugins::load("topic-test");
    let robot = Checkouts::start();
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
    robot.at(&["arm"], "look", "waiting", json!({}));
    wait_painted(&mut harness, "0.25");
    // It keeps running, rather than starting again each frame.
    for _ in 0..5 {
        settle(&mut harness);
        assert!(painted(&harness, "0.25").is_some());
    }
}

#[test]
fn a_steps_widgets_show_in_the_checklists_own_window() {
    let robot = Checkouts::start();
    let (mut main, launch) = main_harness(&robot);
    tap(&mut main, "Checklists");
    let (mut window, _) = window_harness(&launch);
    robot.at(&["after", "feeder"], "belt", "waiting", json!({}));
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

/// A folder for runs, of the test's own and empty.
fn runs_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("raptaboard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The robot's run, finished, with one step skipped.
fn finish_a_run(robot: &Checkouts) {
    let done = |step: &str, result: &str, reason: &str| json!({"path": ["after"], "step": step, "try": 1, "result": result, "reason": reason, "by": "Sam"});
    robot.at(
        &["after"],
        "who",
        "finished",
        json!({"result": "skip", "next_run": 6, "results": [
            done("look", "pass", ""),
            done("volts", "skip", "No beak"),
            done("feeder", "skip", "Part isn't installed"),
            done("who", "pass", "")]}),
    );
}

#[test]
fn runs_are_saved_and_can_be_looked_at_without_the_robot() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("past-runs");
    harness.state_mut().checklists.runs = crate::checkout_runs::Runs::new(dir.clone());
    tap(&mut harness, "Checklists");
    tap(&mut harness, "Past runs");
    assert!(shows(&harness, "No runs are saved on this computer yet."));
    tap(&mut harness, "Back");
    robot.at(&["after"], "look", "waiting", json!({}));
    wait_for(&mut harness, "Walk round it.");
    finish_a_run(&robot);
    wait_for(&mut harness, "After match: Some steps skipped");
    let page = opened_by(&mut harness, "Open as web page");
    assert!(page.contains("No beak"), "{page}");
    let files = || std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(files(), 2, "the run and its page");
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
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("about");
    let runs = crate::checkout_runs::Runs::new(dir.clone());
    let before = About {
        event: "Utah".into(),
        match_name: "Q1".into(),
        notes: "Old".into(),
    };
    runs.starts(&before, 4, "after", chrono::Local::now())
        .unwrap();
    harness.state_mut().checklists.runs = runs;
    let last = &mut String::new();
    tap(&mut harness, "Checklists");
    tap(&mut harness, "After match");
    // The last ones are there already. Another match, no event, and a note.
    wait_for(&mut harness, "Event: Utah");
    tap(&mut harness, "Match: Q1");
    tap(&mut harness, "2");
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
    assert_eq!(
        robot.request(&mut harness, last),
        json!({"action": "begin", "list": "after", "run": 5, "by": "Sam"})
    );
    let skipped = json!({"results": [{"path": ["after"], "step": "look", "try": 1,
        "result": "skip", "reason": "Not enough time"}]});
    robot.at(&["after"], "volts", "waiting", skipped);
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
    // The next run starts with the match, and without the note.
    robot
        .state
        .set(json!({"next_run": 6, "names": ["Sam"]}).to_string());
    wait_for(&mut harness, "After match");
    tap(&mut harness, "After match");
    assert!(shows(&harness, "Match: Q12") && shows(&harness, "Notes…"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn past_runs_are_exported_and_deleted_together() {
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("many-runs");
    harness.state_mut().checklists.runs = crate::checkout_runs::Runs::new(dir.clone());
    for run in 1..=3 {
        let about = About {
            event: "Utah".into(),
            match_name: format!("Q{run}"),
            notes: "Hit hard".into(),
        };
        let runs = &harness.state().checklists.runs;
        runs.starts(&about, run as u64, "after", chrono::Local::now())
            .unwrap();
        robot.at(
            &["after"],
            "who",
            "finished",
            json!({"run": run, "result": "skip", "results": [
                    {"path": ["after"], "step": "volts", "try": 1, "result": "skip", "reason": "No beak"}]}),
        );
        wait_until(&mut harness, |h| {
            h.state().checklists.runs.saved().0.len() == run
        });
        // Their files' names, and so their order, are by the second.
        std::thread::sleep(Duration::from_millis(1100));
    }
    tap(&mut harness, "Checklists");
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
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    let dir = runs_folder("going-on");
    harness.state_mut().checklists.runs = crate::checkout_runs::Runs::new(dir);
    tap(&mut harness, "Checklists");
    tap(&mut harness, "Past runs");
    robot.at(&["after"], "look", "waiting", json!({}));
    wait_for(&mut harness, "Walk round it.");
}

#[test]
fn the_main_window_saves_runs_and_the_checklists_own_shows_them() {
    let robot = Checkouts::start();
    let (mut main, launch) = main_harness(&robot);
    let dir = runs_folder("own-window");
    main.state_mut().checklists.runs = crate::checkout_runs::Runs::new(dir.clone());
    finish_a_run(&robot);
    wait_until(&mut main, |h| h.state().checklists.runs.any());
    tap(&mut main, "raptaboard");
    tap(&mut main, "Checklist runs…");
    assert_eq!(launch.started(), vec!["Checklists".to_owned()]);
    let (mut window, _gone) = window_harness(&launch);
    let mut runs = crate::checkout_runs::Runs::new(dir.clone());
    runs.read_only();
    window.state_mut().checklists.runs = runs;
    wait_for(&mut window, "Past runs");
    assert!(!main.state().checklists.open);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// [`screen_harness`], with the checklists opening in a window of their own.
fn main_harness(robot: &Checkouts) -> (Harness, PipeLaunch) {
    let mut harness = screen_harness(robot);
    let launch = PipeLaunch::default();
    harness
        .state_mut()
        .launch_windows_with(Box::new(launch.clone()));
    (harness, launch)
}

#[test]
fn checklists_open_in_a_window_of_their_own_beside_the_dashboard() {
    let robot = Checkouts::start();
    let (mut main, launch) = main_harness(&robot);
    let last = &mut String::new();
    tap(&mut main, "Checklists");
    assert_eq!(launch.started(), vec!["Checklists".to_owned()]);
    let (mut window, main_gone) = window_harness(&launch);
    // The dashboard stays, and its tabs can be used.
    assert!(!main.state().checklists.open);
    main.get_by_label("Pit").click();
    settle(&mut main);
    assert_eq!(main.state().current_tab, 1);
    assert!(main.state().checklist_window.is_open());
    // A run in the window; the main window's button follows it.
    tap(&mut window, "After match");
    tap(&mut window, "Start");
    assert_eq!(robot.request(&mut window, last)["action"], "begin");
    robot.at(
        &["after"],
        "look",
        "waiting",
        json!({"answered": {"id": last}}),
    );
    wait_for(&mut window, "Walk round it.");
    wait_for(&mut window, "0.25");
    wait_for(&mut main, "Checklist 1/5");
    // Space and Enter press nothing there either.
    for _ in 0..8 {
        press(&mut window, Key::Tab);
        press(&mut window, Key::Enter);
        press(&mut window, Key::Space);
    }
    assert!(!window.state().checklists.waits_for_answer());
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
    while !main_gone.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the window's input never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
    tap(&mut main, "Checklist 1/5");
    let (mut window, _) = window_harness(&launch);
    wait_for(&mut window, "Walk round it.");
    assert!(!main.state().unsaved(), "nothing goes in the layout");
}

#[test]
fn the_checklists_move_between_their_window_and_the_main_one() {
    let robot = Checkouts::start();
    let (mut main, launch) = main_harness(&robot);
    robot.at(&["after"], "look", "waiting", json!({}));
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
    wait_for(&mut window, "Walk round it.");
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
    let robot = Checkouts::start();
    let (mut main, launch) = main_harness(&robot);
    robot
        .state
        .set(json!({"next_run": 5, "names": ["Sam"], "offer": {"list": "after"}}).to_string());
    wait_for(&mut main, "Checklist: After match?");
    assert!(launch.started().is_empty(), "never by itself");
    tap(&mut main, "Open it");
    assert!(!shows(&main, "Checklist: After match?"), "answered");
    let (mut window, _) = window_harness(&launch);
    wait_for(&mut window, "Who is doing it?");
    assert!(shows(&window, "Robot on blocks."));
}

#[test]
fn without_a_window_the_checklists_show_in_the_main_one() {
    // The harness starts no windows.
    let robot = Checkouts::start();
    let mut harness = screen_harness(&robot);
    tap(&mut harness, "Checklists");
    let app = harness.state();
    assert!(app.checklists.open && app.checklist_window.own);
    assert!(app.status.contains("didn't open"), "{}", app.status);
    tap(&mut harness, "Checklists");
    assert!(!harness.state().checklists.open);
}

/// The robot's page `id`, called `title`, with a number on it.
fn publish_page(robot: &Checkouts, id: &str, title: &str) -> Publisher<String> {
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
fn publish_arm(robot: &Checkouts) -> Publisher<String> {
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
    let robot = Checkouts::start();
    let _arm = publish_arm(&robot);
    let _arm_page = publish_page(&robot, "arm", "Arm angles");
    let mut harness = screen_harness(&robot);
    harness.state_mut().checklist_window.own = false;
    tap(&mut harness, "Checklists");
    robot.at(&["arm"], "turn", "waiting", json!({}));
    // The list's page, as the step has none.
    wait_for(&mut harness, "Open page: Arm angles");
    assert!(!harness.state().page_shown(), "never by itself");
    // The next step's page isn't there until the robot has it.
    robot.at(&["arm"], "spin", "waiting", json!({}));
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
    let robot = Checkouts::start();
    let _arm = publish_arm(&robot);
    let _page = publish_page(&robot, "arm", "Arm angles");
    let (mut main, launch) = main_harness(&robot);
    tap(&mut main, "Checklists");
    let (mut window, _) = window_harness(&launch);
    robot.at(&["arm"], "turn", "waiting", json!({}));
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
    // The checklists' own window, as the main one would start it.
    let size = egui::vec2(1000.0, 680.0);
    let showing = crate::window_link::Showing {
        layout: ElasticLayout::default(),
        tab: "Checklists".into(),
        host: Some("127.0.0.1".into()),
        port: super::clips::sim_port(),
        alerts_port: None,
        sound: false,
        checklists: Some(raptaboard_layout::TabWindow {
            x: None,
            y: None,
            width: size.x,
            height: size.y,
            locked: true,
        }),
    };
    let (_main, from) = std::sync::mpsc::channel();
    let out = Box::new(std::io::sink());
    let mut app = DashboardApp::new_window(StartupOptions::default(), showing, out, from)
        .expect("the window starts");
    app.sound = crate::sound::Sound::silent();
    // This window saves the runs itself, with no main one.
    let dir = runs_folder("pictures");
    app.checklists.runs = crate::checkout_runs::Runs::new(dir.clone());
    let mut harness = super::clips::drawn_harness(app, size, 1.0);
    let picture = |harness: &mut Harness, name: &str| {
        // Past the moment after a step changes when taps don't count.
        for _ in 0..6 {
            settle(harness);
        }
        let image = harness.render().expect("render");
        super::clips::save_png(&image, &format!("book/src/images/window/{name}.png"));
    };
    wait_for(&mut harness, "After match (sample)");
    picture(&mut harness, "checklists");
    tap(&mut harness, "After match (sample)");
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
        .robot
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
}
