//! The window as a whole: every widget drawn, settings dialogs, finding widgets in the tree, shortcuts, saving, tab menus.

// Tests written by Claude.

use super::*;

#[test]
fn the_window_draws_every_widget_type_with_live_values() {
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    run_until(&ctx, &mut app, &robot, connected);
    // Values reach the widgets, and the graph records both its lines.
    let graph = app.layout.tabs[0]
        .grid_layout
        .containers
        .iter()
        .find(|w| w.widget_type == "Graph")
        .unwrap()
        .clone();
    run_until(&ctx, &mut app, &robot, |app| {
        graph::series(&graph)
            .iter()
            .all(|s| app.traces.points(&s.key).count() >= 3)
    });
    // Every widget's topic is subscribed, at the widgets' period.
    let topics = app.nt.topics();
    let wanted: Vec<String> = app
        .tab_topics(&topics)
        .into_iter()
        .flat_map(|(_, names)| names)
        .collect();
    for name in [
        "/Test/number",
        "/Test/count",
        "/Test/flag",
        "/Test/color",
        "/Test/colors",
    ] {
        assert!(
            wanted.iter().any(|w| w == name),
            "{name} not wanted: {wanted:?}"
        );
    }
    // Locked, the grid draws without resize corners or menus.
    app.locked = true;
    frame(&ctx, &mut app, vec![]);
    // An empty tab: only the Alerts widget's lists on the other tab, for
    // that tab's mark.
    app.current_tab = 1;
    frame(&ctx, &mut app, vec![]);
    let topics = app.nt.topics();
    let wanted: Vec<String> = app
        .tab_topics(&topics)
        .into_iter()
        .flat_map(|(_, n)| n)
        .collect();
    assert!(!wanted.is_empty());
    assert!(
        wanted.iter().all(|n| n.starts_with("/Test/Auto/")),
        "{wanted:?}"
    );
}

#[test]
fn every_widget_settings_dialog_opens_and_escape_cancels() {
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    run_until(&ctx, &mut app, &robot, connected);
    let before = app.layout.clone();
    let widgets = app.layout.tabs[0].grid_layout.containers.len();
    for index in 0..widgets {
        app.selected = Some(Item::Widget(index));
        app.run_edit_action(&ctx, EditAction::Edit);
        assert!(matches!(app.editing, Some(Editing::Widget { .. })));
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, key(Key::Escape, Modifiers::NONE));
        assert!(
            app.editing.is_none(),
            "widget {index}'s dialog didn't close"
        );
    }
    // The list's dialog, and a child's settings inside it.
    app.selected = Some(Item::List(0));
    app.run_edit_action(&ctx, EditAction::Edit);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    if let Some(Editing::List { child, .. }) = &mut app.editing {
        let first = app.layout.tabs[0].grid_layout.layouts[0].children[0].clone();
        *child = Some((0, first));
    }
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    // Opened from the list's dialog, Escape goes back to it, then closes it.
    frame(&ctx, &mut app, key(Key::Escape, Modifiers::NONE));
    frame(&ctx, &mut app, vec![]);
    assert!(
        matches!(app.editing, Some(Editing::List { child: None, .. })),
        "back to the list's settings"
    );
    frame(&ctx, &mut app, key(Key::Escape, Modifiers::NONE));
    frame(&ctx, &mut app, vec![]);
    assert!(app.editing.is_none());
    // Cancelled every time: nothing changed.
    assert_eq!(app.layout, before);
}

#[test]
fn clicking_a_widget_finds_its_topic_in_the_tree() {
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    run_until(&ctx, &mut app, &robot, connected);
    let number = app.layout.tabs[0]
        .grid_layout
        .containers
        .iter()
        .find(|w| w.topic() == Some("/Test/number"))
        .unwrap()
        .clone();
    app.find_in_tree(&number);
    assert!(app.tree.selection.not_found.is_none());
    // The tree opens the way and shows the rows with their values.
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![]);
    }
    assert_eq!(app.tree.selection.selected().len(), 1);
    assert_eq!(app.tree.selection.selected()[0].name, "/Test/number");
    // A topic that's never sent can't be found, and says so.
    let missing = app.layout.tabs[0]
        .grid_layout
        .containers
        .iter()
        .find(|w| w.topic() == Some("/Test/never_sent"))
        .unwrap()
        .clone();
    app.find_in_tree(&missing);
    frame(&ctx, &mut app, vec![]);
    assert!(app.tree.selection.selected().is_empty());
    assert_eq!(app.status, "/Test/never_sent isn't published");
    // A click that finds one clears that message.
    app.find_in_tree(&number);
    assert_eq!(app.status, "");
    // Metadata rows and the filter.
    app.tree.show_metadata = true;
    app.tree.filter = "count".into();
    frame(&ctx, &mut app, vec![]);
    // Hiding the tree.
    app.tree.shown = false;
    frame(&ctx, &mut app, vec![]);
}

#[test]
fn topics_from_the_tree_menu_go_to_the_grid_a_list_or_a_new_list() {
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    run_until(&ctx, &mut app, &robot, connected);
    let topic = |name: &str, ty: &str| DraggedTopic {
        name: name.into(),
        ty: ty.into(),
        field: None,
    };
    let picked = vec![
        topic("/Test/number", "double"),
        topic("/Test/flag", "boolean"),
    ];
    let grid = |app: &DashboardApp| app.layout.tabs[0].grid_layout.clone();
    let (widgets, lists) = (grid(&app).containers.len(), grid(&app).layouts.len());

    app.add_topics(&picked, AddTo::Grid, None);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(grid(&app).containers.len(), widgets + 2);

    let children = grid(&app).layouts[0].children.len();
    app.add_topics(&picked, AddTo::List(0), None);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(grid(&app).layouts[0].children.len(), children + 2);

    app.add_topics(&picked, AddTo::NewList, None);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(grid(&app).layouts.len(), lists + 1);
    assert_eq!(grid(&app).layouts[lists].children.len(), 2);

    // All of it undoes, one step at a time.
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
        app.run_edit_action(&ctx, EditAction::Undo);
    }
    assert_eq!(grid(&app), every_widget_layout().tabs[0].grid_layout);
}

