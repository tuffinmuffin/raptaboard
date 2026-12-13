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
    // The widget at column 4 is off a Mini's 3 columns, in its parking
    // area: it stays put, marked as not on the deck.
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
fn a_widget_dragged_off_the_keys_parks_until_dragged_back() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let mk2 = DeckModel::of("mk2");
    assert!(harness.query_by_label(OFF_DECK).is_none());
    // Into the parking area, just right of the keys: parked there, marked.
    let (from, to) = (at(&harness, 64.0, 64.0), at(&harness, 5.5 * 128.0, 64.0));
    drag_from(&mut harness, from, to);
    assert_eq!(rect_of(&harness, 0), keys(5.0, 0.0, 1.0));
    assert!(harness.query_by_label(OFF_DECK).is_some());
    // Far past the parking area: it stops at its edge, still parked.
    let (from, to) = (
        at(&harness, 5.5 * 128.0, 64.0),
        at(&harness, 1500.0, 1100.0),
    );
    drag_from(&mut harness, from, to);
    let r = rect_of(&harness, 0);
    assert!(mk2.parking().holds(r, 128.0), "{r:?}");
    assert!(!mk2.holds(r, 128.0), "{r:?}");
    // Back onto a key: on the deck again.
    let from = at(&harness, r.x as f32 + 64.0, r.y as f32 + 64.0);
    let to = at(&harness, 1.5 * 128.0, 64.0);
    drag_from(&mut harness, from, to);
    assert_eq!(rect_of(&harness, 0), keys(1.0, 0.0, 1.0));
    assert!(harness.query_by_label(OFF_DECK).is_none());
}

#[test]
fn a_topic_dropped_in_the_parking_area_parks() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mini", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    open(&mut harness, "Test  (");
    let to = at(&harness, 3.5 * 128.0, 2.5 * 128.0);
    drag_row(&mut harness, "count", 0, to);
    let app = harness.state();
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(grid.containers.len(), 2, "it was added");
    let r = grid.containers[1].rect;
    let mini = DeckModel::of("mini");
    assert!(mini.parking().holds(r, 128.0), "{r:?}");
    assert!(!mini.holds(r, 128.0), "{r:?}");
    assert!(harness.query_by_label(OFF_DECK).is_some());
}

#[test]
fn a_deck_tabs_grid_is_its_keys() {
    let robot = Robot::start();
    let harness = deck_harness(&robot, "mk2", &[]);
    let app = harness.state();
    // Widgets added for the user (Add to grid, Duplicate) go on its keys.
    assert_eq!(app.grid.room, (640.0, 384.0));
}
