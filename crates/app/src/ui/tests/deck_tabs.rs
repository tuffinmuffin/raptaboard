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

#[test]
fn a_deck_tab_widgets_settings_set_its_key_press() {
    use crate::deck::action::{DECK_ACTION, KeyAction, Kind};
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let open_settings = |harness: &mut Harness| {
        let app = harness.state_mut();
        let original = app.layout.tabs[app.current_tab].grid_layout.containers[0].clone();
        app.editing = Some(Editing::Widget {
            tab: app.current_tab,
            index: 0,
            original,
            new: false,
        });
        settle(harness);
    };
    open_settings(&mut harness);
    settings_page(&mut harness, "Deck key");
    assert!(harness.query_by_label("Key press").is_some());
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Cycle through values").click();
    settle(&mut harness);
    let saved = |h: &Harness| {
        KeyAction::of(&h.state().layout.tabs[0].grid_layout.containers[0]).map(|a| a.kind)
    };
    assert!(matches!(saved(&harness), Some(Kind::Cycle { .. })));
    // Its rows show: the values and turning back.
    assert!(harness.query_by_label("Values").is_some());
    harness.get_by_label("Turn back at the ends").click();
    settle(&mut harness);
    assert!(matches!(
        saved(&harness),
        Some(Kind::Cycle {
            ping_pong: true,
            ..
        })
    ));
    // A set value, typed, published as text if nobody has the topic.
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Set a value").click();
    settle(&mut harness);
    harness.get_by_label("Value to write").focus();
    harness.get_by_label("Value to write").type_text("Amp");
    settle(&mut harness);
    harness.get_by_label("If it doesn't exist").click();
    settle(&mut harness);
    harness.get_by_label("publish it as string").click();
    settle(&mut harness);
    let action = KeyAction::of(&harness.state().layout.tabs[0].grid_layout.containers[0]).unwrap();
    assert_eq!(action.nt_type.as_deref(), Some("string"));
    assert!(
        matches!(action.kind, Kind::Set(nt4::Value::String(ref s)) if s.ends_with("Amp")),
        "{action:?}"
    );
    // Another topic, typed.
    harness.get_by_label("Writes to").focus();
    harness.get_by_label("Writes to").type_text("/Test/other");
    settle(&mut harness);
    let action = KeyAction::of(&harness.state().layout.tabs[0].grid_layout.containers[0]).unwrap();
    assert_eq!(action.topic.as_deref(), Some("/Test/other"));
    // Or picked from the server's, sorted by name: the first is shown
    // without scrolling.
    let mut topics = harness.state().topic_list();
    topics.sort();
    let (first, ty) = topics.first().cloned().expect("the server's topics");
    harness.get_by_label("Pick a topic").click();
    settle(&mut harness);
    harness.get_by_label(&format!("{first}  ({ty})")).click();
    settle(&mut harness);
    let action = KeyAction::of(&harness.state().layout.tabs[0].grid_layout.containers[0]).unwrap();
    assert_eq!(action.topic, Some(first.clone()));
    // A long list is filtered by typing, as the tree is: the last topic,
    // past the list's scrolling, typed in capitals and picked with Enter.
    let (last, _) = topics.last().cloned().unwrap();
    let part = last.to_uppercase();
    harness.get_by_label("Pick a topic").click();
    settle(&mut harness);
    harness.get_by_label("Filter topics").type_text(&part);
    settle(&mut harness);
    assert!(
        harness
            .query_by_label(&format!("{first}  ({ty})"))
            .is_none()
    );
    assert!(harness.query_by_label_contains(&last).is_some(), "{last}");
    harness.key_press(egui::Key::Enter);
    settle(&mut harness);
    let action = KeyAction::of(&harness.state().layout.tabs[0].grid_layout.containers[0]).unwrap();
    assert_eq!(action.topic, Some(last));
    assert!(harness.query_by_label("Filter topics").is_none(), "closed");
    // A step shows its three numbers.
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Step up or down").click();
    settle(&mut harness);
    for row in ["Step by", "Lowest", "Highest"] {
        assert!(harness.query_by_label(row).is_some(), "{row}");
    }
    assert!(matches!(saved(&harness), Some(Kind::Step { .. })));
    // Back to nothing: the setting goes.
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Nothing").click();
    settle(&mut harness);
    let props = &harness.state().layout.tabs[0].grid_layout.containers[0].properties;
    assert!(!props.contains_key(DECK_ACTION));
    harness.get_by_label("Done").click();
    settle(&mut harness);

    // A normal tab's widgets have no key.
    harness.state_mut().layout.tabs[0].extra.clear();
    open_settings(&mut harness);
    assert!(harness.query_by_label("Key press").is_none());
}

#[test]
fn a_toggles_default_press_can_be_turned_off() {
    use crate::deck::action::KeyAction;
    let mut props = serde_json::Map::new();
    let toggle =
        |p: &serde_json::Map<String, serde_json::Value>| KeyAction::for_type("Toggle Button", p);
    assert!(toggle(&props).is_some(), "toggles by default");
    props.insert(
        crate::deck::action::DECK_ACTION.into(),
        serde_json::json!({"kind": "none"}),
    );
    assert_eq!(toggle(&props), None);
}

#[test]
fn preview_locked_draws_the_grid_locked_while_a_dialog_is_open() {
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    // On a Deck tab it starts on, as the keys look locked.
    assert!(harness.state().looks_locked());
    assert!(!harness.state().locked, "only the look changes");
    harness.get_by_label("Preview").click();
    settle(&mut harness);
    assert!(!harness.state().looks_locked());
    harness.get_by_label("Preview").click();
    settle(&mut harness);
    harness.get_by_label("Done").click();
    settle(&mut harness);
    // Closed, the grid is drawn unlocked again; the choice is kept.
    assert!(!harness.state().looks_locked());
    assert!(harness.state().preview_locked_deck);

    // On a normal tab it starts off.
    harness.state_mut().layout.tabs[0].extra.clear();
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    assert!(!harness.state().looks_locked());
    harness.get_by_label("Preview").click();
    settle(&mut harness);
    assert!(harness.state().looks_locked());
}

#[test]
fn the_top_bars_deck_dropdown_picks_the_deck_tab_and_follow_robot() {
    use crate::deck::choice::DeckChoice;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    harness
        .state_mut()
        .layout
        .tabs
        .push(Tab::new_deck("Pit deck", "mini"));
    settle(&mut harness);
    assert_eq!(harness.state().deck_tab(), Some(0));
    harness.get_by_label("Deck:").click();
    settle(&mut harness);
    // The tab bar has the name too; the dropdown's item is the last.
    harness.get_all_by_label("Pit deck").last().unwrap().click();
    settle(&mut harness);
    assert_eq!(harness.state().deck_tab(), Some(1));
    harness.get_by_label("Follow robot").click();
    settle(&mut harness);
    let choice = DeckChoice::of(&harness.state().layout);
    assert_eq!(choice.follow_robot, Some(false));
    assert_eq!(choice.active_tab.as_deref(), Some("Pit deck"));

    // Renaming the Deck tab shown keeps it shown.
    let app = harness.state_mut();
    app.current_tab = crate::tabs::apply(
        &mut app.layout,
        0,
        crate::tabs::TabAction::Rename(1, "Pit".into()),
    );
    assert_eq!(harness.state().deck_tab(), Some(1));
}

#[test]
fn with_no_deck_tab_the_top_bar_has_no_deck_dropdown() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    settle(&mut harness);
    assert!(harness.query_by_label("Deck:").is_none());
}

