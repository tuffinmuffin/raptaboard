//! The deck's keys (`docs/streamdeck.md` B1, B3, C, F1–F3): the layout's
//! Deck tab drawn on a pretend deck while another tab is open, redrawn when
//! a value changes, sent again after an unplug, and its keys' presses
//! written to the server.

// Tests written by Claude.

use super::*;
use crate::widgets::builtin::boolean_box::{DEFAULT_FALSE_COLOR, DEFAULT_TRUE_COLOR};
use raptaboard_deck::fake::{Fake, FakeUsb, Shared};
use raptaboard_deck::{Deck, Press, Timing};
use serde_json::json;

/// Short times, so the pretend deck is found at once.
pub(super) const FAST: Timing = Timing {
    scan_every: Duration::from_millis(5),
    listed_every: Duration::from_millis(10),
    elgato_every: Duration::from_millis(5),
    read_timeout: Duration::from_millis(1),
};

/// The first key, `n` keys across.
fn key_rect(n: f64) -> LayoutRect {
    LayoutRect {
        x: n * 128.0,
        y: 0.0,
        width: 128.0,
        height: 128.0,
    }
}

/// The app on `robot` with a normal tab (open) and a Deck tab with a Boolean
/// Box on `/Test/enabled` at the first key, and a pretend MK.2 plugged in.
fn app_with_deck(robot: &Robot) -> (DashboardApp, Shared) {
    app_with_keys(
        robot,
        vec![widget(
            "Boolean Box",
            "/Test/enabled",
            "boolean",
            key_rect(0.0),
        )],
    )
}

/// The app on `robot` with a normal tab (open) and a Deck tab holding
/// `widgets`, and a pretend MK.2 plugged in.
fn app_with_keys(robot: &Robot, widgets: Vec<WidgetContainer>) -> (DashboardApp, Shared) {
    let mut app = app_for(robot);
    let mut deck_tab = Tab::new_deck("Driver deck", "mk2");
    deck_tab.grid_layout.containers = widgets;
    app.layout = ElasticLayout {
        tabs: vec![Tab::new("Main"), deck_tab],
        ..ElasticLayout::default()
    };
    app.current_tab = 0;
    // No splash first (it has tests of its own, below).
    app.deck_out.splash_for = Duration::ZERO;
    let fake = Fake::shared(true);
    app.use_deck(Deck::start_with(FakeUsb::opener(&fake), FAST, || {}));
    (app, fake)
}

/// The color in the middle of key 0, if the deck shows it yet.
fn key_color(fake: &Shared) -> Option<[u8; 3]> {
    let fake = fake.lock().unwrap();
    let key = fake.shown.first()?.as_ref()?;
    Some(key.get_pixel(36, 40).0)
}

pub(super) fn rgb(c: egui::Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

#[test]
fn the_deck_tab_shows_on_the_deck_and_follows_its_value() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    let ctx = egui::Context::default();
    // Its topic is subscribed though another tab is open: false, then true.
    run_until(&ctx, &mut app, &robot, |_| {
        key_color(&fake) == Some(rgb(DEFAULT_FALSE_COLOR))
    });
    let sent = fake.lock().unwrap().set_log.len();
    // Unchanged, nothing more is sent.
    for _ in 0..10 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fake.lock().unwrap().set_log.len(), sent, "nothing changed");
    robot.enabled.set(true);
    run_until(&ctx, &mut app, &robot, |_| {
        key_color(&fake) == Some(rgb(DEFAULT_TRUE_COLOR))
    });
    // Only the key that changed was sent again.
    let log = fake.lock().unwrap().set_log.clone();
    assert!(log[sent..].iter().all(|&k| k == 0), "{:?}", &log[sent..]);
}

#[test]
fn the_deck_is_drawn_again_after_an_unplug() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| key_color(&fake).is_some());
    fake.lock().unwrap().plugged = false;
    run_until(&ctx, &mut app, &robot, |app| app.deck_out_keys().is_none());
    fake.lock().unwrap().plugged = true;
    run_until(&ctx, &mut app, &robot, |_| {
        let fake = fake.lock().unwrap();
        fake.opened == 2 && fake.shown.first().is_some_and(Option::is_some)
    });
}

#[test]
fn elgatos_app_running_says_so() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    fake.lock().unwrap().elgato = true;
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |app| app.status.contains("Elgato"));
}

/// `widget` with press action `action`.
fn with_action(mut widget: WidgetContainer, action: serde_json::Value) -> WidgetContainer {
    widget
        .properties
        .insert(crate::deck::action::DECK_ACTION.into(), action);
    widget
}

/// Runs frames until the app is connected, the deck is drawn and the
/// dashboard has `topic`'s value.
fn ready(ctx: &egui::Context, app: &mut DashboardApp, robot: &Robot, fake: &Shared, topic: &str) {
    run_until(ctx, app, robot, |app| {
        connected(app)
            && key_color(fake).is_some()
            && app
                .nt
                .client()
                .and_then(|c| c.topic(topic))
                .and_then(|t| t.value)
                .is_some()
    });
}

pub(super) fn press(fake: &Shared, press: Press) {
    fake.lock().unwrap().presses.push_back(press);
}

/// Runs frames until the server has `want` for `/Test/enabled`.
fn server_enabled(ctx: &egui::Context, app: &mut DashboardApp, robot: &Robot, want: bool) {
    run_until(ctx, app, robot, |_| robot.seen_enabled.get() == Some(want));
}

#[test]
fn a_toggle_buttons_key_toggles_its_topic() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_keys(
        &robot,
        vec![widget(
            "Toggle Button",
            "/Test/enabled",
            "boolean",
            key_rect(0.0),
        )],
    );
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/enabled");
    press(&fake, Press::Down(0));
    press(&fake, Press::Up(0));
    server_enabled(&ctx, &mut app, &robot, true);
    // The dashboard has it back before the next press reads it.
    run_until(&ctx, &mut app, &robot, |app| {
        app.nt
            .client()
            .and_then(|c| c.topic("/Test/enabled"))
            .and_then(|t| t.value)
            .map(|v| v.value)
            == Some(nt4::Value::Boolean(true))
    });
    press(&fake, Press::Down(0));
    server_enabled(&ctx, &mut app, &robot, false);
    // A key with nothing on it does nothing.
    press(&fake, Press::Down(7));
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![]);
    }
    assert!(app.status.is_empty(), "{}", app.status);
}

