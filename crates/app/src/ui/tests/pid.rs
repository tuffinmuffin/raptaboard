//! The PIDController widget, on 2027's pair of tables (logged under
//! `/Telemetry/`, tunable under `/Tunables/`): it follows the robot from
//! either, and types in new gains when allowed.

// Tests written by Claude.

use std::collections::HashMap;

use super::*;
use crate::widgets::builtin::commands::ALLOW_CONTROL;

/// A pretend robot's controller `Lift`: logged, and tunable if asked.
struct Lift {
    logged: HashMap<&'static str, Publisher<f64>>,
    _tuned: Vec<Publisher<f64>>,
    _types: Vec<Publisher<String>>,
}

impl Lift {
    fn publish(server: &Server, tunable: bool) -> Lift {
        let table = |root: &str, parts: &[(&'static str, f64)]| {
            let ty = server.publish::<String>(&format!("{root}/Robot/Lift/.type"));
            ty.set(crate::types::pid::PID_TYPE.into());
            let parts: Vec<_> = parts
                .iter()
                .map(|(name, value)| {
                    let p = server.publish::<f64>(&format!("{root}/Robot/Lift/{name}"));
                    p.set(*value);
                    (*name, p)
                })
                .collect();
            (ty, parts)
        };
        let gains = [("p", 4.0), ("i", 0.0), ("d", 0.2), ("setpoint", 1.5)];
        let mut all = gains.to_vec();
        all.extend([("measurement", 1.0), ("error", 0.5)]);
        let (ty, logged) = table("/Telemetry", &all);
        let mut types = vec![ty];
        let mut tuned = Vec::new();
        if tunable {
            let (ty, parts) = table("/Tunables", &gains);
            types.push(ty);
            tuned.extend(parts.into_iter().map(|(_, p)| p));
        }
        Lift {
            logged: logged.into_iter().collect(),
            _tuned: tuned,
            _types: types,
        }
    }
}

/// A PIDController titled `Lift` on `table`, on a locked tab.
fn pid_harness(robot: &Robot, table: &str, allow: bool) -> Harness {
    let mut harness = harness_for(robot);
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 512.0,
        height: 256.0,
    };
    let mut w = widget("PIDController", table, "", at);
    w.properties.remove("data_type");
    w.properties.remove("period");
    w.title = "Lift".into();
    if allow {
        w.properties.insert(ALLOW_CONTROL.into(), json!(true));
    }
    let mut tab = Tab::new("PID");
    tab.grid_layout.containers = vec![w];
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = true;
    settle(&mut harness);
    harness
}

const AT_START: &str = "Lift: P 4, I 0, D 0.2, Setpoint 1.5, Measured 1, Error 0.5";

/// Click the row for typing a new `part`, type `text` and press Enter.
fn type_in(harness: &mut Harness, part: &str, text: &str) {
    let row = format!("Set Lift {part}");
    labelled_soon(harness, &row);
    let pos = harness.get_by_label(&row).rect().center();
    click_at(harness, pos, egui::PointerButton::Primary, Modifiers::NONE);
    settle(harness);
    harness.event(egui::Event::Text(text.into()));
    settle(harness);
    harness.key_press(egui::Key::Enter);
    settle(harness);
}

#[test]
fn either_table_shows_the_whole_controller_and_records_its_graph() {
    let robot = Robot::start();
    let lift = Lift::publish(&robot._server, true);
    for table in ["/Telemetry/Robot/Lift", "/Tunables/Robot/Lift"] {
        lift.logged["measurement"].set(1.0);
        lift.logged["error"].set(0.5);
        let mut harness = pid_harness(&robot, table, false);
        labelled_soon(&mut harness, AT_START);
        lift.logged["measurement"].set(1.4);
        lift.logged["error"].set(0.1);
        labelled_soon(
            &mut harness,
            "Lift: P 4, I 0, D 0.2, Setpoint 1.5, Measured 1.4, Error 0.1",
        );
        let key = crate::traces::SeriesKey {
            topic: "/Telemetry/Robot/Lift/measurement".into(),
            field: None,
        };
        let recorded: Vec<f64> = harness.state().traces.points(&key).map(|p| p.1).collect();
        assert_eq!(recorded.last(), Some(&1.4), "{table}");
        // Showing only: nothing to click.
        assert!(harness.query_by_label("Set Lift P").is_none());
    }
}

#[test]
fn a_typed_gain_is_sent_and_a_bad_one_isnt() {
    let robot = Robot::start();
    let _lift = Lift::publish(&robot._server, true);
    let p = robot
        ._server
        .subscribe::<f64>("/Tunables/Robot/Lift/p", Default::default());
    // Dragged from the logged table, it still writes the tunable one.
    let mut harness = pid_harness(&robot, "/Telemetry/Robot/Lift", true);
    labelled_soon(&mut harness, AT_START);
    assert!(harness.query_by_label("Set Lift Measured").is_none());

    // Refused, and Escape closes the box with nothing sent.
    type_in(&mut harness, "P", "-3");
    harness.key_press(egui::Key::Escape);
    settle(&mut harness);
    type_in(&mut harness, "P", "6.5");
    let deadline = Instant::now() + Duration::from_secs(10);
    while p.get() != Some(6.5) {
        assert_eq!(p.get(), Some(4.0), "only the good one is sent");
        assert!(Instant::now() < deadline, "{}", harness.state().status);
        settle(&mut harness);
    }
    // The robot hasn't taken it yet, so its own value still shows.
    labelled_soon(&mut harness, AT_START);
}

#[test]
fn a_controller_only_logged_has_nothing_to_click() {
    let robot = Robot::start();
    let _lift = Lift::publish(&robot._server, false);
    let mut harness = pid_harness(&robot, "/Telemetry/Robot/Lift", true);
    labelled_soon(&mut harness, AT_START);
    settle(&mut harness);
    assert!(harness.query_by_label("Set Lift P").is_none());
}

/// How long the window waits before its next frame, from the widgets shown.
fn next_frame(harness: &mut Harness) -> Duration {
    harness.step();
    harness
        .output()
        .viewport_output
        .values()
        .map(|v| v.repaint_delay)
        .min()
        .expect("a window")
}

#[test]
fn a_tab_of_tables_redraws_as_often_as_its_widgets_ask() {
    let robot = Robot::start();
    let _lift = Lift::publish(&robot._server, true);
    let mut harness = pid_harness(&robot, "/Tunables/Robot/Lift", false);
    labelled_soon(&mut harness, AT_START);
    // Nothing on the tab has a value of its own, only a table's.
    let longest = |harness: &mut Harness| (0..20).map(|_| next_frame(harness)).max().unwrap();
    let graph = longest(&mut harness);
    assert!(graph <= Duration::from_millis(20), "{graph:?}");
    let widgets = &mut harness.state_mut().layout.tabs[0].grid_layout.containers;
    widgets[0].properties.insert("period".into(), json!(0.06));
    let slower = longest(&mut harness);
    assert!(slower <= Duration::from_millis(60), "{slower:?}");
    assert!(slower > Duration::from_millis(20), "{slower:?}");
}