#[test]
fn topics_from_the_tree_menu_go_to_a_group_or_a_new_group_and_lists_list_only_lists() {
    use crate::widgets::group;
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    run_until(&ctx, &mut app, &robot, connected);
    let topic = |name: &str, ty: &str| DraggedTopic {
        name: name.into(),
        ty: ty.into(),
        field: None,
    };
    let picked = vec![
        topic("/Test/number", "double"),
        topic("/Test/flag", "boolean"),
    ];
    // The empty tab, with a list on it, so there's room.
    app.current_tab = 1;
    app.layout.tabs[1]
        .grid_layout
        .layouts
        .push(list_layout::new_list(
            LayoutRect {
                x: 0.0,
                y: 0.0,
                width: 256.0,
                height: 256.0,
            },
            vec![],
        ));
    frame(&ctx, &mut app, vec![]);
    let grid = |app: &DashboardApp| app.layout.tabs[1].grid_layout.clone();
    let lists = grid(&app).layouts.len();
    // A new group holds both, in different cells.
    app.add_topics(&picked, AddTo::NewGroup, None);
    frame(&ctx, &mut app, vec![]);
    let g = grid(&app).layouts.len() - 1;
    assert_eq!(g, lists);
    let made = &grid(&app).layouts[g];
    assert!(group::is_group(made));
    assert_eq!(made.children.len(), 2);
    assert!(!made.children[0].rect.overlaps(&made.children[1].rect));
    // More go into its free cells, overlapping nothing.
    app.add_topics(&picked, AddTo::Group(g), None);
    frame(&ctx, &mut app, vec![]);
    let made = &grid(&app).layouts[g];
    assert_eq!(made.children.len(), 4);
    assert_eq!(group::inner_grid(made).overlap_problem(), None);
    // The menus' names: lists only in one, groups only in the other, each
    // with its index in the tab's layouts.
    let names = app.layout_names(false);
    assert!(
        names
            .iter()
            .all(|(i, _)| !group::is_group(&grid(&app).layouts[*i]))
    );
    assert_eq!(names.len(), lists);
    assert_eq!(app.layout_names(true), [(g, "Group".to_owned())]);
    // A group's index as a list adds nothing (it isn't one).
    app.add_topics(&picked, AddTo::List(g), None);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(grid(&app).layouts[g].children.len(), 4);
}

#[test]
fn put_in_a_new_group_from_a_widgets_menu() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // One widget on the tab, with room around it.
    let one: raptaboard_layout::GridLayout = serde_json::from_value(serde_json::json!({
        "containers": [{"title": "Number", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
            "type": "Text Display", "properties": {"topic": "/Test/number"}}]
    }))
    .unwrap();
    harness.state_mut().layout.tabs[0].grid_layout = one;
    settle(&mut harness);
    let before = harness.state().layout.tabs[0].grid_layout.clone();
    menu_of(&mut harness, 0);
    harness.get_by_label("Put in a new group").click();
    settle(&mut harness);
    let grid = &harness.state().layout.tabs[0].grid_layout;
    assert_eq!(grid.containers.len(), before.containers.len() - 1);
    let g = grid.layouts.last().unwrap();
    assert!(crate::widgets::group::is_group(g));
    assert_eq!(g.children[0].title, before.containers[0].title);
    assert_eq!(
        harness.state().selected,
        Some(Item::List(grid.layouts.len() - 1))
    );
}

#[test]
fn keyboard_shortcuts_edit_and_switch_tabs() {
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    run_until(&ctx, &mut app, &robot, connected);
    let widgets = app.layout.tabs[0].grid_layout.containers.len();
    // Duplicate the selected widget, then delete it, then undo the delete.
    app.selected = Some(Item::Widget(0));
    frame(&ctx, &mut app, key(Key::D, Modifiers::COMMAND));
    assert_eq!(app.layout.tabs[0].grid_layout.containers.len(), widgets + 1);
    frame(&ctx, &mut app, key(Key::Delete, Modifiers::NONE));
    assert_eq!(app.layout.tabs[0].grid_layout.containers.len(), widgets);
    frame(&ctx, &mut app, key(Key::Z, Modifiers::COMMAND));
    assert_eq!(app.layout.tabs[0].grid_layout.containers.len(), widgets + 1);
    assert!(app.unsaved());
    // Next tab.
    frame(&ctx, &mut app, key(Key::Tab, Modifiers::COMMAND));
    assert_eq!(app.current_tab, 1);
}

