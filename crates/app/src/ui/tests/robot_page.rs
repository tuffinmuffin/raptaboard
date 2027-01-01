//! Pages from the robot: the "Robot pages" checkbox, a page's tab, and that it never
//! gets into the layout.

// Tests written by Claude.

use super::deck_keys::{FAST, press, rgb};
use super::*;
use crate::types::from_robot::{
    CONTROLS_TOPIC, FORMAT_TOPIC, LISTS, OPEN_PAGE_TOPIC, PAGES, Phase,
};
use crate::widgets::builtin::boolean_box::{DEFAULT_FALSE_COLOR, DEFAULT_TRUE_COLOR};
use raptaboard_deck::fake::{Fake, FakeUsb, Shared};
use raptaboard_deck::{Deck, Press};
use raptaboard_layout::TabScale;
use serde_json::Value as Json;

/// A robot that publishes a page, and what keeps its topics.
struct Pages {
    robot: Robot,
    arm: Publisher<String>,
    _kept: (Publisher<i64>, Vec<Publisher<String>>),
}

/// The page "Arm" with these widgets: (title, type, topic, column).
fn arm(widgets: &[(&str, &str, &str, f64)]) -> String {
    let containers: Vec<Json> = widgets
        .iter()
        .map(|(title, kind, topic, column)| {
            json!({"title": title, "type": kind, "x": column * 128.0, "y": 0.0,
                "width": 256.0, "height": 128.0, "properties": {"topic": topic}})
        })
        .collect();
    json!({"id": "arm", "title": "Arm",
        "tab": {"name": "Arm", "grid_layout": {"layouts": [], "containers": containers}}})
    .to_string()
}

const SWITCH: (&str, &str, &str, f64) = ("Enabled", "Toggle Button", "/Test/enabled", 0.0);
const NUMBER: (&str, &str, &str, f64) = ("Speed", "Graph", "/Test/number", 2.0);

impl Pages {
    fn start() -> Pages {
        let robot = Robot::start();
        let publish = |topic: &str, text: String| {
            let p = robot._server.publish::<String>(topic);
            p.set(text);
            p
        };
        let format = robot._server.publish::<i64>(FORMAT_TOPIC);
        format.set(2);
        let arm = publish(&format!("{PAGES}arm"), arm(&[SWITCH, NUMBER]));
        // One that can't be read doesn't hide the others.
        let bad = publish(&format!("{PAGES}bad"), json!({"id": "bad"}).to_string());
        Pages {
            arm,
            _kept: (format, vec![bad]),
            robot,
        }
    }
}

/// The app with two tabs, unlocked, once it has the robot's page.
fn page_harness(robot: &Pages) -> Harness {
    let mut harness = harness_for(&robot.robot);
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: ["Teleop", "Pit"].map(Tab::new).to_vec(),
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = false;
    wait_until(&mut harness, |h| shows(h, "Robot pages"));
    harness
}

pub(super) fn shows(harness: &Harness, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

#[track_caller]
pub(super) fn wait_until(harness: &mut Harness, done: impl Fn(&Harness) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(harness) {
        assert!(Instant::now() < deadline, "it never happened");
        turn(harness);
    }
}

/// A few frames, with the deck's work, which the app does before each.
pub(super) fn turn(harness: &mut Harness) {
    let ctx = harness.ctx.clone();
    harness.state_mut().deck_tick(&ctx);
    settle(harness);
}

pub(super) fn click(harness: &mut Harness, label: &str) {
    wait_until(harness, |h| shows(h, label));
    harness.query_all_by_label(label).next().unwrap().click();
    settle(harness);
    settle(harness);
}

fn open_arm(harness: &mut Harness) {
    if !harness.state().pages.on {
        click(harness, "Robot pages");
    }
    wait_until(harness, |h| shows(h, "Arm"));
    // The robot's is after a copy of the same name in the layout.
    harness.query_all_by_label("Arm").last().unwrap().click();
    settle(harness);
    settle(harness);
}

fn titles(harness: &Harness) -> Vec<String> {
    let tabs = &harness.state().layout.tabs;
    tabs.iter().map(|t| t.name.clone()).collect()
}

#[test]
fn a_page_added_later_is_marked_until_it_is_opened() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    click(&mut harness, "Robot pages");
    wait_until(&mut harness, |h| shows(h, "Arm"));
    let new = |h: &Harness, id: &str| h.state().pages.open.get(id).map(|p| p.new);
    assert_eq!(new(&harness, "arm"), Some(false), "there from the start");
    let until = Instant::now() + super::super::robot_page::STARTS_WITHIN;
    wait_until(&mut harness, |_| Instant::now() > until);
    let page = |title: &str| {
        json!({"id": "test", "title": title,
            "tab": {"name": title, "grid_layout": {"layouts": [], "containers": []}}})
        .to_string()
    };
    let test = robot
        .robot
        ._server
        .publish::<String>(&format!("{PAGES}test"));
    test.set(page("Wheel test"));
    wait_until(&mut harness, |h| shows(h, "Wheel test"));
    assert_eq!(new(&harness, "test"), Some(true));
    assert!(!harness.state().page_shown(), "never opened by itself");
    // A change to it isn't an opening.
    test.set(page("Wheel test 2"));
    wait_until(&mut harness, |h| shows(h, "Wheel test 2"));
    assert_eq!(new(&harness, "test"), Some(true));
    click(&mut harness, "Wheel test 2");
    assert_eq!(new(&harness, "test"), Some(false));
}

