//! The Command, Subsystem and Scheduler widgets, on tables in WPILib
//! 2027's format (`telemetry.log`), following the robot's changes; and
//! on tables it publishes with `tunables.publish`, clicks that start and
//! cancel commands.

// Tests written by Claude.

use super::*;

/// A pretend robot's command-based tables under `/Telemetry/Robot/`: the
/// `Intake` subsystem, its commands `IntakeRun` and `IntakeIdle`, and the
/// `Scheduler`.
struct CommandTables {
    command: Publisher<String>,
    has_command: Publisher<bool>,
    run_running: Publisher<bool>,
    scheduled: Publisher<Vec<String>>,
    _rest: Vec<Publisher<String>>,
    _flags: Vec<Publisher<bool>>,
}

impl CommandTables {
    fn publish(server: &Server) -> CommandTables {
        let text = |name: &str, value: &str| {
            let p = server.publish::<String>(&format!("/Telemetry/Robot/{name}"));
            p.set(value.into());
            p
        };
        let flag = |name: &str, value: bool| {
            let p = server.publish::<bool>(&format!("/Telemetry/Robot/{name}"));
            p.set(value);
            p
        };
        let rest = vec![
            text("Intake/.type", crate::types::commands::SUBSYSTEM_TYPE),
            text("Intake/.default", "IntakeIdle"),
            text("IntakeRun/.type", crate::types::commands::COMMAND_TYPE),
            text("IntakeRun/name", "IntakeRun"),
            text("Scheduler/.type", crate::types::commands::SCHEDULER_TYPE),
        ];
        let flags = vec![flag("Intake/.hasDefault", true)];
        let scheduled = server.publish::<Vec<String>>("/Telemetry/Robot/Scheduler/Names");
        scheduled.set(vec!["IntakeIdle".into()]);
        CommandTables {
            command: text("Intake/.command", "IntakeIdle"),
            has_command: flag("Intake/.hasCommand", true),
            run_running: flag("IntakeRun/running", false),
            scheduled,
            _rest: rest,
            _flags: flags,
        }
    }
}

#[test]
fn command_subsystem_and_scheduler_follow_the_robot() {
    let robot = Robot::start();
    let tables = CommandTables::publish(&robot._server);
    let mut harness = harness_for(&robot);
    let app = harness.state_mut();
    let at = |x: f64| LayoutRect {
        x,
        y: 0.0,
        width: 384.0,
        height: 256.0,
    };
    let on = |ty: &str, table: &str, x: f64| {
        let mut w = widget(ty, &format!("/Telemetry/Robot/{table}"), "", at(x));
        w.properties.remove("data_type");
        w.title = table.into();
        w
    };
    let mut tab = Tab::new("Commands");
    tab.grid_layout.containers = vec![
        on("Command", "IntakeRun", 0.0),
        on("Subsystem", "Intake", 384.0),
        on("Scheduler", "Scheduler", 768.0),
    ];
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = true;
    settle(&mut harness);
    labelled_soon(&mut harness, "IntakeRun: IntakeRun, not running");
    labelled_soon(
        &mut harness,
        "Intake: Running: IntakeIdle (default); Default: IntakeIdle",
    );
    labelled_soon(&mut harness, "Scheduler: 1 running: IntakeIdle");

    // The intake runs: the command, the subsystem and the scheduler say so.
    tables.run_running.set(true);
    tables.command.set("IntakeRun".into());
    tables
        .scheduled
        .set(vec!["IntakeRun".into(), "Drive".into()]);
    labelled_soon(&mut harness, "IntakeRun: IntakeRun, running");
    labelled_soon(
        &mut harness,
        "Intake: Running: IntakeRun; Default: IntakeIdle",
    );
    labelled_soon(&mut harness, "Scheduler: 2 running: IntakeRun, Drive");

    // Nothing at all.
    tables.has_command.set(false);
    tables.scheduled.set(Vec::new());
    labelled_soon(
        &mut harness,
        "Intake: Running: nothing; Default: IntakeIdle",
    );
    labelled_soon(&mut harness, "Scheduler: nothing running");
}

#[test]
fn a_scheduler_table_drags_from_the_tree_as_a_scheduler() {
    let robot = Robot::start();
    let _tables = CommandTables::publish(&robot._server);
    let mut harness = harness_for(&robot);
    harness.state_mut().locked = false;
    open(&mut harness, "Telemetry  (");
    open(&mut harness, "Robot  (");
    let to = harness.state().grid.area.min + egui::vec2(300.0, 300.0);
    drag_row(&mut harness, "Scheduler", 0, to);
    let tab = harness.state().current_tab;
    let made = harness.state().layout.tabs[tab]
        .grid_layout
        .containers
        .iter()
        .find(|w| w.topic() == Some("/Telemetry/Robot/Scheduler"))
        .expect("a widget on the Scheduler table");
    assert_eq!(made.widget_type, "Scheduler");
}

