//! The deck-picker plugin with the harness, on a Stream Deck's keys.

// Tests written by Claude.

#![cfg(not(target_arch = "wasm32"))]

use raptaboard_plugin_test::{Harness, NtValue};

// ANCHOR: test
#[test]
fn a_press_writes_its_keys_number() {
    let mut w = Harness::build(env!("CARGO_MANIFEST_DIR"));
    // Two keys by two, showing 1.
    w.property("names", "Low, Mid, High")
        .on_deck(2, 2)
        .set("", 1i64);
    let drawn = w.render();
    assert_eq!(drawn.summary(), Some("Picked Mid"));
    assert!(drawn.has_text("High") && drawn.has_text("3"));
    // The bottom left key is its third: number 2.
    w.press(0, 1).let_go(0, 1);
    assert_eq!(w.take_published(), [(String::new(), NtValue::Int(2))]);
}
// ANCHOR_END: test

#[test]
fn one_key_is_only_ever_its_first() {
    let mut w = Harness::build(env!("CARGO_MANIFEST_DIR"));
    w.on_deck(1, 1).set("", 5i64);
    assert_eq!(w.render().texts(), ["0"]);
    w.press(0, 0);
    assert_eq!(w.take_published(), [(String::new(), NtValue::Int(0))]);
}

#[test]
fn off_a_deck_it_says_where_it_goes() {
    let mut w = Harness::build(env!("CARGO_MANIFEST_DIR"));
    assert!(w.render().has_text("Put me on a Deck tab"));
}
