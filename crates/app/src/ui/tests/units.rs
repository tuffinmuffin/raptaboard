//! Topic units (WPILib 2027's `unit` property): known as the server
//! announces them, set later or changed, for widgets with no unit of their
//! own, and shown in the tree after the value. And "Show as": a value shown,
//! and sent, in another unit than the robot's.

// Tests written by Claude.

use super::*;

/// Wait until the app knows `topic`'s unit is `want`.
fn unit_soon(harness: &mut Harness, topic: &str, want: Option<&str>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let unit = harness
            .state()
            .nt
            .units()
            .and_then(|u| u.get(topic).cloned());
        if unit.as_deref() == want {
            return;
        }
        assert!(Instant::now() < deadline, "{topic}'s unit is {unit:?}");
        settle(harness);
    }
}

#[test]
fn a_topics_unit_comes_with_it_and_follows_changes() {
    let robot = Robot::start();
    let server = &robot._server;
    let mut volts = nt4::Properties::new();
    volts.insert("unit".into(), "V".into());
    let battery = server.publish_generic("/Robot/battery", nt4::NtType::Double, volts);
    battery.set(nt4::Value::Double(12.4)).unwrap();
    // Set after publishing, as RobotPy does.
    let lift = server.publish::<f64>("/Robot/lift");
    lift.set(1.0);
    let mut harness = harness_for(&robot);
    unit_soon(&mut harness, "/Robot/battery", Some("V"));
    unit_soon(&mut harness, "/Robot/lift", None);
    let mut inches = nt4::Properties::new();
    inches.insert("unit".into(), "in".into());
    server.set_properties("/Robot/lift", inches);
    unit_soon(&mut harness, "/Robot/lift", Some("in"));
    // Taken away (a property set to null is removed).
    let mut none = nt4::Properties::new();
    none.insert("unit".into(), serde_json::Value::Null);
    server.set_properties("/Robot/lift", none);
    unit_soon(&mut harness, "/Robot/lift", None);
}

#[test]
fn the_tree_shows_a_unit_after_the_value_and_properties_on_hover() {
    let robot = Robot::start();
    let mut volts = nt4::Properties::new();
    volts.insert("unit".into(), "V".into());
    volts.insert("retained".into(), true.into());
    let battery = robot
        ._server
        .publish_generic("/Robot/battery", nt4::NtType::Double, volts);
    battery.set(nt4::Value::Double(12.5)).unwrap();
    let plain = robot._server.publish::<f64>("/Robot/plain");
    plain.set(3.5);
    let mut harness = harness_for(&robot);
    open(&mut harness, "Robot  (");
    labelled_soon(&mut harness, "12.5 V");
    // A topic with no unit shows its value alone.
    labelled_soon(&mut harness, "3.5");
    // The row's hover text lists every property.
    harness.get_by_label("12.5 V").hover();
    settle(&mut harness);
    let tip = "/Robot/battery\nproperties:\n  retained: true\n  unit: \"V\"";
    assert!(
        harness.query_by_label_contains(tip).is_some(),
        "no hover text {tip:?}"
    );
}

/// Gives `topic` the unit `unit`.
fn set_unit(robot: &Robot, topic: &str, unit: &str) {
    let mut properties = nt4::Properties::new();
    properties.insert("unit".into(), unit.into());
    robot._server.set_properties(topic, properties);
}

