//! The Field widget: the robot's pose from a struct topic or a Field2d
//! table, in either origin, and a Pose2d dragged from the tree.

// Tests written by Claude.

use super::*;

/// A harness with one tab: a Field widget made from `widget`, filling
/// most of the grid.
fn field_harness(robot: &Robot, mut field: WidgetContainer) -> Harness {
    field.rect = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 1024.0,
        height: 512.0,
    };
    let mut tab = Tab::new("Field");
    tab.grid_layout.containers.push(field);
    let mut harness = harness_for(robot);
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..Default::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    settle(&mut harness);
    harness
}

/// A widget's place before [`field_harness`] sets it.
const ZERO_RECT: LayoutRect = LayoutRect {
    x: 0.0,
    y: 0.0,
    width: 256.0,
    height: 256.0,
};

fn pose_field() -> WidgetContainer {
    widget("Field", "/Drive/pose", "struct:Pose2d", ZERO_RECT)
}

#[test]
fn a_pose2d_topic_places_the_robot_in_the_2027_frame() {
    let robot = Robot::start();
    // The test server's pose: (1.5, 2.5), 0.75 rad.
    let mut harness = field_harness(&robot, pose_field());
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
    // From the pre-2027 frame (origin at the blue corner), on the 2026
    // field (16.541 by 8.069 m): turned half round about the center.
    let mut old = pose_field();
    old.properties.insert(
        "origin".into(),
        json!(crate::types::field::Origin::BlueCorner.key()),
    );
    let mut harness = field_harness(&robot, old);
    labelled_soon(
        &mut harness,
        "Field: robot at x 6.77 m, y 1.53 m, facing -137°",
    );
}

#[test]
fn a_field2d_table_places_the_robot_from_its_robot_array() {
    let robot = Robot::start();
    let ty = robot._server.publish::<String>("/Sim/Field/.type");
    ty.set("Field2d".into());
    let pose = robot._server.publish::<Vec<f64>>("/Sim/Field/Robot");
    pose.set(vec![2.0, -1.0, 90.0]);
    let mut table = widget("Field", "/Sim/Field", "", ZERO_RECT);
    table.properties.remove("data_type");
    let mut harness = field_harness(&robot, table);
    labelled_soon(
        &mut harness,
        "Field: robot at x 2.00 m, y -1.00 m, facing 90°",
    );
    // It follows the robot.
    pose.set(vec![-3.0, 0.5, -45.0]);
    labelled_soon(
        &mut harness,
        "Field: robot at x -3.00 m, y 0.50 m, facing -45°",
    );
}

#[test]
fn a_pose2d_drags_as_a_struct_adds_as_a_field_and_still_opens() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // Clicking the struct's row still opens it into its fields.
    open_drive(&mut harness);
    row_at(&harness, "x", 0);
    let widgets = |h: &Harness| h.state().layout.tabs[0].grid_layout.containers.clone();
    let before = widgets(&harness).len();
    drag_row(&mut harness, "pose  Pose2d", 0, Pos2::new(1700.0, 1150.0));
    assert_eq!(widgets(&harness).len(), before + 1);
    let made = widgets(&harness).pop().unwrap();
    // A whole struct drags out as a Struct (decided with the user
    // 2026-11-21); "Add as" makes the Field.
    assert_eq!(made.widget_type, "Struct");
    add_as(&mut harness, "pose  Pose2d", 0, "Field");
    assert_eq!(widgets(&harness).len(), before + 2);
    let made = widgets(&harness).pop().unwrap();
    assert_eq!(made.widget_type, "Field");
    assert_eq!(made.topic(), Some("/Drive/pose"));
    assert_eq!(made.properties["data_type"], "struct:Pose2d");
}

/// Bytes of a `Pose2d[]` for `poses` (x, y, radians each).
fn pose_array(poses: &[[f64; 3]]) -> nt4::Value {
    nt4::Value::Raw(
        poses
            .iter()
            .flatten()
            .flat_map(|d| d.to_le_bytes())
            .collect(),
    )
}

