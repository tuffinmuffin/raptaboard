//! The Driver Station widget's robot state sounds: heard from any tab, from the
//! first Driver Station only, and while the window draws nothing.

// Tests written by Claude.

use super::*;
use crate::sound::{Clip, Tone};
use crate::types::robot_state::Mode;

/// A layout whose open tab has no Driver Station: tab 1 has the first one (its
/// default sounds), tab 2 a second on the other year's table whose teleop
/// sound is a file, which must never play: only the first Driver Station in the
/// layout plays.
fn layout() -> ElasticLayout {
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 384.0,
        height: 256.0,
    };
    let info = |table: &str, extra: serde_json::Value| {
        let mut w = widget("FMSInfo", table, "", at);
        w.properties.remove("data_type");
        for (k, v) in extra.as_object().unwrap() {
            w.properties.insert(k.clone(), v.clone());
        }
        w
    };
    let mut driving = Tab::new("Driving");
    driving.grid_layout.containers = vec![widget("Text Display", "/Test/number", "double", at)];
    let mut first = Tab::new("Robot");
    first.grid_layout.containers = vec![info("/FMSInfo", json!({}))];
    let mut second = Tab::new("Spare");
    second.grid_layout.containers = vec![info(
        "/DriverStation",
        json!({"sound_teleop": "/second.mp3"}),
    )];
    ElasticLayout {
        tabs: vec![driving, first, second],
        ..ElasticLayout::default()
    }
}

/// Wait (without drawing) until the app has played `n` state sounds.
fn sounds_soon(harness: &Harness, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.state().sound.events().len() < n {
        assert!(
            Instant::now() < deadline,
            "{n} sounds, got {:?}; the sound task last read {:?}",
            harness.state().sound.events(),
            harness.state().sound.state_seen()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Step for a while (long enough for a value to arrive and be acted on).
fn wait_a_while(harness: &mut Harness) {
    for _ in 0..20 {
        settle(harness);
    }
}

#[test]
fn state_sounds_play_from_a_closed_tab_without_frames_and_only_for_changes() {
    let robot = Robot::start();
    let table_type = robot._server.publish::<String>("/FMSInfo/.type");
    table_type.set(crate::types::robot_state::TYPE_2026.into());
    let bits = robot._server.publish::<i64>("/FMSInfo/FMSControlData");
    // Disabled, with a DS attached.
    bits.set(0x20);
    let mut harness = harness_for(&robot);
    let app = harness.state_mut();
    app.layout = layout();
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.alert_sound = true;
    // The tree and the e-stop pop-up ask for values of their own; with them
    // off, only the sounds' count (so the wait below means the sound task
    // has seen the state).
    app.tree.shown = false;
    crate::ui::robot_state_view::Look {
        estop_popup: Some(false),
        ..Default::default()
    }
    .write_to(&mut app.layout);
    wait_a_while(&mut harness);
    // The sound task itself has read it disabled: only then is enabling it
    // a change. (Waiting for the dashboard's own copy wasn't enough: on a
    // slow machine the task's first reading could be the enabled one, which
    // is quiet, as at connect.)
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.state().sound.state_seen().map(|s| s.mode) != Some(Mode::Disabled) {
        assert!(
            Instant::now() < deadline,
            "the sound task never saw it disabled"
        );
        settle(&mut harness);
        std::thread::sleep(Duration::from_millis(20));
    }
    // Disabled when it connected: no sound for that.
    assert!(harness.state().sound.events().is_empty());
    // Enabled in teleop, with no frames drawn (a window in the background):
    // the first Driver Station's default, though its tab is closed; never the
    // second one's file.
    bits.set(0x21);
    sounds_soon(&harness, 1);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        harness.state().sound.events(),
        [(Clip::Tone(Tone::GoGoGo), 0.8)]
    );
    // Muted with the bell button: a change plays nothing.
    harness.state_mut().alert_sound = false;
    wait_a_while(&mut harness);
    bits.set(0x20);
    wait_a_while(&mut harness);
    assert_eq!(harness.state().sound.events().len(), 1);
}

/// Give the app's installed sounds `fire 1` and `horn` from the
/// "IT Crowd clips" pack, as installing it would.
fn install_clips(harness: &mut Harness) {
    let files = harness.state().sound.files();
    let mut layers = files.write().unwrap();
    for (name, file) in [
        ("fire 1", "/packs/fan-clips/fire1.mp3"),
        ("horn", "/packs/fan-clips/horn.mp3"),
    ] {
        layers.add(
            name,
            crate::sound::LayeredSound {
                pack: "fan-clips".into(),
                pack_name: "IT Crowd clips".into(),
                path: file.into(),
                installed_at: 1,
            },
        );
    }
}

/// The dropdown named `name` (beside the label of the same text).
fn combo<'h>(harness: &'h Harness, name: &'h str) -> egui_kittest::Node<'h> {
    harness.get_by(|n| {
        n.role() == egui::accesskit::Role::ComboBox && n.label().as_deref() == Some(name)
    })
}

/// Open the dropdown named `name`, and pick `entry` in it.
fn pick_sound(harness: &mut Harness, name: &str, entry: &str) {
    // The dialog scrolls: bring the dropdown into view first.
    combo(harness, name).scroll_to_me();
    settle(harness);
    let combo = combo(harness, name).rect().center();
    click_at(
        harness,
        combo,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    // The list scrolls: bring `entry` into view first.
    harness.get_by_label(entry).scroll_to_me();
    settle(harness);
    harness.get_by_label(entry).click();
    settle(harness);
}

/// The Driver Station's saved sound for test mode.
fn test_sound(harness: &Harness) -> Option<serde_json::Value> {
    harness.state().layout.tabs[1].grid_layout.containers[0]
        .properties
        .get("sound_test")
        .cloned()
}

#[test]
fn the_sound_picker_offers_each_packs_sound_and_the_built_in_one() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let app = harness.state_mut();
    app.layout = layout();
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 1;
    let original = app.layout.tabs[1].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 1,
        index: 0,
        original,
        new: false,
    });
    install_clips(&mut harness);
    settle(&mut harness);
    // Test mode's "danger danger" to the built-in fire 1, ignoring the pack.
    assert_eq!(
        combo(&harness, "Sound: Test").value().as_deref(),
        Some("danger danger")
    );
    pick_sound(&mut harness, "Sound: Test", "    fire 1 (built in)");
    assert_eq!(test_sound(&harness), Some(json!("builtin:fire 1")));
    let plays = |h: &Harness| {
        let w = &h.state().layout.tabs[1].grid_layout.containers[0];
        let clip = crate::widgets::builtin::driver_station::sound_for(
            &w.properties,
            crate::types::robot_state::Event::Test,
        )
        .unwrap();
        clip.playable(&h.state().sound.files().read().unwrap())
    };
    assert_eq!(
        plays(&harness),
        crate::sound::Playable::BuiltIn(Tone::Fire1)
    );
    // Then a sound only the pack has.
    pick_sound(&mut harness, "Sound: Test", "horn");
    assert_eq!(test_sound(&harness), Some(json!("horn")));
    assert_eq!(
        plays(&harness),
        crate::sound::Playable::File("/packs/fan-clips/horn.mp3".into())
    );
    assert!(harness.query_by_label("not installed").is_none());
    // The pack removed: it says so, and plays nothing.
    *harness.state().sound.files().write().unwrap() = Default::default();
    settle(&mut harness);
    assert_eq!(
        combo(&harness, "Sound: Test").value().as_deref(),
        Some("horn (not installed)")
    );
    harness.get_by_label("not installed");
    assert_eq!(plays(&harness), crate::sound::Playable::Nothing);
}