#[test]
fn a_page_works_as_a_tab_and_never_gets_into_the_layout() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    let before = harness.state().layout.clone();
    assert!(!shows(&harness, "Checklists"), "it has none");
    open_arm(&mut harness);
    assert!(harness.state().page_shown());
    // Its widgets are live, graphs too, and its buttons work.
    let key = crate::traces::SeriesKey {
        topic: "/Test/number".into(),
        field: None,
    };
    wait_until(&mut harness, |h| h.state().traces.points(&key).count() > 0);
    wait_until(&mut harness, |h| {
        let topics = h.state().nt.topics();
        let seen = |t: &&nt4::Topic| &*t.name == "/Test/enabled";
        topics.iter().find(seen).is_some_and(|t| t.value.is_some())
    });
    let spot = harness.state().grid.visible.min + egui::vec2(128.0, 80.0);
    click_at(
        &mut harness,
        spot,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    wait_until(&mut harness, |_| {
        robot.robot.seen_enabled.get() == Some(true)
    });
    // It's locked, whatever the layout is: Delete and Ctrl+Z do nothing.
    assert!(!harness.state().locked);
    harness.key_press(egui::Key::Delete);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    settle(&mut harness);
    // Another tab, and back.
    click(&mut harness, "Pit");
    assert!(!harness.state().page_shown());
    assert_eq!(harness.state().current_tab, 1);
    click(&mut harness, "Arm");
    assert!(harness.state().page_shown());
    let app = harness.state();
    assert_eq!(app.layout, before);
    assert!(!app.unsaved() && !app.history.can_undo());
    assert_eq!(app.current_settings(None).tab.as_deref(), Some("Pit"));
    assert_eq!(app.current_settings(None).robot_pages, Some(true));
    // Turned off from the page itself: back to the layout's tab.
    click(&mut harness, "Arm");
    click(&mut harness, "Robot pages");
    assert!(!shows(&harness, "Arm"));
    assert!(!harness.state().page_shown());
    assert_eq!(harness.state().current_tab, 1);
    assert_eq!(harness.state().layout, before);
}

#[test]
fn a_page_too_big_for_the_window_is_drawn_smaller_and_still_works() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    let scale = |h: &Harness| h.state().grid.to_screen.scaling;
    assert_eq!(scale(&harness), 1.0, "it fits");
    // The graph ends at 32 cells across: 4096 points.
    let far = ("Speed", "Graph", "/Test/number", 30.0);
    robot.arm.set(arm(&[SWITCH, far]));
    wait_until(&mut harness, |h| scale(h) < 1.0);
    let shown = harness.state().grid.on_screen();
    assert!(4096.0 * scale(&harness) <= shown.width() + 1.0);
    let button = shown.min + egui::vec2(128.0, 80.0) * scale(&harness);
    let primary = egui::PointerButton::Primary;
    dashboard_has(&mut harness, "/Test/enabled", nt4::Value::Boolean(false));
    click_at(&mut harness, button, primary, Modifiers::NONE);
    wait_until(&mut harness, |_| {
        robot.robot.seen_enabled.get() == Some(true)
    });
    // Robot code can choose the scale itself.
    let mut page: Json = serde_json::from_str(&arm(&[SWITCH, far])).unwrap();
    page["tab"]["scale"] = json!(150);
    robot.arm.set(page.to_string());
    wait_until(&mut harness, |h| scale(h) == 1.5);
}

#[test]
fn robot_code_opens_a_page_as_it_does_a_tab() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    let server = &robot.robot._server;
    let ask = server.publish::<String>(crate::robot_requests::SELECTED_TAB);
    let on = |h: &Harness| {
        let page = h.state().pages.shown_id().map(str::to_owned);
        page.filter(|_| h.state().page_shown())
    };
    let arm_page = |h: &Harness| on(h).as_deref() == Some("arm");
    click(&mut harness, "Pit");
    // By its title, though "Robot pages" isn't ticked: only it gets a tab.
    ask.set("arm".into());
    wait_until(&mut harness, arm_page);
    assert!(!harness.state().pages.on && shows(&harness, "Arm"));
    // Another tab, and back to it by hand.
    click(&mut harness, "Teleop");
    assert_eq!(on(&harness), None);
    click(&mut harness, "Arm");
    assert!(arm_page(&harness));
    // Another page over it, asked for by its topic a moment before it's there
    // (longer than the app waits, on a slow computer).
    harness.state_mut().robot_requests.comes_within = Duration::from_secs(60);
    ask.set(format!("{PAGES}wheel"));
    for _ in 0..3 {
        turn(&mut harness);
    }
    let page = |id: &str| arm(&[NUMBER]).replace("arm", id).replace("Arm", id);
    let wheel = server.publish::<String>(&format!("{PAGES}wheel"));
    wheel.set(page("wheel"));
    wait_until(&mut harness, |h| on(h).as_deref() == Some("wheel"));
    // The next test's page in place of that one, and then none: back to the
    // page from before, and with that gone too, to the layout's tab.
    let steer = server.publish::<String>(&format!("{PAGES}steer"));
    steer.set(page("steer"));
    ask.set(format!("{PAGES}steer"));
    wait_until(&mut harness, |h| on(h).as_deref() == Some("steer"));
    drop(wheel);
    drop(steer);
    wait_until(&mut harness, arm_page);
    // Unticking "Robot pages" hides those opened this way too.
    click(&mut harness, "Robot pages");
    click(&mut harness, "Robot pages");
    assert!(!shows(&harness, "Arm") && on(&harness).is_none());
    assert_eq!(harness.state().current_tab, 0);
    // One of the layout's tabs with a page's name comes first.
    harness.state_mut().layout.tabs[1].name = "Arm".into();
    ask.set("Arm".into());
    wait_until(&mut harness, |h| h.state().current_tab == 1);
    assert_eq!(on(&harness), None);
    // Turned off in the settings, nothing opens.
    let app = harness.state_mut();
    let off = crate::robot_requests::Allowed {
        tabs: Some(false),
        ..Default::default()
    };
    off.write_to(&mut app.layout);
    ask.set(format!("{PAGES}arm"));
    for _ in 0..10 {
        turn(&mut harness);
    }
    assert_eq!(on(&harness), None);
}

#[test]
fn a_page_published_again_changes_while_its_open() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    let widgets = |h: &mut Harness| {
        let app = h.state_mut();
        app.with_page(|app| {
            let tab = &app.layout.tabs[app.current_tab];
            assert!(app.locked);
            tab.grid_layout.containers.len()
        })
    };
    assert_eq!(widgets(&mut harness), 2);
    robot.arm.set(arm(&[SWITCH]));
    let deadline = Instant::now() + Duration::from_secs(10);
    while widgets(&mut harness) != 1 {
        assert!(Instant::now() < deadline);
        settle(&mut harness);
    }
    // A version that can't be read leaves the last one.
    robot.arm.set("{".into());
    for _ in 0..10 {
        settle(&mut harness);
    }
    assert_eq!(widgets(&mut harness), 1);
}