#[test]
fn layers_draw_other_robots_paths_and_the_tags_seen() {
    let robot = Robot::start();
    let fleet = robot._server.publish_generic(
        "/Sim/Fleet",
        "struct:Pose2d[]".parse().unwrap(),
        nt4::Properties::new(),
    );
    fleet
        .set(pose_array(&[[1.0, 1.0, 0.0], [-1.0, -1.0, 3.0]]))
        .unwrap();
    let path = robot._server.publish_generic(
        "/Sim/Trajectory",
        "struct:Pose2d[]".parse().unwrap(),
        nt4::Properties::new(),
    );
    path.set(pose_array(&[
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [4.0, 1.0, 0.0],
    ]))
    .unwrap();
    let tags = robot._server.publish::<Vec<i64>>("/Sim/seenTags");
    // 99 isn't on the 2026 field, so it isn't lit.
    tags.set(vec![7, 3, 99]);
    let mut field = pose_field();
    crate::widgets::builtin::field::layers::add_layers(
        &mut field.properties,
        &[
            ("/Sim/Fleet".into(), "struct:Pose2d[]".into()),
            ("/Sim/Trajectory".into(), "struct:Pose2d[]".into()),
            ("/Sim/seenTags".into(), "int[]".into()),
        ],
    );
    let mut harness = field_harness(&robot, field);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 2 more robots; 1 path; tags seen 3, 7",
    );
    // The tags a camera sees change as it looks round.
    tags.set(vec![12]);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 2 more robots; 1 path; tags seen 12",
    );
}

#[test]
fn a_field2d_tables_other_objects_are_robots_or_trajectories() {
    let robot = Robot::start();
    let ty = robot._server.publish::<String>("/Sim/Field/.type");
    ty.set("Field2d".into());
    let me = robot._server.publish::<Vec<f64>>("/Sim/Field/Robot");
    me.set(vec![0.0, 0.0, 0.0]);
    let ghost = robot._server.publish::<Vec<f64>>("/Sim/Field/Ghost");
    ghost.set(vec![1.0, 1.0, 0.0, 2.0, 2.0, 90.0]);
    // More than 8 poses: a trajectory.
    let traj = robot._server.publish::<Vec<f64>>("/Sim/Field/Auto");
    traj.set(
        (0..10)
            .flat_map(|i| [f64::from(i) * 0.5, 0.0, 0.0])
            .collect(),
    );
    let mut table = widget("Field", "/Sim/Field", "", ZERO_RECT);
    table.properties.remove("data_type");
    let mut harness = field_harness(&robot, table.clone());
    labelled_soon(
        &mut harness,
        "Field: robot at x 0.00 m, y 0.00 m, facing 0°; 2 more robots; 1 path",
    );
    // Elastic's switches turn them off.
    table
        .properties
        .insert("show_trajectories".into(), json!(false));
    table
        .properties
        .insert("show_other_objects".into(), json!(false));
    let mut harness = field_harness(&robot, table);
    labelled_soon(
        &mut harness,
        "Field: robot at x 0.00 m, y 0.00 m, facing 0°",
    );
}

/// WPILib 2027's Field2d: `Robot` and the other objects are
/// `struct:Pose2d[]`.
#[test]
fn a_2027_field2d_tables_objects_are_pose2d_arrays() {
    let robot = Robot::start();
    let ty = robot._server.publish::<String>("/Telemetry/Field/.type");
    ty.set("Field2d".into());
    let pose2d_array = |name: &str| {
        robot._server.publish_generic(
            name,
            "struct:Pose2d[]".parse().unwrap(),
            nt4::Properties::new(),
        )
    };
    let me = pose2d_array("/Telemetry/Field/Robot");
    me.set(pose_array(&[[2.0, -1.0, std::f64::consts::FRAC_PI_2]]))
        .unwrap();
    let fleet = pose2d_array("/Telemetry/Field/Fleet");
    fleet
        .set(pose_array(&[[1.0, 1.0, 0.0], [-1.0, -1.0, 3.0]]))
        .unwrap();
    let mut table = widget("Field", "/Telemetry/Field", "", ZERO_RECT);
    table.properties.remove("data_type");
    let mut harness = field_harness(&robot, table);
    labelled_soon(
        &mut harness,
        "Field: robot at x 2.00 m, y -1.00 m, facing 90°; 2 more robots",
    );
    // It follows the robot.
    me.set(pose_array(&[[-3.0, 0.5, -std::f64::consts::FRAC_PI_4]]))
        .unwrap();
    labelled_soon(
        &mut harness,
        "Field: robot at x -3.00 m, y 0.50 m, facing -45°; 2 more robots",
    );
}