#[test]
fn a_momentary_key_is_true_while_held() {
    let robot = Robot::start();
    let flag = with_action(
        widget("Boolean Box", "/Test/enabled", "boolean", key_rect(1.0)),
        json!({"kind": "momentary"}),
    );
    let (mut app, fake) = app_with_keys(&robot, vec![flag]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/enabled");
    press(&fake, Press::Down(1));
    server_enabled(&ctx, &mut app, &robot, true);
    press(&fake, Press::Up(1));
    server_enabled(&ctx, &mut app, &robot, false);
    // Held when the deck is unplugged: let go.
    press(&fake, Press::Down(1));
    server_enabled(&ctx, &mut app, &robot, true);
    fake.lock().unwrap().plugged = false;
    server_enabled(&ctx, &mut app, &robot, false);
}

#[test]
fn a_cycle_key_writes_another_topic_the_next_value() {
    let robot = Robot::start();
    // A text display of something else, whose key steps the setpoint.
    let key = with_action(
        widget("Text Display", "/Test/number", "double", key_rect(2.0)),
        json!({"kind": "cycle", "topic": "/Test/setpoint", "values": [0, 50, 100]}),
    );
    let (mut app, fake) = app_with_keys(&robot, vec![key]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/setpoint");
    for want in [50.0, 100.0, 0.0] {
        press(&fake, Press::Down(2));
        run_until(&ctx, &mut app, &robot, |app| {
            robot.seen_setpoint.get() == Some(want)
                && app
                    .nt
                    .client()
                    .and_then(|c| c.topic("/Test/setpoint"))
                    .and_then(|t| t.value)
                    .map(|v| v.value)
                    == Some(nt4::Value::Double(want))
        });
    }
}

#[test]
fn a_set_key_publishes_a_new_topic_or_says_why_not() {
    let robot = Robot::start();
    let publishes = with_action(
        widget("Text Display", "/Test/number", "double", key_rect(3.0)),
        json!({"kind": "set", "topic": "/Test/DeckTarget", "value": "Amp", "type": "string"}),
    );
    let fails = with_action(
        widget("Text Display", "/Test/number", "double", key_rect(4.0)),
        json!({"kind": "set", "topic": "/Test/NobodyHasThis", "value": 1}),
    );
    let (mut app, fake) = app_with_keys(&robot, vec![publishes, fails]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/number");
    press(&fake, Press::Down(3));
    run_until(&ctx, &mut app, &robot, |app| {
        app.nt
            .client()
            .and_then(|c| c.topic("/Test/DeckTarget"))
            .and_then(|t| t.value)
            .map(|v| v.value)
            == Some(nt4::Value::String("Amp".into()))
    });
    press(&fake, Press::Down(4));
    run_until(&ctx, &mut app, &robot, |app| {
        app.status.contains("Stream Deck")
    });
    assert!(app.status.contains("NobodyHasThis"), "{}", app.status);
}

#[test]
fn with_no_robot_keys_are_dimmed_and_presses_ignored() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_keys(
        &robot,
        vec![widget(
            "Toggle Button",
            "/Test/enabled",
            "boolean",
            key_rect(0.0),
        )],
    );
    // Nothing listens on port 1.
    app.address.port = 1;
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| key_color(&fake).is_some());
    press(&fake, Press::Down(0));
    for _ in 0..10 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        fake.lock().unwrap().presses.is_empty(),
        "the press was read"
    );
    assert!(app.status.is_empty(), "ignored quietly: {}", app.status);
    // The key's picture is mostly dark.
    let fake = fake.lock().unwrap();
    let key = fake.shown[0].as_ref().unwrap();
    let bright = key
        .pixels()
        .filter(|p| p.0.iter().any(|&c| c > 150))
        .count();
    assert!(bright < 72 * 72 / 10, "{bright} bright pixels");
}

#[test]
fn reconnecting_lets_go_of_momentary_keys_released_while_away() {
    use super::super::deck_out::{KeySource, released_while_away};
    use std::collections::{HashMap, HashSet};
    let momentary: HashSet<String> = ["/a".into(), "/b".into()].into();
    let held: HashMap<(KeySource, u8), String> = [((KeySource::Screen, 3), "/b".to_owned())].into();
    let out = released_while_away(&momentary, &held);
    assert_eq!(out, HashSet::from(["/a".to_owned()]), "/b is still held");
}

#[test]
fn the_deck_keeps_working_with_the_window_hidden() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_keys(
        &robot,
        vec![
            widget("Toggle Button", "/Test/enabled", "boolean", key_rect(0.0)),
            widget("Boolean Box", "/Test/enabled", "boolean", key_rect(1.0)),
        ],
    );
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/enabled");
    // Minimized: eframe runs only the app's logic from now on.
    let mut hidden = RawInput::default();
    hidden
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .minimized = Some(true);
    let _ = ctx.run_ui(hidden, |_| {});
    assert_eq!(ctx.input(|i| i.viewport().visible()), Some(false));
    let tick_until = |app: &mut DashboardApp, done: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            app.deck_tick(&ctx);
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let key1 = |fake: &Shared| {
        let fake = fake.lock().unwrap();
        fake.shown.get(1)?.as_ref().map(|k| k.get_pixel(36, 40).0)
    };
    // A press still reaches the server, and the key next to it follows.
    press(&fake, Press::Down(0));
    tick_until(&mut app, &|| robot.seen_enabled.get() == Some(true));
    tick_until(&mut app, &|| key1(&fake) == Some(rgb(DEFAULT_TRUE_COLOR)));
    // And a change from the robot shows.
    robot.enabled.set(false);
    tick_until(&mut app, &|| key1(&fake) == Some(rgb(DEFAULT_FALSE_COLOR)));
}

