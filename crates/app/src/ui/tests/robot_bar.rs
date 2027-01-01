//! What robot code puts in the bars: a menu, a checkbox and a label, which row
//! they're in, and that the tabs stay put as they come and go.

// Tests written by Claude.

use super::robot_page::{click, shows, turn, wait_until};
use super::*;
use crate::types::from_robot::BAR;
use egui_kittest::kittest::NodeT;

/// A robot with a chooser as WPILib 2027 publishes one, a setting and a text.
struct Bars {
    robot: Robot,
    using: Publisher<String>,
    picked: nt4::Subscriber<String>,
    extra: Publisher<bool>,
    seen_extra: nt4::Subscriber<bool>,
    _kept: (Publisher<Vec<String>>, Publisher<String>),
}

impl Bars {
    fn start() -> Bars {
        let robot = Robot::start();
        let server = &robot._server;
        let options = server.publish::<Vec<String>>("/Tunables/Auto/options");
        options.set(vec!["Leave".into(), "Two piece".into()]);
        let using = server.publish::<String>("/Tunables/Auto/selected/value");
        using.set("Leave".into());
        let extra = server.publish::<bool>("/Tunables/Log extra");
        extra.set(false);
        let code = server.publish::<String>("/Telemetry/Code/version");
        code.set("main @ 4a40603 (uncommitted code)".into());
        Bars {
            picked: server.subscribe("/Tunables/Auto/selected/tune", Default::default()),
            seen_extra: server.subscribe("/Tunables/Log extra", Default::default()),
            using,
            extra,
            _kept: (options, code),
            robot,
        }
    }

    /// Puts an item in the bars, for as long as what's returned is kept.
    fn add(&self, id: &str, item: serde_json::Value) -> Publisher<String> {
        let p = self.robot._server.publish::<String>(&format!("{BAR}{id}"));
        p.set(item.to_string());
        p
    }

    fn auto(&self) -> Publisher<String> {
        let item = json!({"title": "Auto", "kind": "choices", "topic": "/Tunables/Auto"});
        self.add("auto", item)
    }

    fn log_extra(&self) -> Publisher<String> {
        let topic = "/Tunables/Log extra";
        let item = json!({"title": "Log extra", "kind": "checkbox", "topic": topic, "order": 1});
        self.add("log-extra", item)
    }

    fn code(&self, row: usize) -> Publisher<String> {
        let topic = "/Telemetry/Code/version";
        let item =
            json!({"title": "Code", "kind": "info", "topic": topic, "row": row, "warn": true});
        self.add("code", item)
    }
}

/// How far down the window what's called `label` is.
fn height(harness: &Harness, label: &str) -> f32 {
    let found = harness.query_all_by_label_contains(label).next();
    found.expect(label).rect().center().y
}

const CODE: &str = "Code: main @ 4a40603 (uncommitted code)";

#[test]
fn a_menu_sends_its_pick_and_shows_what_the_robot_took() {
    let robot = Bars::start();
    let _auto = robot.auto();
    let mut harness = harness_for(&robot.robot);
    wait_until(&mut harness, |h| shows(h, "Auto:"));
    let menu = |h: &Harness| {
        let menu = h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Auto:");
        menu.accesskit_node().value().unwrap_or_default()
    };
    wait_until(&mut harness, |h| menu(h) == "Leave");
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Auto:")
        .click();
    settle(&mut harness);
    click(&mut harness, "Two piece");
    wait_until(&mut harness, |_| {
        robot.picked.get().as_deref() == Some("Two piece")
    });
    wait_until(&mut harness, |h| menu(h) == "Two piece");
    robot.using.set("Two piece".into());
    turn(&mut harness);
    assert_eq!(menu(&harness), "Two piece");
    assert!(!harness.state().unsaved(), "it isn't part of the layout");
}

#[test]
fn a_checkbox_changes_its_value_and_the_robot_can_put_it_back() {
    let robot = Bars::start();
    let _box = robot.log_extra();
    let mut harness = harness_for(&robot.robot);
    let on = |h: &Harness| {
        let state = h.get_by_label("Log extra").accesskit_node().toggled();
        state == Some(egui::accesskit::Toggled::True)
    };
    // Usable once its value is here.
    wait_until(&mut harness, |h| {
        shows(h, "Log extra") && !h.get_by_label("Log extra").accesskit_node().is_disabled()
    });
    assert!(!on(&harness));
    click(&mut harness, "Log extra");
    wait_until(&mut harness, |_| robot.seen_extra.get() == Some(true));
    wait_until(&mut harness, on);
    robot.extra.set(false);
    wait_until(&mut harness, |h| !on(h));
}