#[test]
fn a_switch_tab_keys_settings_pick_the_deck_tab() {
    use crate::deck::action::KeyAction;
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    harness
        .state_mut()
        .layout
        .tabs
        .push(Tab::new_deck("Pit deck", "mini"));
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    settings_page(&mut harness, "Deck key");
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Switch deck tab").click();
    settle(&mut harness);
    harness.get_by_label("Deck tab").click();
    settle(&mut harness);
    harness.get_all_by_label("Pit deck").last().unwrap().click();
    settle(&mut harness);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[0];
    assert_eq!(KeyAction::of(w).unwrap().switches_to(), Some("Pit deck"));
    // No topic rows for it.
    assert!(harness.query_by_label("Writes to").is_none());
}

#[test]
fn the_deck_tab_topic_is_set_in_settings_once_typed() {
    use crate::deck::choice::{DEFAULT_TOPIC, DeckChoice};
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    harness.get_by_label("⚙").click();
    settle(&mut harness);
    settings_page(&mut harness, "Stream Deck");
    harness.get_by_label("Deck tab topic").click();
    settle(&mut harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness
        .get_by_label("Deck tab topic")
        .type_text("/Deck/Tab");
    settle(&mut harness);
    // Not yet: half-typed names aren't used.
    assert_eq!(
        DeckChoice::of(&harness.state().layout).topic(),
        DEFAULT_TOPIC
    );
    harness.key_press(Key::Enter);
    settle(&mut harness);
    assert_eq!(DeckChoice::of(&harness.state().layout).topic(), "/Deck/Tab");
    assert_eq!(
        harness.state().deck_selection_topic().as_deref(),
        Some("/Deck/Tab")
    );
    // Undo leaves it: a setting.
    assert!(!harness.state().history.can_undo());
    // Or picked from the server's string topics, filtered by typing.
    harness.get_by_label("…").click();
    settle(&mut harness);
    assert!(
        harness.query_by_label_contains("/Test/enabled").is_none(),
        "a boolean"
    );
    harness.get_by_label("Filter topics").type_text("COLOR");
    settle(&mut harness);
    harness.key_press(Key::Enter);
    settle(&mut harness);
    assert_eq!(
        DeckChoice::of(&harness.state().layout).topic(),
        "/Test/color"
    );
}

#[test]
fn an_unknown_robot_choice_shows_a_warning() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    assert!(harness.query_by_label("⚠").is_none());
    harness.state_mut().deck_out.select.unknown = Some("Auto deck".into());
    settle(&mut harness);
    assert!(harness.query_by_label("⚠").is_some());
}

#[test]
fn a_radio_keys_settings_take_its_value() {
    use crate::deck::action::{KeyAction, Kind};
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/level", keys(0.0, 0.0, 1.0))]);
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    settings_page(&mut harness, "Deck key");
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Radio (one of a group)").click();
    settle(&mut harness);
    harness.get_by_label("Value to write").click();
    settle(&mut harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.get_by_label("Value to write").type_text("3");
    settle(&mut harness);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[0];
    assert_eq!(
        KeyAction::of(w).unwrap().kind,
        Kind::Radio(nt4::Value::Double(3.0))
    );
}

#[test]
fn the_tab_the_deck_shows_has_a_green_mark() {
    use crate::ui::panels::{deck_tab_label, on_deck_color};
    let style = egui::Style::default();
    let shown = deck_tab_label(&style, "Driver deck", true);
    let other = deck_tab_label(&style, "Pit deck", false);
    assert_eq!(shown.text, format!("{DECK_MARK} Driver deck"));
    assert_eq!(
        shown.sections[0].format.color,
        on_deck_color(&style.visuals)
    );
    assert_ne!(
        other.sections[0].format.color,
        on_deck_color(&style.visuals)
    );
    // Darker green on a light theme, to read on white.
    let light = egui::Visuals::light();
    assert_ne!(on_deck_color(&light), on_deck_color(&style.visuals));
}

/// Sends the primary mouse button going down (`pressed`) or up at `pos`.
fn mouse(harness: &mut Harness, pos: Pos2, pressed: bool) {
    harness.hover_at(pos);
    harness.step();
    harness.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    settle(harness);
}

/// Steps the window until the server has `want` for `/Test/enabled`.
fn enabled_soon(harness: &mut Harness, robot: &Robot, want: bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while robot.seen_enabled.get() != Some(want) {
        assert!(Instant::now() < deadline, "/Test/enabled never {want}");
        settle(harness);
    }
}

#[test]
fn clicking_a_key_on_the_screen_presses_it_once_locked() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let mut hold = widget(
        "Boolean Box",
        "/Test/enabled",
        "boolean",
        keys(1.0, 0.0, 1.0),
    );
    hold.properties.insert(
        crate::deck::action::DECK_ACTION.into(),
        serde_json::json!({"kind": "momentary"}),
    );
    let app = harness.state_mut();
    app.layout.tabs[0].grid_layout.containers = vec![
        widget(
            "Toggle Button",
            "/Test/enabled",
            "boolean",
            keys(0.0, 0.0, 1.0),
        ),
        hold,
    ];
    app.locked = true;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !connected(harness.state())
        || harness
            .state()
            .nt
            .client()
            .and_then(|c| c.topic("/Test/enabled"))
            .and_then(|t| t.value)
            .is_none()
    {
        assert!(Instant::now() < deadline, "never connected");
        settle(&mut harness);
    }
    // The momentary key: true while the mouse is down on it, false when it
    // comes up.
    let (toggle, momentary) = (at(&harness, 64.0, 64.0), at(&harness, 192.0, 64.0));
    mouse(&mut harness, momentary, true);
    enabled_soon(&mut harness, &robot, true);
    assert_eq!(harness.state().deck_out.screen_key, Some(1));
    mouse(&mut harness, momentary, false);
    enabled_soon(&mut harness, &robot, false);
    assert_eq!(harness.state().deck_out.screen_key, None);
    // The Toggle Button's key toggles once: the widget's own click is left
    // out, as the key's press does it.
    click_at(
        &mut harness,
        toggle,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    enabled_soon(&mut harness, &robot, true);
    for _ in 0..3 {
        settle(&mut harness);
    }
    assert_eq!(
        robot.seen_enabled.get(),
        Some(true),
        "toggled once, not twice"
    );
    // Unlocked, a click edits: it presses no key (a widget's own input,
    // like the Toggle Button's, works as on other tabs).
    harness.state_mut().locked = false;
    settle(&mut harness);
    mouse(&mut harness, momentary, true);
    assert_eq!(harness.state().deck_out.screen_key, None);
    mouse(&mut harness, momentary, false);
    for _ in 0..3 {
        settle(&mut harness);
    }
    assert_eq!(robot.seen_enabled.get(), Some(true));
}

#[test]
fn the_keys_area_is_black_whatever_the_theme() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    harness.ctx.set_visuals(egui::Visuals::light());
    harness.state_mut().locked = true;
    settle(&mut harness);
    // Black rectangles drawn this frame (from the shapes, as CI has no GPU
    // to render with).
    let black: Vec<Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == egui::Color32::BLACK => Some(r.rect),
            _ => None,
        })
        .collect();
    let is_black = |p: Pos2| black.iter().any(|r| r.contains(p));
    // An empty key, and the gap between two keys: black.
    assert!(is_black(at(&harness, 300.0, 64.0)), "{black:?}");
    assert!(is_black(at(&harness, 256.0, 64.0)));
    assert!(is_black(at(
        &harness,
        4.0 * 128.0 + 100.0,
        3.0 * 128.0 - 10.0
    )));
    // The parking area keeps the light theme's background.
    assert!(!is_black(at(&harness, 5.0 * 128.0 + 64.0, 64.0)));
}