/// A Driver Station on WPILib 2027's table, `/DriverStation`, with its
/// `ControlWord` (`mode` in bits 56-57, enabled 58, DS attached 61) and
/// `OpMode` set.
#[test]
fn a_2027_driver_station_says_no_ds_unknown_modes_and_its_op_mode() {
    let robot = Robot::start();
    let server = &robot._server;
    let table_type = server.publish::<String>("/DriverStation/.type");
    table_type.set(crate::types::robot_state::TYPE_2027.into());
    server.add_schema(
        "struct:ControlWord",
        "structschema",
        b"uint64 opModeHash:56;enum{unknown=0,autonomous=1,teleoperated=2,utility=3} \
          int8 robotMode:2;bool enabled:1;bool eStop:1;bool fmsAttached:1;bool dsAttached:1",
    );
    let control = server.publish_generic(
        "/DriverStation/ControlWord",
        nt4::NtType::Raw,
        nt4::Properties::new(),
    );
    let word = |bits: u64| nt4::Value::Raw(bits.to_le_bytes().to_vec());
    // Connected, but no DS: the robot's there, with nothing driving it.
    control.set(word(0)).unwrap();
    let op_mode = server.publish::<String>("/DriverStation/OpMode");
    op_mode.set(String::new());

    let mut harness = harness_for(&robot);
    let app = harness.state_mut();
    let mut ds = widget(
        "Driver Station",
        "/DriverStation",
        "",
        LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 384.0,
            height: 256.0,
        },
    );
    ds.properties.remove("data_type");
    ds.title = "Robot".into();
    let mut tab = Tab::new("Robot");
    tab.grid_layout.containers = vec![ds];
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = true;
    settle(&mut harness);
    labelled_soon(&mut harness, "Robot: No DS; No match; no DS   no FMS");

    // A DS attaches and enables the robot in teleop, with an op mode.
    control
        .set(word((2 << 56) | (1 << 58) | (1 << 61)))
        .unwrap();
    op_mode.set("Drive".into());
    labelled_soon(
        &mut harness,
        "Robot: Teleop; No match; OpMode: Drive; DS   no FMS",
    );

    // Enabled in a mode the robot doesn't say: not taken for teleop.
    control.set(word((1 << 58) | (1 << 61))).unwrap();
    labelled_soon(
        &mut harness,
        "Robot: Enabled; No match; OpMode: Drive; DS   no FMS",
    );
}