#[test]
fn saving_writes_the_file_and_clears_unsaved() {
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    frame(&ctx, &mut app, vec![]);
    let folder = std::env::temp_dir().join(format!("raptaboard_save_{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("layout.json");
    app.file.path = Some(path.clone());
    app.layout.tabs[0].name = "Renamed".into();
    assert!(app.unsaved());
    assert!(app.save(false));
    assert!(!app.unsaved());
    frame(&ctx, &mut app, vec![]);
    let saved = ElasticLayout::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.tabs[0].name, "Renamed");
    // Opening it again shows it as it was saved.
    app.show_layout(saved, path);
    assert!(!app.unsaved());
    assert_eq!(app.layout.tabs[0].name, "Renamed");
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn right_clicking_a_tab_opens_its_menu() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    harness.state_mut().locked = false;
    settle(&mut harness);
    let tab = harness.get_by_label("Empty").rect().center();
    click_at(
        &mut harness,
        tab,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert!(
        harness.query_by_label("Rename").is_some(),
        "no menu on the tab"
    );
}

#[test]
fn any_click_on_a_widget_finds_it_in_the_tree_unlocked_only() {
    let robot = Robot::start();
    let mut harness = chooser_harness(&robot);
    // Locked (driving), the click does what the widget does and the tree
    // stays put.
    harness.state_mut().locked = true;
    harness.state_mut().tree.selection.clear();
    settle(&mut harness);
    let card = card_on_screen(&harness, 1);
    click_label_in(&mut harness, "Left", card);
    settle(&mut harness);
    assert!(picked(&harness).is_empty(), "{:?}", picked(&harness));
    server_has_pick(&mut harness, &robot, "Left");
    // Unlocked, a click on one of the chooser's buttons picks and finds it.
    harness.state_mut().locked = false;
    harness.state_mut().tree.selection.clear();
    settle(&mut harness);
    let card = card_on_screen(&harness, 1);
    click_label_in(&mut harness, "Left", card);
    settle(&mut harness);
    assert_eq!(picked(&harness), ["/Test/Auto"], "unlocked");
    // So does a click on a list's child.
    harness.state_mut().tree.selection.clear();
    let app = harness.state();
    let l = &app.layout.tabs[0].grid_layout.layouts[0];
    let min = app.grid.area.min + egui::vec2(l.rect.x as f32, l.rect.y as f32);
    let list = Rect::from_min_size(min, egui::vec2(l.rect.width as f32, l.rect.height as f32));
    click_label_in(&mut harness, "Right", list);
    settle(&mut harness);
    assert_eq!(picked(&harness), ["/Test/Auto"], "list child");
    // With hidden fields shown it's still a chooser row, found the same.
    harness.state_mut().tree.show_metadata = true;
    harness.state_mut().tree.selection.clear();
    settle(&mut harness);
    let card = card_on_screen(&harness, 1);
    click_label_in(&mut harness, "Middle", card);
    settle(&mut harness);
    assert_eq!(picked(&harness), ["/Test/Auto"], "with hidden fields shown");
    server_has_pick(&mut harness, &robot, "Middle");
}

#[test]
fn a_touchscreen_tap_finds_the_widget_tapped_not_the_one_under_the_mouse() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // Unlocked, where a tap finds the widget in the tree.
    harness.state_mut().locked = false;
    settle(&mut harness);
    let topic_of = |h: &Harness, i: usize| {
        h.state().layout.tabs[0].grid_layout.containers[i]
            .topic()
            .unwrap()
            .to_owned()
    };
    // The first widget is tapped; the mouse was on the fourth.
    let (tapped, mouse) = (0, 3);
    assert_ne!(topic_of(&harness, tapped), topic_of(&harness, mouse));
    let at = card_on_screen(&harness, tapped).center();
    let away = card_on_screen(&harness, mouse).center();
    tap_burst(&mut harness, at, away);
    assert_eq!(picked(&harness), [topic_of(&harness, tapped)]);
}

#[test]
fn a_tab_drags_along_the_tab_bar_to_move_it() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let names = |h: &Harness| -> Vec<String> {
        h.state()
            .layout
            .tabs
            .iter()
            .map(|t| t.name.clone())
            .collect()
    };
    for name in ["Second", "Third"] {
        harness.state_mut().layout.tabs.push(Tab::new(name));
    }
    harness.state_mut().locked = false;
    settle(&mut harness);
    let before = names(&harness);
    let first = before[0].clone();
    // Drag the first tab to just past the last one's middle.
    let tab_at = |h: &Harness, name: &str| h.get_by_label(name).rect();
    let from = tab_at(&harness, &first).center();
    let last = tab_at(&harness, "Third");
    let to = egui::pos2(last.center().x + 4.0, last.center().y);
    let drag = |harness: &mut Harness, from: Pos2, to: Pos2| {
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        for step in 1..=10 {
            harness.hover_at(from + (to - from) * (step as f32 / 10.0));
            harness.step();
        }
        harness.drop_at(to);
        settle(harness);
    };
    drag(&mut harness, from, to);
    let mut moved = before.clone();
    let t = moved.remove(0);
    moved.push(t);
    assert_eq!(names(&harness), moved, "the first tab went last");
    let last = harness.state().layout.tabs.len() - 1;
    assert_eq!(harness.state().current_tab, last, "and it's open");
    // One undo puts it back.
    harness.get_by_label("Undo").click();
    settle(&mut harness);
    assert_eq!(names(&harness), before);
    // Locked, a drag moves nothing.
    harness.state_mut().locked = true;
    settle(&mut harness);
    let from = tab_at(&harness, &first).center();
    let last = tab_at(&harness, "Third");
    drag(
        &mut harness,
        from,
        egui::pos2(last.center().x + 4.0, last.center().y),
    );
    assert_eq!(names(&harness), before);
}