/// A Command and a Subsystem on `/<root>/Robot/`, side by side on a locked
/// tab, letting clicks control commands if `allow`.
fn control_harness(robot: &Robot, root: &str, allow: bool) -> Harness {
    let mut harness = harness_for(robot);
    let on = |ty: &str, table: &str, x: f64| {
        let at = LayoutRect {
            x,
            y: 0.0,
            width: 384.0,
            height: 256.0,
        };
        let mut w = widget(ty, &format!("{root}/Robot/{table}"), "", at);
        w.properties.remove("data_type");
        if allow {
            w.properties.insert(
                crate::widgets::builtin::commands::ALLOW_CONTROL.into(),
                json!(true),
            );
        }
        w.title = table.into();
        w
    };
    let mut tab = Tab::new("Control");
    tab.grid_layout.containers = vec![
        on("Command", "IntakeRun", 0.0),
        on("Subsystem", "Intake", 384.0),
    ];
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

/// `/<root>/Robot/`'s command `IntakeRun`, running and using the subsystem
/// `Intake`, and a scheduler running it as id 42.
struct Controlled {
    _running: Publisher<bool>,
    _command: Publisher<String>,
    _texts: Vec<Publisher<String>>,
    _names: Publisher<Vec<String>>,
    _ids: Publisher<Vec<i64>>,
    _cancel: Publisher<Vec<i64>>,
}

impl Controlled {
    fn publish(server: &Server, root: &str) -> Controlled {
        use crate::types::commands::{COMMAND_TYPE, SCHEDULER_TYPE, SUBSYSTEM_TYPE};
        let text = |name: &str, value: &str| {
            let p = server.publish::<String>(&format!("{root}/Robot/{name}"));
            p.set(value.into());
            p
        };
        let running = server.publish::<bool>(&format!("{root}/Robot/IntakeRun/running"));
        running.set(true);
        let names = server.publish::<Vec<String>>(&format!("{root}/Robot/Scheduler/Names"));
        names.set(vec!["Drive".into(), "IntakeRun".into()]);
        let ids = server.publish::<Vec<i64>>(&format!("{root}/Robot/Scheduler/Ids"));
        ids.set(vec![41, 42]);
        let cancel = server.publish::<Vec<i64>>(&format!("{root}/Robot/Scheduler/Cancel"));
        cancel.set(Vec::new());
        Controlled {
            _running: running,
            _command: text("Intake/.command", "IntakeRun"),
            _texts: vec![
                text("Intake/.type", SUBSYSTEM_TYPE),
                text("Intake/.default", "IntakeIdle"),
                text("IntakeRun/.type", COMMAND_TYPE),
                text("IntakeRun/name", "IntakeRun"),
                text("Scheduler/.type", SCHEDULER_TYPE),
            ],
            _names: names,
            _ids: ids,
            _cancel: cancel,
        }
    }
}

const RUNNING: &str = "IntakeRun: IntakeRun, running";
const STOPPED: &str = "IntakeRun: IntakeRun, not running";
const USING: &str = "Intake: Running: IntakeRun; Default: IntakeIdle";

/// Click the middle of the widget labelled `label`.
fn click_widget(harness: &mut Harness, label: &str) {
    labelled_soon(harness, label);
    let pos = harness.get_by_label(label).rect().center();
    click_at(harness, pos, egui::PointerButton::Primary, Modifiers::NONE);
}

/// Run frames until `sub`'s value is `want`.
fn received<T: nt4::NtValue + PartialEq + std::fmt::Debug>(
    harness: &mut Harness,
    sub: &nt4::Subscriber<T>,
    want: T,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while sub.get().as_ref() != Some(&want) {
        assert!(Instant::now() < deadline, "never {want:?}: {:?}", sub.get());
        settle(harness);
    }
}

#[test]
fn clicks_cancel_and_start_commands_when_allowed() {
    let robot = Robot::start();
    let tables = Controlled::publish(&robot._server, "/Tunables");
    let running = robot
        ._server
        .subscribe::<bool>("/Tunables/Robot/IntakeRun/running", Default::default());
    let cancel = robot
        ._server
        .subscribe::<Vec<i64>>("/Tunables/Robot/Scheduler/Cancel", Default::default());
    let mut harness = control_harness(&robot, "/Tunables", true);

    // The command: cancelled, then started again.
    click_widget(&mut harness, RUNNING);
    received(&mut harness, &running, false);
    click_widget(&mut harness, STOPPED);
    received(&mut harness, &running, true);

    // The subsystem: its command cancelled by its id, not the other one's.
    // Its scheduler's topics take a moment, so click until it's sent.
    labelled_soon(&mut harness, USING);
    let deadline = Instant::now() + Duration::from_secs(10);
    while cancel.get() != Some(vec![42]) {
        assert!(
            Instant::now() < deadline,
            "never cancelled: {:?} {:?}",
            harness.state().status,
            cancel.get()
        );
        click_widget(&mut harness, USING);
        settle(&mut harness);
    }
    drop(tables);
}

/// Click both widgets on `root`'s tables and check nothing was written.
fn clicks_do_nothing(root: &str, allow: bool) {
    let robot = Robot::start();
    let tables = Controlled::publish(&robot._server, root);
    let running = robot._server.subscribe::<bool>(
        &format!("{root}/Robot/IntakeRun/running"),
        Default::default(),
    );
    let cancel = robot._server.subscribe::<Vec<i64>>(
        &format!("{root}/Robot/Scheduler/Cancel"),
        Default::default(),
    );
    let mut harness = control_harness(&robot, root, allow);
    for _ in 0..3 {
        click_widget(&mut harness, RUNNING);
        click_widget(&mut harness, USING);
        settle(&mut harness);
    }
    // Had a click been sent, it would have come before this.
    let marker = robot
        ._server
        .subscribe::<bool>("/Test/marker", Default::default());
    harness
        .state_mut()
        .nt
        .write_or_publish(
            "/Test/marker",
            nt4::Value::Boolean(true),
            nt4::NtType::Boolean,
        )
        .unwrap();
    received(&mut harness, &marker, true);
    assert_eq!(running.get(), Some(true));
    assert_eq!(cancel.get(), Some(Vec::new()));
    drop(tables);
}

#[test]
fn clicks_do_nothing_unless_control_is_allowed() {
    clicks_do_nothing("/Tunables", false);
}

#[test]
fn clicks_do_nothing_on_logged_tables() {
    clicks_do_nothing("/Telemetry", true);
}
