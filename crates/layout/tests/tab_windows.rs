//! A tab popped out into a window of its own: its `"window"` object.

// Tests written by Claude.

use raptaboard_layout::{ElasticLayout, Tab, TabWindow};

#[test]
fn a_tabs_window_survives_saving_and_opening() {
    let mut layout = ElasticLayout::default();
    let at = TabWindow {
        x: Some(-1200.4),
        y: Some(30.6),
        width: 1280.0,
        height: 720.0,
        locked: true,
    };
    layout.tabs[1].set_window(Some(at));
    let text = serde_json::to_string(&layout).unwrap();
    let opened: ElasticLayout = serde_json::from_str(&text).unwrap();
    // Saved in whole points.
    let expected = TabWindow {
        x: Some(-1200.0),
        y: Some(31.0),
        ..at
    };
    assert_eq!(opened.tabs[1].window(), Some(expected));
    assert_eq!(opened.tabs[0].window(), None);
}

#[test]
fn a_window_not_placed_yet_has_only_a_size() {
    let mut tab = Tab::new("Pit");
    tab.set_window(Some(TabWindow {
        x: None,
        y: Some(5.0),
        width: 800.0,
        height: 600.0,
        locked: false,
    }));
    let saved = &tab.extra["window"];
    assert!(saved.get("x").is_none() && saved.get("y").is_none());
    // Unlocked isn't written: only locked.
    assert!(saved.get("locked").is_none());
    assert_eq!(tab.window().map(|w| (w.x, w.width)), Some((None, 800.0)));
}

#[test]
fn a_window_with_no_usable_size_is_ignored() {
    let tab: Tab = serde_json::from_value(serde_json::json!({
        "name": "Pit",
        "grid_layout": {},
        "window": {"x": 10, "y": 10, "width": 0, "height": "big"}
    }))
    .unwrap();
    assert_eq!(tab.window(), None);
    // Its other settings stay when it's put back.
    let mut deck = Tab::new_deck("Deck", "mk2");
    deck.set_window(Some(TabWindow {
        x: None,
        y: None,
        width: 640.0,
        height: 480.0,
        locked: false,
    }));
    deck.set_window(None);
    assert_eq!(deck.deck_model(), Some("mk2"));
    assert!(!deck.extra.contains_key("window"));
}
