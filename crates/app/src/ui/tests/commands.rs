//! The Command, Subsystem and Scheduler widgets, on tables in WPILib
//! 2027's format (`telemetry.log`), following the robot's changes.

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