#[test]
fn tabs_that_dont_fit_go_on_another_row() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let all: Vec<String> = (1..=16).map(|n| format!("Subsystem {n}")).collect();
    let app = harness.state_mut();
    app.layout.tabs = all.iter().map(|n| Tab::new(&**n)).collect();
    app.current_tab = 0;
    app.locked = false;
    // Too narrow for the settings bar, which mustn't widen the tabs' rows.
    harness.set_size(egui::vec2(560.0, 600.0));
    settle(&mut harness);
    settle(&mut harness);
    let tab_at = |h: &Harness, name: &str| h.get_by_label(name).rect();
    let first = tab_at(&harness, &all[0]);
    let last = tab_at(&harness, &all[15]);
    assert!(last.top() > first.bottom(), "{last} is under {first}");
    for name in &all {
        let at = tab_at(&harness, name);
        assert!(at.left() >= 0.0 && at.right() <= 560.0, "{name}: {at}");
        assert_eq!(at.height(), first.height(), "{name} is on one line");
    }
    // The grid starts below them all.
    assert!(harness.state().grid.visible.top() >= last.bottom());
    // From the first row to the end of the last, and back to the front.
    let mut drag = |name: &str, to: Pos2| {
        let from = tab_at(&harness, name).center();
        drag_from(&mut harness, from, to);
        settle(&mut harness);
        let tabs = &harness.state().layout.tabs;
        tabs.iter().position(|t| t.name == name)
    };
    let end = egui::pos2(last.center().x + 4.0, last.center().y);
    assert_eq!(drag(&all[1], end), Some(15));
    let front = egui::pos2(first.center().x - 4.0, first.center().y);
    assert_eq!(drag(&all[1], front), Some(0));
}

/// A window with a Deck tab, a saved layout file with a long name and a long
/// message in the bar.
fn full_bar(robot: &Robot) -> Harness {
    let mut harness = harness_for(robot);
    let app = harness.state_mut();
    let deck = Tab::new_deck("On the deck", "mk2");
    app.layout.tabs = vec![Tab::new("Drive"), deck];
    app.current_tab = 0;
    app.locked = false;
    app.file.path = Some("/layouts/the_robot_at_the_first_event.json".into());
    app.status = LONG_MESSAGE.into();
    harness
}

const LONG_MESSAGE: &str = "Couldn't save the layout: the disk is full, or this folder can't be \
                            written to; pick another with Save as, or free some space first";

#[test]
fn the_bars_go_on_another_row_in_a_narrow_window() {
    let robot = Robot::start();
    let mut harness = full_bar(&robot);
    let named = |app: &DashboardApp| match app.nt.status() {
        ConnectionStatus::Connected { host, port, topics } => {
            format!("Connected to {host}:{port}, {topics} topics")
        }
        other => panic!("{other:?}"),
    };
    let mut rows = Vec::new();
    for width in [1600.0, 560.0, 380.0] {
        harness.set_size(egui::vec2(width, 600.0));
        for _ in 0..4 {
            settle(&mut harness);
        }
        let status = named(harness.state());
        let parts = [
            "🔓 Unlocked",
            "⚙",
            &status,
            "Deck:",
            "Follow robot",
            super::super::panels::APP_MENU,
            "Redo",
            LONG_MESSAGE,
        ];
        for part in parts {
            let at = harness.get_by_label(part).rect();
            assert!(
                at.left() >= 0.0 && at.right() <= width && at.width() > 0.0,
                "{part} at {width}: {at}"
            );
            assert!(harness.state().grid.visible.top() >= at.bottom(), "{part}");
        }
        // The dropdown's name and checkbox stay together.
        let deck = harness.get_by_label("Deck:").rect();
        let follow = harness.get_by_label("Follow robot").rect();
        assert!((deck.center().y - follow.center().y).abs() < 4.0, "{width}");
        rows.push(harness.state().grid.visible.top());
    }
    assert!(rows[0] < rows[1] && rows[1] < rows[2], "{rows:?}");
    // A long message is cut to the row, so a short one leaves the grid there.
    harness.set_size(egui::vec2(1000.0, 600.0));
    settle(&mut harness);
    settle(&mut harness);
    let top = harness.state().grid.visible.top();
    harness.state_mut().status = "Saved".into();
    settle(&mut harness);
    settle(&mut harness);
    assert_eq!(harness.state().grid.visible.top(), top);
}

#[test]
fn settings_hide_parts_of_the_top_bar() {
    let robot = Robot::start();
    let mut harness = full_bar(&robot);
    settle(&mut harness);
    let dot_width = |h: &Harness| h.get_by_label_contains("Connected to").rect().width();
    assert!(dot_width(&harness) > 100.0);
    harness.get_by_label("⚙").click();
    settle(&mut harness);
    settings_page(&mut harness, "Window");
    for part in [
        "Address and topics while connected",
        "Stream Deck's tab",
        "Robot menus",
    ] {
        labelled_soon(&mut harness, part);
        harness.get_by_label(part).click();
        settle(&mut harness);
    }
    settle(&mut harness);
    // Only the dot, still named in full for screen readers.
    assert!(dot_width(&harness) < 20.0);
    for hidden in ["Deck:", "Follow robot"] {
        assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
    }
    // The deck still has its tab, and what needs attention still shows.
    let app = harness.state_mut();
    assert_eq!(app.deck_tab(), Some(1));
    assert!(app.unsaved());
    app.deck_out.select.unknown = Some("Climb".into());
    settle(&mut harness);
    assert!(harness.query_by_label("⚠").is_some());
    let kept = harness.state().current_settings(None);
    assert_eq!(
        (kept.bar_connection, kept.bar_deck),
        (Some(false), Some(false))
    );
    assert_eq!(kept.bar_robot, Some(false));
    // Not connected, the bar says why.
    harness.state_mut().address.mode = AddressMode::TeamNumber;
    harness.state_mut().address.team = 0;
    settle(&mut harness);
    settle(&mut harness);
    let status = harness.get_by_label("Set a team number").rect();
    assert!(status.width() > 60.0, "{status}");
}