#[test]
fn a_switch_tab_key_clicked_on_the_screen_opens_its_tab_there_too() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let mut key = widget(
        "Text Display",
        "/Test/number",
        "double",
        keys(2.0, 0.0, 1.0),
    );
    key.properties.insert(
        crate::deck::action::DECK_ACTION.into(),
        serde_json::json!({"kind": "switch_tab", "tab": "Pit deck"}),
    );
    let app = harness.state_mut();
    app.layout.tabs[0].grid_layout.containers = vec![key];
    app.layout.tabs.push(Tab::new("Main"));
    app.layout.tabs.push(Tab::new_deck("Pit deck", "mini"));
    app.locked = true;
    app.file.saved = app.layout.clone();
    settle(&mut harness);
    // No robot needed: switching tabs writes nothing.
    let switch = at(&harness, 2.0 * 128.0 + 64.0, 64.0);
    click_at(
        &mut harness,
        switch,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    let app = harness.state();
    assert_eq!(app.current_tab, 2, "the window shows it");
    assert_eq!(app.deck_tab(), Some(2), "and so does the deck");
    assert_eq!(app.deck_out.screen_key, None);
    // The deck's tab isn't an unsaved change (robot code and keys change it
    // while driving); the deck's other settings are.
    assert!(!app.unsaved());
    let app = harness.state_mut();
    let mut choice = crate::deck::choice::DeckChoice::of(&app.layout);
    choice.follow_robot = Some(false);
    choice.write_to(&mut app.layout);
    assert!(app.unsaved());
}

#[test]
fn a_new_label_goes_on_a_key_and_its_settings_open_to_name_it() {
    use crate::widgets::shared::card::TITLE_PLACE;
    let robot = Robot::start();
    // The first key taken, so the label goes in the free one nearest.
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let menu = at(&harness, 64.0, 64.0 + 128.0);
    click_at(
        &mut harness,
        menu,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("New Label").click();
    settle(&mut harness);
    {
        let app = harness.state();
        let w = &app.layout.tabs[0].grid_layout.containers[1];
        assert_eq!((w.widget_type.as_str(), w.topic()), ("Label", None));
        assert_eq!((w.rect.x, w.rect.y), (0.0, 128.0), "on the key clicked");
        assert!(matches!(
            app.editing,
            Some(crate::ui::dialogs::Editing::Widget { index: 1, .. })
        ));
    }
    // No topic, so nothing about one in its settings.
    assert!(harness.query_by_label("Update period").is_none());
    assert!(harness.query_by_label("Fit text").is_some());
    harness.get_by_label("Title").click();
    settle(&mut harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.get_by_label("Title").type_text("Low");
    settle(&mut harness);
    harness.get_by_label("Done").click();
    settle(&mut harness);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[1];
    assert_eq!(w.title, "Low");
    // Saved with no title place: the text is the title, so no bar.
    assert!(!w.properties.contains_key(TITLE_PLACE));
}

#[test]
fn cancelling_a_new_labels_settings_takes_it_away() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let menu = at(&harness, 64.0 + 128.0, 64.0);
    click_at(
        &mut harness,
        menu,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("New Label").click();
    settle(&mut harness);
    assert_eq!(
        harness.state().layout.tabs[0].grid_layout.containers.len(),
        2
    );
    harness.get_by_label("Cancel").click();
    settle(&mut harness);
    let app = harness.state();
    assert_eq!(app.layout.tabs[0].grid_layout.containers.len(), 1, "gone");
    assert!(app.editing.is_none() && app.selected.is_none());
    // Nothing to undo: the label came and went inside the dialog.
    assert!(!app.history.can_undo());
}

/// Right-clicks key (`column`, `row`) and picks "New radio group…".
fn open_radio_wizard(harness: &mut Harness, column: f32, row: f32) {
    let menu = at(harness, 64.0 + column * 128.0, 64.0 + row * 128.0);
    click_at(
        harness,
        menu,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("New radio group…").click();
    settle(harness);
    assert!(harness.state().radio_wizard.is_some());
}

/// Types `text` into the wizard's box named `name`, over what's there.
fn wizard_types(harness: &mut Harness, name: &str, text: &str) {
    harness.get_by_label(name).click();
    settle(harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.get_by_label(name).type_text(text);
    settle(harness);
}

/// The wizard's choices as (name, value) text.
fn wizard_rows(harness: &Harness) -> Vec<(String, String)> {
    let w = harness.state().radio_wizard.as_ref().unwrap();
    w.choices
        .iter()
        .map(|c| (c.name.clone(), c.value.clone()))
        .collect()
}

#[test]
fn the_radio_wizard_makes_a_label_per_choice_with_its_radio_action() {
    use crate::deck::action::{KeyAction, Kind};
    let robot = Robot::start();
    // Key (2, 0) taken: the group skips it.
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(2.0, 0.0, 1.0))]);
    open_radio_wizard(&mut harness, 1.0, 0.0);
    assert!(
        harness
            .query_by_label("Pick the topic the keys write")
            .is_some()
    );
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    wizard_types(&mut harness, "Choice 1 name", "Low");
    wizard_types(&mut harness, "Choice 2 name", "Mid");
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Choice 3 name", "High");
    // Each new row's value filled in, the next number.
    let rows = wizard_rows(&harness);
    let values: Vec<&str> = rows.iter().map(|(_, v)| v.as_str()).collect();
    assert_eq!(values, ["0", "1", "2"]);
    wizard_types(&mut harness, "Choice 3 value", "7");
    // Loose keys, skipping the taken one.
    harness.get_by_label("Put the keys in a Group").click();
    settle(&mut harness);
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let app = harness.state();
    assert!(app.radio_wizard.is_none(), "closed");
    let made = &app.layout.tabs[0].grid_layout.containers[1..];
    let placed: Vec<(&str, f64, f64)> = made
        .iter()
        .map(|w| (w.title.as_str(), w.rect.x, w.rect.y))
        .collect();
    assert_eq!(
        placed,
        [
            ("Low", 128.0, 0.0),
            ("Mid", 384.0, 0.0),
            ("High", 512.0, 0.0)
        ]
    );
    for (w, value) in made.iter().zip([0.0, 1.0, 7.0]) {
        assert_eq!(w.widget_type, "Label");
        let a = KeyAction::of(w).unwrap();
        assert_eq!(a.kind, Kind::Radio(nt4::Value::Double(value)));
        assert_eq!(a.target(w), Some("/Arm/Level"));
    }
    assert!(app.status.contains("Made 3 radio keys"), "{}", app.status);
}

#[test]
fn a_block_and_keys_past_the_deck_to_drag_on_later() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    open_radio_wizard(&mut harness, 3.0, 1.0);
    harness.get_by_label("Put the keys in a Group").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    for (i, name) in ["A", "B", "C", "D"].iter().enumerate() {
        wizard_types(&mut harness, &format!("Choice {} name", i + 1), name);
    }
    // A block 2 wide from (3,1) holds 4 on the deck: nothing parked.
    harness.get_by_label("a block").click();
    settle(&mut harness);
    assert!(
        harness
            .query_by_label_contains("won't fit on the keys")
            .is_none()
    );
    // A fifth: past the keys.
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Choice 5 name", "E");
    assert!(
        harness
            .query_by_label_contains("1 won't fit on the keys")
            .is_some()
    );
    // Removing a row takes it back.
    harness.get_by_label("Remove choice 5").click();
    settle(&mut harness);
    assert_eq!(wizard_rows(&harness).len(), 4);
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Choice 5 name", "E");
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let made: Vec<(String, f64, f64)> = harness.state().layout.tabs[0]
        .grid_layout
        .containers
        .iter()
        .map(|w| (w.title.clone(), w.rect.x / 128.0, w.rect.y / 128.0))
        .collect();
    let want = [
        ("A", 3.0, 1.0),
        ("B", 4.0, 1.0),
        ("C", 3.0, 2.0),
        ("D", 4.0, 2.0),
        ("E", 3.0, 3.0),
    ];
    let want: Vec<(String, f64, f64)> = want
        .iter()
        .map(|(n, x, y)| ((*n).to_owned(), *x, *y))
        .collect();
    assert_eq!(made, want, "E below the block, past the deck");
}