#[test]
fn the_checkbox_shows_every_page_and_opens_none() {
    let robot = Pages::start();
    let server = &robot.robot._server;
    let zero = server.publish::<String>(&format!("{PAGES}zero"));
    let page = arm(&[NUMBER]).replace("\"title\":\"Arm\"", "\"title\":\"A zero\"");
    zero.set(page.clone());
    let mut harness = page_harness(&robot);
    assert!(!shows(&harness, "Arm"), "off until it's ticked");
    click(&mut harness, "Robot pages");
    wait_until(&mut harness, |h| shows(h, "Arm") && shows(h, "A zero"));
    assert!(!harness.state().page_shown());
    let left = |h: &Harness, name: &str| h.get_by_label(name).rect().left();
    assert!(left(&harness, "A zero") < left(&harness, "Arm"));
    // From one to the other, each with its own widgets.
    let count = |h: &mut Harness| {
        h.state_mut()
            .with_page(|app| app.layout.tabs[2].grid_layout.containers.len())
    };
    click(&mut harness, "Arm");
    assert_eq!(count(&mut harness), 2);
    click(&mut harness, "A zero");
    assert_eq!(count(&mut harness), 1);
    // One the robot takes back goes, and only that one.
    drop(zero);
    wait_until(&mut harness, |h| !shows(h, "A zero"));
    assert!(!harness.state().page_shown());
    assert!(shows(&harness, "Arm"));
}

#[test]
fn keep_a_copy_makes_an_ordinary_tab() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    harness.state_mut().locked = true;
    open_arm(&mut harness);
    click(&mut harness, "Keep a copy");
    assert_eq!(titles(&harness), ["Teleop", "Pit"], "locked");
    harness.state_mut().locked = false;
    settle(&mut harness);
    click(&mut harness, "Keep a copy");
    assert_eq!(titles(&harness), ["Teleop", "Arm", "Pit"]);
    let app = harness.state();
    assert_eq!(app.current_tab, 1);
    assert_eq!(app.layout.tabs[1].grid_layout.containers.len(), 2);
    assert!(app.unsaved() && app.history.can_undo());
    assert!(!app.page_shown());
    let both = harness.query_all_by_label("Arm").count();
    assert_eq!(both, 2, "the copy, and the robot's still there");
    // Again: a name of its own.
    open_arm(&mut harness);
    click(&mut harness, "Keep a copy");
    assert_eq!(titles(&harness).len(), 4);
    assert_ne!(titles(&harness)[1], titles(&harness)[2]);
}

#[test]
fn a_pages_controls_are_shown_and_the_robot_is_told_which_page_is_open() {
    let robot = Pages::start();
    let server = &robot.robot._server;
    let told = server.subscribe::<String>(OPEN_PAGE_TOPIC, Default::default());
    let state = server.publish::<String>(CONTROLS_TOPIC);
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    settle(&mut harness);
    assert_eq!(told.get(), None, "no page here has controls");
    let mut page: Json = serde_json::from_str(&arm(&[NUMBER])).unwrap();
    let button = |button: &str, label: &str| json!({"port": 0, "button": button, "label": label});
    page["controls"] = json!([
        {"title": "Up", "control": "hold", "controller": button("face_down", "A"), "limit_s": 10},
        {"title": "Down", "control": "toggle", "controller": button("face_right", "B"), "limit_s": 10},
    ]);
    robot.arm.set(page.to_string());
    wait_until(&mut harness, |h| {
        shows(h, "Hold A on controller 0: Up")
            && shows(h, "Press B on controller 0 to start and stop: Down")
    });
    wait_until(&mut harness, |_| told.get().as_deref() == Some("arm"));
    let grid = |h: &Harness| h.state().grid.visible;
    let was = grid(&harness);
    let say = |phase: &str, message: &str| {
        let text = json!({"page": "arm", "phase": phase, "message": message, "running": 0});
        state.set(text.to_string());
    };
    say("blocked", "1. Plug in controller 0\n2. Enable");
    wait_until(&mut harness, |h| {
        shows(h, "1. Plug in controller 0   2. Enable")
    });
    say("ready", "Ready");
    wait_until(&mut harness, |h| shows(h, "Ready"));
    say("running", "Up. Let go of A on controller 0 to stop");
    wait_until(&mut harness, |h| {
        shows(h, "Up. Let go of A on controller 0 to stop")
    });
    assert_eq!(grid(&harness), was, "the page under it stays put");
    // Another tab: the robot has to know, as that stops the motors.
    click(&mut harness, "Teleop");
    wait_until(&mut harness, |_| told.get().as_deref() == Some(""));
    assert!(!shows(&harness, "Hold A on controller 0: Up"));
    // And the checklists in the page's place.
    open_arm(&mut harness);
    wait_until(&mut harness, |_| told.get().as_deref() == Some("arm"));
    harness.state_mut().checklists.open = true;
    wait_until(&mut harness, |_| told.get().as_deref() == Some(""));
}

#[test]
fn copy_as_page_copies_only_that_tab() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let app = harness.state_mut();
    app.locked = false;
    let mut pit = app.layout.tabs[0].clone();
    pit.name = "Pit".into();
    pit.set_scale(TabScale::Fit);
    pit.extra.insert("window".into(), json!({"x": 1, "y": 2}));
    let mut grid = pit.grid_layout.clone();
    assert!(!grid.containers.is_empty() && !grid.layouts.is_empty());
    grid.containers[0].title = "Mine".into();
    pit.grid_layout = grid.clone();
    app.layout = ElasticLayout {
        grid_size: Some(64),
        tabs: vec![Tab::new("Teleop"), pit, Tab::new_deck("Keys", "mk2")],
        ..ElasticLayout::default()
    };
    let before = app.layout.clone();
    app.copy_as_page(&egui::Context::default(), 9);
    settle(&mut harness);
    let menu = |harness: &mut Harness, tab: &str| {
        let at = harness.get_by_label_contains(tab).rect().center();
        click_at(harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
        settle(harness);
    };
    menu(&mut harness, "Keys");
    assert!(shows(&harness, "Rename") && !shows(&harness, "Copy as page"));
    harness.key_press(egui::Key::Escape);
    settle(&mut harness);
    menu(&mut harness, "Pit");
    harness.get_by_label("Copy as page").click();
    let mut copied = None;
    for _ in 0..5 {
        harness.step();
        let commands = &harness.output().platform_output.commands;
        copied = copied.or(commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        }));
    }
    let page = ElasticLayout::from_json(&copied.expect("copied")).expect("a layout file");
    assert_eq!(page.grid_size(), 64);
    let [tab] = &page.tabs[..] else {
        panic!("one tab")
    };
    assert_eq!((&*tab.name, &tab.grid_layout), ("Pit", &grid));
    assert_eq!(tab.scale(), TabScale::Fit);
    assert!(!tab.extra.contains_key("window"));
    let app = harness.state();
    assert_eq!(app.layout.tabs, before.tabs, "only copied");
    assert!(app.status.contains("Copied \"Pit\""), "{}", app.status);
}