/// The app as [`app_with_keys`], plus a second Deck tab, "Pit deck", with
/// a Boolean Box on `/Test/flag`.
fn app_with_two_decks(robot: &Robot, widgets: Vec<WidgetContainer>) -> (DashboardApp, Shared) {
    let (mut app, fake) = app_with_keys(robot, widgets);
    let mut pit = Tab::new_deck("Pit deck", "mk2");
    pit.grid_layout.containers = vec![widget(
        "Boolean Box",
        "/Test/flag",
        "boolean",
        key_rect(0.0),
    )];
    app.layout.tabs.push(pit);
    (app, fake)
}

/// What the server has on the Deck tab choice's topic.
fn chosen_on_server(seen: &nt4::Subscriber<String>) -> Option<String> {
    seen.get()
}

/// The robot writes `name` on the Deck tab topic, once the server's clock
/// has passed the time of the value it has (the dashboard's last answer).
/// NetworkTables drops a value older than the one it holds, and the
/// dashboard stamps its writes with its estimate of the server's clock, a
/// little off on a busy computer: a write right after the answer could look
/// older and be dropped, as with a real robot writing within a few
/// milliseconds of the dashboard.
fn robot_writes(
    ctx: &egui::Context,
    app: &mut DashboardApp,
    robot: &Robot,
    seen: &nt4::Subscriber<String>,
    from_robot: &nt4::Publisher<String>,
    name: &str,
) {
    let last = seen.get_timestamped().map_or(0, |(_, v)| v.server_time_us);
    run_until(ctx, app, robot, |_| robot._server.now_us() > last + 1000);
    from_robot.set(name.into());
}

#[test]
fn the_deck_tab_chosen_is_shown_and_published() {
    use crate::deck::choice::{DEFAULT_TOPIC, DeckChoice};
    let robot = Robot::start();
    let seen = robot
        ._server
        .subscribe::<String>(DEFAULT_TOPIC, Default::default());
    let (mut app, fake) = app_with_two_decks(&robot, Vec::new());
    let ctx = egui::Context::default();
    // The first Deck tab to start with, published by name.
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
    assert_eq!(app.deck_tab(), Some(1));
    app.history = History::new(&app.layout);
    app.select_deck_tab(2);
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Pit deck")
            && key_color(&fake) == Some(rgb(DEFAULT_TRUE_COLOR))
    });
    // Kept in the layout as a setting: undo doesn't change it back.
    assert_eq!(
        DeckChoice::of(&app.layout).active_tab.as_deref(),
        Some("Pit deck")
    );
    assert!(!app.history.can_undo());
    // A name that isn't a Deck tab is refused with a message.
    app.select_deck_tab_named("Main");
    assert!(app.status.contains("no Deck tab named"), "{}", app.status);
    assert_eq!(app.deck_tab(), Some(2));
}

#[test]
fn the_robot_chooses_the_deck_tab_unless_not_followed() {
    use crate::deck::choice::{DEFAULT_TOPIC, DeckChoice};
    let robot = Robot::start();
    let seen = robot
        ._server
        .subscribe::<String>(DEFAULT_TOPIC, Default::default());
    let (mut app, _fake) = app_with_two_decks(&robot, Vec::new());
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
    let from_robot = robot._server.publish::<String>(DEFAULT_TOPIC);
    // By name, and by number counting only Deck tabs.
    robot_writes(&ctx, &mut app, &robot, &seen, &from_robot, "Pit deck");
    run_until(&ctx, &mut app, &robot, |app| app.deck_tab() == Some(2));
    robot_writes(&ctx, &mut app, &robot, &seen, &from_robot, "0");
    run_until(&ctx, &mut app, &robot, |app| app.deck_tab() == Some(1));
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
    // Unknown: nothing changes, a warning names it, and the topic says
    // what's shown again.
    robot_writes(&ctx, &mut app, &robot, &seen, &from_robot, "Auto deck");
    run_until(&ctx, &mut app, &robot, |app| {
        app.deck_out.select.unknown.as_deref() == Some("Auto deck")
    });
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
    assert_eq!(app.deck_tab(), Some(1));
    // Not following: the robot's write is answered with the choice here.
    let mut choice = DeckChoice::of(&app.layout);
    choice.follow_robot = Some(false);
    choice.write_to(&mut app.layout);
    // Wait for the dashboard to have read the robot's write (on the server
    // the answer can replace it before a check would see it).
    robot_writes(&ctx, &mut app, &robot, &seen, &from_robot, "Pit deck");
    run_until(&ctx, &mut app, &robot, |app| {
        app.deck_out.select.seen == Some(nt4::Value::String("Pit deck".into()))
    });
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
    assert_eq!(app.deck_tab(), Some(1));
    // A good choice clears the warning.
    app.select_deck_tab(2);
    assert_eq!(app.deck_out.select.unknown, None);
}

#[test]
fn a_switch_tab_key_shows_another_deck_tab_even_with_no_robot() {
    let robot = Robot::start();
    let key = with_action(
        widget("Text Display", "/Test/number", "double", key_rect(1.0)),
        json!({"kind": "switch_tab", "tab": "Pit deck"}),
    );
    let (mut app, fake) = app_with_two_decks(&robot, vec![key]);
    // Nowhere to connect.
    app.address.port = 1;
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| key_color(&fake).is_some());
    press(&fake, Press::Down(1));
    run_until(&ctx, &mut app, &robot, |app| app.deck_tab() == Some(2));
    press(&fake, Press::Up(1));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    assert_eq!(app.deck_tab(), Some(2));
}

/// How many of key `key`'s pixels on the deck are `color`.
fn key_pixels(fake: &Shared, key: usize, color: egui::Color32) -> usize {
    let fake = fake.lock().unwrap();
    let Some(Some(picture)) = fake.shown.get(key) else {
        return 0;
    };
    picture.pixels().filter(|p| p.0 == rgb(color)).count()
}