#[test]
fn the_radio_wizard_says_what_is_missing_and_cancel_makes_nothing() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mini", &[]);
    open_radio_wizard(&mut harness, 2.0, 1.0);
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    wizard_types(&mut harness, "Choice 1 name", "Low");
    wizard_types(&mut harness, "Choice 2 name", "High");
    wizard_types(&mut harness, "Choice 2 value", "0");
    assert!(
        harness
            .query_by_label("Two choices write the same value")
            .is_some()
    );
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    assert!(harness.state().radio_wizard.is_some(), "Make keys is off");
    harness.get_by_label("down the column").click();
    settle(&mut harness);
    harness.get_by_label("Cancel").click();
    settle(&mut harness);
    let app = harness.state();
    assert!(app.radio_wizard.is_none());
    assert!(app.layout.tabs[0].grid_layout.containers.is_empty());
}

#[test]
fn delete_leaves_the_grid_alone_while_the_radio_wizard_is_open() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(2.0, 0.0, 1.0))]);
    open_radio_wizard(&mut harness, 1.0, 0.0);
    harness.state_mut().selected = Some(Item::Widget(0));
    harness.key_press(Key::Delete);
    settle(&mut harness);
    let app = harness.state();
    assert!(app.radio_wizard.is_some());
    assert_eq!(app.layout.tabs[0].grid_layout.containers.len(), 1);
}

#[test]
fn only_a_deck_tabs_keys_offer_a_radio_group() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mini", &[]);
    // Past the keys, in the parking area.
    let parked = at(&harness, 64.0 + 3.0 * 128.0, 64.0);
    click_at(
        &mut harness,
        parked,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert!(harness.query_by_label("New Label").is_some());
    assert!(harness.query_by_label("New radio group…").is_none());
}

#[test]
fn clicking_the_wizards_picture_moves_where_the_keys_start() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    open_radio_wizard(&mut harness, 3.0, 1.0);
    let picture = harness.get_by_label("Where the keys go").rect();
    // Its keys are 40 px with 4 px gaps: the middle of (1, 2), then of (5, 3)
    // in the parking area.
    for (c, r) in [(1u8, 2u8), (5, 3)] {
        let p = picture.min + egui::vec2(f32::from(c) * 44.0 + 20.0, f32::from(r) * 44.0 + 20.0);
        click_at(
            &mut harness,
            p,
            egui::PointerButton::Primary,
            Modifiers::NONE,
        );
        settle(&mut harness);
        assert_eq!(harness.state().radio_wizard.as_ref().unwrap().start, (c, r));
    }
}

/// Waits up to 10 s for a button whose label starts with `start`, then
/// clicks it.
fn click_when_shown(harness: &mut Harness, start: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while harness.query_by_label_contains(start).is_none() {
        assert!(std::time::Instant::now() < deadline, "no {start:?}");
        settle(harness);
    }
    harness.get_by_label_contains(start).click();
    settle(harness);
}

#[test]
fn the_tree_starts_a_radio_group_named_from_a_names_topic() {
    use crate::deck::action::{KeyAction, Kind};
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    open(&mut harness, "Test  (");
    right_click_row(&mut harness, "mode", 0);
    harness.get_by_label("New radio group…").click();
    settle(&mut harness);
    assert_eq!(
        harness.state().radio_wizard.as_ref().unwrap().topic,
        "/Test/mode"
    );
    // Its names are in /Test/modeOptions (string[]), read once subscribed.
    click_when_shown(&mut harness, "Use the 3 names from /Test/modeOptions");
    assert!(
        harness.query_by_label_contains("Use the 3 names").is_none(),
        "used"
    );
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    // In a Group named after the topic, from the first key.
    let g = &harness.state().layout.tabs[0].grid_layout.layouts[0];
    assert_eq!((g.title.as_str(), g.rect.x, g.rect.y), ("mode", 0.0, 0.0));
    assert!(crate::widgets::group::on_keys(g));
    let made = &g.children;
    let names: Vec<&str> = made.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(names, ["Stowed", "Intaking", "Shooting"]);
    let a = KeyAction::of(&made[1]).unwrap();
    assert_eq!(a.kind, Kind::Radio(nt4::Value::String("Intaking".into())));
}

#[test]
fn a_chooser_tables_options_make_keys_writing_its_selected() {
    use crate::deck::action::KeyAction;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    open_radio_wizard(&mut harness, 0.0, 0.0);
    wizard_types(&mut harness, "Topic", "/Test/Auto");
    click_when_shown(&mut harness, "Use the ");
    let w = harness.state().radio_wizard.as_ref().unwrap();
    assert_eq!(w.topic, "/Test/Auto/selected");
    assert_eq!(w.nt_type.as_deref(), Some("string"));
    let count = w.choices.len();
    assert!(count >= 2, "the chooser's options");
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let made = &harness.state().layout.tabs[0].grid_layout.layouts[0].children;
    assert_eq!(made.len(), count);
    assert_eq!(
        KeyAction::of(&made[0]).unwrap().target(&made[0]),
        Some("/Test/Auto/selected")
    );
}

#[test]
fn the_trees_radio_group_needs_a_deck_tab_open() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open(&mut harness, "Test  (");
    right_click_row(&mut harness, "mode", 0);
    harness.get_by_label("New radio group…").click();
    settle(&mut harness);
    assert!(
        harness.state().radio_wizard.is_none(),
        "not on a normal tab"
    );
}

