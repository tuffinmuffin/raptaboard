//! The NT tree: picking rows, dragging topics and struct fields onto the grid, a graph and lists, and its right-click menu.

// Tests written by Claude.

use super::*;

#[test]
fn tree_rows_select_with_click_ctrl_and_shift() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open(&mut harness, "Test  (");
    let none = Modifiers::NONE;
    click_row(&mut harness, "count", 0, none);
    assert_eq!(picked(&harness), ["/Test/count"]);
    // Ctrl (Cmd) adds one; clicking it again takes it out.
    click_row(&mut harness, "number", 0, Modifiers::COMMAND);
    assert_eq!(picked(&harness), ["/Test/count", "/Test/number"]);
    click_row(&mut harness, "number", 0, Modifiers::COMMAND);
    assert_eq!(picked(&harness), ["/Test/count"]);
    // Shift takes the rows from the last one clicked (Ctrl clicks count
    // too), in name order: count, enabled, flag, level, mode,
    // modeOptions, number.
    click_row(&mut harness, "count", 0, none);
    click_row(&mut harness, "number", 0, Modifiers::SHIFT);
    assert_eq!(
        picked(&harness),
        [
            "/Test/count",
            "/Test/enabled",
            "/Test/flag",
            "/Test/level",
            "/Test/mode",
            "/Test/modeOptions",
            "/Test/number"
        ]
    );
    // And upwards, from the last click: number back to color.
    click_row(&mut harness, "number", 0, none);
    click_row(&mut harness, "color", 0, Modifiers::SHIFT);
    assert_eq!(
        picked(&harness),
        [
            "/Test/color",
            "/Test/colors",
            "/Test/count",
            "/Test/enabled",
            "/Test/flag",
            "/Test/level",
            "/Test/mode",
            "/Test/modeOptions",
            "/Test/number"
        ]
    );
    // A plain click picks just that row.
    click_row(&mut harness, "flag", 0, none);
    assert_eq!(picked(&harness), ["/Test/flag"]);
    // A click on empty grid clears it.
    click_at(
        &mut harness,
        Pos2::new(1700.0, 1250.0),
        egui::PointerButton::Primary,
        none,
    );
    assert!(picked(&harness).is_empty());
}

#[test]
fn nested_struct_fields_and_struct_array_items_select() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open_drive(&mut harness);
    let none = Modifiers::NONE;
    // A field inside a nested struct: pose → translation → x.
    click_row(&mut harness, "x", 0, none);
    assert_eq!(picked(&harness), ["/Drive/pose translation.x"]);
    // Another branch of the same struct, added: pose → rotation → value
    // (the third "value": both modules come first).
    click_row(&mut harness, "value", 2, Modifiers::COMMAND);
    assert_eq!(
        picked(&harness),
        ["/Drive/pose translation.x", "/Drive/pose rotation.value"]
    );
    // A field of one item of a struct array: modules → [1] → speed.
    click_row(&mut harness, "speed", 1, none);
    assert_eq!(picked(&harness), ["/Drive/modules [1].speed"]);
    // A struct nested in an array item: modules → [0] → angle → value.
    click_row(&mut harness, "value", 0, none);
    assert_eq!(picked(&harness), ["/Drive/modules [0].angle.value"]);
    // Ctrl across topics: the same field of the other item.
    click_row(&mut harness, "value", 1, Modifiers::COMMAND);
    assert_eq!(
        picked(&harness),
        [
            "/Drive/modules [0].angle.value",
            "/Drive/modules [1].angle.value"
        ]
    );
}

#[test]
fn struct_fields_drag_onto_the_grid_as_field_widgets() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open_drive(&mut harness);
    let widgets = |h: &Harness| h.state().layout.tabs[0].grid_layout.containers.clone();
    let before = widgets(&harness).len();
    // A nested field, onto empty grid right of the test widgets (they're
    // five across).
    drag_row(&mut harness, "y", 0, Pos2::new(1700.0, 1150.0));
    assert_eq!(widgets(&harness).len(), before + 1);
    let made = widgets(&harness).pop().unwrap();
    assert_eq!(made.topic(), Some("/Drive/pose"));
    let meta = made.struct_meta().expect("bound to a field");
    assert_eq!(meta.path, ["translation", "y"]);
    assert_eq!(meta.schema_name, "Pose2d");
    // A field of a struct array item, somewhere else.
    drag_row(&mut harness, "speed", 1, Pos2::new(1700.0, 900.0));
    assert_eq!(widgets(&harness).len(), before + 2);
    let made = widgets(&harness).pop().unwrap();
    assert_eq!(made.topic(), Some("/Drive/modules"));
    assert_eq!(made.struct_meta().unwrap().path, ["[1]", "speed"]);
    // Dragging a selected row takes the whole selection with it.
    click_row(&mut harness, "x", 0, Modifiers::NONE);
    click_row(&mut harness, "value", 2, Modifiers::COMMAND);
    drag_row(&mut harness, "x", 0, Pos2::new(1700.0, 650.0));
    assert_eq!(widgets(&harness).len(), before + 4);
}