#[test]
fn radio_keys_light_the_one_chosen_and_a_press_that_doesnt_take_is_outlined() {
    use crate::deck::keys::{LIT, MISSED};
    let robot = Robot::start();
    let level = |n: f64, value: i64| {
        with_action(
            widget("Text Display", "/Test/level", "int", key_rect(n)),
            json!({"kind": "radio", "value": value}),
        )
    };
    let (mut app, fake) = app_with_keys(&robot, vec![level(0.0, 1), level(1.0, 2), level(2.0, 3)]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/level");
    // Level 0 to start: none lit.
    assert_eq!(key_pixels(&fake, 0, LIT), 0);
    press(&fake, Press::Down(1));
    press(&fake, Press::Up(1));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_level.get() == Some(2) && key_pixels(&fake, 1, LIT) > 300
    });
    assert_eq!(key_pixels(&fake, 0, LIT), 0);
    assert_eq!(key_pixels(&fake, 2, LIT), 0);
    // Taken: no outline once it's checked.
    std::thread::sleep(super::super::deck_out::CONFIRM_WITHIN);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    assert!(app.deck_out.missed.is_empty());
    // Robot code puts it back at once: the press didn't take.
    press(&fake, Press::Down(2));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_level.get() == Some(3)
    });
    robot.level.set(2);
    run_until(&ctx, &mut app, &robot, |_| {
        key_pixels(&fake, 2, MISSED) > 100
    });
    assert!(key_pixels(&fake, 1, LIT) > 300, "still level 2");
    // The outline shows once, then goes.
    run_until(&ctx, &mut app, &robot, |_| {
        key_pixels(&fake, 2, MISSED) == 0
    });
    assert!(app.deck_out.missed.is_empty());
}

#[test]
fn a_groups_radio_keys_press_and_light_as_the_tabs_do() {
    use crate::deck::keys::{LIT, MISSED};
    use crate::widgets::group;
    let robot = Robot::start();
    let (mut app, fake) = app_with_keys(&robot, vec![]);
    // A group on the second to fourth keys, a level a key.
    let mut g = group::new_group(LayoutRect {
        width: 3.0 * 128.0,
        ..key_rect(1.0)
    });
    g.children = (0..3)
        .map(|i| {
            with_action(
                widget("Text Display", "/Test/level", "int", key_rect(i as f64)),
                json!({"kind": "radio", "value": i + 1}),
            )
        })
        .collect();
    let deck_tab = &mut app.layout.tabs[1];
    deck_tab.grid_layout.layouts = vec![g];
    crate::deck::model::fit_key_groups(&mut deck_tab.grid_layout, 128.0);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/level");
    // Key 2 is the group's second widget: level 2.
    press(&fake, Press::Down(2));
    press(&fake, Press::Up(2));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_level.get() == Some(2) && key_pixels(&fake, 2, LIT) > 300
    });
    assert_eq!(key_pixels(&fake, 1, LIT) + key_pixels(&fake, 3, LIT), 0);
    // Key 0, outside the group, is empty: nothing written.
    press(&fake, Press::Down(0));
    // Level 3, put back by robot code at once: its key outlined.
    press(&fake, Press::Down(3));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_level.get() == Some(3)
    });
    robot.level.set(2);
    run_until(&ctx, &mut app, &robot, |_| {
        key_pixels(&fake, 3, MISSED) > 100
    });
    assert_eq!(key_pixels(&fake, 2, MISSED), 0);
}

#[test]
fn writes_waiting_to_be_checked_are_dropped_with_the_connection() {
    let robot = Robot::start();
    let key = with_action(
        widget("Text Display", "/Test/level", "int", key_rect(0.0)),
        json!({"kind": "radio", "value": 4}),
    );
    let (mut app, fake) = app_with_keys(&robot, vec![key]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/level");
    press(&fake, Press::Down(0));
    run_until(&ctx, &mut app, &robot, |app| {
        !app.deck_out.pending.is_empty()
    });
    app.address.port = 1;
    run_until(&ctx, &mut app, &robot, |app| !connected(app));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    assert!(app.deck_out.pending.is_empty());
}

#[test]
fn an_answer_is_stamped_after_the_robot_write_it_answers() {
    use crate::deck::choice::DEFAULT_TOPIC;
    let robot = Robot::start();
    let seen = robot
        ._server
        .subscribe::<String>(DEFAULT_TOPIC, Default::default());
    let (mut app, _fake) = app_with_two_decks(&robot, Vec::new());
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
    // A robot write stamped 2 s ahead: as if this client's estimate of the
    // server's clock were 2 s behind. An answer stamped "now" would look
    // older to the server and be dropped, leaving the topic wrong.
    let from_robot = robot._server.publish::<String>(DEFAULT_TOPIC);
    from_robot.set_at("Auto deck".into(), robot._server.now_us() + 2_000_000);
    run_until(&ctx, &mut app, &robot, |app| {
        app.deck_out.select.unknown.as_deref() == Some("Auto deck")
    });
    run_until(&ctx, &mut app, &robot, |_| {
        chosen_on_server(&seen).as_deref() == Some("Driver deck")
    });
}

/// Runs frames until `done`, for up to 10 s.
fn wait_for(harness: &mut Harness, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out");
        harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_decks_brightness_is_set_at_start_and_from_the_settings_window() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // The saved brightness reaches a deck plugged in later.
    let fake = Fake::shared(false);
    harness.state_mut().set_deck_brightness(40);
    harness
        .state_mut()
        .use_deck(Deck::start_with(FakeUsb::opener(&fake), FAST, || {}));
    fake.lock().unwrap().plugged = true;
    wait_for(&mut harness, || fake.lock().unwrap().brightness == Some(40));
    // ⚙ Settings: the Stream Deck section's slider, turned up a step.
    harness.get_by_label("⚙").click();
    settle(&mut harness);
    harness
        .get_by_role_and_label(egui::accesskit::Role::Slider, "Brightness")
        .focus();
    settle(&mut harness);
    harness.key_press(egui::Key::ArrowRight);
    settle(&mut harness);
    let now = harness.state().deck_out.brightness;
    assert!(now > 40, "{now}");
    wait_for(&mut harness, || {
        fake.lock().unwrap().brightness == Some(now)
    });
    // Kept with the other settings.
    assert_eq!(
        harness.state().current_settings(None).deck_brightness,
        Some(now)
    );
}

/// The color in the middle of key `key` (0 at the top left), if shown yet.
fn key_middle(fake: &Shared, key: usize) -> Option<[u8; 3]> {
    let fake = fake.lock().unwrap();
    let shown = fake.shown.get(key)?.as_ref()?;
    Some(shown.get_pixel(36, 36).0)
}

#[test]
fn the_deck_shows_the_splash_then_its_tab() {
    use crate::deck::splash::BACKGROUND;
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    app.deck_out.splash_for = Duration::from_millis(400);
    let ctx = egui::Context::default();
    // The splash: the icon in the middle keys, its background at the corner.
    run_until(&ctx, &mut app, &robot, |_| {
        key_middle(&fake, 0) == Some(BACKGROUND)
            && key_middle(&fake, 7).is_some_and(|c| c != BACKGROUND)
    });
    // Then the Deck tab, dissolving in from the middle.
    run_until(&ctx, &mut app, &robot, |_| {
        key_color(&fake) == Some(rgb(DEFAULT_FALSE_COLOR))
    });
}

#[test]
fn a_press_during_the_splash_ends_it_and_does_nothing_else() {
    use crate::deck::splash::BACKGROUND;
    let robot = Robot::start();
    let (mut app, fake) = app_with_keys(
        &robot,
        vec![widget(
            "Toggle Button",
            "/Test/enabled",
            "boolean",
            key_rect(0.0),
        )],
    );
    app.deck_out.splash_for = Duration::from_secs(60);
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |a| {
        connected(a) && key_middle(&fake, 0) == Some(BACKGROUND)
    });
    press(&fake, Press::Down(0));
    press(&fake, Press::Up(0));
    // The tab shows long before the minute is up, and nothing was sent.
    run_until(&ctx, &mut app, &robot, |_| {
        key_middle(&fake, 0).is_some_and(|c| c != BACKGROUND)
    });
    assert!(app.deck_out.pending.is_empty(), "the press was sent");
    assert!(app.status.is_empty(), "{}", app.status);
}