/// Every text drawn in the last frame.
fn drawn(harness: &Harness) -> Vec<String> {
    let shapes = harness.output().shapes.iter();
    shapes
        .filter_map(|s| match &s.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

/// Wait until `text` is drawn `count` times.
fn drawn_soon(harness: &mut Harness, text: &str, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let texts = drawn(harness);
        if texts.iter().filter(|t| *t == text).count() == count {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{text:?} not drawn {count} times: {texts:?}"
        );
        settle(harness);
    }
}

/// Widgets of `types` in a row on `/Test/setpoint`, each with `more` settings.
fn setpoint_harness(robot: &Robot, types: &[&str], more: serde_json::Value) -> Harness {
    let mut tab = Tab::new("Units");
    tab.grid_layout.containers = types
        .iter()
        .enumerate()
        .map(|(i, ty)| {
            let at = LayoutRect {
                x: i as f64 * 256.0,
                y: 0.0,
                width: 256.0,
                height: 256.0,
            };
            let mut w = widget(ty, "/Test/setpoint", "double", at);
            w.title = (*ty).to_owned();
            w.properties.extend(more.as_object().unwrap().clone());
            w
        })
        .collect();
    let mut harness = harness_for(robot);
    show(&mut harness, tab);
    harness
}

/// Shows `tab` alone, locked, without the tree.
fn show(harness: &mut Harness, tab: Tab) {
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = true;
    app.tree.shown = false;
    settle(harness);
}

#[test]
fn every_number_widget_shows_another_unit_and_follows_the_robots() {
    let robot = Robot::start();
    set_unit(&robot, "/Test/setpoint", "rad");
    robot.setpoint.set(std::f64::consts::FRAC_PI_2);
    let mut harness = setpoint_harness(
        &robot,
        &[
            "Number Bar",
            "Voltage View",
            "Radial Gauge",
            "Number Slider",
        ],
        json!({"convert": {"from": "rad", "to": "deg"}, "min_value": 0, "max_value": 360}),
    );
    drawn_soon(&mut harness, "90.00 deg", 4);
    // The robot's code changes to rotations: the same angle.
    set_unit(&robot, "/Test/setpoint", "rotations");
    robot.setpoint.set(0.5);
    drawn_soon(&mut harness, "180.00 deg", 4);
    // To something that isn't an angle: as sent, saying so.
    set_unit(&robot, "/Test/setpoint", "V");
    drawn_soon(&mut harness, "0.50 V", 4);
}

#[test]
fn the_scale_and_statistics_are_in_the_unit_shown() {
    let robot = Robot::start();
    robot.setpoint.set(1.0);
    let mut harness = setpoint_harness(
        &robot,
        &["Number Bar", "Text Display"],
        json!({
            "convert": {"factor": -2.0, "offset": 100.0, "to": "in"},
            "autoscale": true, "show_stats": true,
        }),
    );
    labelled_soon(&mut harness, "Text Display: min 98, avg 98, max 98");
    drawn_soon(&mut harness, "98 in", 1);
    robot.setpoint.set(6.0);
    labelled_soon(&mut harness, "Text Display: min 88, avg 93, max 98");
    // Seen 88 to 98, rounded out.
    labelled_soon(&mut harness, "Number Bar: scale 85 to 100");
}

#[test]
fn a_slider_and_typed_text_send_the_robots_own_unit() {
    let robot = Robot::start();
    set_unit(&robot, "/Test/setpoint", "ft");
    robot.setpoint.set(1.0);
    let mut harness = setpoint_harness(
        &robot,
        &["Number Slider", "Text Display"],
        json!({
            "convert": {"from": "ft", "to": "in"},
            "min_value": 0, "max_value": 120, "divisions": 4, "editable": true,
        }),
    );
    drawn_soon(&mut harness, "12 in", 1);
    let sent = |harness: &mut Harness, want: f64| {
        dashboard_has(harness, "/Test/setpoint", nt4::Value::Double(want));
    };
    let props = harness.state().layout.tabs[0].grid_layout.containers[0]
        .properties
        .clone();
    let track = widgets::builtin::number_slider::track_on_card(card_on_screen(&harness, 0), &props);
    let primary = egui::PointerButton::Primary;
    click_at(&mut harness, track.center(), primary, Modifiers::NONE);
    sent(&mut harness, 5.0);
    drawn_soon(&mut harness, "60.00 in", 1);
    // Typed in inches; the box starts with inches too.
    let text = card_on_screen(&harness, 1).center();
    click_at(&mut harness, text, primary, Modifiers::NONE);
    settle(&mut harness);
    assert!(drawn(&harness).iter().any(|t| t == "60"), "the typing box");
    harness.event(Event::Text("18".into()));
    press(&mut harness, Key::Enter);
    sent(&mut harness, 1.5);
    drawn_soon(&mut harness, "18 in", 1);
}

#[test]
fn the_settings_dialog_knows_the_topics_unit() {
    let robot = Robot::start();
    set_unit(&robot, "/Test/setpoint", "m/s");
    let mut harness = setpoint_harness(&robot, &["Number Bar"], json!({"max_value": 5}));
    unit_soon(&mut harness, "/Test/setpoint", Some("m/s"));
    open_settings(&mut harness);
    harness.get_by_label("Show as").click();
    settle(&mut harness);
    harness.get_by_label("ft/s").click();
    settle(&mut harness);
    let p = &harness.state().layout.tabs[0].grid_layout.containers[0].properties;
    assert_eq!(p["convert"], json!({"from": "m/s", "to": "ft/s"}));
    assert_eq!(p["max_value"], 16.4042);
}

#[test]
fn a_graph_lines_unit_is_set_from_its_row() {
    let robot = Robot::start();
    set_unit(&robot, "/Test/setpoint", "rad");
    robot.setpoint.set(1.0);
    let rule = json!([{"when": "greater_than", "value": 180.0, "color": 4283215696u32}]);
    let mut harness = setpoint_harness(
        &robot,
        &["Graph"],
        json!({"min_value": 0, "max_value": 10, "border_rules": rule, "unit": "deg"}),
    );
    unit_soon(&mut harness, "/Test/setpoint", Some("rad"));
    open_settings(&mut harness);
    let props = |h: &Harness| {
        let grid = &h.state().layout.tabs[0].grid_layout;
        grid.containers[0].properties.clone()
    };
    // Clicked by its place on screen: the window over it must take the click.
    let primary = egui::PointerButton::Primary;
    let click = |h: &mut Harness, label: &str| {
        let at = h.get_by_label(label).rect().center();
        click_at(h, at, primary, Modifiers::NONE);
        settle(h);
    };
    click(&mut harness, "Unit of setpoint");
    click(&mut harness, "Show as");
    click(&mut harness, "rot");
    let p = props(&harness);
    assert_eq!(p["convert"], json!({"from": "deg", "to": "rot"}));
    // Rules on its value move; the range, every line's, doesn't.
    assert_eq!(p["border_rules"][0]["value"], 0.5);
    assert_eq!(p["max_value"], 10);
    // Still open after picking from its list; a click elsewhere closes it.
    assert!(harness.query_by_label("Show as").is_some());
    click(&mut harness, "Line width");
    assert!(harness.query_by_label("Show as").is_none());
    assert_eq!(props(&harness), p);
    // Left open when the dialog closes, it isn't open the next time.
    click(&mut harness, "Unit of setpoint");
    assert!(harness.query_by_label("Show as").is_some());
    harness.state_mut().editing = None;
    settle(&mut harness);
    open_settings(&mut harness);
    assert!(harness.query_by_label("Show as").is_none());
}

/// Opens widget 0's settings.
fn open_settings(harness: &mut Harness) {
    let app = harness.state_mut();
    app.locked = false;
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(harness);
}

/// The window with `tab`, drawn as the app looks, for the book's pictures.
fn picture_harness(robot: &Robot, tab: Tab) -> Harness {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1310.0, 640.0))
        .allow_missing_glyphs()
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .build_ui_state(|ui, app: &mut DashboardApp| app.show(ui), app_for(robot));
    // Symbols from the computer's fonts, as the app gets them.
    harness.ctx.add_font_provider(std::sync::Arc::new(
        egui_system_font_provider::SystemFontProvider::new(),
    ));
    show(&mut harness, tab);
    harness
}