#[test]
fn hints_say_what_the_robots_own_buttons_do() {
    let robot = Pages::start();
    let mut page: Json = serde_json::from_str(&arm(&[NUMBER])).unwrap();
    let hint = |title: &str, how: &str, controller: Json| json!({"title": title, "hint": true, "control": how, "controller": controller});
    page["controls"] = json!([
        hint(
            "Intake",
            "hold",
            json!({"name": "mechanisms", "button": "face_right", "label": "B"})
        ),
        hint(
            "Drive",
            "move",
            json!({"port": 0, "button": "left_stick_move", "label": "Left stick"})
        ),
        hint(
            "Shoot",
            "hold",
            json!({"port": 1, "button": "right_trigger", "label": "R2"})
        ),
        // One not on the picture still has its words.
        hint(
            "Lights",
            "press",
            json!({"port": 1, "button": "paddle", "label": "Paddle"})
        ),
    ]);
    robot.arm.set(page.to_string());
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    for says in [
        "Hold B on the mechanisms controller: Intake",
        "Move Left stick on controller 0: Drive",
        "Hold R2 on controller 1: Shoot",
        "Press Paddle on controller 1: Lights",
    ] {
        wait_until(&mut harness, |h| shows(h, says));
    }
    assert!(shows(&harness, "Left stick on controller 0"), "its picture");
    // Lit while the robot says it's used, and only for this page.
    let state = robot.robot._server.publish::<String>(CONTROLS_TOPIC);
    state.set(json!({"page": "arm", "pressed": [1, 2, 9]}).to_string());
    wait_until(&mut harness, |h| {
        shows(h, "Left stick on controller 0, lit") && shows(h, "R2 on controller 1, lit")
    });
    assert!(shows(&harness, "B on the mechanisms controller"));
    state.set(json!({"page": "leg", "pressed": [1]}).to_string());
    wait_until(&mut harness, |h| shows(h, "Left stick on controller 0"));
    assert!(!shows(&harness, "Paddle on controller 1"));
}

#[test]
fn a_page_and_a_checklist_take_turns() {
    let robot = Pages::start();
    let server = &robot.robot._server;
    let list = server.publish::<String>(&format!("{LISTS}pit"));
    list.set(
        json!({"id": "pit", "title": "Pit check", "text": "Robot on blocks.", "steps": [
            {"id": "look", "kind": "confirm", "title": "Look"}]})
        .to_string(),
    );
    let mut harness = page_harness(&robot);
    wait_until(&mut harness, |h| shows(h, "Checklists"));
    open_arm(&mut harness);
    click(&mut harness, "Checklists");
    click(&mut harness, "Pit check");
    wait_until(&mut harness, |h| shows(h, "Robot on blocks."));
    assert!(!harness.state().page_shown(), "one or the other");
    click(&mut harness, "Arm");
    assert!(harness.state().page_shown());
    assert!(!shows(&harness, "Robot on blocks."));
}

#[test]
fn a_plugin_on_a_page_keeps_running() {
    let plugin = super::plugins::load("topic-test");
    let robot = Pages::start();
    robot
        .arm
        .set(arm(&[("Angle", &plugin, "/Test/number", 0.0)]));
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    wait_until(&mut harness, |h| {
        super::checklists::painted(h, "0.25").is_some()
    });
    // It keeps running, rather than starting again each frame.
    for _ in 0..5 {
        settle(&mut harness);
        assert!(super::checklists::painted(&harness, "0.25").is_some());
    }
}

#[test]
fn robot_code_can_switch_from_a_page_to_a_tab() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    let asked = robot
        .robot
        ._server
        .publish::<String>(crate::robot_requests::SELECTED_TAB);
    // The tab under the page: it has to be shown, though it's the open one.
    asked.set("Teleop".into());
    wait_until(&mut harness, |h| !h.state().page_shown());
    assert_eq!(harness.state().current_tab, 0);
    assert!(shows(&harness, "Arm"), "still there to go back to");
}

#[test]
fn right_clicking_a_page_or_its_tab_offers_a_copy() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    click(&mut harness, "Robot pages");
    wait_until(&mut harness, |h| shows(h, "Arm"));
    let right_click = |harness: &mut Harness, at: egui::Pos2| {
        click_at(harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
        settle(harness);
    };
    // Locked, it's there and says why it can't be picked.
    harness.state_mut().locked = true;
    settle(&mut harness);
    let on_tab = harness.get_by_label("Arm").rect().center();
    right_click(&mut harness, on_tab);
    assert!(shows(&harness, "Unlock the layout first"));
    click(&mut harness, "Keep a copy");
    assert_eq!(titles(&harness), ["Teleop", "Pit"]);
    harness.key_press(egui::Key::Escape);
    harness.state_mut().locked = false;
    settle(&mut harness);
    // From the tab, without opening the page.
    let on_tab = harness.get_by_label("Arm").rect().center();
    right_click(&mut harness, on_tab);
    assert!(!shows(&harness, "Unlock the layout first"));
    click(&mut harness, "Keep a copy");
    assert_eq!(titles(&harness), ["Teleop", "Arm", "Pit"]);
    // From the page, on one of its widgets. The button in the tab bar has the
    // same name, so the menu's is the lower one.
    harness.state_mut().show_page_for_robot("arm");
    settle(&mut harness);
    let page = harness.state().grid.area;
    right_click(&mut harness, page.min + egui::vec2(60.0, 60.0));
    let all = harness.get_all_by_label("Keep a copy");
    let lowest = all.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    lowest.expect("the menu").click();
    settle(&mut harness);
    settle(&mut harness);
    assert_eq!(
        harness.state().layout.tabs.len(),
        4,
        "{:?}",
        titles(&harness)
    );
    assert!(!harness.state().page_shown());
}