#[test]
fn a_pose_array_dropped_on_a_field_becomes_a_layer() {
    let robot = Robot::start();
    let fleet = robot._server.publish_generic(
        "/Drive/fleet",
        "struct:Pose2d[]".parse().unwrap(),
        nt4::Properties::new(),
    );
    fleet
        .set(pose_array(&[[1.0, 1.0, 0.0], [-1.0, -1.0, 3.0]]))
        .unwrap();
    let mut harness = field_harness(&robot, pose_field());
    let on_field = harness.state().grid.area.min + egui::vec2(512.0, 256.0);
    open(&mut harness, "Drive  (");
    drag_row(&mut harness, "fleet  Pose2d[2]", 0, on_field);
    let field = harness.state().layout.tabs[0]
        .grid_layout
        .containers
        .clone();
    assert_eq!(field.len(), 1, "a layer, not a new widget");
    let layers = crate::widgets::builtin::field::layers::layers(&field[0].properties);
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].topic, "/Drive/fleet");
    assert!(harness.state().status.starts_with("Added a layer"));
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 2 more robots",
    );
}

#[test]
fn objects_draw_on_the_field_or_from_the_robot() {
    let robot = Robot::start();
    let points = |xy: &[[f64; 2]]| {
        nt4::Value::Raw(xy.iter().flatten().flat_map(|d| d.to_le_bytes()).collect())
    };
    let fuel = robot._server.publish_generic(
        "/Sim/fuel",
        "struct:Translation2d[]".parse().unwrap(),
        nt4::Properties::new(),
    );
    fuel.set(points(&[[0.0, 0.0], [3.0, -2.0]])).unwrap();
    let seen = robot._server.publish_generic(
        "/Sim/seenBalls",
        "struct:Translation2d[]".parse().unwrap(),
        nt4::Properties::new(),
    );
    seen.set(points(&[[1.5, 0.0]])).unwrap();
    let mut field = pose_field();
    use crate::widgets::builtin::field::layers::{self, Layer, LayerKind};
    let mut ahead = Layer::new(
        LayerKind::Objects,
        "/Sim/seenBalls",
        "struct:Translation2d[]",
    );
    ahead.robot_relative = true;
    layers::set_layers(
        &mut field.properties,
        &[
            Layer::new(LayerKind::Objects, "/Sim/fuel", "struct:Translation2d[]"),
            ahead,
        ],
    );
    let mut harness = field_harness(&robot, field);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 3 objects",
    );
    // Relative to a robot with no pose: not drawn.
    let mut lost = pose_field();
    lost.properties
        .insert("topic".into(), json!("/Sim/nowhere"));
    let mut ahead = Layer::new(
        LayerKind::Objects,
        "/Sim/seenBalls",
        "struct:Translation2d[]",
    );
    ahead.robot_relative = true;
    layers::set_layers(&mut lost.properties, &[ahead]);
    let mut harness = field_harness(&robot, lost);
    labelled_soon(&mut harness, "Field: no robot pose");
}

#[test]
fn cameras_and_a_part_ride_on_the_robot() {
    let robot = Robot::start();
    let out = robot._server.publish::<bool>("/Sim/intakeOut");
    out.set(true);
    let mut field = pose_field();
    field.properties.insert(
        "attachments".into(),
        json!([
            {"kind": "camera", "name": "Side", "x": -0.15, "y": 0.3, "yaw": 90},
            {"kind": "camera", "name": "Back", "x": -0.23, "y": 0.19, "yaw": 180},
            {"kind": "part", "name": "Intake", "x": 0.34, "shown_by": "/Sim/intakeOut"}
        ]),
    );
    let mut harness = field_harness(&robot, field);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 2 cameras; 1 part",
    );
    // Stowed: the intake isn't drawn, the cameras still are.
    out.set(false);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 2 cameras",
    );
}