#[test]
fn with_no_deck_tab_picked_the_splash_stays() {
    use crate::deck::splash::BACKGROUND;
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    app.deck_out.splash_for = Duration::from_millis(100);
    // Only a normal tab: nothing for the deck to show.
    app.layout.tabs.truncate(1);
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| {
        key_middle(&fake, 0) == Some(BACKGROUND)
            && key_middle(&fake, 7).is_some_and(|c| c != BACKGROUND)
    });
    std::thread::sleep(Duration::from_millis(150));
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    let shown = fake.lock().unwrap().shown.clone();
    for _ in 0..30 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fake.lock().unwrap().shown, shown, "the splash stays still");
}

#[test]
fn with_no_robot_a_sign_fades_in_over_the_keys() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    // Nothing listens on port 1.
    app.address.port = 1;
    let ctx = egui::Context::default();
    // Key 7's middle is under the X's crossing: red as the sign fades in.
    let red =
        |c: [u8; 3]| c[0] > 120 && c[0] > c[1].saturating_mul(2) && c[0] > c[2].saturating_mul(2);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !key_middle(&fake, 7).is_some_and(red) {
        assert!(Instant::now() < deadline, "no sign");
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `widget` with `props` added to its settings.
fn with_props(mut widget: WidgetContainer, props: serde_json::Value) -> WidgetContainer {
    for (k, v) in props.as_object().unwrap() {
        widget.properties.insert(k.clone(), v.clone());
    }
    widget
}

/// The dashboard's value for `topic` now.
fn dashboard_value(app: &DashboardApp, topic: &str) -> Option<nt4::Value> {
    app.nt
        .client()
        .and_then(|c| c.topic(topic))
        .and_then(|t| t.value)
        .map(|v| v.value)
}

#[test]
fn an_enum_key_steps_to_its_next_name_from_the_robots_list() {
    let robot = Robot::start();
    // No action set: an enum's key steps through its names (C7).
    let mode = with_props(
        widget("Enum Dropdown", "/Test/mode", "string", key_rect(0.0)),
        json!({"enum_source": "topic", "options_topic": "/Test/modeOptions"}),
    );
    let auto = with_props(
        widget("Enum Toggle", "/Test/Auto", "", key_rect(1.0)),
        json!({"enum_source": "chooser"}),
    );
    let (mut app, fake) = app_with_keys(&robot, vec![mode, auto]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/modeOptions");
    run_until(&ctx, &mut app, &robot, |app| {
        dashboard_value(app, "/Test/mode").is_some()
            && dashboard_value(app, "/Test/Auto/active").is_some()
    });
    for want in ["Intaking", "Shooting", "Stowed"] {
        press(&fake, Press::Down(0));
        press(&fake, Press::Up(0));
        run_until(&ctx, &mut app, &robot, |app| {
            robot.seen_mode.get().as_deref() == Some(want)
                && dashboard_value(app, "/Test/mode") == Some(nt4::Value::String(want.into()))
        });
    }
    // A chooser's key writes the next option to its `selected`.
    press(&fake, Press::Down(1));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_selected.get().as_deref() == Some("Right")
    });
    assert!(app.status.is_empty(), "{}", app.status);
}

/// A Text Display at the third key whose press sets `/Test/setpoint` to 50
/// and whose long press, held 200 ms, sets it to 100 (C6).
fn long_press_key() -> WidgetContainer {
    let mut key = with_action(
        widget("Text Display", "/Test/number", "double", key_rect(2.0)),
        json!({"kind": "set", "topic": "/Test/setpoint", "value": 50}),
    );
    key.properties.insert(
        crate::deck::action::DECK_LONG_ACTION.into(),
        json!({"kind": "set", "topic": "/Test/setpoint", "value": 100}),
    );
    key.properties
        .insert(crate::deck::action::DECK_HOLD_MS.into(), json!(200));
    key
}

