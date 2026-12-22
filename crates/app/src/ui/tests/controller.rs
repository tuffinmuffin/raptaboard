//! The Controller widget, on tables as WPILib 2027's `telemetry.log` makes
//! them: it follows what's pressed, drags from the tree, and redraws often
//! enough for its sticks to move smoothly.

// Tests written by Claude.

use super::*;

/// A pretend robot's logged controller at `/Telemetry/Robot/Driver`, of
/// type `ty`.
struct Driver {
    x: Publisher<f64>,
    trigger: Publisher<f64>,
    buttons: Vec<Publisher<bool>>,
    _ty: Publisher<String>,
}

impl Driver {
    fn publish(server: &Server, ty: &str, trigger: &str, buttons: &[&str]) -> Driver {
        let at = |name: &str| format!("/Telemetry/Robot/Driver/{name}");
        let number = |name: &str| {
            let p = server.publish::<f64>(&at(name));
            p.set(0.0);
            p
        };
        let named = server.publish::<String>(&at(".type"));
        named.set(ty.into());
        Driver {
            x: number("LeftX"),
            trigger: number(trigger),
            buttons: buttons
                .iter()
                .map(|name| {
                    let p = server.publish::<bool>(&at(name));
                    p.set(false);
                    p
                })
                .collect(),
            _ty: named,
        }
    }
}

/// A Controller titled `Driver`, alone on a locked tab.
fn controller_harness(robot: &Robot) -> Harness {
    let mut harness = harness_for(robot);
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 512.0,
        height: 384.0,
    };
    let mut w = widget("Controller", "/Telemetry/Robot/Driver", "", at);
    w.properties.remove("data_type");
    w.properties.remove("period");
    w.title = "Driver".into();
    let mut tab = Tab::new("Controllers");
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

#[test]
fn a_controller_shows_what_the_driver_does() {
    let robot = Robot::start();
    let driver = Driver::publish(
        &robot._server,
        "HID:DualSense",
        "R2",
        &["Cross", "Touchpad"],
    );
    let mut harness = controller_harness(&robot);
    labelled_soon(
        &mut harness,
        "Driver: left stick 0.00 0.00, right stick 0.00 0.00, triggers 0.00 0.00",
    );
    driver.x.set(-0.5);
    driver.trigger.set(1.0);
    for button in &driver.buttons {
        button.set(true);
    }
    labelled_soon(
        &mut harness,
        "Driver: left stick -0.50 0.00, right stick 0.00 0.00, triggers 0.00 1.00, \
         pressed Cross, Touchpad",
    );
    driver.buttons[0].set(false);
    labelled_soon(
        &mut harness,
        "Driver: left stick -0.50 0.00, right stick 0.00 0.00, triggers 0.00 1.00, \
         pressed Touchpad",
    );
}

#[test]
fn alone_on_a_tab_it_redraws_about_60_times_a_second() {
    let robot = Robot::start();
    let _driver = Driver::publish(&robot._server, "HID:Xbox", "RightTrigger", &["A"]);
    let mut harness = controller_harness(&robot);
    labelled_soon(
        &mut harness,
        "Driver: left stick 0.00 0.00, right stick 0.00 0.00, triggers 0.00 0.00",
    );
    let longest = longest_wait(&mut harness);
    assert!(longest <= Duration::from_millis(20), "{longest:?}");
}

#[test]
fn a_controllers_table_drags_from_the_tree_as_a_controller() {
    let robot = Robot::start();
    let _driver = Driver::publish(&robot._server, "HID:SwitchPro", "ZR", &["B"]);
    let mut harness = harness_for(&robot);
    harness.state_mut().locked = false;
    open(&mut harness, "Telemetry  (");
    open(&mut harness, "Robot  (");
    let to = harness.state().grid.area.min + egui::vec2(300.0, 300.0);
    drag_row(&mut harness, "Driver", 0, to);
    let tab = harness.state().current_tab;
    let made = harness.state().layout.tabs[tab]
        .grid_layout
        .containers
        .iter()
        .find(|w| w.topic() == Some("/Telemetry/Robot/Driver"))
        .expect("a widget on the controller's table");
    assert_eq!(made.widget_type, "Controller");
}
