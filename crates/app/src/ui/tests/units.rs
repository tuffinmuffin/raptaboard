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
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1310.0, 640.0))
        .allow_missing_glyphs()
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .build_ui_state(|ui, app: &mut DashboardApp| app.show(ui), app_for(&robot));
    // Symbols from the computer's fonts, as the app gets them.
    harness.ctx.add_font_provider(std::sync::Arc::new(
        egui_system_font_provider::SystemFontProvider::new(),
    ));
    show(&mut harness, tab);
    drawn_soon(&mut harness, "44.98 deg", 1);
    open_settings(&mut harness);
    harness.get_by_label("Show as").click();
    settle(&mut harness);
    let image = harness.render().expect("render a frame");
    let out = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../book/src/images/window/show-as.png"
    );
    image.save(out).expect("save the picture");
}