#[test]
fn topics_dropped_on_a_graph_become_its_lines() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open_drive(&mut harness);
    let widgets = |h: &Harness| h.state().layout.tabs[0].grid_layout.containers.clone();
    let index = widgets(&harness)
        .iter()
        .position(|w| w.widget_type == "Graph")
        .expect("the test layout has a graph");
    let on_graph = {
        let app = harness.state();
        let r = widgets(&harness)[index].rect;
        app.grid.area.min + egui::vec2((r.x + r.width / 2.0) as f32, (r.y + r.height / 2.0) as f32)
    };
    let count = widgets(&harness).len();
    let lines = |h: &Harness| graph::series(&widgets(h)[index]);
    let before = lines(&harness).len();
    // A struct field dropped on the graph is one more line, not a widget.
    drag_row(&mut harness, "y", 0, on_graph);
    assert_eq!(widgets(&harness).len(), count);
    let now = lines(&harness);
    assert_eq!(now.len(), before + 1);
    assert_eq!(
        now.last().unwrap().key.field.as_deref(),
        Some(&["translation".to_string(), "y".to_string()][..])
    );
    assert!(harness.state().status.starts_with("Added a line"));
    // The same again adds nothing, and says so.
    drag_row(&mut harness, "y", 0, on_graph);
    assert_eq!(lines(&harness).len(), before + 1);
    assert!(harness.state().status.starts_with("Nothing new"));
}

#[test]
fn the_right_click_menu_adds_the_selection_and_locking_stops_it() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open_drive(&mut harness);
    let count = |h: &Harness| h.state().layout.tabs[0].grid_layout.containers.len();
    let before = count(&harness);
    // Select two fields in different structs, then right-click one.
    click_row(&mut harness, "x", 0, Modifiers::NONE);
    click_row(&mut harness, "speed", 0, Modifiers::COMMAND);
    right_click_row(&mut harness, "x", 0);
    harness.get_by_label("Add 2 to grid").click();
    settle(&mut harness);
    assert_eq!(count(&harness), before + 2);
    // Right-clicking a row that isn't selected picks just it.
    right_click_row(&mut harness, "y", 0);
    assert_eq!(picked(&harness), ["/Drive/pose translation.y"]);
    // Into a new list, through the submenu.
    harness.get_by_label("Add to list").hover();
    settle(&mut harness);
    harness.get_by_label("New list").click();
    settle(&mut harness);
    let lists = harness.state().layout.tabs[0].grid_layout.layouts.clone();
    assert_eq!(lists.len(), 2);
    assert_eq!(
        lists[1].children[0].struct_meta().unwrap().path,
        ["translation", "y"]
    );
    // Into a new group the same way, in its top-left cell (on the empty
    // tab: this one has no room for a group); the list menu doesn't offer
    // the group.
    harness.state_mut().current_tab = 1;
    settle(&mut harness);
    right_click_row(&mut harness, "y", 0);
    harness.get_by_label("Add to group").hover();
    settle(&mut harness);
    harness.get_by_label("New group").click();
    settle(&mut harness);
    let layouts = harness.state().layout.tabs[1].grid_layout.layouts.clone();
    assert_eq!(layouts.len(), 1, "{}", harness.state().status);
    assert!(crate::widgets::group::is_group(&layouts[0]));
    assert_eq!(layouts[0].children.len(), 1);
    let inside = layouts[0].children[0].rect;
    assert_eq!((inside.x, inside.y), (0.0, 0.0));
    right_click_row(&mut harness, "y", 0);
    harness.get_by_label("Add to list").hover();
    settle(&mut harness);
    assert!(harness.query_by_label("Group").is_none(), "not a list");
    harness.key_press(Key::Escape);
    settle(&mut harness);
    harness.state_mut().current_tab = 0;
    settle(&mut harness);
    // Locked: rows still select, but there's no menu and no dragging.
    harness.state_mut().locked = true;
    settle(&mut harness);
    right_click_row(&mut harness, "x", 0);
    assert_eq!(picked(&harness), ["/Drive/pose translation.x"]);
    assert!(harness.query_by_label("Add to grid").is_none());
    harness.key_press(Key::Escape);
    settle(&mut harness);
    let before = count(&harness);
    drag_row(&mut harness, "y", 0, Pos2::new(1500.0, 1150.0));
    assert_eq!(count(&harness), before);
}

