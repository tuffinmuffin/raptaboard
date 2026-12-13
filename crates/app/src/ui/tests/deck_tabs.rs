//! Deck tabs (`docs/streamdeck.md` A1, A2, A5): adding one from the "+"
//! button's menu, changing its model, and the grid kept to the deck's keys.

// Tests written by Claude.

use super::*;
use crate::deck::model::DeckModel;
use crate::ui::grid_view::OFF_DECK;
use crate::ui::panels::DECK_MARK;

/// A key's rect (one cell) at `column`, `row`, `wide` keys across.
fn keys(column: f64, row: f64, wide: f64) -> LayoutRect {
    LayoutRect {
        x: column * 128.0,
        y: row * 128.0,
        width: wide * 128.0,
        height: 128.0,
    }
}

/// The window with one Deck tab for `model`, holding `widgets` (topic and
/// rect), unlocked.
fn deck_harness(robot: &Robot, model: &str, widgets: &[(&str, LayoutRect)]) -> Harness {
    let mut harness = harness_for(robot);
    let mut tab = Tab::new_deck("Driver deck", model);
    tab.grid_layout.containers = widgets
        .iter()
        .map(|(topic, r)| widget("Text Display", topic, "double", *r))
        .collect();
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = false;
    settle(&mut harness);
    harness
}

/// Widget `index`'s rect on the open tab.
fn rect_of(harness: &Harness, index: usize) -> LayoutRect {
    let app = harness.state();
    app.layout.tabs[app.current_tab].grid_layout.containers[index].rect
}

/// A point `x`, `y` grid pixels from the grid's top left, on screen.
fn at(harness: &Harness, x: f32, y: f32) -> Pos2 {
    harness.state().grid.area.min + egui::vec2(x, y)
}

#[test]
fn the_plus_buttons_menu_adds_a_deck_tab_for_the_model_picked() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    harness.state_mut().locked = false;
    settle(&mut harness);
    let tabs = harness.state().layout.tabs.len();
    let plus = harness.get_by_label("+").rect().center();
    click_at(
        &mut harness,
        plus,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("New Deck tab").hover();
    settle(&mut harness);
    harness.get_by_label(DeckModel::of("xl").name).click();
    settle(&mut harness);
    let app = harness.state();
    assert_eq!(app.layout.tabs.len(), tabs + 1);
    // After the open tab, and open.
    assert_eq!(app.current_tab, 1, "the new tab is open");
    let tab = &app.layout.tabs[1];
    assert_eq!(tab.deck_model(), Some("xl"));
    assert_eq!(tab.name, "Deck");
    // Marked in the tab bar.
    assert!(
        harness
            .query_by_label(&format!("{DECK_MARK} Deck"))
            .is_some()
    );
    // One undo takes it away.
    harness.get_by_label("Undo").click();
    settle(&mut harness);
    assert_eq!(harness.state().layout.tabs.len(), tabs);
}

#[test]
fn a_deck_tabs_menu_changes_its_model() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(4.0, 0.0, 1.0))]);
    let tab = harness
        .get_by_label(&format!("{DECK_MARK} Driver deck"))
        .rect()
        .center();
    click_at(
        &mut harness,
        tab,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("Deck model").hover();
    settle(&mut harness);
    harness.get_by_label(DeckModel::of("mini").name).click();
    settle(&mut harness);
    assert_eq!(harness.state().layout.tabs[0].deck_model(), Some("mini"));
    // The widget at column 4 is off a Mini's 3 columns: it stays put,
    // marked as not on the deck.
    assert_eq!(rect_of(&harness, 0), keys(4.0, 0.0, 1.0));
    assert!(harness.query_by_label(OFF_DECK).is_some());
    // It still drags back onto the keys.
    let from = at(&harness, 4.5 * 128.0, 64.0);
    let to = at(&harness, 1.5 * 128.0, 64.0);
    drag_from(&mut harness, from, to);
    assert_eq!(rect_of(&harness, 0), keys(1.0, 0.0, 1.0));
    assert!(harness.query_by_label(OFF_DECK).is_none());
}

#[test]
fn a_widget_dragged_past_the_deck_stays_on_its_keys() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    assert!(harness.query_by_label(OFF_DECK).is_none());
    // Far right and down, well past the MK.2's 5 by 3 keys.
    let from = at(&harness, 64.0, 64.0);
    let to = at(&harness, 1300.0, 900.0);
    drag_from(&mut harness, from, to);
    let r = rect_of(&harness, 0);
    assert!(DeckModel::of("mk2").holds(r, 128.0), "{r:?}");
    assert_ne!(r, keys(0.0, 0.0, 1.0), "it moved");
    assert!(harness.query_by_label(OFF_DECK).is_none());
}

#[test]
fn a_topic_dropped_past_the_deck_lands_on_a_free_key() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mini", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    open(&mut harness, "Test  (");
    let to = at(&harness, 1200.0, 700.0);
    drag_row(&mut harness, "count", 0, to);
    let app = harness.state();
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(grid.containers.len(), 2, "it was added");
    let r = grid.containers[1].rect;
    assert!(DeckModel::of("mini").holds(r, 128.0), "{r:?}");
    assert!(!r.overlaps(&grid.containers[0].rect));
}

#[test]
fn a_deck_tabs_grid_is_its_keys() {
    let robot = Robot::start();
    let harness = deck_harness(&robot, "mk2", &[]);
    let app = harness.state();
    // New widgets and drags stay within the deck's keys.
    assert_eq!(app.grid.room, (640.0, 384.0));
}