#[test]
fn a_pages_tab_and_button_stay_on_one_row() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    let tabs = (1..=9).map(|n| Tab::new(format!("Subsystem {n}")));
    harness.state_mut().layout.tabs = tabs.collect();
    open_arm(&mut harness);
    let mut rows = std::collections::BTreeSet::new();
    for width in (500..1100).step_by(50) {
        harness.set_size(egui::vec2(width as f32, 600.0));
        for _ in 0..3 {
            settle(&mut harness);
        }
        let middle = |label: &str| harness.get_by_label(label).rect().center().y;
        let tab = middle("Arm");
        let button = middle("Keep a copy");
        assert!((button - tab).abs() < 5.0, "at {width}");
        rows.insert(tab as i32);
    }
    assert!(rows.len() > 1, "it was on different rows");
}

/// The page "Arm" with a key for the MK.2: a light on `/Test/enabled`, true
/// while the key at `column` is held.
fn arm_with_key(column: f64) -> String {
    let mut page: Json = serde_json::from_str(&arm(&[SWITCH, NUMBER])).unwrap();
    page["decks"] = json!([
        {"name": "Deck: Arm (mini)", "deck": {"model": "mini"},
            "grid_layout": {"layouts": [], "containers": []}},
        {"name": "Deck: Arm (mk2)", "deck": {"model": "mk2"},
            "grid_layout": {"layouts": [], "containers": [
                {"title": "Run", "type": "Boolean Box", "x": column * 128.0, "y": 0.0,
                    "width": 128.0, "height": 128.0,
                    "properties": {"topic": "/Test/enabled",
                        "deck_action": {"kind": "momentary"}}}]}},
    ]);
    page.to_string()
}

/// [`page_harness`] with an MK.2 plugged in and a Deck tab, "Driver keys",
/// whose light is on key 2, at `cell` pixels a grid cell.
fn deck_harness(robot: &Pages, cell: u32) -> (Harness, Shared) {
    let mut harness = page_harness(robot);
    let app = harness.state_mut();
    let size = f64::from(cell);
    let rect = LayoutRect {
        x: 2.0 * size,
        y: 0.0,
        width: size,
        height: size,
    };
    let mut keys = Tab::new_deck("Driver keys", "mk2");
    keys.grid_layout.containers = vec![widget("Boolean Box", "/Test/enabled", "boolean", rect)];
    app.layout.grid_size = Some(cell);
    app.layout.tabs.push(keys);
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.deck_out.splash_for = Duration::ZERO;
    let fake = Fake::shared(true);
    app.use_deck(Deck::start_with(FakeUsb::opener(&fake), FAST, || {}));
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
    (harness, fake)
}

/// The keys of the top row with a light showing `on`.
fn lit(fake: &Shared, on: bool) -> Vec<usize> {
    let color = rgb(if on {
        DEFAULT_TRUE_COLOR
    } else {
        DEFAULT_FALSE_COLOR
    });
    let fake = fake.lock().unwrap();
    let keys = fake.shown.iter().take(5).enumerate();
    // Near the bottom: a title is bigger beside a small cell.
    keys.filter(|(_, key)| key.as_ref().is_some_and(|k| k.get_pixel(36, 60).0 == color))
        .map(|(n, _)| n)
        .collect()
}

/// Picks `name` in the `Deck:` dropdown.
fn pick(harness: &mut Harness, name: &str) {
    // The tab bar has the name too: the dropdown's is the one that's new.
    let rects = |h: &Harness| -> Vec<egui::Rect> {
        let names = h.query_all_by_label_contains(name);
        names.map(|n| n.rect()).collect()
    };
    let before = rects(harness);
    harness.get_by_label("Deck:").click();
    settle(harness);
    {
        let mut names = harness.query_all_by_label_contains(name);
        let new = names.find(|n| !before.contains(&n.rect()));
        new.expect("in the dropdown").click();
    }
    settle(harness);
}

/// How many widgets the window's tab has, and whether they're deck keys.
fn view(harness: &mut Harness) -> (usize, bool) {
    harness.state_mut().with_page(|app| {
        let tab = &app.layout.tabs[app.current_tab];
        (tab.grid_layout.containers.len(), tab.deck_model().is_some())
    })
}