#[test]
fn settings_scroll_in_a_short_window() {
    use crate::ui::settings_window::SettingsPage;
    // The last on the Window page, which shows the border's colors once it's on.
    let last_row = "E-Stop";
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    harness.set_size(egui::vec2(1366.0, 480.0));
    harness.state_mut().gear.settings = true;
    harness.state_mut().gear.settings_page = SettingsPage::Window;
    let look = crate::ui::robot_state_view::Look {
        border: true,
        ..Default::default()
    };
    look.write_to(&mut harness.state_mut().layout);
    for _ in 0..4 {
        settle(&mut harness);
    }
    let window = |h: &Harness| {
        let id = egui::Id::unique("settings_window");
        h.ctx.memory(|m| m.area_rect(id)).expect("Settings is open")
    };
    let at = window(&harness);
    // Its top may move up a little, but not over the ⚙.
    assert!(at.top() >= 70.0 && at.bottom() <= 480.0, "{at}");
    // Always there, under every page.
    let about = harness.get_by_label("About and licenses…").rect();
    assert!(about.bottom() <= at.bottom(), "{about}");
    // The page's last row is under the edge until it's scrolled to.
    let last = |h: &Harness| h.get_by_label(last_row).rect();
    assert!(last(&harness).top() > about.top());
    harness.event(Event::PointerMoved(at.center()));
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -2000.0),
        source: egui::MouseWheelSource::Unknown,
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    let done = Instant::now() + Duration::from_secs(5);
    while last(&harness).bottom() > about.top() && Instant::now() < done {
        settle(&mut harness);
    }
    assert!(last(&harness).bottom() <= about.top());
}

#[test]
fn the_gear_opens_connection_settings_and_the_licenses() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // The address is no longer in the bar, only in the Settings window.
    assert!(harness.query_by_label("Robot address").is_none());
    // Clicked through accesskit, so it doesn't depend on where the button
    // lands (macOS CI missed a pointer click on it).
    harness.get_by_label("⚙").click();
    settle(&mut harness);
    assert!(
        harness.state().gear.settings,
        "the gear didn't open Settings"
    );
    labelled_soon(&mut harness, "Robot address");
    assert!(harness.query_by_label("Server address").is_some());
    // Still connected while the window is open.
    settle(&mut harness);
    assert!(connected(harness.state()));
    // About and licenses: each page draws, with the credits and crates.
    harness.get_by_label("About and licenses…").click();
    settle(&mut harness);
    labelled_soon(&mut harness, "Sounds, images, fields");
    // The first has the icon and the links.
    for (link, to) in [
        ("raptacon.org", "https://raptacon.org"),
        ("Raptacon on GitHub", "https://github.com/Raptacon"),
        (
            "raptaboard on GitHub",
            "https://github.com/tuffinmuffin/raptaboard",
        ),
    ] {
        harness.get_by_label(link).click();
        harness.step();
        let opened = harness.output().platform_output.commands.iter();
        let opened: Vec<_> = opened
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(open) => Some(&*open.url),
                _ => None,
            })
            .collect();
        assert_eq!(opened, [to], "{link}");
    }
    let icon = harness.get_by_label("raptaboard's icon").rect();
    assert_eq!(icon.size(), egui::Vec2::splat(96.0));
    for (page, shows) in [
        ("Sounds, images, fields", "Sarah-Christin Freytag"),
        ("Privacy", "We collect no data"),
        ("Rust crates", "Rust crates. Their licenses:"),
        ("License texts", "Copy all"),
    ] {
        harness.get_by_label(page).click();
        settle(&mut harness);
        assert!(
            harness.query_by_label_contains(shows).is_some(),
            "{page} doesn't show {shows:?}"
        );
    }
    assert!(harness.state().gear.about && harness.state().gear.settings);
}

/// The book's picture of the About window.
#[test]
#[ignore = "makes the book's picture of the About window: needs a GPU; run with --ignored"]
fn record_about_picture() {
    let robot = Robot::start();
    let mut app = app_for(&robot);
    app.tree.shown = false;
    app.gear.about = true;
    let mut harness = super::clips::drawn_harness(app, egui::vec2(652.0, 508.0), 1.0);
    for _ in 0..30 {
        settle(&mut harness);
    }
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/about.png");
}