#[test]
fn a_group_on_a_deck_tab_is_on_its_keys_and_its_widgets_press_them() {
    use crate::ui::dialogs::Editing;
    use crate::widgets::group;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let menu = at(&harness, 64.0, 64.0);
    click_at(
        &mut harness,
        menu,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("New Group").click();
    settle(&mut harness);
    let g = harness.state().layout.tabs[0].grid_layout.layouts[0].clone();
    assert!(group::on_keys(&g), "made on keys");
    let (wide, high) = (g.rect.width / 128.0, g.rect.height / 128.0);
    assert_eq!(group::cells(&g), (wide as u32, high as u32), "a cell a key");
    // A Toggle Button in its second cell: the key right of the group's first.
    let mut toggle = widget(
        "Toggle Button",
        "/Test/enabled",
        "boolean",
        LayoutRect {
            x: group::INNER_CELL,
            y: 0.0,
            width: group::INNER_CELL,
            height: group::INNER_CELL,
        },
    );
    toggle.title = "In group".into();
    harness.state_mut().layout.tabs[0].grid_layout.layouts[0].children = vec![toggle.clone()];
    // Its settings, like a widget's on the tab, give its key a press.
    harness.state_mut().editing = Some(Editing::List {
        tab: 0,
        index: 0,
        original: Box::new(g.clone()),
        child: Some((0, toggle)),
        child_only: true,
    });
    settle(&mut harness);
    assert!(harness.query_by_label("Deck key").is_some());
    harness.get_by_label("Done").click();
    settle(&mut harness);
    // The group's own settings speak of keys, not rows.
    harness.state_mut().editing = Some(Editing::List {
        tab: 0,
        index: 0,
        original: Box::new(g.clone()),
        child: None,
        child_only: false,
    });
    settle(&mut harness);
    assert!(harness.query_by_label("Rows").is_none());
    assert!(
        harness
            .query_by_label_contains(&format!("{} keys by {}", wide, high))
            .is_some()
    );
    harness.get_by_label("Done").click();
    settle(&mut harness);
    // Locked, clicking its key on the screen toggles it once.
    harness.state_mut().locked = true;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !connected(harness.state())
        || harness
            .state()
            .nt
            .client()
            .and_then(|c| c.topic("/Test/enabled"))
            .and_then(|t| t.value)
            .is_none()
    {
        assert!(Instant::now() < deadline, "never connected");
        settle(&mut harness);
    }
    let key = at(
        &harness,
        (g.rect.x + 128.0 + 64.0) as f32,
        (g.rect.y + 64.0) as f32,
    );
    click_at(
        &mut harness,
        key,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    enabled_soon(&mut harness, &robot, true);
    for _ in 0..3 {
        settle(&mut harness);
    }
    assert_eq!(robot.seen_enabled.get(), Some(true), "toggled once");
}

#[test]
fn the_wizards_keys_go_in_a_group_in_one_piece() {
    use crate::deck::radio::KEYS_IN_THE_WAY;
    use crate::grid::Item;
    use crate::widgets::group;
    let robot = Robot::start();
    // Key (2, 0) taken: a row of three from (1, 0) can't be in one piece.
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(2.0, 0.0, 1.0))]);
    open_radio_wizard(&mut harness, 1.0, 0.0);
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    wizard_types(&mut harness, "Choice 1 name", "Low");
    wizard_types(&mut harness, "Choice 2 name", "Mid");
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Choice 3 name", "High");
    assert!(harness.query_by_label(KEYS_IN_THE_WAY).is_some());
    // Started on the next row, clicked in the picture: it fits.
    let picture = harness.get_by_label("Where the keys go").rect();
    click_at(
        &mut harness,
        picture.min + egui::vec2(44.0 + 20.0, 44.0 + 20.0),
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    settle(&mut harness);
    assert!(harness.query_by_label(KEYS_IN_THE_WAY).is_none());
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let app = harness.state();
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(grid.containers.len(), 1, "no loose keys");
    let g = &grid.layouts[0];
    assert_eq!(g.title, "Level");
    assert_eq!(
        (g.rect.x, g.rect.y, g.rect.width, g.rect.height),
        (128.0, 128.0, 384.0, 128.0)
    );
    assert!(group::on_keys(g));
    assert_eq!(group::cells(g), (3, 1));
    let names: Vec<&str> = g.children.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(names, ["Low", "Mid", "High"]);
    assert_eq!(app.selected, Some(Item::List(0)), "selected, to drag");
}

#[test]
fn a_block_in_a_group_reaches_past_the_deck_but_not_the_parking() {
    use crate::deck::radio::NO_ROOM_IN_ONE_PIECE;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mini", &[]);
    // A Mini is 3 by 2, 5 by 4 with its parking area.
    open_radio_wizard(&mut harness, 2.0, 1.0);
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    for _ in 0..2 {
        harness.get_by_label("+ Add choice").click();
        settle(&mut harness);
    }
    for (i, name) in ["A", "B", "C", "D"].iter().enumerate() {
        wizard_types(&mut harness, &format!("Choice {} name", i + 1), name);
    }
    // Four along the row from the third column: past the parking area.
    assert!(harness.query_by_label(NO_ROOM_IN_ONE_PIECE).is_some());
    harness.get_by_label("a block").click();
    settle(&mut harness);
    assert!(harness.query_by_label(NO_ROOM_IN_ONE_PIECE).is_none());
    assert!(
        harness
            .query_by_label_contains("3 won't fit on the keys")
            .is_some()
    );
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let g = &harness.state().layout.tabs[0].grid_layout.layouts[0];
    assert_eq!(crate::widgets::group::cells(g), (2, 2));
    assert_eq!((g.rect.x, g.rect.y), (256.0, 128.0));
}

#[test]
fn a_radio_keys_settings_tint_its_whole_group_and_cancel_puts_it_back() {
    use crate::deck::tint::{self, KEY_TINT, PALETTE};
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let radio = |column: f64, value: i64| {
        let mut w = crate::widgets::builtin::label::new_label("L", column * 128.0, 0.0, 128.0);
        w.properties.insert(
            crate::deck::action::DECK_ACTION.into(),
            serde_json::json!({"kind": "radio", "value": value, "topic": "/Test/level"}),
        );
        w
    };
    let open_settings = |harness: &mut Harness| {
        let app = harness.state_mut();
        let original = app.layout.tabs[0].grid_layout.containers[0].clone();
        app.editing = Some(Editing::Widget {
            tab: 0,
            index: 0,
            original,
            new: false,
        });
        settle(harness);
    };
    harness.state_mut().layout.tabs[0].grid_layout.containers = vec![radio(0.0, 1), radio(1.0, 2)];
    open_settings(&mut harness);
    settings_page(&mut harness, "Deck key");
    // No tint yet: only the group's row.
    assert!(harness.query_by_label("Tinted with its group").is_none());
    harness.get_by_label("Tint").click();
    settle(&mut harness);
    let level_tint = |harness: &Harness| {
        tint::tint_in(&tint::tints(&harness.state().layout.tabs[0]), "/Test/level")
    };
    assert_eq!(level_tint(&harness), Some(PALETTE[0]), "set for the group");
    // Both keys take it, as the other key's settings would show.
    let tab = &harness.state().layout.tabs[0];
    for w in &tab.grid_layout.containers {
        assert_eq!(tint::key_tint(tab, w), Some(PALETTE[0]));
    }
    // This key opts out.
    harness.get_by_label("Tinted with its group").click();
    settle(&mut harness);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[0];
    assert_eq!(w.properties.get(KEY_TINT), Some(&false.into()));
    // Cancel: no tint, and the key as it was.
    harness.get_by_label("Cancel").click();
    settle(&mut harness);
    assert_eq!(level_tint(&harness), None);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[0];
    assert!(!w.properties.contains_key(KEY_TINT));
    assert!(harness.state().tints_before.is_none());
    // Done keeps it.
    open_settings(&mut harness);
    harness.get_by_label("Tint").click();
    settle(&mut harness);
    harness.get_by_label("Done").click();
    settle(&mut harness);
    assert_eq!(level_tint(&harness), Some(PALETTE[0]));
    assert!(harness.state().tints_before.is_none());
}

#[test]
fn the_wizard_tints_its_group_in_a_color_no_other_group_has() {
    use crate::deck::tint::{self, PALETTE};
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let make = |harness: &mut Harness, row: f32, topic: &str| {
        open_radio_wizard(harness, 0.0, row);
        wizard_types(harness, "Topic", topic);
        wizard_types(harness, "Choice 1 name", "A");
        wizard_types(harness, "Choice 2 name", "B");
        harness.get_by_label("Make keys").click();
        settle(harness);
    };
    make(&mut harness, 0.0, "/Arm/Level");
    make(&mut harness, 1.0, "/Arm/Mode");
    let tints = tint::tints(&harness.state().layout.tabs[0]);
    assert_eq!(tint::tint_in(&tints, "/Arm/Level"), Some(PALETTE[0]));
    assert_eq!(tint::tint_in(&tints, "/Arm/Mode"), Some(PALETTE[1]));
    // Unticked: none.
    open_radio_wizard(&mut harness, 0.0, 2.0);
    wizard_types(&mut harness, "Topic", "/Arm/Plain");
    wizard_types(&mut harness, "Choice 1 name", "A");
    wizard_types(&mut harness, "Choice 2 name", "B");
    harness.get_by_label("Tint the keys").click();
    settle(&mut harness);
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let tints = tint::tints(&harness.state().layout.tabs[0]);
    assert_eq!(tint::tint_in(&tints, "/Arm/Plain"), None);
    assert_eq!(harness.state().layout.tabs[0].grid_layout.layouts.len(), 3);
}