#[test]
fn a_key_with_a_long_press_does_its_press_when_let_go_sooner() {
    let robot = Robot::start();
    // A hold far longer than a slow computer takes between down and up.
    let mut key = long_press_key();
    key.properties
        .insert(crate::deck::action::DECK_HOLD_MS.into(), json!(5000));
    let (mut app, fake) = app_with_keys(&robot, vec![key]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/setpoint");
    press(&fake, Press::Down(2));
    // Held, nothing yet: it waits to see which it is.
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    assert_eq!(robot.seen_setpoint.get(), Some(0.0));
    press(&fake, Press::Up(2));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_setpoint.get() == Some(50.0)
    });
    // Let go, it's no longer held: its long press can't come.
    assert!(app.hold_progress(1).is_empty());
    assert!(app.deck_out.holding.is_empty());
    assert_eq!(robot.seen_setpoint.get(), Some(50.0));
}

#[test]
fn a_key_held_its_hold_time_does_its_long_press_while_still_down() {
    let robot = Robot::start();
    // Long enough to see its ring first on a slow computer.
    let mut key = long_press_key();
    key.properties
        .insert(crate::deck::action::DECK_HOLD_MS.into(), json!(1000));
    let (mut app, fake) = app_with_keys(&robot, vec![key]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/setpoint");
    let down = Instant::now();
    press(&fake, Press::Down(2));
    // The ring shows on the screen's copy while it's held.
    run_until(&ctx, &mut app, &robot, |app| {
        !app.hold_progress(1).is_empty()
    });
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_setpoint.get() == Some(100.0)
    });
    assert!(down.elapsed() >= Duration::from_millis(1000));
    assert!(app.hold_progress(1).is_empty(), "its ring gone once done");
    // Let go: nothing more (not the press).
    press(&fake, Press::Up(2));
    for _ in 0..10 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(robot.seen_setpoint.get(), Some(100.0));
    assert!(app.status.is_empty(), "{}", app.status);
}

#[test]
fn a_long_press_held_as_the_deck_unplugs_does_nothing() {
    let robot = Robot::start();
    // Held long enough that the unplug is seen first, however slow.
    let mut key = long_press_key();
    key.properties
        .insert(crate::deck::action::DECK_HOLD_MS.into(), json!(3000));
    let (mut app, fake) = app_with_keys(&robot, vec![key]);
    let ctx = egui::Context::default();
    ready(&ctx, &mut app, &robot, &fake, "/Test/setpoint");
    press(&fake, Press::Down(2));
    run_until(&ctx, &mut app, &robot, |app| {
        !app.hold_progress(1).is_empty()
    });
    fake.lock().unwrap().plugged = false;
    run_until(&ctx, &mut app, &robot, |app| {
        app.hold_progress(1).is_empty()
    });
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![]);
    }
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![]);
    }
    assert_eq!(robot.seen_setpoint.get(), Some(0.0));
}

/// The app on `robot` with a normal tab (open) and an empty Deck tab named
/// for the tab-test plugin, which fills it, and a pretend MK.2.
fn app_with_plugin_deck(robot: &Robot) -> (DashboardApp, Shared) {
    raptaboard_plugin_host::dev::repo_plugins();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/tab-test");
    crate::plugins::load(&folder).unwrap();
    let (mut app, fake) = app_with_keys(robot, vec![]);
    app.layout.tabs[1].name = "Tab test".into();
    (app, fake)
}

/// The tab-test plugin's summary in the window `ctx`, if it has drawn.
fn plugin_says(ctx: &egui::Context, app: &DashboardApp) -> String {
    app.deck_plugin()
        .and_then(|(ty, widget)| {
            ty.with_latest(ctx, &widget, |l| l.picture.as_ref()?.summary.clone())
        })
        .flatten()
        .unwrap_or_default()
}

/// The size the plugin's newest picture was drawn for.
fn plugin_size(ctx: &egui::Context, app: &DashboardApp) -> (f32, f32) {
    app.deck_plugin()
        .and_then(|(ty, widget)| ty.with_latest(ctx, &widget, |l| l.picture_size))
        .unwrap_or_default()
}

/// Whether the deck shows the plugin's dark blue frame on its second or
/// fourth key (a tall tab's picture has black either side, on the first and
/// last): its square covers one of them at most.
fn shows_plugin(fake: &Shared) -> bool {
    let fake = fake.lock().unwrap();
    [1, 3].iter().any(|&k| {
        fake.shown
            .get(k)
            .and_then(Option::as_ref)
            .is_some_and(|key| key.get_pixel(36, 40).0 == [10, 20, 60])
    })
}

#[test]
fn a_plugins_deck_tab_plays_on_the_deck_and_gets_its_keys() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_plugin_deck(&robot);
    let ctx = egui::Context::default();
    // Drawn for the deck, at its size, while another tab is open, and moving.
    run_until(&ctx, &mut app, &robot, |_| shows_plugin(&fake));
    assert_eq!(plugin_size(&ctx, &app), (360.0, 216.0));
    let sent = fake.lock().unwrap().set_log.len();
    run_until(&ctx, &mut app, &robot, |_| {
        fake.lock().unwrap().set_log.len() > sent + 10
    });
    // Its keys reach the plugin, though it doesn't have the keyboard.
    press(&fake, Press::Down(7));
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_says(&ctx, app).ends_with("Keys: 1, deck key 2,1")
    });
    // And when it's let go.
    press(&fake, Press::Up(7));
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_says(&ctx, app).ends_with("Keys: 1")
    });
    // Unplugged with a key held: let go too.
    press(&fake, Press::Down(0));
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_says(&ctx, app).ends_with("Keys: 2, deck key 0,0")
    });
    fake.lock().unwrap().plugged = false;
    run_until(&ctx, &mut app, &robot, |app| app.deck_out_keys().is_none());
    fake.lock().unwrap().plugged = true;
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_says(&ctx, app).ends_with("Keys: 2")
    });
}