#[test]
fn the_driver_station_choice_connects_where_the_driver_station_says() {
    use std::io::Write;
    let robot = Robot::start();
    let ctx = egui::Context::default();
    let mut app = app_for(&robot);
    // An NI Driver Station on this computer that knows the robot is at
    // 127.0.0.1 (2130706433) once asked a second time.
    let ni = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let ni_at = ni.local_addr().unwrap();
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let (tell, told) = std::sync::mpsc::channel::<()>();
    let ds = std::thread::spawn(move || {
        let (mut stream, _) = ni.accept().unwrap();
        stream.write_all(b"{\"robotIP\":0}\n").unwrap();
        told.recv().unwrap();
        stream.write_all(b"{\"robotIP\":2130706433}\n").unwrap();
        let _ = told.recv();
    });
    app.ds.at = Some((format!("ws://{closed}/ipws"), ni_at));
    app.address.mode = AddressMode::DriverStation;
    for _ in 0..30 {
        frame(&ctx, &mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.ds.lookup.is_some());
    assert_eq!(app.nt.status(), ConnectionStatus::NoTarget);
    tell.send(()).unwrap();
    run_until(&ctx, &mut app, &robot, connected);
    // Another choice stops listening to the Driver Station.
    app.address.mode = AddressMode::Custom;
    frame(&ctx, &mut app, vec![]);
    assert!(app.ds.lookup.is_none());
    drop(tell);
    ds.join().unwrap();
}

#[test]
fn the_right_click_menus_pin_fill_and_pack() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let area = harness.state().grid.area.min;
    let grid = |h: &Harness| h.state().layout.tabs[0].grid_layout.clone();
    // Pin the first widget from its menu.
    let first = area + egui::vec2(128.0, 160.0);
    click_at(
        &mut harness,
        first,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("Pin in place").click();
    settle(&mut harness);
    assert!(crate::grid::Item::Widget(0).pinned(&grid(&harness)));
    // A checkbox leaves the menu open; a click on empty grid closes it.
    // (Past the fifth column of 256-point cells, inside the window.)
    let empty = area + egui::vec2(1350.0, 100.0);
    click_at(
        &mut harness,
        empty,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    // Take the second widget away, and pack: the third slides left into
    // the gap; the pinned first stays.
    let third_before = grid(&harness).containers[2].rect;
    harness.state_mut().layout.tabs[0]
        .grid_layout
        .containers
        .remove(1);
    settle(&mut harness);
    // Right-click empty grid, past the last column of widgets.
    click_at(
        &mut harness,
        empty,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("Pack widgets").click();
    settle(&mut harness);
    let after = grid(&harness);
    assert_eq!(after.containers[0].rect.x, 0.0, "pinned stays");
    assert!(
        after.containers[1].rect.x < third_before.x,
        "slid into the gap"
    );
    assert!(
        harness.state().status.starts_with("Packed"),
        "{}",
        harness.state().status
    );
    // Fill space from the first widget's menu: nothing beside it is free
    // after packing, so it says so.
    click_at(
        &mut harness,
        first,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("Fill space").click();
    settle(&mut harness);
    assert!(!harness.state().status.is_empty());
}

#[test]
fn new_group_from_the_empty_grids_menu() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // The empty tab: room for a group.
    harness.state_mut().current_tab = 1;
    settle(&mut harness);
    let area = harness.state().grid.area.min;
    click_at(
        &mut harness,
        area + egui::vec2(300.0, 200.0),
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    harness.get_by_label("New Group").click();
    settle(&mut harness);
    let layouts = &harness.state().layout.tabs[1].grid_layout.layouts;
    assert_eq!(layouts.len(), 1);
    assert!(crate::widgets::group::is_group(&layouts[0]));
    // Near where it was asked for: the cell under the click.
    assert_eq!((layouts[0].rect.x, layouts[0].rect.y), (256.0, 128.0));
    assert_eq!(harness.state().selected, Some(crate::grid::Item::List(0)));
}

#[test]
fn a_groups_shared_period_reaches_the_widgets_inside_unless_they_opt_out() {
    use crate::widgets::{for_topic, group};
    let robot = Robot::start();
    let mut app = app_for(&robot);
    let cell = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: group::INNER_CELL,
        height: group::INNER_CELL,
    };
    let mut g = group::new_group(LayoutRect {
        x: 0.0,
        y: 2048.0,
        width: 512.0,
        height: 256.0,
    });
    // One at its type's usual period and one with its own: the group's
    // applies to both. One not using the shared settings: its own.
    let usual = for_topic("/Test/count", "int", None, cell).unwrap();
    let mut own = for_topic(
        "/Test/number",
        "double",
        None,
        LayoutRect { x: 128.0, ..cell },
    )
    .unwrap();
    own.properties.insert("period".into(), 0.2.into());
    let mut apart = for_topic(
        "/Test/flag",
        "boolean",
        None,
        LayoutRect { x: 256.0, ..cell },
    )
    .unwrap();
    apart.properties.insert("period".into(), 0.2.into());
    apart
        .properties
        .insert(group::USE_SHARED.into(), false.into());
    g.children.extend([usual, own, apart]);
    g.properties
        .insert(group::SHARED.into(), serde_json::json!({"period": 0.75}));
    g.properties.insert(group::SHARED_ON.into(), true.into());
    app.layout.tabs[0].grid_layout.layouts.push(g);
    let wanted = app.tab_topics(&[]);
    let at = |period: f64| {
        wanted
            .iter()
            .find(|(p, _)| *p == period)
            .map(|(_, names)| names.clone())
            .unwrap_or_default()
    };
    assert!(at(0.75).contains(&"/Test/count".to_owned()), "{wanted:?}");
    assert!(at(0.75).contains(&"/Test/number".to_owned()), "{wanted:?}");
    assert!(!at(0.2).contains(&"/Test/number".to_owned()), "{wanted:?}");
    assert!(at(0.2).contains(&"/Test/flag".to_owned()), "{wanted:?}");
}

#[test]
fn a_widget_in_a_group_shows_what_the_group_sets_greyed_until_it_opts_out() {
    use crate::widgets::{for_topic, group};
    use egui_kittest::kittest::NodeT;
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let cell = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: group::INNER_CELL,
        height: group::INNER_CELL,
    };
    let mut g = group::new_group(LayoutRect {
        x: 0.0,
        y: 2048.0,
        width: 512.0,
        height: 256.0,
    });
    // Its own text size, which the group's replaces.
    let mut child = for_topic("/Test/number", "double", None, cell).unwrap();
    child.properties.insert("font_size".into(), 20.0.into());
    g.children.push(child.clone());
    g.properties
        .insert(group::SHARED.into(), serde_json::json!({"font_size": 30.0}));
    g.properties.insert(group::SHARED_ON.into(), true.into());
    let app = harness.state_mut();
    let tab = &mut app.layout.tabs[0].grid_layout.layouts;
    tab.push(g.clone());
    let index = tab.len() - 1;
    app.editing = Some(Editing::List {
        tab: 0,
        index,
        original: Box::new(g),
        child: Some((0, child)),
        child_only: true,
    });
    settle(&mut harness);
    // Resets: the title's (it has the topic's name) and the text size's
    // (its own, but the group sets it): both off.
    let any_reset_on = |h: &Harness| {
        h.query_all_by_label("Reset")
            .any(|r| !r.accesskit_node().is_disabled())
    };
    assert!(
        harness
            .query_by_label_contains("Set by the group: text size 30 pt")
            .is_some()
    );
    assert!(!any_reset_on(&harness));
    harness.get_by_label("Use the shared settings").click();
    settle(&mut harness);
    assert!(any_reset_on(&harness), "its own text size can be reset");
    let saved = &harness.state().layout.tabs[0].grid_layout.layouts[index].children[0];
    assert_eq!(saved.properties[group::USE_SHARED], false);
}

#[test]
fn every_stream_deck_setting_fits_in_the_settings_window() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // A small laptop screen's window, as the user's was.
    harness.set_size(egui::vec2(560.0, 900.0));
    settle(&mut harness);
    harness.get_by_label("⚙").click();
    settle(&mut harness);
    settings_page(&mut harness, "Stream Deck");
    let window = harness
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("settings_window")))
        .expect("the Settings window");
    // Inside the window, which egui keeps on the screen: beside the
    // refresh, the deck tab topic was squeezed against its edge.
    for (role, label) in [
        (egui::accesskit::Role::TextInput, "Deck tab topic"),
        (egui::accesskit::Role::Slider, "Brightness"),
        (
            egui::accesskit::Role::SpinButton,
            "Stream Deck refresh, milliseconds",
        ),
    ] {
        let rect = harness.get_by_role_and_label(role, label).rect();
        assert!(
            window.contains_rect(rect),
            "{label} at {rect:?}, outside {window:?}"
        );
    }
    // Wide enough to read the topic: egui squeezed it to 36 points.
    let topic = harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Deck tab topic")
        .rect();
    assert!(topic.width() >= 200.0, "{topic:?}");
}

