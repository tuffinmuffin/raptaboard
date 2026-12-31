//! What robot code asks for through Elastic's topics: tabs and
//! notifications.

// Tests written by Claude.

use super::*;
use crate::robot_requests::{Allowed, NOTIFICATIONS, SELECTED_TAB};

/// Three empty tabs, with the first open.
fn three_tabs(robot: &Robot) -> Harness {
    let mut harness = harness_for(robot);
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: ["Auto", "Teleop", "Pit"].map(Tab::new).to_vec(),
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    harness
}

fn until(harness: &mut Harness, what: &str, done: impl Fn(&DashboardApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(harness.state()) {
        assert!(Instant::now() < deadline, "{what}");
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn note(level: &str, title: &str, ms: i64) -> String {
    serde_json::json!({"level": level, "title": title, "description": "From the robot",
        "displayTime": ms, "width": 350.0, "height": -1.0})
    .to_string()
}

#[test]
fn robot_code_switches_tabs() {
    let robot = Robot::start();
    let mut harness = three_tabs(&robot);
    let asked = robot._server.publish::<String>(SELECTED_TAB);
    asked.set("Teleop".into());
    until(&mut harness, "by name", |app| app.current_tab == 1);
    asked.set("2".into());
    until(&mut harness, "by number", |app| app.current_tab == 2);
    assert!(!harness.state().unsaved(), "not a change to the layout");
    // The driver picks another: it stays until the robot asks again.
    harness.get_by_label("Auto").click();
    settle(&mut harness);
    assert_eq!(harness.state().current_tab, 0);
    asked.set("Climb".into());
    until(&mut harness, "says so", |app| {
        app.status.contains("asked for tab \"Climb\"")
    });
    assert_eq!(harness.state().current_tab, 0);
    // In the middle of naming a tab, it waits.
    harness.state_mut().tab_edit.renaming = Some((0, "Autonomous".into(), false));
    asked.set("Pit".into());
    let until_now = Instant::now() + Duration::from_millis(400);
    while Instant::now() < until_now {
        settle(&mut harness);
    }
    assert_eq!(harness.state().current_tab, 0);
    harness.state_mut().tab_edit.renaming = None;
    until(&mut harness, "afterwards", |app| app.current_tab == 2);
}

#[test]
fn robot_codes_notifications_show_and_close() {
    let robot = Robot::start();
    let mut harness = three_tabs(&robot);
    let send = robot._server.publish::<String>(NOTIFICATIONS);
    // Two at once: both show.
    send.set(note("ERROR", "Arm jammed", 0));
    send.set(note("INFO", "Auto done", 1500));
    let titles = |app: &DashboardApp| -> Vec<String> {
        let shown = &app.robot_requests.shown;
        shown.iter().map(|s| s.note.title.clone()).collect()
    };
    until(&mut harness, "both", |app| {
        titles(app) == ["Arm jammed", "Auto done"]
    });
    settle(&mut harness);
    let (first, second) = (
        harness.get_by_label("Arm jammed").rect(),
        harness.get_by_label("Auto done").rect(),
    );
    assert!(first.max.y < second.min.y, "the newest at the bottom");
    assert!(second.min.x > 1300.0 && second.max.y > 1150.0, "{second:?}");
    // One goes by itself, the other stays until it's clicked.
    until(&mut harness, "time's up", |app| {
        titles(app) == ["Arm jammed"]
    });
    settle(&mut harness);
    let at = harness.get_by_label("Arm jammed").rect().center();
    click_at(
        &mut harness,
        at,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    settle(&mut harness);
    assert!(harness.query_by_label("Arm jammed").is_none());
    // The × does too, and the same one again counts instead of piling up.
    // Sent as Elastic's library does, asking to keep repeats.
    let _guard = robot._rt.enter();
    let code = nt4::Client::start(nt4::ClientConfig::server("code", "127.0.0.1", robot.port));
    let repeat = code.publish_generic(
        NOTIFICATIONS,
        nt4::NtType::String,
        nt4::Properties::new(),
        nt4::PublishOptions {
            send_all: true,
            keep_duplicates: true,
            ..Default::default()
        },
    );
    until(&mut harness, "connects", |_| code.is_connected());
    for _ in 0..3 {
        repeat
            .set(nt4::Value::String(note("WARNING", "Low battery", 0)))
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    until(&mut harness, "counted", |app| {
        app.robot_requests.shown.iter().map(|s| s.times).eq([3])
    });
    labelled_soon(&mut harness, "3 times");
    harness.get_by_label("×").click();
    settle(&mut harness);
    assert!(harness.state().robot_requests.shown.is_empty());
    // Many at once: the newest few.
    for i in 0..9 {
        send.set(note("INFO", &format!("Note {i}"), 0));
    }
    until(&mut harness, "the newest", |app| {
        titles(app) == ["Note 4", "Note 5", "Note 6", "Note 7", "Note 8"]
    });
    send.set("oops".into());
    until(&mut harness, "says so", |app| {
        app.status.contains("can't be read")
    });
}

#[test]
fn a_long_notification_stays_in_the_window() {
    let robot = Robot::start();
    let mut harness = three_tabs(&robot);
    let send = robot._server.publish::<String>(NOTIFICATIONS);
    let long = "very long words ".repeat(200);
    send.set(
        serde_json::json!({"level": "INFO", "title": long, "description": long,
            "displayTime": 0, "width": 9000, "height": 9000})
        .to_string(),
    );
    until(&mut harness, "it shows", |app| {
        !app.robot_requests.shown.is_empty()
    });
    settle(&mut harness);
    let close = harness.get_by_label("×").rect();
    let window = harness.ctx.content_rect();
    assert!(window.contains_rect(close), "{close:?} in {window:?}");
}

#[test]
fn both_can_be_turned_off_in_the_settings() {
    let robot = Robot::start();
    let mut harness = three_tabs(&robot);
    harness.get_by_label("⚙").click();
    settle(&mut harness);
    settings_page(&mut harness, "Robot code");
    for row in [
        "Robot code can switch tabs",
        "Show robot code's notifications",
    ] {
        harness.get_by_label(row).click();
        settle(&mut harness);
    }
    let allowed = Allowed::of(&harness.state().layout);
    assert!(!allowed.tabs() && !allowed.notifications());
    assert!(harness.state().unsaved(), "kept in the layout file");
    assert!(
        !harness.state().history.can_undo(),
        "a setting, not an edit"
    );
    let tab = robot._server.publish::<String>(SELECTED_TAB);
    let send = robot._server.publish::<String>(NOTIFICATIONS);
    tab.set("Pit".into());
    send.set(note("INFO", "Hello", 0));
    let until_now = Instant::now() + Duration::from_millis(500);
    while Instant::now() < until_now {
        settle(&mut harness);
    }
    assert_eq!(harness.state().current_tab, 0);
    assert!(harness.state().robot_requests.shown.is_empty());
    // On again, and only what's sent from now on counts.
    harness.get_by_label("Robot code can switch tabs").click();
    settle(&mut harness);
    assert!(Allowed::of(&harness.state().layout).tabs());
    assert_eq!(harness.state().current_tab, 0);
}
