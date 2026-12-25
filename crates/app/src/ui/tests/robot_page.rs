//! Pages from the robot: the "Robot pages" checkbox, a page's tab, and that it never
//! gets into the layout.

// Tests written by Claude.

use super::*;
use crate::types::checkout::{FORMAT_TOPIC, LISTS, PAGES, STATE_TOPIC};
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
        format.set(1);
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

fn shows(harness: &Harness, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

fn wait_until(harness: &mut Harness, done: impl Fn(&Harness) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(harness) {
        assert!(Instant::now() < deadline, "it never happened");
        settle(harness);
    }
}

fn click(harness: &mut Harness, label: &str) {
    wait_until(harness, |h| shows(h, label));
    harness.query_all_by_label(label).next().unwrap().click();
    settle(harness);
    settle(harness);
}

fn open_arm(harness: &mut Harness) {
    if !harness.state().pages.on {
        click(harness, "Robot pages");
    }
    click(harness, "Arm (robot)");
}

fn titles(harness: &Harness) -> Vec<String> {
    let tabs = &harness.state().layout.tabs;
    tabs.iter().map(|t| t.name.clone()).collect()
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
    click(&mut harness, "Arm (robot)");
    assert!(harness.state().page_shown());
    let app = harness.state();
    assert_eq!(app.layout, before);
    assert!(!app.unsaved() && !app.history.can_undo());
    assert_eq!(app.current_settings(None).tab.as_deref(), Some("Pit"));
    assert_eq!(app.current_settings(None).robot_pages, Some(true));
    // Turned off from the page itself: back to the layout's tab.
    click(&mut harness, "Arm (robot)");
    click(&mut harness, "Robot pages");
    assert!(!shows(&harness, "Arm (robot)"));
    assert!(!harness.state().page_shown());
    assert_eq!(harness.state().current_tab, 1);
    assert_eq!(harness.state().layout, before);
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
    assert!(!shows(&harness, "Arm (robot)"), "off until it's ticked");
    click(&mut harness, "Robot pages");
    wait_until(&mut harness, |h| {
        shows(h, "Arm (robot)") && shows(h, "A zero (robot)")
    });
    assert!(!harness.state().page_shown());
    let left = |h: &Harness, name: &str| h.get_by_label(name).rect().left();
    assert!(left(&harness, "A zero (robot)") < left(&harness, "Arm (robot)"));
    // From one to the other, each with its own widgets.
    let count = |h: &mut Harness| {
        h.state_mut()
            .with_page(|app| app.layout.tabs[2].grid_layout.containers.len())
    };
    click(&mut harness, "Arm (robot)");
    assert_eq!(count(&mut harness), 2);
    click(&mut harness, "A zero (robot)");
    assert_eq!(count(&mut harness), 1);
    // One the robot takes back stays while it's shown, then goes.
    drop(zero);
    wait_until(&mut harness, |h| {
        !h.state().checklists.robot.pages.contains_key("zero")
    });
    settle(&mut harness);
    assert!(harness.state().page_shown());
    click(&mut harness, "Arm (robot)");
    wait_until(&mut harness, |h| !shows(h, "A zero (robot)"));
    assert!(shows(&harness, "Arm (robot)"));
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
    assert!(!app.page_shown() && shows(&harness, "Arm (robot)"));
    // Again: a name of its own.
    open_arm(&mut harness);
    click(&mut harness, "Keep a copy");
    assert_eq!(titles(&harness).len(), 4);
    assert_ne!(titles(&harness)[1], titles(&harness)[2]);
}

#[test]
fn a_page_that_runs_motors_says_it_cant_yet() {
    let robot = Pages::start();
    let mut page: Json = serde_json::from_str(&arm(&[NUMBER])).unwrap();
    page["control"] = json!("hold");
    page["limit_s"] = json!(10);
    robot.arm.set(page.to_string());
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    let says = "This raptaboard can't run this page's motors yet. It only shows the page.";
    wait_until(&mut harness, |h| shows(h, says));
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
    let state = server.publish::<String>(STATE_TOPIC);
    state.set(json!({"next_run": 1}).to_string());
    let mut harness = page_harness(&robot);
    wait_until(&mut harness, |h| shows(h, "Checklists"));
    open_arm(&mut harness);
    click(&mut harness, "Checklists");
    click(&mut harness, "Pit check");
    wait_until(&mut harness, |h| shows(h, "Robot on blocks."));
    assert!(!harness.state().page_shown(), "one or the other");
    click(&mut harness, "Arm (robot)");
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
        super::checkout::painted(h, "0.25").is_some()
    });
    // It keeps running, rather than starting again each frame.
    for _ in 0..5 {
        settle(&mut harness);
        assert!(super::checkout::painted(&harness, "0.25").is_some());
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
    assert!(shows(&harness, "Arm (robot)"), "still there to go back to");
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
        let tab = middle("Arm (robot)");
        let button = middle("Keep a copy");
        assert!((button - tab).abs() < 5.0, "at {width}");
        rows.insert(tab as i32);
    }
    assert!(rows.len() > 1, "it was on different rows");
}

/// Opens the sample page of robot-2027's `examples/dashboard-test`, built by
/// the real Python library, and takes the book's picture of it, and one of a
/// tab bar with more tabs than fit on a row.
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
    click(&mut harness, "Robot pages");
    click(&mut harness, "Sample page (robot)");
    // Time for the graph to fill.
    let filled = Instant::now() + Duration::from_secs(6);
    while Instant::now() < filled {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page.png");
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
        file_name: false,
    };
    for _ in 0..4 {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/short-bars.png");
}
