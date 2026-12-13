//! Deck tabs (`Tab::new_deck`) in layout files.

// Tests written by Claude.

use raptaboard_layout::{ElasticLayout, Tab};
use serde_json::json;

#[test]
fn a_deck_tab_survives_saving_and_opening() {
    let mut layout = ElasticLayout::default();
    layout.tabs.push(Tab::new_deck("Driver deck", "xl"));
    let text = serde_json::to_string(&layout).unwrap();
    let opened: ElasticLayout = serde_json::from_str(&text).unwrap();
    assert_eq!(opened.tabs[2].deck_model(), Some("xl"));
    assert_eq!(opened.tabs[0].deck_model(), None);
    assert_eq!(opened, layout);
}

#[test]
fn a_deck_tab_is_saved_beside_its_grid() {
    let value = serde_json::to_value(Tab::new_deck("Deck", "mk2")).unwrap();
    assert_eq!(value["deck"], json!({"model": "mk2"}));
    assert!(value["grid_layout"].is_object());
}

#[test]
fn other_deck_settings_are_kept_when_the_model_changes() {
    let mut tab: Tab = serde_json::from_value(json!({
        "name": "Deck",
        "grid_layout": {"layouts": [], "containers": []},
        "deck": {"model": "mk2", "brightness": 40}
    }))
    .unwrap();
    tab.set_deck_model("mini");
    assert_eq!(
        serde_json::to_value(&tab).unwrap()["deck"],
        json!({"model": "mini", "brightness": 40})
    );
}

#[test]
fn a_broken_deck_entry_is_not_a_model_and_can_be_fixed() {
    let mut tab: Tab = serde_json::from_value(json!({
        "name": "Odd",
        "grid_layout": {"layouts": [], "containers": []},
        "deck": "mk2"
    }))
    .unwrap();
    assert_eq!(tab.deck_model(), None);
    tab.set_deck_model("neo");
    assert_eq!(tab.deck_model(), Some("neo"));
}