/// The file actions are in the menu under the app's name, and what's in the
/// layout is in the connection's hover, not a message that stays.
#[test]
fn the_apps_menu_saves_and_the_connection_says_what_is_in_the_layout() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let folder = std::env::temp_dir().join(format!("raptaboard-menu-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let path = folder.join("match.json");
    let app = harness.state_mut();
    app.status = "Couldn't save".into();
    let mut layout = app.layout.clone();
    layout.tabs = vec![Tab::new("Drive"), Tab::new("Pit")];
    app.show_layout(layout, path.clone());
    assert_eq!(app.status, "", "the old message is about something else");
    settle(&mut harness);
    // A menu item's name ends with its shortcut.
    fn find<'a>(h: &'a Harness, item: &'a str) -> Option<egui_kittest::Node<'a>> {
        h.query_all_by_label_contains(item).next()
    }
    assert!(find(&harness, "Save as…").is_none());
    let menu = super::super::panels::APP_MENU;
    harness.get_by_label(menu).click();
    settle(&mut harness);
    for item in ["Open…", "Save as…", "About and licenses…"] {
        assert!(find(&harness, item).is_some(), "{item}");
    }
    find(&harness, "Save").expect("Save").click();
    settle(&mut harness);
    assert!(path.exists(), "saved to its file");
    std::fs::remove_dir_all(&folder).expect("clean up");
    settle(&mut harness);
    assert!(find(&harness, "Save as…").is_none(), "closed");
    harness.get_by_label_contains("Connected to").hover();
    let deadline = Instant::now() + Duration::from_secs(5);
    while harness
        .query_by_label_contains("Layout: 2 tabs, 0 widgets")
        .is_none()
    {
        assert!(Instant::now() < deadline, "no hover");
        settle(&mut harness);
    }
}

/// The arrow at the grid's edge hides the tree and shows it, as the tick in
/// the app's menu does. Neither the grid nor the robot state's border covers
/// it.
#[test]
fn the_tree_opens_and_closes_from_its_arrow_and_the_menu() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    harness.state_mut().tree.shown = true;
    settle(&mut harness);
    settle(&mut harness);
    let open = harness.state().grid.visible.left();
    let arrow = harness.get_by_label("Hide the NetworkTables tree");
    assert!(arrow.rect().right() <= open + 2.0, "beside the widgets");
    arrow.click();
    settle(&mut harness);
    settle(&mut harness);
    assert!(!harness.state().tree.shown);
    assert!(harness.query_by_label("NetworkTables").is_none());
    let closed = harness.state().grid.visible.left();
    assert!(closed < open - 100.0);
    let arrow = harness.get_by_label("Show the NetworkTables tree");
    let place = arrow.rect();
    assert!(place.right() <= closed + 2.0);
    let border = crate::ui::robot_state_view::BORDER_WIDTH;
    assert!(place.left() >= border && place.width() >= 16.0, "{place}");
    harness.get_by_label(super::super::panels::APP_MENU).click();
    settle(&mut harness);
    harness.get_by_label("NetworkTables tree").click();
    settle(&mut harness);
    assert!(harness.state().tree.shown);
}

/// The menu's Settings… opens the window that ⚙ does, and leaves it open.
#[test]
fn settings_is_in_the_apps_menu() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    for _ in 0..2 {
        harness.get_by_label(super::super::panels::APP_MENU).click();
        settle(&mut harness);
        harness.get_by_label("Settings…").click();
        settle(&mut harness);
        assert!(harness.state().gear.settings);
    }
}