/// Where the Field's drawing area is on screen (its node, named with the
/// robot's pose).
fn field_area(harness: &Harness) -> Rect {
    harness.get_by_label_contains("Field: robot at").rect()
}

/// Drag with the primary button from `from` to `to`.
fn drag_on(harness: &mut Harness, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for step in 1..=10 {
        harness.hover_at(from + (to - from) * (step as f32 / 10.0));
        harness.step();
    }
    harness.drop_at(to);
    settle(harness);
}

#[test]
fn clicking_the_field_sets_a_target_and_right_click_clears_it() {
    let robot = Robot::start();
    let set = robot
        ._server
        .subscribe::<bool>("/raptaboard/target_set", Default::default());
    let mut field = pose_field();
    field.properties.insert("click_target".into(), json!(true));
    let mut harness = field_harness(&robot, field);
    harness.state_mut().locked = true;
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
    // A click in the middle: the target at the field's center.
    let middle = field_area(&harness).center();
    click_at(
        &mut harness,
        middle,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; target at x 0.00 m, y 0.00 m, facing 0°",
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while set.get() != Some(true) {
        assert!(Instant::now() < deadline, "target_set never became true");
        settle(&mut harness);
    }
    // A drag up the screen: facing +Y.
    drag_on(&mut harness, middle, middle - egui::vec2(0.0, 80.0));
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; target at x 0.00 m, y 0.00 m, facing 90°",
    );
    // Right-click: cleared, and the robot is told so.
    click_at(
        &mut harness,
        middle,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while set.get() != Some(false) {
        assert!(Instant::now() < deadline, "target_set never went false");
        settle(&mut harness);
    }
}

#[test]
fn a_target_goes_out_in_the_widgets_origin() {
    let robot = Robot::start();
    let sent = robot
        ._server
        .subscribe::<Vec<u8>>("/Driver/aim", Default::default());
    let mut field = pose_field();
    field.properties.insert("click_target".into(), json!(true));
    field
        .properties
        .insert("target_topic".into(), json!("/Driver/aim"));
    field
        .properties
        .insert("origin".into(), json!("blue_corner"));
    let mut harness = field_harness(&robot, field);
    harness.state_mut().locked = true;
    let middle = loop {
        if let Some(node) = harness.query_by_label_contains("Field: robot at") {
            break node.rect().center();
        }
        settle(&mut harness);
    };
    click_at(
        &mut harness,
        middle,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    // The field's center in the pre-2027 frame is half its length and
    // width from the blue corner (16.541 by 8.069 m), facing back toward
    // blue.
    let deadline = Instant::now() + Duration::from_secs(10);
    let bytes = loop {
        if let Some(b) = sent.get() {
            break b;
        }
        assert!(Instant::now() < deadline, "no target sent");
        settle(&mut harness);
    };
    let read = |i: usize| f64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap());
    assert!((read(0) - 16.541 / 2.0).abs() < 0.05, "x {}", read(0));
    assert!((read(1) - 8.069 / 2.0).abs() < 0.05, "y {}", read(1));
    assert!(
        (read(2).abs() - std::f64::consts::PI).abs() < 1e-6,
        "heading {}",
        read(2)
    );
}

#[test]
fn a_target_robot_code_sets_shows_too() {
    let robot = Robot::start();
    let aim = robot._server.publish_generic(
        "/raptaboard/target",
        "struct:Pose2d".parse().unwrap(),
        nt4::Properties::new(),
    );
    aim.set(pose_array(&[[3.0, -1.0, std::f64::consts::PI]]))
        .unwrap();
    let flag = robot._server.publish::<bool>("/raptaboard/target_set");
    flag.set(true);
    let mut field = pose_field();
    field.properties.insert("click_target".into(), json!(true));
    let mut harness = field_harness(&robot, field);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; target at x 3.00 m, y -1.00 m, facing 180°",
    );
    // Cleared by the robot: gone.
    flag.set(false);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
}

