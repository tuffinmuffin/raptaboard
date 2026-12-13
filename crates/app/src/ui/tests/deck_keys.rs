//! The deck's keys (`docs/streamdeck.md` B1, B3, F1–F3): the layout's Deck
//! tab drawn on a pretend deck while another tab is open, redrawn when a
//! value changes, and sent again after an unplug.

// Tests written by Claude.

use super::*;
use crate::widgets::builtin::boolean_box::{DEFAULT_FALSE_COLOR, DEFAULT_TRUE_COLOR};
use raptaboard_deck::fake::{Fake, FakeUsb, Shared};
use raptaboard_deck::{Deck, Timing};

/// Short times, so the pretend deck is found at once.
const FAST: Timing = Timing {
    scan_every: Duration::from_millis(5),
    listed_every: Duration::from_millis(10),
    elgato_every: Duration::from_millis(5),
    read_timeout: Duration::from_millis(1),
};

/// The app on `robot` with a normal tab (open) and a Deck tab with a Boolean
/// Box on `/Test/enabled` at the first key, and a pretend MK.2 plugged in.
fn app_with_deck(robot: &Robot) -> (DashboardApp, Shared) {
    let mut app = app_for(robot);
    let mut deck_tab = Tab::new_deck("Driver deck", "mk2");
    deck_tab.grid_layout.containers = vec![widget(
        "Boolean Box",
        "/Test/enabled",
        "boolean",
        LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 128.0,
            height: 128.0,
        },
    )];
    app.layout = ElasticLayout {
        tabs: vec![Tab::new("Main"), deck_tab],
        ..ElasticLayout::default()
    };
    app.current_tab = 0;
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

fn rgb(c: egui::Color32) -> [u8; 3] {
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

#[test]
fn with_no_deck_tab_nothing_is_drawn() {
    let robot = Robot::start();
    let (mut app, fake) = app_with_deck(&robot);
    app.layout.tabs.pop();
    let ctx = egui::Context::default();
    run_until(&ctx, &mut app, &robot, |app| app.deck_out_keys().is_some());
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![]);
    }
    assert!(fake.lock().unwrap().set_log.is_empty());
}