/// Right-clicks key (`column`, `row`) and picks "Edit radio group…".
fn edit_radio_at(harness: &mut Harness, column: f32, row: f32) {
    let key = at(harness, 64.0 + column * 128.0, 64.0 + row * 128.0);
    click_at(
        harness,
        key,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("Edit radio group…").click();
    settle(harness);
    let w = harness
        .state()
        .radio_wizard
        .as_ref()
        .expect("the wizard open");
    assert!(w.editing.is_some(), "editing");
}

#[test]
fn a_radio_groups_key_opens_the_wizard_on_it_and_save_replaces_it() {
    use crate::deck::tint;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    open_radio_wizard(&mut harness, 0.0, 0.0);
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    wizard_types(&mut harness, "Choice 1 name", "Low");
    wizard_types(&mut harness, "Choice 2 name", "Mid");
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Choice 3 name", "High");
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    // The group renamed, and Mid given a background, by hand.
    {
        let g = &mut harness.state_mut().layout.tabs[0].grid_layout.layouts[0];
        g.title = "Arm".into();
        g.children[1]
            .properties
            .insert("background_color".into(), 4282811110u32.into());
    }
    settle(&mut harness);
    let tint_before = tint::tint_in(&tint::tints(&harness.state().layout.tabs[0]), "/Arm/Level");
    assert!(tint_before.is_some());
    // From Mid's own menu.
    edit_radio_at(&mut harness, 1.0, 0.0);
    assert!(harness.query_by_label("Edit radio group").is_some());
    let names: Vec<String> = wizard_rows(&harness).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["Low", "Mid", "High"]);
    assert!(harness.state().radio_wizard.as_ref().unwrap().grouped);
    // Renamed, and a fourth: the old keys are free for the new ones.
    wizard_types(&mut harness, "Choice 1 name", "Stow");
    harness.get_by_label("+ Add choice").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Choice 4 name", "Top");
    harness.get_by_label("Save keys").click();
    settle(&mut harness);
    let app = harness.state();
    assert!(app.radio_wizard.is_none());
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(grid.layouts.len(), 1, "one group, in place of the old");
    let g = &grid.layouts[0];
    assert_eq!((g.title.as_str(), g.rect.x, g.rect.y), ("Arm", 0.0, 0.0));
    let names: Vec<&str> = g.children.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(names, ["Stow", "Mid", "High", "Top"]);
    assert_eq!(g.children[1].properties["background_color"], 4282811110u32);
    assert_eq!(
        tint::tint_in(&tint::tints(&app.layout.tabs[0]), "/Arm/Level"),
        tint_before
    );
    assert!(app.status.contains("Saved 4 radio keys"), "{}", app.status);
    // One undo step puts the old group back.
    harness.get_by_label("Undo").click();
    settle(&mut harness);
    let g = &harness.state().layout.tabs[0].grid_layout.layouts[0];
    let names: Vec<&str> = g.children.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(names, ["Low", "Mid", "High"]);
}

#[test]
fn loose_radio_keys_edited_onto_another_topic_take_their_tint_along() {
    use crate::deck::action::KeyAction;
    use crate::deck::tint;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    open_radio_wizard(&mut harness, 0.0, 1.0);
    harness.get_by_label("Put the keys in a Group").click();
    settle(&mut harness);
    wizard_types(&mut harness, "Topic", "/Arm/Level");
    wizard_types(&mut harness, "Choice 1 name", "A");
    wizard_types(&mut harness, "Choice 2 name", "B");
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    edit_radio_at(&mut harness, 1.0, 1.0);
    assert!(!harness.state().radio_wizard.as_ref().unwrap().grouped);
    wizard_types(&mut harness, "Topic", "/Arm/Other");
    harness.get_by_label("Save keys").click();
    settle(&mut harness);
    let app = harness.state();
    let made = &app.layout.tabs[0].grid_layout.containers;
    assert_eq!(made.len(), 2, "replaced, not added");
    for w in made {
        assert_eq!(KeyAction::of(w).unwrap().target(w), Some("/Arm/Other"));
    }
    let tints = tint::tints(&app.layout.tabs[0]);
    assert_eq!(tint::tint_in(&tints, "/Arm/Level"), None);
    assert_eq!(tint::tint_in(&tints, "/Arm/Other"), Some(tint::PALETTE[0]));
    // A plain widget's menu has no such item.
    harness.state_mut().layout.tabs[0]
        .grid_layout
        .containers
        .push(widget(
            "Text Display",
            "/Test/number",
            "double",
            keys(4.0, 2.0, 1.0),
        ));
    settle(&mut harness);
    let key = at(&harness, 64.0 + 4.0 * 128.0, 64.0 + 2.0 * 128.0);
    click_at(
        &mut harness,
        key,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert!(
        harness.query_by_label_contains("Duplicate").is_some(),
        "its menu open"
    );
    assert!(harness.query_by_label("Edit radio group…").is_none());
}

#[test]
fn a_widgets_border_rules_are_set_in_its_settings_and_their_topics_subscribed() {
    use crate::ui::dialogs::Editing;
    use crate::widgets::shared::border::{self, Test};
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let label = crate::widgets::builtin::label::new_label("Intake", 0.0, 0.0, 128.0);
    harness.state_mut().layout.tabs[0].grid_layout.containers = vec![label.clone()];
    harness.state_mut().editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original: label,
        new: false,
    });
    settle(&mut harness);
    settings_page(&mut harness, "Colors");
    harness.get_by_label("Border").click();
    settle(&mut harness);
    harness.get_by_label("+ Add rule").click();
    settle(&mut harness);
    // Read from a topic, and true by default.
    harness.get_by_label("Rule 1 reads").click();
    settle(&mut harness);
    harness.get_by_label("topic").click();
    settle(&mut harness);
    harness.get_by_label("Rule 1 topic").click();
    settle(&mut harness);
    harness
        .get_by_label("Rule 1 topic")
        .type_text("/Test/enabled");
    settle(&mut harness);
    harness.get_by_label("Rule 1 blinks").click();
    settle(&mut harness);
    // A second rule: its own value equal to 3; then removed.
    harness.get_by_label("+ Add rule").click();
    settle(&mut harness);
    harness.get_by_label("Rule 2 test").click();
    settle(&mut harness);
    harness.get_by_label("equals").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Rule 2 value").is_some());
    // Or a comparison, for a float or int: more than a number.
    harness.get_by_label("Rule 2 test").click();
    settle(&mut harness);
    harness.get_by_label("is more than").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Rule 2 value").is_some());
    let p = &harness.state().layout.tabs[0].grid_layout.containers[0].properties;
    assert_eq!(border::rules(p)[1].test, Test::GreaterThan(0.0));
    harness.get_by_label("Remove rule 2").click();
    settle(&mut harness);
    harness.get_by_label("Otherwise a border of").click();
    settle(&mut harness);
    harness.get_by_label("Done").click();
    settle(&mut harness);
    let app = harness.state();
    let p = &app.layout.tabs[0].grid_layout.containers[0].properties;
    let rules = border::rules(p);
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].topic.as_deref(), Some("/Test/enabled"));
    assert_eq!(rules[0].test, Test::True);
    assert!(rules[0].blink);
    assert!(p.contains_key(border::BORDER_DEFAULT));
    // The Label has no topic, but its rule's topic is subscribed.
    let topics = app.nt.topics();
    let wanted: Vec<String> = app
        .tab_topics(&topics)
        .into_iter()
        .flat_map(|(_, t)| t)
        .collect();
    assert!(wanted.contains(&"/Test/enabled".to_owned()), "{wanted:?}");
}