/// Saves what `harness` shows as the book's `window/<name>.png`.
fn save_picture(harness: &mut Harness, name: &str) {
    let image = harness.render().expect("render a frame");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join(format!("book/src/images/window/{name}.png"));
    image.save(out).expect("save the picture");
}

#[test]
#[ignore = "makes book/src/images/window/show-as.png: needs a GPU; run with --ignored"]
fn record_show_as_picture() {
    let robot = Robot::start();
    set_unit(&robot, "/Test/setpoint", "rad");
    robot.setpoint.set(0.785);
    let at = LayoutRect {
        x: 1024.0, // Beside the dialog.
        y: 0.0,
        width: 256.0,
        height: 128.0,
    };
    let mut bar = widget("Number Bar", "/Test/setpoint", "double", at);
    bar.title = "Arm angle".into();
    let more = json!({"convert": {"from": "rad", "to": "deg"}, "min_value": 0, "max_value": 180});
    bar.properties.extend(more.as_object().unwrap().clone());
    let mut tab = Tab::new("Arm");
    tab.grid_layout.containers = vec![bar];
    let mut harness = picture_harness(&robot, tab);
    drawn_soon(&mut harness, "44.98 deg", 1);
    open_settings(&mut harness);
    harness.get_by_label("Show as").click();
    settle(&mut harness);
    save_picture(&mut harness, "show-as");
}

#[test]
#[ignore = "makes book/src/images/window/graph-units.png: needs a GPU; run with --ignored"]
fn record_graph_units_picture() {
    let robot = Robot::start();
    set_unit(&robot, "/Test/setpoint", "deg");
    set_unit(&robot, "/Test/number", "rad");
    let at = LayoutRect {
        x: 1152.0, // Beside the dialog.
        y: 0.0,
        width: 384.0,
        height: 384.0,
    };
    let mut graph = widget("Graph", "/Test/setpoint", "double", at);
    graph.title = "Arm".into();
    let more = json!({"time_displayed": 2, "series": [{
        "topic": "/Test/number", "data_type": "double", "name": "measured",
        "convert": {"from": "rad", "to": "deg"},
    }]});
    graph.properties.extend(more.as_object().unwrap().clone());
    let mut tab = Tab::new("Arm");
    tab.grid_layout.containers = vec![graph];
    let mut harness = picture_harness(&robot, tab);
    harness.set_size(egui::vec2(1560.0, 640.0));
    settle(&mut harness);
    open_settings(&mut harness);
    // The lines are at the bottom of the settings.
    harness.get_by_label("Unit of measured").scroll_to_me();
    settle(&mut harness);
    harness.get_by_label("Unit of measured").click();
    settle(&mut harness);
    // The arm following its setpoint, as if it moved.
    let mut measured = 0.0;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(4) {
        let t = started.elapsed().as_secs_f64();
        let setpoint = if ((t / 0.8) as u32).is_multiple_of(2) {
            20.0
        } else {
            80.0
        };
        measured += (setpoint - measured) * 0.08;
        robot.setpoint.set(setpoint);
        robot.number.set(f64::to_radians(measured));
        harness.step();
        std::thread::sleep(Duration::from_millis(15));
    }
    save_picture(&mut harness, "graph-units");
}