/// The lock and the bell keep their size, so the row after them stays put.
#[test]
fn the_lock_and_bell_keep_their_size() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let rect = |h: &Harness, label: &str| h.get_by_label(label).rect();
    harness.state_mut().locked = false;
    harness.state_mut().alert_sound = true;
    settle(&mut harness);
    let (lock, bell) = (rect(&harness, "🔓 Unlocked"), rect(&harness, "🔔"));
    harness.get_by_label("🔓 Unlocked").click();
    harness.get_by_label("🔔").click();
    settle(&mut harness);
    assert_eq!(rect(&harness, "🔒 Locked"), lock);
    assert_eq!(rect(&harness, "🔕"), bell);
}

/// Exit asks the window to close, as its own button does.
#[test]
fn exit_is_in_the_apps_menu() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    harness.get_by_label(super::super::panels::APP_MENU).click();
    settle(&mut harness);
    harness.get_by_label("Exit").click();
    let closes = |h: &Harness| {
        let windows = h.output().viewport_output.values();
        let mut asked = windows.flat_map(|w| &w.commands);
        asked.any(|c| matches!(c, egui::ViewportCommand::Close))
    };
    let mut closed = false;
    for _ in 0..5 {
        harness.step();
        closed |= closes(&harness);
    }
    assert!(closed);
}

/// Straight on the grid a graph can be paused and looked round while
/// unlocked; in a group its drag handle used to take every click.
#[test]
fn an_unlocked_groups_graph_takes_clicks_and_still_moves_and_resizes() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let one: raptaboard_layout::GridLayout = serde_json::from_value(serde_json::json!({
        "layouts": [{"title": "Group", "x": 0.0, "y": 0.0, "width": 768.0, "height": 512.0,
            "type": "Group", "properties": {"rows": 4}, "children": [
                {"title": "Speed", "x": 0.0, "y": 0.0, "width": 256.0, "height": 256.0,
                    "type": "Graph", "properties": {"topic": "/Test/number"}},
                {"title": "Flag", "x": 0.0, "y": 256.0, "width": 128.0, "height": 128.0,
                    "type": "Toggle Switch", "properties": {"topic": "/Test/flag"}}]}],
        "containers": []
    }))
    .unwrap();
    assert!(crate::widgets::group::is_group(&one.layouts[0]));
    harness.state_mut().layout.tabs[0].grid_layout = one;
    harness.state_mut().locked = false;
    settle(&mut harness);
    // Where a child's cells are on the screen.
    let at = |h: &Harness, c: usize| {
        let app = h.state();
        let g = &app.layout.tabs[0].grid_layout.layouts[0];
        let r = &g.rect;
        let card = egui::Rect::from_min_size(
            app.grid.area.min + egui::vec2(r.x as f32, r.y as f32),
            egui::vec2(r.width as f32, r.height as f32),
        )
        .shrink(crate::ui::style::CELL_GAP);
        crate::widgets::group::Mapping::of(card, g).to_screen(&g.children[c].rect)
    };
    let rect = |h: &Harness, c: usize| {
        let r = &h.state().layout.tabs[0].grid_layout.layouts[0].children[c].rect;
        (r.x, r.y, r.width, r.height)
    };
    let cell = at(&harness, 0).width() / 2.0;

    // Its pause button works, and so does the paused plot: dragging over it
    // looks back rather than moving the graph.
    let pause = super::checklists::painted(&harness, "⏸")
        .expect("a pause button")
        .center();
    click_at(
        &mut harness,
        pause,
        egui::PointerButton::Primary,
        Modifiers::NONE,
    );
    settle(&mut harness);
    assert!(
        super::checklists::painted(&harness, "▶").is_some(),
        "paused"
    );
    let middle = at(&harness, 0).center();
    drag_from(&mut harness, middle, middle + egui::vec2(2.0 * cell, 0.0));
    assert_eq!(
        rect(&harness, 0),
        (0.0, 0.0, 256.0, 256.0),
        "the plot moved"
    );

    // By its title it moves, still paused; its corner resizes it. It goes in
    // the cell under the pointer, so it's picked up over its first column.
    let title = at(&harness, 0).min + egui::vec2(cell / 2.0, 10.0);
    drag_from(&mut harness, title, title + egui::vec2(2.0 * cell, 0.0));
    assert_eq!(rect(&harness, 0), (256.0, 0.0, 256.0, 256.0), "moved");
    assert!(
        super::checklists::painted(&harness, "▶").is_some(),
        "still paused"
    );
    let corner = at(&harness, 0).max - egui::vec2(4.0, 4.0);
    drag_from(&mut harness, corner, corner + egui::vec2(0.0, cell));
    assert_eq!(rect(&harness, 0), (256.0, 0.0, 256.0, 384.0), "resized");

    // Its own right-click menu opens.
    let title = at(&harness, 0).center_top() + egui::vec2(0.0, 10.0);
    click_at(
        &mut harness,
        title,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    settle(&mut harness);
    assert!(harness.query_by_label("Remove from group").is_some());
    harness.key_press(Key::Escape);
    settle(&mut harness);

    // A switch beside it still only moves: a click there sends nothing.
    let flag = at(&harness, 1).center();
    drag_from(&mut harness, flag, flag + egui::vec2(cell, 0.0));
    assert_eq!(rect(&harness, 1), (128.0, 256.0, 128.0, 128.0));

    // Locked and unlocked again, it's still paused.
    for locked in [true, false] {
        harness.state_mut().locked = locked;
        settle(&mut harness);
        assert!(
            super::checklists::painted(&harness, "▶").is_some(),
            "locked: {locked}"
        );
    }
}