#[test]
fn background_and_tint_rules_are_set_in_their_own_sections() {
    use crate::ui::dialogs::Editing;
    use crate::widgets::shared::border::{self, BACKGROUND, TINT, Test};
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let label = crate::widgets::builtin::label::new_label("Intake", 0.0, 0.0, 128.0);
    let text = widget(
        "Text Display",
        "/Test/number",
        "double",
        keys(1.0, 0.0, 1.0),
    );
    harness.state_mut().layout.tabs[0].grid_layout.containers = vec![label.clone(), text.clone()];
    harness.state_mut().editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original: label,
        new: false,
    });
    settle(&mut harness);
    // A Label draws an icon, so it has a tint section too.
    settings_page(&mut harness, "Colors");
    harness.get_by_label("Background rules").click();
    settle(&mut harness);
    harness.get_by_label("+ Add background rule").click();
    settle(&mut harness);
    harness.get_by_label("Background rule 1 test").click();
    settle(&mut harness);
    harness.get_by_label("is false").click();
    settle(&mut harness);
    harness.get_by_label("Picture tint rules").click();
    settle(&mut harness);
    harness.get_by_label("+ Add tint rule").click();
    settle(&mut harness);
    harness.get_by_label("Tint rule 1 reads").click();
    settle(&mut harness);
    harness.get_by_label("topic").click();
    settle(&mut harness);
    harness.get_by_label("Tint rule 1 topic").click();
    settle(&mut harness);
    harness
        .get_by_label("Tint rule 1 topic")
        .type_text("/Test/enabled");
    settle(&mut harness);
    harness.get_by_label("Otherwise a tint of").click();
    settle(&mut harness);
    harness.get_by_label("Done").click();
    settle(&mut harness);
    let app = harness.state();
    let p = &app.layout.tabs[0].grid_layout.containers[0].properties;
    assert_eq!(border::rules_in(p, &BACKGROUND)[0].test, Test::False);
    assert!(border::rules(p).is_empty(), "no border rules");
    let tint = border::rules_in(p, &TINT);
    assert_eq!(tint[0].topic.as_deref(), Some("/Test/enabled"));
    assert!(p.contains_key(border::TINT_DEFAULT));
    let topics = app.nt.topics();
    let wanted: Vec<String> = app
        .tab_topics(&topics)
        .into_iter()
        .flat_map(|(_, t)| t)
        .collect();
    assert!(wanted.contains(&"/Test/enabled".to_owned()), "{wanted:?}");
    // A Text Display draws no picture: a background, but no tint.
    harness.state_mut().editing = Some(Editing::Widget {
        tab: 0,
        index: 1,
        original: text,
        new: false,
    });
    settle(&mut harness);
    assert!(harness.query_by_label("Background rules").is_some());
    assert!(harness.query_by_label("Picture tint rules").is_none());
    harness.get_by_label("Done").click();
    settle(&mut harness);
}

/// A Deck tab with an Enum Toggle on the `/Test/Auto` chooser on its first
/// key.
fn enum_key_harness(robot: &Robot) -> Harness {
    let mut harness = deck_harness(robot, "mk2", &[]);
    let mut toggle = widget("Enum Toggle", "/Test/Auto", "", keys(0.0, 0.0, 1.0));
    toggle
        .properties
        .insert("enum_source".into(), serde_json::json!("chooser"));
    let app = harness.state_mut();
    app.layout.tabs[0].grid_layout.containers.push(toggle);
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    settle(&mut harness);
    harness
}

/// Runs frames until `done`, for up to 10 s.
fn settle_until(harness: &mut Harness, what: &str, done: impl Fn(&mut Harness) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !done(harness) {
        assert!(std::time::Instant::now() < deadline, "no {what}");
        settle(harness);
    }
}

#[test]
fn an_enum_keys_settings_step_its_names_or_fill_a_cycle_with_them() {
    use crate::deck::action::{KeyAction, Kind};
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = enum_key_harness(&robot);
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    settings_page(&mut harness, "Deck key");
    // By default its key steps to the next name, which the dialog lists.
    let saved =
        |h: &Harness| KeyAction::of(&h.state().layout.tabs[0].grid_layout.containers[0]).unwrap();
    assert_eq!(saved(&harness).kind, Kind::CycleEnum);
    settle_until(&mut harness, "names", |h| {
        h.query_by_label("Left, Middle, Right").is_some()
    });
    // A cycle filled from the enum writes where the chooser is picked.
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Cycle through values").click();
    settle(&mut harness);
    harness.get_by_label("Fill from the enum").click();
    settle(&mut harness);
    let a = saved(&harness);
    let text = |s: &str| nt4::Value::String(s.into());
    assert_eq!(
        a.kind,
        Kind::Cycle {
            values: vec![text("Left"), text("Middle"), text("Right")],
            ping_pong: false
        }
    );
    assert_eq!(a.topic.as_deref(), Some("/Test/Auto/selected"));
    assert_eq!(a.nt_type.as_deref(), Some("string"));
    // The values box shows them.
    assert_eq!(
        harness.get_by_label("Values").value().as_deref(),
        Some("Left, Middle, Right")
    );
    // Back to the default: saved as nothing.
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Next name (from its enum)").click();
    settle(&mut harness);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[0];
    assert!(!w.properties.contains_key(crate::deck::action::DECK_ACTION));
}

#[test]
fn only_an_enums_key_offers_its_next_name() {
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    settings_page(&mut harness, "Deck key");
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Cycle through values").is_some());
    assert!(
        harness
            .query_by_label("Next name (from its enum)")
            .is_none()
    );
    assert!(harness.query_by_label("Fill from the enum").is_none());
}