#[test]
fn a_touchscreen_tap_sets_the_target_where_it_was_not_where_the_mouse_went_back() {
    let robot = Robot::start();
    let mut field = pose_field();
    field.properties.insert("click_target".into(), json!(true));
    let mut harness = field_harness(&robot, field);
    harness.state_mut().locked = true;
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
    let tap = field_area(&harness).center();
    // The mouse was off the Field, below it.
    let mouse = field_area(&harness).center_bottom() + egui::vec2(0.0, 60.0);
    tap_burst(&mut harness, tap, mouse);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; target at x 0.00 m, y 0.00 m, facing 0°",
    );
}

#[test]
fn a_tap_on_the_target_clears_it() {
    let robot = Robot::start();
    let mut field = pose_field();
    field.properties.insert("click_target".into(), json!(true));
    let mut harness = field_harness(&robot, field);
    harness.state_mut().locked = true;
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
    let middle = field_area(&harness).center();
    // The mouse was off the Field, below it.
    let mouse = field_area(&harness).center_bottom() + egui::vec2(0.0, 60.0);
    tap_burst(&mut harness, middle, mouse);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; target at x 0.00 m, y 0.00 m, facing 0°",
    );
    // A tap a little way off the target (within 20 points) clears it.
    tap_burst(&mut harness, middle + egui::vec2(8.0, -6.0), mouse);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°",
    );
    // Farther off, it sets a new one.
    tap_burst(&mut harness, middle, mouse);
    tap_burst(&mut harness, middle + egui::vec2(60.0, 0.0), mouse);
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness
        .query_by_label_contains("; target at x 0.00 m")
        .is_some()
        || harness.query_by_label_contains("; target at").is_none()
    {
        assert!(Instant::now() < deadline, "the target never moved");
        settle(&mut harness);
    }
}

/// A Field on `/Sim/Pose` with a trail, on a first tab, and an empty second
/// tab, which is open. The trail is the longest there is (60 s), so its first
/// points are still there at the end of a test on a slow computer.
fn trail_harness(robot: &Robot) -> Harness {
    let mut field = widget("Field", "/Sim/Pose", "struct:Pose2d", ZERO_RECT);
    field.properties.insert("trail_time".into(), json!(60.0));
    let mut harness = field_harness(robot, field);
    let app = harness.state_mut();
    app.layout.tabs.push(Tab::new("Other"));
    app.current_tab = 1;
    settle(&mut harness);
    harness
}

#[test]
fn the_robots_trail_is_there_after_auto_and_starts_again_at_the_next_enable() {
    let robot = Robot::start();
    let ty = robot._server.publish::<String>("/FMSInfo/.type");
    ty.set("FMSInfo".into());
    let bits = robot._server.publish::<i64>("/FMSInfo/FMSControlData");
    let pose = robot._server.publish_generic(
        "/Sim/Pose",
        "struct:Pose2d".parse().unwrap(),
        nt4::Properties::new(),
    );
    let mut harness = trail_harness(&robot);
    let turn = |harness: &mut Harness, on: bool| {
        // With a DS attached; enabled is teleop.
        bits.set(if on { 0x21 } else { 0x20 });
        let deadline = Instant::now() + Duration::from_secs(10);
        while harness.state().robot.mode.map(|m| m.is_enabled()) != Some(on) {
            assert!(Instant::now() < deadline, "enabled never became {on}");
            settle(harness);
        }
        settle(harness);
    };
    let go = |harness: &mut Harness, x: f64, y: f64| {
        let there = pose_array(&[[x, y, 0.0]]);
        pose.set(there.clone()).unwrap();
        dashboard_has(harness, "/Sim/Pose", there);
        // Longer than a trail's poses are apart.
        std::thread::sleep(Duration::from_millis(60));
        settle(harness);
    };
    let at = |x: f64, y: f64| format!("Field: robot at x {x:.2} m, y {y:.2} m, facing 0°");

    // Disabled: carried about, no trail. Then enabled, with its tab hidden.
    turn(&mut harness, false);
    go(&mut harness, -1.0, 0.0);
    go(&mut harness, 0.0, 0.0);
    turn(&mut harness, true);
    for x in [0.5, 1.0, 1.5] {
        go(&mut harness, x, 0.0);
    }
    harness.state_mut().current_tab = 0;
    labelled_soon(&mut harness, &format!("{}; trail 1.5 m long", at(1.5, 0.0)));
    // A reset pose isn't a line across the field.
    go(&mut harness, -6.0, 2.0);
    labelled_soon(
        &mut harness,
        &format!("{}; trail 1.5 m long", at(-6.0, 2.0)),
    );
    // It stays after a disable, and starts again when enabled.
    turn(&mut harness, false);
    go(&mut harness, -5.5, 2.0);
    labelled_soon(
        &mut harness,
        &format!("{}; trail 1.5 m long", at(-5.5, 2.0)),
    );
    turn(&mut harness, true);
    labelled_soon(&mut harness, &at(-5.5, 2.0));
    go(&mut harness, -5.0, 2.0);
    labelled_soon(
        &mut harness,
        &format!("{}; trail 0.5 m long", at(-5.0, 2.0)),
    );
    // And from its menu.
    menu_of(&mut harness, 0);
    harness.get_by_label("Clear trail").click();
    labelled_soon(&mut harness, &at(-5.0, 2.0));
}

