//! The Camera Stream widget on a pretend camera, listed as WPILib's camera
//! server lists one.

// Tests written by Claude.

use super::*;
use crate::cameras::tests::FakeCamera;
use std::sync::atomic::Ordering;

const TABLE: &str = "/CameraPublisher/Front";

/// What the camera server publishes for `camera`.
fn list_camera(robot: &Robot, camera: &FakeCamera) -> Vec<Publisher<Vec<String>>> {
    let list = |name: &str, value: String| {
        let p = robot
            ._server
            .publish::<Vec<String>>(&format!("{TABLE}/{name}"));
        p.set(vec![value]);
        p
    };
    vec![
        list("streams", format!("mjpg:{}", camera.address("127.0.0.1"))),
        list("modes", "800x600 MJPEG 30 fps".into()),
    ]
}

/// A locked window with the camera on the first tab and nothing on the
/// second.
fn camera_harness(robot: &Robot, props: serde_json::Value) -> Harness {
    let mut harness = harness_for(robot);
    let app = harness.state_mut();
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 512.0,
        height: 384.0,
    };
    let mut camera = widget("Camera Stream", TABLE, "", at);
    camera.properties.remove("data_type");
    camera.title = "Front".into();
    for (key, value) in props.as_object().unwrap() {
        camera.properties.insert(key.clone(), value.clone());
    }
    let mut tab = Tab::new("Camera");
    tab.grid_layout.containers = vec![camera];
    app.layout = ElasticLayout {
        tabs: vec![tab, Tab::new("Empty")],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = true;
    settle(&mut harness);
    harness
}

/// Draw frames until `done`.
fn until(harness: &mut Harness, what: &str, done: impl Fn(&Harness) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(harness) {
        assert!(Instant::now() < deadline, "{what}");
        settle(harness);
    }
}

#[test]
fn a_camera_on_a_hidden_tab_isnt_streaming() {
    let robot = Robot::start();
    let camera = FakeCamera::start("Front");
    let _listed = list_camera(&robot, &camera);
    let mut harness = camera_harness(&robot, json!({}));
    labelled_soon(&mut harness, "Front: live, 64 by 48");
    assert_eq!(camera.open(), 1);

    harness.state_mut().current_tab = 1;
    until(&mut harness, "the stream closes", |_| camera.open() == 0);
    let asked = camera.asked.lock().unwrap().len();
    for _ in 0..5 {
        settle(&mut harness);
    }
    assert_eq!(
        camera.asked.lock().unwrap().len(),
        asked,
        "and stays closed"
    );

    harness.state_mut().current_tab = 0;
    labelled_soon(&mut harness, "Front: live, 64 by 48");
    assert_eq!(camera.open(), 1);
}

#[test]
fn a_tap_on_the_picture_switches_to_the_low_rate_and_back() {
    let robot = Robot::start();
    let camera = FakeCamera::start("Front");
    let _listed = list_camera(&robot, &camera);
    let props = json!({"tap_low_rate": true, "low_fps": 8});
    let mut harness = camera_harness(&robot, props);
    labelled_soon(&mut harness, "Front: live, 64 by 48");
    // The tag shows without the pointer over the picture.
    labelled_soon(&mut harness, "Low rate");
    let middle = card_on_screen(&harness, 0).center();
    let away = card_on_screen(&harness, 0).right_bottom() + egui::vec2(80.0, 40.0);
    let before = harness.state().layout.clone();
    tap_burst(&mut harness, middle, away);
    // The pretend camera sends smaller pictures when asked for a rate.
    labelled_soon(&mut harness, "Front: live, 32 by 24");
    let last = camera.asked.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last, "/?action=stream&fps=8");
    assert_eq!(harness.state().layout, before, "the layout isn't changed");

    // The tag itself works too.
    let tag = harness.get_by_label("Low rate").rect().center();
    click_at(
        &mut harness,
        tag,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    labelled_soon(&mut harness, "Front: live, 64 by 48");
}

#[test]
fn a_tap_does_nothing_unless_turned_on_and_locked() {
    let robot = Robot::start();
    let camera = FakeCamera::start("Front");
    let _listed = list_camera(&robot, &camera);
    for (props, locked) in [(json!({}), true), (json!({"tap_low_rate": true}), false)] {
        let mut harness = camera_harness(&robot, props);
        harness.state_mut().locked = locked;
        labelled_soon(&mut harness, "Front: live, 64 by 48");
        assert_eq!(harness.query_by_label("Low rate").is_some(), !locked);
        let middle = card_on_screen(&harness, 0).center();
        click_at(
            &mut harness,
            middle,
            egui::PointerButton::Primary,
            Modifiers::NONE,
        );
        // Longer than a new way of asking takes to be used.
        let since = Instant::now();
        while since.elapsed() < Duration::from_millis(600) {
            settle(&mut harness);
        }
        let asked = camera.asked.lock().unwrap().clone();
        assert!(asked.iter().all(|path| !path.contains("fps=")), "{asked:?}");
    }
}

#[test]
fn a_picture_that_stopped_says_so() {
    let robot = Robot::start();
    let camera = FakeCamera::start("Front");
    let _listed = list_camera(&robot, &camera);
    let mut harness = camera_harness(&robot, json!({}));
    labelled_soon(&mut harness, "Front: live, 64 by 48");
    camera.sending.store(false, Ordering::Relaxed);
    labelled_soon(&mut harness, "Front: No new picture for 1 s");
    camera.sending.store(true, Ordering::Relaxed);
    labelled_soon(&mut harness, "Front: live, 64 by 48");
}

#[test]
fn a_camera_drags_from_the_tree_as_a_camera_stream() {
    let robot = Robot::start();
    let camera = FakeCamera::start("Front");
    let _listed = list_camera(&robot, &camera);
    let mut harness = harness_for(&robot);
    harness.state_mut().locked = false;
    open(&mut harness, "CameraPublisher  (");
    let to = harness.state().grid.area.min + egui::vec2(300.0, 300.0);
    drag_row(&mut harness, "Front", 0, to);
    let app = harness.state();
    let made = app.layout.tabs[app.current_tab]
        .grid_layout
        .containers
        .iter()
        .find(|w| w.topic() == Some(TABLE))
        .expect("a widget on the camera's table");
    assert_eq!(made.widget_type, "Camera Stream");
}

#[test]
fn a_camera_never_listed_says_no_camera() {
    let robot = Robot::start();
    let mut harness = camera_harness(&robot, json!({}));
    labelled_soon(&mut harness, "Front: no camera");
}