#[test]
fn a_plugin_on_the_screen_and_the_deck_is_one_game_at_the_screens_size() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_plugin_deck(&robot);
    app.current_tab = 1;
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| shows_plugin(&fake));
    // The tab's size, not the deck's, and it stays that.
    for _ in 0..20 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
        assert!(plugin_size(&ctx, &app).0 > 500.0, "drawn for the tab");
    }
    press(&fake, Press::Down(14));
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_says(&ctx, app).ends_with("Keys: 1, deck key 4,2")
    });
    // The window opens another tab: the game goes on, at the deck's size.
    app.current_tab = 0;
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_size(&ctx, app) == (360.0, 216.0)
    });
    assert!(plugin_says(&ctx, &app).contains("Keys: 1"), "the same game");
}

#[test]
fn a_plugins_deck_tab_plays_with_no_robot() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_plugin_deck(&robot);
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |app| {
        connected(app) && shows_plugin(&fake)
    });
    app.address.port = 1;
    run_until(&ctx, &mut app, &robot, |app| !app.nt_connected());
    // No sign over it, and its keys work.
    let shown = Instant::now() + Duration::from_millis(500);
    run_until(&ctx, &mut app, &robot, |_| Instant::now() > shown);
    assert!(shows_plugin(&fake), "not dimmed");
    press(&fake, Press::Down(3));
    run_until(&ctx, &mut app, &robot, |app| {
        plugin_says(&ctx, app).ends_with("Keys: 1, deck key 3,0")
    });
}

#[test]
fn the_splash_is_left_on_the_deck_when_raptaboard_closes() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |_| {
        key_color(&fake) == Some(rgb(DEFAULT_FALSE_COLOR))
    });
    drop(app);
    use crate::deck::splash::{SPLASH_S, splash};
    let keys = raptaboard_deck::Grid::of(raptaboard_deck::Kind::Mk2);
    let want = raptaboard_deck::tiles(&splash(keys, SPLASH_S), keys);
    let fake = fake.lock().unwrap();
    assert!(
        want.iter()
            .eq(fake.shown.iter().map(|k| k.as_ref().unwrap()))
    );
}

/// Loads the deck-picker plugin (the book's Stream Deck guide's): each key
/// it covers writes its number to the widget's topic.
fn load_deck_picker() {
    raptaboard_plugin_host::dev::repo_plugins();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/deck-picker");
    crate::plugins::load(&folder).unwrap();
}

/// A deck-picker on `/Test/setpoint`, its top left on key (`column`, `row`).
fn picker(column: f64, row: f64, wide: f64, high: f64) -> WidgetContainer {
    let rect = LayoutRect {
        x: column * 128.0,
        y: row * 128.0,
        width: wide * 128.0,
        height: high * 128.0,
    };
    widget("plugin:deck-picker", "/Test/setpoint", "double", rect)
}

/// Runs frames until key 0's Boolean Box and the picker's key `key` are
/// drawn on the deck.
fn picker_ready(
    ctx: &egui::Context,
    app: &mut DashboardApp,
    robot: &Robot,
    fake: &Shared,
    key: usize,
) {
    ready(ctx, app, robot, fake, "/Test/setpoint");
    run_until(ctx, app, robot, |_| {
        key_pixels(fake, key, PICKER_UNLIT) > 500 || key_pixels(fake, key, PICKER_LIT) > 500
    });
}

/// The deck-picker's colors.
const PICKER_LIT: egui::Color32 = egui::Color32::from_rgb(60, 210, 100);
const PICKER_UNLIT: egui::Color32 = egui::Color32::from_rgb(45, 48, 56);

/// Presses and lets go of the deck's `key`, until the server has `want` for
/// the setpoint.
fn picks(
    ctx: &egui::Context,
    app: &mut DashboardApp,
    robot: &Robot,
    fake: &Shared,
    key: u8,
    want: f64,
) {
    press(fake, Press::Down(key));
    press(fake, Press::Up(key));
    run_until(ctx, app, robot, |_| robot.seen_setpoint.get() == Some(want));
}

#[test]
fn a_plugin_widgets_keys_are_counted_from_its_own_corner() {
    load_deck_picker();
    let robot = Robot::start();
    let flag = widget("Boolean Box", "/Test/enabled", "boolean", key_rect(0.0));
    // Two keys by two, from the deck's third key across and second down; and
    // one of one key at the bottom left.
    let (mut app, fake) = app_with_keys(
        &robot,
        vec![flag, picker(2.0, 1.0, 2.0, 2.0), picker(0.0, 2.0, 1.0, 1.0)],
    );
    let ctx = egui::Context::default();
    picker_ready(&ctx, &mut app, &robot, &fake, 7);
    // Its picture is the whole of its keys, so each key's part is that key:
    // no title bar, and no key's box runs onto the next.
    let two_by_two = app.layout.tabs[1].grid_layout.containers[1].clone();
    let size = crate::plugins::find("plugin:deck-picker")
        .unwrap()
        .with_latest(&ctx, &two_by_two, |l| l.picture_size);
    assert_eq!(size, Some((256.0, 256.0)));
    let box_on = |key| key_pixels(&fake, key, PICKER_UNLIT).max(key_pixels(&fake, key, PICKER_LIT));
    let boxes = [7, 8, 12, 13].map(box_on);
    assert!(
        boxes.iter().all(|n| n.abs_diff(boxes[0]) < 400),
        "{boxes:?}"
    );
    // Another tab is open: what the deck's copy publishes still goes.
    for (key, want) in [(8, 1.0), (12, 2.0), (13, 3.0), (7, 0.0)] {
        picks(&ctx, &mut app, &robot, &fake, key, want);
    }
    // The key picked is lit, on the deck.
    picks(&ctx, &mut app, &robot, &fake, 13, 3.0);
    run_until(&ctx, &mut app, &robot, |_| {
        key_pixels(&fake, 13, PICKER_LIT) > 500 && key_pixels(&fake, 7, PICKER_LIT) == 0
    });
    // One key is always its first.
    picks(&ctx, &mut app, &robot, &fake, 10, 0.0);
    // With the Deck tab open the window's copy is the deck's too.
    app.current_tab = 1;
    for (key, want) in [(8, 1.0), (13, 3.0)] {
        picks(&ctx, &mut app, &robot, &fake, key, want);
    }
    run_until(&ctx, &mut app, &robot, |_| {
        key_pixels(&fake, 13, PICKER_LIT) > 500
    });
}