#[test]
fn add_as_makes_any_type_that_shows_the_topic_and_sets_it_up() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open(&mut harness, "Test  (");
    let widgets = |h: &Harness| h.state().layout.tabs[0].grid_layout.containers.clone();
    let before = widgets(&harness).len();
    // A string topic as an Enum Dropdown: set up as the settings dialog
    // sets up a type picked there, its names found in /Test/modeOptions.
    add_as(&mut harness, "mode", 0, "Enum Dropdown");
    assert_eq!(widgets(&harness).len(), before + 1);
    let made = widgets(&harness).pop().unwrap();
    assert_eq!(made.widget_type, "Enum Dropdown");
    assert_eq!(made.topic(), Some("/Test/mode"));
    assert_eq!(made.properties["enum_source"], "topic");
    assert_eq!(made.properties["options_topic"], "/Test/modeOptions");
    // A number as a Graph, with a graph's own update period.
    add_as(&mut harness, "number", 0, "Graph");
    let made = widgets(&harness).pop().unwrap();
    assert_eq!(made.widget_type, "Graph");
    assert_eq!(
        made.period(),
        crate::widgets::find("Graph").map(|g| g.default_period())
    );
}

#[test]
fn a_topic_dropped_on_a_widget_pushes_it_aside() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open(&mut harness, "Test  (");
    let grid = |h: &Harness| h.state().layout.tabs[0].grid_layout.clone();
    let first = grid(&harness).containers[0].clone();
    assert_eq!((first.rect.x, first.rect.y), (0.0, 0.0));
    let before = grid(&harness).containers.len();
    // Onto the first widget's top-left cell.
    let to = harness.state().grid.area.min + egui::vec2(64.0, 64.0);
    drag_row(&mut harness, "flag", 0, to);
    let after = grid(&harness);
    assert_eq!(after.containers.len(), before + 1);
    let made = after.containers.last().unwrap();
    assert_eq!(made.topic(), Some("/Test/flag"));
    assert_eq!((made.rect.x, made.rect.y), (0.0, 0.0));
    // The widget that was there moved, and nothing covers anything.
    // (Still first in the list: new widgets go on the end.)
    let moved = &after.containers[0];
    assert_ne!(moved.rect, first.rect);
    let rects: Vec<_> = crate::grid::items(&after)
        .into_iter()
        .map(|(_, r)| r)
        .collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(!a.overlaps(b), "{a:?} on {b:?}");
        }
    }
}

#[test]
fn a_topic_dropped_on_a_group_goes_into_the_cell_under_the_pointer() {
    use crate::widgets::group;
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // Just a group on the tab, four cells by two.
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 512.0,
        height: 256.0,
    };
    let app = harness.state_mut();
    app.layout.tabs[0].grid_layout = raptaboard_layout::GridLayout::default();
    app.layout.tabs[0]
        .grid_layout
        .layouts
        .push(group::new_group(at));
    settle(&mut harness);
    open(&mut harness, "Test  (");
    let area = harness.state().grid.area;
    let card = Rect::from_min_size(area.min, egui::vec2(512.0, 256.0)).shrink(4.0);
    let grid = harness.state().layout.tabs[0].grid_layout.clone();
    let m = group::Mapping::of(card, &grid.layouts[0]);
    let third = LayoutRect {
        x: 2.0 * group::INNER_CELL,
        y: group::INNER_CELL,
        width: group::INNER_CELL,
        height: group::INNER_CELL,
    };
    drag_row(&mut harness, "flag", 0, m.to_screen(&third).center());
    let grid = harness.state().layout.tabs[0].grid_layout.clone();
    assert!(grid.containers.is_empty(), "not onto the grid");
    let inside = &grid.layouts[0].children;
    assert_eq!(inside.len(), 1);
    assert_eq!(inside[0].topic(), Some("/Test/flag"));
    assert_eq!(inside[0].rect, third);
}