#[test]
fn a_field2d_tables_robot_has_a_trail_too() {
    let robot = Robot::start();
    let ty = robot._server.publish::<String>("/Sim/Field/.type");
    ty.set("Field2d".into());
    let pose = robot._server.publish::<Vec<f64>>("/Sim/Field/Robot");
    pose.set(vec![1.0, 0.0, 0.0]);
    let mut table = widget("Field", "/Sim/Field", "", ZERO_RECT);
    table.properties.remove("data_type");
    table.properties.insert("trail_time".into(), json!(10.0));
    let mut harness = field_harness(&robot, table);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.00 m, y 0.00 m, facing 0°",
    );
    // No Driver Station to say it's enabled: always recorded.
    pose.set(vec![1.5, 0.0, 0.0]);
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 0.00 m, facing 0°; trail 0.5 m long",
    );
}

#[test]
fn pathplanners_path_is_added_with_a_button_before_its_there() {
    use crate::widgets::builtin::field::layers::{LayerKind, layers};
    let robot = Robot::start();
    let mut harness = field_harness(&robot, pose_field());
    let original = harness.state().layout.tabs[0].grid_layout.containers[0].clone();
    harness.state_mut().editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    harness.get_by_label("Add PathPlanner's path").click();
    settle(&mut harness);
    let of = |harness: &Harness| {
        let field = &harness.state().layout.tabs[0].grid_layout.containers[0];
        layers(&field.properties)
    };
    let kinds: Vec<LayerKind> = of(&harness).iter().map(|l| l.kind).collect();
    assert_eq!(kinds, [LayerKind::Path, LayerKind::Robots]);
    // Once is enough.
    harness.get_by_label("Add PathPlanner's path").click();
    settle(&mut harness);
    assert_eq!(of(&harness).len(), 2);
    assert!(harness.query_by_label("Layer 1 line").is_some());

    // As PathPlanner's library sends them, once a path starts.
    let publish = |topic: &str, ty: &str| {
        let ty = ty.parse().unwrap();
        robot
            ._server
            .publish_generic(topic, ty, nt4::Properties::new())
    };
    let path = publish("/PathPlanner/activePath", "struct:Pose2d[]");
    path.set(pose_array(&[[0.0, 0.0, 0.0], [2.0, 1.0, 0.0]]))
        .unwrap();
    let target = publish("/PathPlanner/targetPose", "struct:Pose2d");
    target.set(pose_array(&[[0.5, 0.2, 0.0]])).unwrap();
    labelled_soon(
        &mut harness,
        "Field: robot at x 1.50 m, y 2.50 m, facing 43°; 1 more robot; 1 path",
    );
}