#[test]
fn a_pages_keys_go_on_the_deck_when_picked_and_work() {
    let robot = Pages::start();
    robot.arm.set(arm_with_key(0.0));
    let (mut harness, fake) = deck_harness(&robot, 128);
    let before = harness.state().layout.clone();
    open_arm(&mut harness);
    for _ in 0..10 {
        turn(&mut harness);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(lit(&fake, false), [2], "opening it leaves the deck alone");
    pick(&mut harness, "Arm");
    wait_until(&mut harness, |_| lit(&fake, false) == [0]);
    press(&fake, Press::Down(0));
    wait_until(&mut harness, |_| {
        robot.robot.seen_enabled.get() == Some(true) && lit(&fake, true) == [0]
    });
    // Changed by the robot with the key down: it still comes up.
    robot.arm.set(arm_with_key(1.0));
    wait_until(&mut harness, |_| lit(&fake, true) == [1]);
    press(&fake, Press::Up(0));
    wait_until(&mut harness, |_| {
        robot.robot.seen_enabled.get() == Some(false) && lit(&fake, false) == [1]
    });
    // Whatever tab is open, they stay.
    for tab in ["Pit", "Teleop"] {
        click(&mut harness, tab);
        for _ in 0..5 {
            turn(&mut harness);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(lit(&fake, false), [1], "{tab}");
    }
    let app = harness.state();
    assert_eq!(app.layout, before);
    assert!(!app.unsaved() && !app.history.can_undo());
    pick(&mut harness, "Driver keys");
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
    // As a key that switches the Deck tab does.
    pick(&mut harness, "Arm");
    wait_until(&mut harness, |_| lit(&fake, false) == [1]);
    harness.state_mut().select_deck_tab_named("Driver keys");
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
    // With the pages turned off, the deck isn't left on one.
    pick(&mut harness, "Arm");
    wait_until(&mut harness, |_| lit(&fake, false) == [1]);
    click(&mut harness, "Robot pages");
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
}

#[test]
fn a_page_and_its_keys_are_two_tabs() {
    let robot = Pages::start();
    robot.arm.set(arm_with_key(0.0));
    let (mut harness, fake) = deck_harness(&robot, 128);
    open_arm(&mut harness);
    assert_eq!(view(&mut harness), (2, false));
    let place = |h: &Harness| h.get_by_label("⊞ Arm").rect();
    let before = place(&harness);
    click(&mut harness, "⊞ Arm");
    assert_eq!(place(&harness), before, "no tab moves under the pointer");
    assert_eq!(view(&mut harness), (1, true));
    assert_eq!(harness.state().page_on_deck(), None, "only looked at");
    // Its keys work on the screen, as a Deck tab's do, on the deck or not.
    let spot = harness.state().grid.visible.min + egui::vec2(64.0, 80.0);
    let button = |pressed| Event::PointerButton {
        pos: spot,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for keys in [vec![2], vec![0]] {
        wait_until(&mut harness, |_| lit(&fake, false) == keys);
        harness.event(Event::PointerMoved(spot));
        harness.event(button(true));
        wait_until(&mut harness, |_| {
            robot.robot.seen_enabled.get() == Some(true) && lit(&fake, true) == keys
        });
        harness.event(button(false));
        wait_until(&mut harness, |_| {
            robot.robot.seen_enabled.get() == Some(false) && lit(&fake, false) == keys
        });
        pick(&mut harness, "Arm");
        assert_eq!(view(&mut harness), (1, true), "picking changes no tab");
    }
    // The page on the screen, its keys on the deck.
    click(&mut harness, "Arm");
    assert_eq!(view(&mut harness), (2, false));
    assert_eq!(harness.state().page_on_deck().as_deref(), Some("arm"));
    // Kept, the keys are an ordinary Deck tab.
    click(&mut harness, "⊞ Arm");
    click(&mut harness, "Keep a copy");
    let app = harness.state();
    assert!(app.layout.tabs[app.current_tab].deck_model().is_some());
}

#[test]
fn a_key_on_a_pages_tab_can_open_one_of_the_layouts() {
    let robot = Pages::start();
    let page = arm_with_key(0.0).replace(
        r#"{"kind":"momentary"}"#,
        r#"{"kind":"switch_tab","tab":"Driver keys"}"#,
    );
    robot.arm.set(page);
    let (mut harness, _fake) = deck_harness(&robot, 128);
    pick_after_opening(&mut harness);
    let spot = harness.state().grid.visible.min + egui::vec2(64.0, 80.0);
    click_at(
        &mut harness,
        spot,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    wait_until(&mut harness, |h| !h.state().page_shown());
    let app = harness.state();
    assert_eq!(app.layout.tabs[app.current_tab].name, "Driver keys");
    assert_eq!(app.page_on_deck(), None);
}

fn pick_after_opening(harness: &mut Harness) {
    open_arm(harness);
    click(harness, "⊞ Arm");
    pick(harness, "Arm");
}

#[test]
fn a_pages_keys_fit_a_layout_with_smaller_cells() {
    let robot = Pages::start();
    robot.arm.set(arm_with_key(4.0));
    let (mut harness, fake) = deck_harness(&robot, 64);
    pick_after_opening(&mut harness);
    wait_until(&mut harness, |_| lit(&fake, false) == [4]);
}

#[test]
fn a_page_with_no_keys_for_this_deck_leaves_it() {
    let robot = Pages::start();
    let (mut harness, fake) = deck_harness(&robot, 128);
    open_arm(&mut harness);
    for _ in 0..10 {
        turn(&mut harness);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(lit(&fake, false), [2]);
    assert_eq!(harness.state().page_on_deck(), None);
}

#[test]
fn a_page_the_robot_takes_back_goes_at_once() {
    let robot = Pages::start();
    robot.arm.set(arm_with_key(0.0));
    let (mut harness, fake) = deck_harness(&robot, 128);
    click(&mut harness, "Pit");
    pick_after_opening(&mut harness);
    wait_until(&mut harness, |_| lit(&fake, false) == [0]);
    // On the screen and the deck, and the robot's only one.
    let Pages { robot, arm, _kept } = robot;
    drop(arm);
    let taken = Instant::now();
    wait_until(&mut harness, |h| !shows(h, "Arm"));
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
    assert!(taken.elapsed() < Duration::from_secs(3));
    let app = harness.state();
    assert!(!app.page_shown());
    assert_eq!(app.current_tab, 1, "back to the tab before");
    assert!(!shows(&harness, "⊞ Arm") && !shows(&harness, "Robot pages"));
    drop(robot);
}

/// Opens the sample page of robot-2027's `examples/dashboard-test`, built by
/// the real Python library, and takes the book's pictures of it and its
/// Stream Deck keys, and one of a tab bar with more tabs than fit on a row.
#[test]
#[ignore = "makes the book's picture of a robot's page: needs a GPU and robot-2027's \
            examples/dashboard-test running on this computer (RAPTABOARD_SIM_PORT for its port); \
            run with --ignored"]
fn record_robot_page_pictures() {
    let size = egui::vec2(1240.0, 620.0);
    let mut app = DashboardApp::new(StartupOptions {
        mode: AddressMode::Localhost,
        port: super::clips::sim_port(),
        show_tree: false,
        locked: false,
        ..StartupOptions::default()
    })
    .expect("the app starts");
    app.sound = crate::sound::Sound::silent();
    let mut harness = super::clips::drawn_harness(app, size, 1.0);
    // The sim's robot code opens it when asked to.
    let ask = "/DashTest/ShowPage";
    wait_until(&mut harness, |h| {
        let topics = h.state().nt.topics();
        topics.iter().any(|t| *t.name == *ask)
    });
    let nt = &mut harness.state_mut().nt;
    nt.write(ask, nt4::Value::Boolean(true)).expect("sent");
    wait_until(&mut harness, |h| h.state().page_shown());
    click(&mut harness, "Robot pages");
    // Time for the graph to fill.
    let filled = Instant::now() + Duration::from_secs(6);
    while Instant::now() < filled {
        turn(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page.png");
    // Its keys, in the tab beside it.
    click(&mut harness, "⊞ Sample page");
    pick(&mut harness, "Sample page");
    let filled = Instant::now() + Duration::from_secs(2);
    while Instant::now() < filled {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page-keys.png");
    harness.state_mut().take_deck_from_page();
    click(&mut harness, "Sample page");
    let many = "Drive,Auto,Teleop,Field,Cameras,Elevator,Arm,Intake,Shooter,Climber,Swerve modules,\
                Power,CAN bus,Alerts,Commands,Pit";
    harness.state_mut().layout.tabs = many.split(',').map(Tab::new).collect();
    harness.set_size(egui::vec2(720.0, 560.0));
    for _ in 0..10 {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/tab-rows.png");
    // The same window with less in the bars.
    harness.state_mut().bar = crate::settings::BarParts {
        connection: false,
        deck: false,
        robot: true,
    };
    for _ in 0..4 {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/short-bars.png");
}

/// Opens the "Sample flywheel" page of robot-2027's `examples/dashboard-test`
/// and takes the book's picture of it while its button is held.
#[test]
#[ignore = "makes the book's picture of a page's controls: needs a GPU and robot-2027's sample \
            checklists running on this computer (RAPTABOARD_SIM_PORT for its port), enabled in \
            Utility mode with A held on controller 0 once the page is open; run with --ignored"]
fn record_page_controls_picture() {
    let mut app = DashboardApp::new(StartupOptions {
        mode: AddressMode::Localhost,
        port: super::clips::sim_port(),
        show_tree: false,
        systemcore_alerts: false,
        ..StartupOptions::default()
    })
    .expect("the app starts");
    app.sound = crate::sound::Sound::silent();
    let mut harness = super::clips::drawn_harness(app, egui::vec2(1240.0, 760.0), 1.0);
    click(&mut harness, "Robot pages");
    click(&mut harness, "Sample flywheel");
    wait_until(&mut harness, |h| {
        h.state().checklists.robot.controls.phase == Phase::Running
    });
    let settled = Instant::now() + Duration::from_secs(5);
    while Instant::now() < settled {
        turn(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page-controls.png");
    // Another tab gives the flywheel back.
    harness.state_mut().hide_page();
    wait_until(&mut harness, |h| {
        h.state().checklists.robot.controls.page.is_empty()
    });
}

/// Opens the "Sample hints" page of the same sample checklists and takes the
/// book's picture of it.
#[test]
#[ignore = "makes the book's picture of a page's hints: needs a GPU and robot-2027's sample \
            checklists running on this computer (RAPTABOARD_SIM_PORT for its port); run with \
            --ignored"]
fn record_page_hints_picture() {
    let mut app = DashboardApp::new(StartupOptions {
        mode: AddressMode::Localhost,
        port: super::clips::sim_port(),
        show_tree: false,
        systemcore_alerts: false,
        ..StartupOptions::default()
    })
    .expect("the app starts");
    app.sound = crate::sound::Sound::silent();
    let mut harness = super::clips::drawn_harness(app, egui::vec2(1240.0, 600.0), 1.0);
    click(&mut harness, "Robot pages");
    click(&mut harness, "Sample hints");
    let filled = Instant::now() + Duration::from_secs(8);
    while Instant::now() < filled {
        turn(&mut harness);
    }
    // With a button held, so its picture is lit.
    wait_until(&mut harness, |h| {
        !h.state().checklists.robot.controls.pressed.is_empty()
    });
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page-hints.png");
}

/// The page "Arm" with a mistake, a topic nobody sends in a Group, a good
/// widget, and a mistake on its keys.
fn arm_with_mistakes() -> String {
    let widget = |title: &str, ty: &str, x: f64, properties: Json| {
        json!({"title": title, "type": ty, "x": x, "y": 0.0, "width": 256.0, "height": 128.0,
            "properties": properties})
    };
    let gone = widget("Gone", "Text Display", 0.0, json!({"topic": "/Gone"}));
    json!({"id": "arm", "title": "Arm",
        "tab": {"name": "Arm", "grid_layout": {
            "containers": [
                widget("Speed", "Graph", 0.0, json!({"topic": "/Test/number", "colour": 1})),
                widget("Good", "Text Display", 256.0, json!({"topic": "/Test/number"}))],
            "layouts": [{"title": "Side", "type": "Group", "x": 512.0, "y": 0.0,
                "width": 256.0, "height": 256.0, "properties": {}, "children": [gone]}]}},
        "decks": [{"name": "Arm", "deck": {"model": "mk2"}, "grid_layout": {"layouts": [],
            "containers": [widget("Key", "Label", 0.0, json!({"size": 1}))]}}]})
    .to_string()
}

#[test]
fn the_check_window_lists_mistakes_and_tints_them_until_it_is_closed() {
    let robot = Pages::start();
    robot.arm.set(arm_with_mistakes());
    let mut harness = page_harness(&robot);
    const MISTAKE: &str = r#"Graph "Speed": a Graph has no setting "colour""#;
    const GONE: &str = r#"nothing publishes "/Gone", for Group "Side", Text Display "Gone""#;
    const KEY: &str = r#"deck "mk2": Label "Key": a Label has no setting "size""#;
    let count = |h: &Harness, label: &str| h.query_all_by_label(label).count();
    open_arm(&mut harness);
    assert_eq!(count(&harness, MISTAKE), 0, "only when asked");
    click(&mut harness, crate::ui::panels::APP_MENU);
    click(&mut harness, "Check layout and robot pages…");
    // Once in the window, and once over the widget.
    wait_until(&mut harness, |h| count(h, MISTAKE) == 2);
    assert_eq!((count(&harness, GONE), count(&harness, KEY)), (2, 1));
    // One that can't be read is listed too.
    assert!(shows(&harness, "/raptaboard/Pages/bad"));
    let app = harness.state();
    let said = |keys| app.check.of_tab("arm", keys);
    assert_eq!(said(false), Some((true, format!("{MISTAKE}\n{GONE}"))));
    assert_eq!(said(true), Some((true, KEY.into())));

    // The page's keys have their own.
    app.check
        .findings
        .iter()
        .for_each(|f| assert!(f.widgets.len() <= 1));
    harness.query_all_by_label("⊞ Arm").last().unwrap().click();
    settle(&mut harness);
    settle(&mut harness);
    assert_eq!((count(&harness, MISTAKE), count(&harness, KEY)), (1, 2));

    // Without the tint only the list is left.
    click(&mut harness, "Tint the widgets");
    assert_eq!(count(&harness, KEY), 1);
    click(&mut harness, "Tint the widgets");
    // Robot code is fixed: it clears by itself.
    robot.arm.set(arm(&[SWITCH, NUMBER]));
    wait_until(&mut harness, |h| {
        count(h, MISTAKE) == 0 && count(h, KEY) == 0
    });
    robot.arm.set(arm_with_mistakes());
    wait_until(&mut harness, |h| count(h, MISTAKE) == 1);
    // The window has just grown to fit the list, so its buttons moved.
    settle(&mut harness);
    click(&mut harness, "Show");
    wait_until(&mut harness, |h| count(h, MISTAKE) == 2);
    // Closed, nothing is left of it.
    harness.state_mut().check.open = false;
    settle(&mut harness);
    assert_eq!(count(&harness, MISTAKE), 0);
    assert_eq!(harness.state().check.of_tab("arm", false), None);
}

#[test]
fn the_check_window_checks_the_layout_too_with_no_robot_as_well() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    let app = harness.state_mut();
    let pit: Tab = serde_json::from_value(json!({"name": "Pit", "grid_layout": {"layouts": [],
        "containers": [
            {"title": "Slow", "type": "Graph", "x": 0, "y": 0, "width": 256, "height": 256,
             "properties": {"topic": "/Old", "period": "fast"}},
            {"title": "Fine", "type": "Label", "x": 256, "y": 0, "width": 128, "height": 128,
             "properties": {}}]}}))
    .unwrap();
    app.layout.tabs[1] = pit;
    app.file.saved = app.layout.clone();
    app.file.fixes = vec!["tab \"Pit\" was fixed".into()];
    const MISTAKE: &str = r#"tab "Pit": Graph "Slow": "period" has to be a number, and is "fast""#;
    const GONE: &str = r#"nothing publishes "/Old", for tab "Pit", Graph "Slow""#;
    const FIXED: &str = r#"tab "Pit" was fixed. Save the layout to keep this fix"#;
    let count = |h: &Harness, label: &str| h.query_all_by_label(label).count();
    click(&mut harness, crate::ui::panels::APP_MENU);
    click(&mut harness, "Check layout and robot pages…");
    wait_until(&mut harness, |h| shows(h, GONE));
    assert_eq!(harness.state().current_tab, 0);
    assert_eq!((count(&harness, MISTAKE), count(&harness, FIXED)), (1, 1));
    let said = harness.state().check.of_layout_tab(1);
    assert_eq!(said, Some((true, format!("{MISTAKE}\n{GONE}"))));
    assert_eq!(harness.state().check.of_layout_tab(0), None);

    // Shown, the widget says both.
    let show = harness.query_all_by_label("Show tab").next().unwrap();
    show.click();
    settle(&mut harness);
    settle(&mut harness);
    assert_eq!(harness.state().current_tab, 1);
    let both = format!("{MISTAKE}\n{GONE}");
    assert_eq!(count(&harness, &both), 1);
    // A page of the robot's in its place isn't tinted for it.
    open_arm(&mut harness);
    assert_eq!(count(&harness, &both), 0);

    // Only the robot's.
    click(&mut harness, "This layout");
    settle(&mut harness);
    assert_eq!(count(&harness, MISTAKE), 0);
    click(&mut harness, "This layout");
    settle(&mut harness);
    // With the server gone, it's checked against the topics it had.
    drop(robot);
    wait_until(&mut harness, |h| !h.state().nt_connected());
    settle(&mut harness);
    assert_eq!((count(&harness, MISTAKE), count(&harness, GONE)), (1, 1));
    // An edit counts at once.
    let slow = &mut harness.state_mut().layout.tabs[1].grid_layout.containers[0];
    slow.properties.remove("period");
    settle(&mut harness);
    assert_eq!((count(&harness, MISTAKE), count(&harness, GONE)), (0, 1));

    // Opened with no server there yet, topics aren't checked.
    click(&mut harness, crate::ui::panels::APP_MENU);
    click(&mut harness, "Check layout and robot pages…");
    wait_until(&mut harness, |h| {
        shows(h, "Not connected, so topics aren't checked.")
    });
    assert_eq!((count(&harness, GONE), count(&harness, FIXED)), (0, 1));
}

#[test]
fn checking_a_big_layout_is_quick() {
    let layout = include_str!("../../../../../layouts/robot2027_sim.json");
    let layout = ElasticLayout::from_json(layout).unwrap();
    let begun = Instant::now();
    for _ in 0..5 {
        let item = crate::robot_check::from_layout("sim".into(), &layout);
        assert!(
            !crate::robot_check::check(&[item], None)
                .iter()
                .any(|f| f.mistake)
        );
    }
    eprintln!("{:?} each", begun.elapsed() / 5);
    // Once a second, on the window's own thread.
    assert!(begun.elapsed() < Duration::from_secs(2));
}

/// The book's picture of the check: `book/src/images/window/robot-check.png`.
#[test]
#[ignore = "saves a picture; needs a GPU"]
fn record_robot_check_picture() {
    let mut robot = Pages::start();
    robot._kept.1.clear();
    let server = &robot.robot._server;
    let angle = server.publish::<f64>("/Telemetry/Arm/angle");
    let arm_state = server.publish::<String>("/Telemetry/Arm/state");
    arm_state.set("holding".into());
    let widget = |title: &str, ty: &str, at: (f64, f64), size: (f64, f64), properties: Json| {
        json!({"title": title, "type": ty, "x": at.0 * 128.0, "y": at.1 * 128.0,
            "width": size.0 * 128.0, "height": size.1 * 128.0, "properties": properties})
    };
    let number = json!({"topic": "/Telemetry/Arm/angle"});
    robot.arm.set(
        json!({"id": "arm", "title": "Arm", "tab": {"name": "Arm", "grid_layout": {"layouts": [],
            "containers": [
                widget("Angle", "Graph", (0.0, 0.0), (4.0, 2.0), number.clone()),
                widget("Now", "Radial Gauge", (4.0, 0.0), (2.0, 2.0), json!({"topic": "/Telemetry/Arm/state"})),
                widget("Wanted", "Text Display", (6.0, 0.0), (2.0, 1.0), json!({"topic": "/Tunables/Arm/setpiont"})),
                widget("Encoder", "Text Display", (6.0, 1.0), (2.0, 1.0), number)]}}})
        .to_string(),
    );
    let mut app = app_for(&robot.robot);
    app.tree.shown = false;
    let mut harness = super::clips::drawn_harness(app, egui::vec2(1100.0, 640.0), 1.0);
    open_arm(&mut harness);
    click(&mut harness, crate::ui::panels::APP_MENU);
    click(&mut harness, "Check layout and robot pages…");
    let begun = Instant::now();
    wait_until(&mut harness, |_| {
        let t = begun.elapsed().as_secs_f64();
        angle.set(45.0 + 30.0 * (t * 1.5).sin());
        t > 6.0
    });
    let gauge = harness.state().grid.visible.min + egui::vec2(5.2 * 128.0, 100.0);
    harness.hover_at(gauge);
    settle(&mut harness);
    settle(&mut harness);
    let image = harness.render().unwrap();
    super::clips::save_png(&image, "book/src/images/window/robot-check.png");
}