#[test]
fn a_plugin_widget_can_have_a_long_press_beside_its_own_keys() {
    load_deck_picker();
    let robot = Robot::start();
    let flag = widget("Boolean Box", "/Test/enabled", "boolean", key_rect(0.0));
    let held = with_props(
        picker(1.0, 0.0, 2.0, 1.0),
        json!({
            "deck_long_action": {"kind": "set", "topic": "/Test/setpoint", "value": 42},
            "deck_hold_ms": 300,
        }),
    );
    let (mut app, fake) = app_with_keys(&robot, vec![flag, held]);
    let ctx = egui::Context::default();
    picker_ready(&ctx, &mut app, &robot, &fake, 2);
    // Let go sooner: the plugin's, down and up at once.
    picks(&ctx, &mut app, &robot, &fake, 2, 1.0);
    assert!(app.deck_out.plugin_keys.is_empty(), "let go");
    // Held: the long press, and nothing for the plugin.
    press(&fake, Press::Down(1));
    run_until(&ctx, &mut app, &robot, |_| {
        robot.seen_setpoint.get() == Some(42.0)
    });
    press(&fake, Press::Up(1));
    for _ in 0..10 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(robot.seen_setpoint.get(), Some(42.0));
}

#[test]
fn a_plugin_widgets_key_is_let_go_when_the_deck_unplugs() {
    load_deck_picker();
    let robot = Robot::start();
    let flag = widget("Boolean Box", "/Test/enabled", "boolean", key_rect(0.0));
    let (mut app, fake) = app_with_keys(&robot, vec![flag, picker(1.0, 0.0, 1.0, 1.0)]);
    let ctx = egui::Context::default();
    picker_ready(&ctx, &mut app, &robot, &fake, 1);
    press(&fake, Press::Down(1));
    run_until(&ctx, &mut app, &robot, |app| {
        !app.deck_out.plugin_keys.is_empty()
    });
    fake.lock().unwrap().plugged = false;
    run_until(&ctx, &mut app, &robot, |app| {
        app.deck_out_keys().is_none() && app.deck_out.plugin_keys.is_empty()
    });
}

#[test]
fn a_plugin_widget_is_told_its_keys_only_on_a_deck_tab() {
    load_deck_picker();
    let robot = Robot::start();
    let (mut app, _fake) = app_with_keys(&robot, vec![picker(0.0, 0.0, 2.0, 2.0)]);
    let ctx = egui::Context::default();
    let told = |app: &DashboardApp, tab: usize| {
        app.layout.tabs[tab].grid_layout.containers[0]
            .properties
            .get(raptaboard_plugin_host::DECK_KEYS)
            .cloned()
    };
    frame(&ctx, &mut app, vec![]);
    assert_eq!(told(&app, 1), Some(json!("2x2")));
    // Being told is no edit: nothing to undo.
    app.history = History::new(&app.layout);
    app.layout.tabs[1].grid_layout.containers[0]
        .properties
        .remove(raptaboard_plugin_host::DECK_KEYS);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(told(&app, 1), Some(json!("2x2")));
    assert!(!app.history.can_undo());
    // Made one key wide.
    app.layout.tabs[1].grid_layout.containers[0].rect.width = 128.0;
    frame(&ctx, &mut app, vec![]);
    assert_eq!(told(&app, 1), Some(json!("1x2")));
    // Moved to a normal tab.
    let moved = app.layout.tabs[1].grid_layout.containers.remove(0);
    app.layout.tabs[0].grid_layout.containers.push(moved);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(told(&app, 0), None);
}

/// Makes the picture in the book's Stream Deck plugin guide: deck-pickers
/// of three sizes on a pretend MK.2.
#[test]
#[ignore = "makes book/src/images/plugins/deck-picker.png: run with --ignored"]
fn record_deck_picker_picture() {
    load_deck_picker();
    let robot = Robot::start();
    let named = |w, names: &str| with_props(w, json!({ "names": names }));
    let (mut app, fake) = app_with_keys(
        &robot,
        vec![
            named(picker(0.0, 0.0, 3.0, 1.0), "Low, Mid, High"),
            picker(3.0, 0.0, 2.0, 2.0),
            named(picker(0.0, 2.0, 1.0, 1.0), "Home"),
        ],
    );
    let ctx = egui::Context::default();
    picker_ready(&ctx, &mut app, &robot, &fake, 1);
    picks(&ctx, &mut app, &robot, &fake, 1, 1.0);
    run_until(&ctx, &mut app, &robot, |_| {
        key_pixels(&fake, 1, PICKER_LIT) > 500 && key_pixels(&fake, 4, PICKER_LIT) > 500
    });
    let to = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../book/src/images/plugins/deck-picker.png");
    deck_picture(&fake).save(to).unwrap();
}

/// What an MK.2 shows, its keys apart as on the real one.
pub(super) fn deck_picture(fake: &Shared) -> image::RgbImage {
    const GAP: u32 = 16;
    let step = 72 + GAP;
    let mut out = image::RgbImage::from_pixel(5 * step + GAP, 3 * step + GAP, image::Rgb([24; 3]));
    for (k, key) in fake.lock().unwrap().shown.iter().enumerate() {
        let blank = image::RgbImage::new(72, 72);
        let (x, y) = (k as u32 % 5 * step + GAP, k as u32 / 5 * step + GAP);
        image::imageops::replace(&mut out, key.as_ref().unwrap_or(&blank), x.into(), y.into());
    }
    out
}