#[test]
fn with_alt_topics_go_over_widgets_and_lists_not_into_them() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    // A widget two cells wide, and an empty list two by two below it.
    let grid: raptaboard_layout::GridLayout = serde_json::from_value(serde_json::json!({
        "containers": [{"title": "wide", "x": 0.0, "y": 0.0, "width": 256.0, "height": 128.0,
            "type": "Text Display", "properties": {"topic": "/Test/number"}}],
        "layouts": [{"title": "list", "x": 0.0, "y": 256.0, "width": 256.0, "height": 256.0,
            "type": "List Layout", "properties": {}, "children": []}]
    }))
    .unwrap();
    harness.state_mut().layout.tabs[0].grid_layout = grid;
    settle(&mut harness);
    open(&mut harness, "Test  (");
    let area = harness.state().grid.area;
    harness.event(egui::Event::ModifiersChanged(Modifiers::ALT));
    // Onto the wide widget's left half: over it, not pushing it.
    drag_row(&mut harness, "flag", 0, area.min + egui::vec2(64.0, 64.0));
    // Onto the list: over it, not into it.
    drag_row(&mut harness, "count", 0, area.min + egui::vec2(64.0, 320.0));
    harness.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    settle(&mut harness);
    let grid = &harness.state().layout.tabs[0].grid_layout;
    assert!(grid.layouts[0].children.is_empty(), "not into the list");
    let at = |topic: &str| {
        let w = grid
            .containers
            .iter()
            .find(|w| w.topic() == Some(topic))
            .unwrap_or_else(|| panic!("no {topic}"));
        (w.rect.x, w.rect.y)
    };
    assert_eq!(at("/Test/number"), (0.0, 0.0), "the wide one stayed");
    assert_eq!(at("/Test/flag"), (0.0, 0.0));
    assert_eq!(at("/Test/count"), (0.0, 256.0));
    assert_eq!(grid.overlap_problem(), None);
}

/// Whether the tree has a control to change `topic`.
fn can_change(harness: &Harness, topic: &str) -> bool {
    harness.query_by_label(&format!("Change {topic}")).is_some()
}

/// Click the control for `topic`'s value.
fn change(harness: &mut Harness, topic: &str) {
    let at = harness.get_by_label(&format!("Change {topic}")).rect();
    let primary = egui::PointerButton::Primary;
    click_at(harness, at.center(), primary, Modifiers::NONE);
}

fn key(harness: &mut Harness, key: Key) {
    harness.key_press(key);
    settle(harness);
}

#[test]
fn values_change_in_the_tree_only_with_edit_values_ticked() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    harness.state_mut().locked = true;
    open(&mut harness, "Test  (");
    row_soon(&mut harness, "enabled", 0);
    assert!(!can_change(&harness, "/Test/enabled"));
    harness.get_by_label("Edit values").click();
    settle(&mut harness);

    // A boolean, there and back.
    change(&mut harness, "/Test/enabled");
    server_sees(&mut harness, &robot, true);
    change(&mut harness, "/Test/enabled");
    server_sees(&mut harness, &robot, false);
    // The row under it wasn't clicked.
    assert!(picked(&harness).is_empty());

    // A number: typed over the old one, sent with Enter.
    let setpoint = |harness: &mut Harness, wanted: f64| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while robot.seen_setpoint.get() != Some(wanted) {
            assert!(Instant::now() < deadline, "{:?}", robot.seen_setpoint.get());
            settle(harness);
        }
    };
    let typed = |harness: &mut Harness, text: &str| {
        harness.event(Event::Text(text.into()));
        settle(harness);
    };
    change(&mut harness, "/Test/setpoint");
    typed(&mut harness, "12.5");
    key(&mut harness, Key::Enter);
    setpoint(&mut harness, 12.5);
    // Escape sends nothing, and neither does something that isn't a number.
    change(&mut harness, "/Test/setpoint");
    typed(&mut harness, "99");
    key(&mut harness, Key::Escape);
    assert!(can_change(&harness, "/Test/setpoint"), "the box closed");
    change(&mut harness, "/Test/setpoint");
    typed(&mut harness, "lots");
    key(&mut harness, Key::Enter);
    assert!(
        !can_change(&harness, "/Test/setpoint"),
        "still open, to fix"
    );
    setpoint(&mut harness, 12.5);

    // Lists can't be changed, and unticked nothing can.
    assert!(!can_change(&harness, "/Test/numbers"));
    harness.get_by_label("Edit values").click();
    settle(&mut harness);
    assert!(!can_change(&harness, "/Test/enabled"));
    harness.get_by_label("Edit values").click();
    settle(&mut harness);
    assert!(
        can_change(&harness, "/Test/setpoint"),
        "the box didn't stay"
    );
}

