//! Pages from the robot: the "Robot pages" checkbox, a page's tab, and that it never
//! gets into the layout.

// Tests written by Claude.

use super::deck_keys::{FAST, press, rgb};
use super::*;
use crate::types::checkout::{FORMAT_TOPIC, LISTS, PAGES, STATE_TOPIC};
use crate::widgets::builtin::boolean_box::{DEFAULT_FALSE_COLOR, DEFAULT_TRUE_COLOR};
use raptaboard_deck::fake::{Fake, FakeUsb, Shared};
use raptaboard_deck::{Deck, Press};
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
        turn(harness);
    }
}

/// A few frames, with the deck's work, which the app does before each.
fn turn(harness: &mut Harness) {
    let ctx = harness.ctx.clone();
    harness.state_mut().deck_tick(&ctx);
    settle(harness);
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
    harness.get_by_label("Deck:").click();
    settle(harness);
    // The tab bar has the name too, well to the left.
    let left = |n: &egui_kittest::Node<'_>| n.rect().left() as i32;
    let names = harness.get_all_by_label_contains(name);
    names.max_by_key(left).unwrap().click();
    settle(harness);
}

/// Right-clicks the page's tab and picks `item`.
fn tab_menu(harness: &mut Harness, item: &str) {
    let tab = harness.get_all_by_label_contains("Arm (robot)");
    let left = |n: &egui_kittest::Node<'_>| n.rect().left() as i32;
    tab.min_by_key(left).unwrap().click_secondary();
    settle(harness);
    click(harness, item);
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
    pick(&mut harness, "Arm (robot)");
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
    pick(&mut harness, "Arm (robot)");
    wait_until(&mut harness, |_| lit(&fake, false) == [1]);
    harness.state_mut().select_deck_tab_named("Driver keys");
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
    // With the pages turned off, the deck isn't left on one.
    pick(&mut harness, "Arm (robot)");
    wait_until(&mut harness, |_| lit(&fake, false) == [1]);
    click(&mut harness, "Robot pages");
    wait_until(&mut harness, |_| lit(&fake, false) == [2]);
}

#[test]
fn a_pages_tab_shows_the_page_or_its_keys() {
    let robot = Pages::start();
    robot.arm.set(arm_with_key(0.0));
    let (mut harness, fake) = deck_harness(&robot, 128);
    open_arm(&mut harness);
    assert_eq!(view(&mut harness), (2, false));
    // From its right-click menu, which leaves the deck alone.
    tab_menu(&mut harness, "Show as Stream Deck");
    assert_eq!(view(&mut harness), (1, true));
    assert_eq!(harness.state().page_on_deck(), None);
    // Its keys work on the screen, as a Deck tab's do.
    let spot = harness.state().grid.visible.min + egui::vec2(64.0, 80.0);
    harness.event(Event::PointerMoved(spot));
    let button = |pressed| Event::PointerButton {
        pos: spot,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(button(true));
    wait_until(&mut harness, |_| {
        robot.robot.seen_enabled.get() == Some(true)
    });
    harness.event(button(false));
    wait_until(&mut harness, |_| {
        robot.robot.seen_enabled.get() == Some(false)
    });
    tab_menu(&mut harness, "Show as page");
    assert_eq!(view(&mut harness), (2, false));
    // Picked for the deck, it shows the keys; changed back, the deck has them
    // still; picked again, it shows them again.
    for _ in 0..2 {
        pick(&mut harness, "Arm (robot)");
        assert_eq!(view(&mut harness), (1, true));
        wait_until(&mut harness, |_| lit(&fake, false) == [0]);
        press(&fake, Press::Down(0));
        wait_until(&mut harness, |_| lit(&fake, true) == [0]);
        press(&fake, Press::Up(0));
        wait_until(&mut harness, |_| lit(&fake, false) == [0]);
        tab_menu(&mut harness, "Show as page");
        assert_eq!(view(&mut harness), (2, false));
        assert_eq!(harness.state().page_on_deck().as_deref(), Some("arm"));
    }
    // Kept while the keys show, the copy is a Deck tab.
    tab_menu(&mut harness, "Show as Stream Deck");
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
    pick(harness, "Arm (robot)");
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
fn a_page_the_robot_takes_back_goes_though_its_the_only_one() {
    let robot = Pages::start();
    let mut harness = page_harness(&robot);
    open_arm(&mut harness);
    let Pages { robot, arm, _kept } = robot;
    drop(arm);
    wait_until(&mut harness, |h| {
        !h.state().checklists.robot.pages.contains_key("arm")
    });
    settle(&mut harness);
    assert!(harness.state().page_shown(), "not from under the user");
    click(&mut harness, "Pit");
    wait_until(&mut harness, |h| !shows(h, "Arm (robot)"));
    assert!(!shows(&harness, "Robot pages"), "it has none now");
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
    click(&mut harness, "Robot pages");
    click(&mut harness, "Sample page (robot)");
    // Time for the graph to fill.
    let filled = Instant::now() + Duration::from_secs(6);
    while Instant::now() < filled {
        turn(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page.png");
    // The same tab showing its keys.
    harness
        .get_by_label("Sample page (robot)")
        .click_secondary();
    settle(&mut harness);
    click(&mut harness, "Show as Stream Deck");
    pick(&mut harness, "Sample page (robot)");
    let filled = Instant::now() + Duration::from_secs(2);
    while Instant::now() < filled {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-page-keys.png");
    harness.state_mut().take_deck_from_page();
    harness
        .get_by_label("⊞ Sample page (robot)")
        .click_secondary();
    settle(&mut harness);
    click(&mut harness, "Show as page");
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