#[test]
fn each_item_is_in_the_row_it_asks_for() {
    let robot = Bars::start();
    let items = (robot.auto(), robot.log_extra(), robot.code(2));
    let mut harness = harness_for(&robot.robot);
    wait_until(&mut harness, |h| {
        shows(h, "Auto:") && shows(h, "Log extra") && shows(h, CODE)
    });
    turn(&mut harness);
    let near = |a: f32, b: f32| (a - b).abs() < 6.0;
    let h = &harness;
    assert!(near(height(h, CODE), height(h, "Unlocked")), "row 2");
    assert!(near(height(h, "Auto:"), height(h, "Log extra")), "its own");
    assert!(height(h, "Auto:") > height(h, "Unlocked") + 10.0);
    // Moved to the first row, by publishing it again.
    let item = json!({"title": "Auto", "kind": "choices", "topic": "/Tunables/Auto", "row": 1});
    items.0.set(item.to_string());
    wait_until(&mut harness, |h| {
        near(height(h, "Auto:"), height(h, "Undo"))
    });
}

#[test]
fn the_tabs_stay_put_until_the_robot_is_gone() {
    let robot = Bars::start();
    let mut harness = harness_for(&robot.robot);
    let top = |h: &Harness| h.state().grid.visible.top();
    turn(&mut harness);
    let without = top(&harness);
    assert!(!shows(&harness, "Robot"), "no row for nothing");
    let auto = robot.auto();
    wait_until(&mut harness, |h| shows(h, "Auto:"));
    turn(&mut harness);
    let with = top(&harness);
    assert!(with > without + 10.0);
    // Taken back, as when the robot is enabled: nothing moves.
    drop(auto);
    wait_until(&mut harness, |h| !shows(h, "Auto:"));
    turn(&mut harness);
    assert_eq!(top(&harness), with);
    // Hidden in Settings.
    harness.state_mut().bar.robot = false;
    turn(&mut harness);
    assert_eq!(top(&harness), without);
    assert_eq!(
        harness.state().current_settings(None).bar_robot,
        Some(false)
    );
    harness.state_mut().bar.robot = true;
    let _auto = robot.auto();
    wait_until(&mut harness, |h| shows(h, "Auto:"));
    // Another robot, or none.
    harness.state_mut().address.mode = AddressMode::TeamNumber;
    harness.state_mut().address.team = 0;
    wait_until(&mut harness, |h| !shows(h, "Auto:") && !shows(h, "Robot"));
}

#[test]
fn too_many_are_counted_not_drawn() {
    let robot = Bars::start();
    let _items: Vec<Publisher<String>> = (0..8)
        .map(|i| {
            let title = format!("Item {i}");
            let topic = "/Telemetry/Code/version";
            let item = json!({"title": title, "kind": "info", "topic": topic, "order": i});
            robot.add(&format!("item-{i}"), item)
        })
        .collect();
    let mut harness = harness_for(&robot.robot);
    wait_until(&mut harness, |h| shows(h, "+2"));
    let there = |h: &Harness, i: usize| {
        let name = format!("Item {i}: ");
        h.query_all_by_label_contains(&name).next().is_some()
    };
    assert!(there(&harness, 5) && !there(&harness, 6));
}

#[test]
#[ignore = "makes the book's picture of the robot's menus: needs a GPU; run with --ignored"]
fn record_robot_menus_picture() {
    let robot = Bars::start();
    let _items = (robot.auto(), robot.log_extra(), robot.code(1));
    let battery = json!({"title": "Battery", "kind": "info", "topic": "/Test/number", "order": 2});
    let _battery = robot.add("battery", battery);
    robot.robot.number.set(12.6);
    let mut app = DashboardApp::new(StartupOptions {
        mode: AddressMode::Localhost,
        port: robot.robot.port,
        show_tree: false,
        ..StartupOptions::default()
    })
    .expect("the app starts");
    app.sound = crate::sound::Sound::silent();
    app.layout.tabs = ["Drive", "Auto", "Pit"].map(Tab::new).into();
    app.file.path = Some("match.json".into());
    let mut harness = super::clips::drawn_harness(app, egui::vec2(1240.0, 200.0), 1.0);
    wait_until(&mut harness, |h| {
        shows(h, "Auto:") && shows(h, "Log extra") && shows(h, CODE)
    });
    for _ in 0..10 {
        turn(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/robot-menus.png");
    // The same in the light theme, only to look at.
    if let Some(folder) = std::env::var_os("RAPTABOARD_LOOK") {
        harness.ctx.set_theme(egui::Theme::Light);
        turn(&mut harness);
        let image = harness.render().expect("render");
        let file = std::path::Path::new(&folder).join("robot-menus-light.png");
        super::clips::save_png(&image, file.to_str().expect("a path"));
    }
}