#[test]
fn an_enum_keys_menu_makes_radio_keys_from_its_names() {
    use crate::deck::action::KeyAction;
    let robot = Robot::start();
    let mut harness = enum_key_harness(&robot);
    // Its title bar: unlocked, its body takes clicks as the widget's own.
    let menu = at(&harness, 64.0, 8.0);
    click_at(
        &mut harness,
        menu,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("Radio keys from its names…").click();
    settle(&mut harness);
    // Filled with the chooser's options once they're known, written to its
    // `selected`.
    settle_until(&mut harness, "names filled", |h| {
        h.state()
            .radio_wizard
            .as_ref()
            .is_some_and(|w| w.choices.iter().filter(|c| !c.is_blank()).count() == 3)
    });
    let w = harness.state().radio_wizard.as_ref().unwrap();
    assert_eq!(w.topic, "/Test/Auto/selected");
    assert_eq!(w.nt_type.as_deref(), Some("string"));
    harness.get_by_label("Make keys").click();
    settle(&mut harness);
    let made = &harness.state().layout.tabs[0].grid_layout.layouts[0].children;
    let names: Vec<&str> = made.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(names, ["Left", "Middle", "Right"]);
    assert_eq!(
        KeyAction::of(&made[2]).unwrap().target(&made[2]),
        Some("/Test/Auto/selected")
    );
}

#[test]
fn only_an_enums_key_has_radio_keys_from_its_names() {
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let menu = at(&harness, 64.0, 64.0);
    click_at(
        &mut harness,
        menu,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert!(
        harness.query_by_label_contains("Duplicate").is_some(),
        "its menu"
    );
    assert!(
        harness
            .query_by_label("Radio keys from its names…")
            .is_none()
    );
}

#[test]
fn a_keys_settings_set_its_long_press_and_hold_time() {
    use crate::deck::action::{DECK_HOLD_MS, DECK_LONG_ACTION, KeyAction, Kind};
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[("/Test/number", keys(0.0, 0.0, 1.0))]);
    let app = harness.state_mut();
    let original = app.layout.tabs[0].grid_layout.containers[0].clone();
    app.editing = Some(Editing::Widget {
        tab: 0,
        index: 0,
        original,
        new: false,
    });
    settle(&mut harness);
    let props = |h: &Harness| {
        h.state().layout.tabs[0].grid_layout.containers[0]
            .properties
            .clone()
    };
    settings_page(&mut harness, "Deck key");
    // None to start, and no hold time to set.
    assert!(harness.query_by_label("Long press").is_some());
    assert!(harness.query_by_label("Hold for").is_none());
    harness.get_by_label("Long press").click();
    settle(&mut harness);
    // A long press is never momentary.
    assert!(
        harness
            .query_by_label("Momentary (true while held)")
            .is_none()
    );
    harness.get_by_label("Switch deck tab").click();
    settle(&mut harness);
    let w = &harness.state().layout.tabs[0].grid_layout.containers[0];
    assert!(matches!(
        KeyAction::long_of(w).map(|a| a.kind),
        Some(Kind::SwitchTab(_))
    ));
    // Its hold time, 500 ms unless changed.
    assert_eq!(
        harness.get_by_label("Hold for").value().as_deref(),
        Some("500 ms")
    );
    harness.get_by_label("Hold for").focus();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.get_by_label("Hold for").type_text("800");
    harness.key_press(Key::Enter);
    settle(&mut harness);
    assert_eq!(
        props(&harness).get(DECK_HOLD_MS),
        Some(&serde_json::json!(800))
    );
    // Back to nothing: both settings gone.
    harness.get_by_label("Long press").click();
    settle(&mut harness);
    harness.get_all_by_label("Nothing").last().unwrap().click();
    settle(&mut harness);
    assert!(!props(&harness).contains_key(DECK_LONG_ACTION));
    assert!(!props(&harness).contains_key(DECK_HOLD_MS));
    // A momentary key's hold is its press: no long press offered.
    harness.get_by_label("Key press").click();
    settle(&mut harness);
    harness.get_by_label("Momentary (true while held)").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Long press").is_none());
}

#[test]
fn a_key_on_the_screen_has_its_long_press_when_held_and_its_press_when_tapped() {
    use crate::deck::action::{DECK_ACTION, DECK_HOLD_MS, DECK_LONG_ACTION};
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let mut key = widget(
        "Text Display",
        "/Test/setpoint",
        "double",
        keys(0.0, 0.0, 1.0),
    );
    let set = |v: f64| serde_json::json!({"kind": "set", "value": v});
    key.properties.insert(DECK_ACTION.into(), set(50.0));
    key.properties.insert(DECK_LONG_ACTION.into(), set(100.0));
    key.properties
        .insert(DECK_HOLD_MS.into(), serde_json::json!(1000));
    let app = harness.state_mut();
    app.layout.tabs[0].grid_layout.containers = vec![key];
    app.locked = true;
    let setpoint_soon = |harness: &mut Harness, want: f64| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while robot.seen_setpoint.get() != Some(want) {
            assert!(Instant::now() < deadline, "/Test/setpoint never {want}");
            settle(harness);
        }
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !connected(harness.state())
        || harness
            .state()
            .nt
            .client()
            .and_then(|c| c.topic("/Test/setpoint"))
            .and_then(|t| t.value)
            .is_none()
    {
        assert!(Instant::now() < deadline, "never connected");
        settle(&mut harness);
    }
    let middle = at(&harness, 64.0, 64.0);
    // A tap as a Mac's touchscreen sends it, down and up in one frame: the
    // press.
    let away = at(&harness, 600.0, 300.0);
    tap_burst(&mut harness, middle, away);
    setpoint_soon(&mut harness, 50.0);
    // Held (a finger or the mouse kept down): the long press, while down,
    // its ring showing till then.
    let down = Instant::now();
    mouse(&mut harness, middle, true);
    assert!(!harness.state().hold_progress(0).is_empty(), "its ring");
    setpoint_soon(&mut harness, 100.0);
    assert!(down.elapsed() >= Duration::from_millis(1000));
    assert_eq!(harness.state().deck_out.screen_key, Some(0), "still down");
    mouse(&mut harness, middle, false);
    for _ in 0..3 {
        settle(&mut harness);
    }
    assert_eq!(
        robot.seen_setpoint.get(),
        Some(100.0),
        "nothing on letting go"
    );
    // A right-click, which is how a Mac's touchscreen sends a long touch
    // (from a real input log): the long press at once, no menu.
    tap_burst(&mut harness, middle, away);
    setpoint_soon(&mut harness, 50.0);
    let right = |harness: &mut Harness, pressed| {
        harness.event(Event::PointerButton {
            pos: middle,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        settle(harness);
    };
    harness.hover_at(middle);
    harness.step();
    let down = Instant::now();
    right(&mut harness, true);
    setpoint_soon(&mut harness, 100.0);
    assert!(down.elapsed() < Duration::from_millis(1000), "no waiting");
    assert!(harness.query_by_label_contains("Duplicate").is_none());
    right(&mut harness, false);
    assert_eq!(harness.state().deck_out.screen_key, None);
    assert!(harness.state().deck_out.holding.is_empty());
}

#[test]
fn the_settings_pages_are_kept_and_deck_key_is_only_on_deck_tabs() {
    use crate::ui::dialogs::Editing;
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let label = crate::widgets::builtin::label::new_label("Intake", 0.0, 0.0, 128.0);
    let mut plain = Tab::new("Plain");
    plain.grid_layout.containers = vec![label.clone()];
    let app = harness.state_mut();
    app.layout.tabs[0].grid_layout.containers = vec![label.clone()];
    app.layout.tabs.push(plain);
    let open = |harness: &mut Harness, tab: usize| {
        harness.state_mut().editing = Some(Editing::Widget {
            tab,
            index: 0,
            original: label.clone(),
            new: false,
        });
        settle(harness);
    };
    // The General page first, with three pages on a Deck tab.
    open(&mut harness, 0);
    assert!(harness.query_by_label("Title").is_some());
    assert!(harness.query_by_label("Key press").is_none());
    settings_page(&mut harness, "Deck key");
    assert!(harness.query_by_label("Key press").is_some());
    assert!(harness.query_by_label("Title").is_none());
    harness.get_by_label("Done").click();
    settle(&mut harness);
    // The page picked stays for the next widget's settings.
    open(&mut harness, 0);
    assert!(harness.query_by_label("Key press").is_some());
    harness.get_by_label("Done").click();
    settle(&mut harness);
    // A normal tab has no Deck key page: General instead.
    open(&mut harness, 1);
    assert!(harness.query_by_label("Deck key").is_none());
    assert!(harness.query_by_label("Title").is_some());
    settings_page(&mut harness, "Colors");
    assert!(harness.query_by_label("Border").is_some());
    harness.get_by_label("Done").click();
    settle(&mut harness);
}

#[test]
fn clicking_a_plugins_key_on_the_screen_presses_it_once_locked() {
    raptaboard_plugin_host::dev::repo_plugins();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/deck-picker");
    crate::plugins::load(&folder).unwrap();
    let robot = Robot::start();
    let mut harness = deck_harness(&robot, "mk2", &[]);
    let app = harness.state_mut();
    // Two keys, from the second across and down.
    app.layout.tabs[0].grid_layout.containers = vec![widget(
        "plugin:deck-picker",
        "/Test/setpoint",
        "double",
        keys(1.0, 1.0, 2.0),
    )];
    app.locked = true;
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.query_by_label_contains("Picked ").is_none() {
        assert!(Instant::now() < deadline, "never drawn");
        settle(&mut harness);
    }
    // Its second key.
    let second = at(&harness, 320.0, 192.0);
    mouse(&mut harness, second, true);
    mouse(&mut harness, second, false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while robot.seen_setpoint.get() != Some(1.0) {
        assert!(Instant::now() < deadline, "never picked");
        settle(&mut harness);
    }
}