/// Pick `choice` in the dropdown for `topic`.
fn pick(harness: &mut Harness, topic: &str, choice: &str) {
    change(harness, topic);
    settle(harness);
    // The popup's: widgets on the grid may have a button for it too.
    let at = harness
        .query_all_by_label(choice)
        .map(|node| node.rect().center())
        .min_by(|a, b| a.x.total_cmp(&b.x));
    let at = at.expect("in the popup");
    click_at(harness, at, egui::PointerButton::Primary, Modifiers::NONE);
}

/// Draw until `seen` gives `wanted`.
fn until<T: PartialEq + std::fmt::Debug>(
    harness: &mut Harness,
    seen: impl Fn() -> Option<T>,
    wanted: T,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while seen().as_ref() != Some(&wanted) {
        assert!(Instant::now() < deadline, "{:?}, not {wanted:?}", seen());
        settle(harness);
    }
}

#[test]
fn a_topic_with_its_names_beside_it_is_a_dropdown_to_change() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open(&mut harness, "Test  (");
    row_soon(&mut harness, "mode", 0);
    harness.get_by_label("Edit values").click();
    settle(&mut harness);
    pick(&mut harness, "/Test/mode", "Shooting");
    until(&mut harness, || robot.seen_mode.get(), "Shooting".into());
    assert!(picked(&harness).is_empty(), "the row wasn't clicked");
    // One that isn't listed can still be typed.
    pick(&mut harness, "/Test/mode", "Type another…");
    harness.event(Event::Text("Climbing".into()));
    settle(&mut harness);
    key(&mut harness, Key::Enter);
    until(&mut harness, || robot.seen_mode.get(), "Climbing".into());

    // An int is shown with its name, and its number is sent.
    let level = robot._server.publish::<Vec<String>>("/Test/levelNames");
    level.set(vec!["Low".into(), "High".into()]);
    let until_there = Instant::now() + Duration::from_secs(10);
    while harness
        .state()
        .nt
        .topics()
        .iter()
        .all(|t| &*t.name != "/Test/levelNames")
    {
        assert!(Instant::now() < until_there);
        settle(&mut harness);
    }
    settle(&mut harness);
    settle(&mut harness);
    pick(&mut harness, "/Test/level", "High (1)");
    until(&mut harness, || robot.seen_level.get(), 1);
}

#[test]
fn a_chooser_is_a_dropdown_to_change() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    open(&mut harness, "Test  (");
    row_soon(&mut harness, "Auto", 0);
    assert!(!can_change(&harness, "/Test/Auto"));
    harness.get_by_label("Edit values").click();
    settle(&mut harness);
    // Nobody has published where the pick goes yet.
    pick(&mut harness, "/Test/Auto", "Right");
    until(&mut harness, || robot.seen_selected.get(), "Right".into());
}

#[test]
fn a_change_that_cannot_be_sent_says_why() {
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let unsent = crate::tree::edit::Change {
        topic: "/Test/nobody".into(),
        value: nt4::Value::Boolean(true),
        publish: None,
    };
    harness.state_mut().tree.selection.edits.send.push(unsent);
    settle(&mut harness);
    let status = &harness.state().status;
    assert!(status.contains("/Test/nobody"), "{status}");
    assert_eq!(harness.state().sound.played(), 1);
}

/// The book's picture: `book/src/images/window/edit-values.png`.
#[test]
#[ignore = "saves a picture; needs a GPU"]
fn record_edit_values_picture() {
    let robot = Robot::start();
    let app = app_for(&robot);
    let mut harness = super::clips::drawn_harness(app, egui::vec2(760.0, 560.0), 1.0);
    open(&mut harness, "Test  (");
    harness.get_by_label("Edit values").click();
    settle(&mut harness);
    row_soon(&mut harness, "number", 0);
    change(&mut harness, "/Test/number");
    harness.event(Event::Text("12.5".into()));
    harness.hover_at(egui::pos2(600.0, 60.0));
    settle(&mut harness);
    let image = harness.render().expect("drawn");
    super::clips::save_png(&image, "book/src/images/window/edit-values.png");
}
