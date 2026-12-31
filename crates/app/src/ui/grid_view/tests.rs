//! Dragging, dropping and clicking on the grid.

// Tests written by Claude.
use super::draw::PIN_HEAD;
use super::*;

#[test]
fn a_drag_near_an_edge_pushes_that_way_harder_closer() {
    let shown = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(400.0, 300.0));
    let push = |x: f32, y: f32| edge_push(shown, Some(Pos2::new(x, y)));
    assert_eq!(push(300.0, 200.0), Vec2::ZERO, "the middle");
    assert!(push(495.0, 200.0).x > 0.8 && push(495.0, 200.0).y == 0.0);
    assert!(push(480.0, 200.0).x < push(495.0, 200.0).x, "harder closer");
    assert!(push(105.0, 200.0).x < -0.8, "left");
    assert!(push(300.0, 345.0).y > 0.8, "bottom");
    let corner = push(495.0, 55.0);
    assert!(
        corner.x > 0.8 && corner.y < -0.8,
        "a corner pushes both ways"
    );
    // Past the edge (the pointer left the grid) it pushes fully.
    assert_eq!(push(520.0, 200.0).x, 1.0);
    // Far away, or no pointer: nothing.
    assert_eq!(push(900.0, 200.0), Vec2::ZERO);
    assert_eq!(edge_push(shown, None), Vec2::ZERO);
}

#[test]
fn the_extent_is_how_far_widgets_and_lists_reach() {
    let mut grid = raptaboard_layout::GridLayout::default();
    assert_eq!(extent(&grid), Vec2::ZERO);
    let mut w: WidgetContainer = serde_json::from_value(serde_json::json!({
        "title": "A", "x": 3200, "y": 128, "width": 256, "height": 128,
        "type": "Text Display", "properties": {}
    }))
    .unwrap();
    grid.containers.push(w.clone());
    w.rect.x = 0.0;
    w.rect.y = 2400.0;
    grid.containers.push(w);
    assert_eq!(extent(&grid), Vec2::new(3456.0, 2528.0));
}
use crate::cli::StartupOptions;
use eframe::egui::{Event, PointerButton, RawInput};
use raptaboard_layout::ElasticLayout;

/// A 128-pixel grid with a Text Display at (0, 0), another at (384, 0),
/// and an empty List Layout at (0, 256), all one cell (the list two
/// tall).
const LAYOUT: &str = r#"{
    "version": 1.0, "grid_size": 128,
    "tabs": [{ "name": "Test", "grid_layout": {
        "layouts": [{ "title": "List", "x": 0, "y": 256, "width": 128, "height": 256,
                      "type": "List Layout", "properties": {}, "children": [] }],
        "containers": [
            { "title": "A", "x": 0, "y": 0, "width": 128, "height": 128,
              "type": "Text Display", "properties": { "topic": "/A" } },
            { "title": "B", "x": 384, "y": 0, "width": 128, "height": 128,
              "type": "Text Display", "properties": { "topic": "/B" } }
        ]
    }}]
}"#;

/// The app with [`LAYOUT`] open and unlocked, and nowhere to save
/// settings.
fn app() -> DashboardApp {
    let mut app = DashboardApp::new(StartupOptions::default()).expect("app starts");
    app.layout = ElasticLayout::from_json(LAYOUT).expect("test layout parses");
    app.current_tab = 0;
    app.locked = false;
    app
}

/// One frame of just the grid, with `events`; returns the grid's top
/// left on screen.
fn frame(ctx: &egui::Context, app: &mut DashboardApp, events: Vec<Event>) -> Pos2 {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
        events,
        ..Default::default()
    };
    let mut origin = Pos2::ZERO;
    let mut output = ctx.run_ui(raw, |ui| {
        origin = ui.available_rect_before_wrap().min;
        app.grid(ui, &HashMap::new(), Instant::now());
    });
    output.textures_delta.clear();
    origin
}

/// One frame with `events`, and where the text `title` was drawn (its
/// left edge on screen), if it was.
fn drawn_at(
    ctx: &egui::Context,
    app: &mut DashboardApp,
    events: Vec<Event>,
    title: &str,
) -> Option<f32> {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        app.grid(ui, &HashMap::new(), Instant::now());
    });
    output.textures_delta.clear();
    fn find(shape: &egui::Shape, title: &str) -> Option<f32> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == title => Some(t.pos.x),
            egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, title)),
            _ => None,
        }
    }
    output.shapes.iter().find_map(|s| find(&s.shape, title))
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// Press at `from` (grid pixels), move to `to` in steps, and let go.
fn drag(ctx: &egui::Context, app: &mut DashboardApp, from: (f32, f32), to: (f32, f32)) {
    let origin = frame(ctx, app, vec![]);
    let start = origin + Vec2::new(from.0, from.1);
    let end = origin + Vec2::new(to.0, to.1);
    frame(ctx, app, vec![Event::PointerMoved(start)]);
    frame(ctx, app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + (end - start) * (step as f32 / 8.0);
        frame(ctx, app, vec![Event::PointerMoved(at)]);
    }
    frame(ctx, app, vec![button(end, false)]);
    frame(ctx, app, vec![]);
}

fn click(ctx: &egui::Context, app: &mut DashboardApp, at: (f32, f32)) {
    let origin = frame(ctx, app, vec![]);
    let p = origin + Vec2::new(at.0, at.1);
    frame(ctx, app, vec![Event::PointerMoved(p)]);
    frame(ctx, app, vec![button(p, true)]);
    frame(ctx, app, vec![button(p, false)]);
    frame(ctx, app, vec![]);
}

fn rect_of(app: &DashboardApp, widget: usize) -> (f64, f64, f64, f64) {
    let r = app.layout.tabs[0].grid_layout.containers[widget].rect;
    (r.x, r.y, r.width, r.height)
}

#[test]
fn dragging_a_widget_moves_it_to_the_nearest_cell() {
    let ctx = egui::Context::default();
    let mut app = app();
    // Two cells right and a bit: snaps to x = 256.
    drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 270.0, 40.0));
    assert_eq!(rect_of(&app, 0), (256.0, 0.0, 128.0, 128.0));
    assert_eq!(app.selected, Some(Item::Widget(0)));
    assert!(app.grid.drag.is_none());
}

#[test]
fn dragging_the_corner_resizes() {
    let ctx = egui::Context::default();
    let mut app = app();
    // The resize corner is the bottom right few points of the widget.
    drag(&ctx, &mut app, (124.0, 124.0), (124.0 + 128.0, 124.0));
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 256.0, 128.0));
}

#[test]
fn a_drop_onto_another_widget_pushes_it_aside_in_one_undo() {
    let ctx = egui::Context::default();
    let mut app = app();
    app.history = crate::edit::History::new(&app.layout);
    // A onto B: A goes there, and B to the nearest free cell, beside it
    // on the left (as near as right; on the same row, the left wins).
    drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
    assert_eq!(rect_of(&app, 0), (384.0, 0.0, 128.0, 128.0));
    assert_eq!(rect_of(&app, 1), (256.0, 0.0, 128.0, 128.0));
    assert_eq!(
        app.status,
        "Moved 1 widget out of the way (hold Alt to overlap instead)"
    );
    // One undo puts both back.
    app.history.record(&app.layout);
    assert!(app.history.undo(&mut app.layout));
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
}

/// The grid's view in a window 768 by 512 points, as the tests draw it.
fn test_view(origin: Pos2) -> GridView {
    let window = Rect::from_min_size(origin, egui::vec2(768.0, 512.0));
    GridView {
        area: window,
        visible: window,
        cell: 128.0,
        room: (768.0, 512.0),
    }
}

#[test]
fn pack_fill_and_pin_from_the_menus_each_say_what_they_did() {
    let ctx = egui::Context::default();
    let mut app = app();
    let origin = frame(&ctx, &mut app, vec![]);
    let view = test_view(origin);
    // B pinned: Pack slides A and the list but not B.
    app.arrange(false, None, Some((Item::Widget(1), true)), view);
    assert!(Item::Widget(1).pinned(&app.layout.tabs[0].grid_layout));
    app.layout.tabs[0].grid_layout.containers[0].rect.y = 128.0;
    app.arrange(true, None, None, view);
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0), "pinned");
    let list = app.layout.tabs[0].grid_layout.layouts[0].rect;
    assert_eq!((list.x, list.y), (0.0, 128.0), "the list slid up under A");
    assert_eq!(app.status, "Packed: moved 2 widgets");
    app.arrange(true, None, None, view);
    assert_eq!(app.status, "Already packed");
    // A fills the space left of B: three columns, the whole window's
    // height but the list's column below it.
    app.arrange(false, Some(Item::Widget(0)), None, view);
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 384.0, 128.0));
    assert_eq!(app.selected, Some(Item::Widget(0)));
    app.arrange(false, Some(Item::Widget(0)), None, view);
    assert_eq!(app.status, "No empty space next to it");
}

#[test]
fn a_drop_onto_a_pinned_widget_is_refused_and_pins_show_while_unlocked() {
    let ctx = egui::Context::default();
    let mut app = app();
    Item::Widget(1).set_pinned(&mut app.layout.tabs[0].grid_layout, true);
    drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0), "refused");
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
    // The pin is drawn unlocked, not locked.
    let pins = |app: &mut DashboardApp| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| app.grid(ui, &HashMap::new(), Instant::now()));
        output.textures_delta.clear();
        fn count(shape: &egui::Shape) -> usize {
            match shape {
                egui::Shape::Circle(c) if c.radius == PIN_HEAD => 1,
                egui::Shape::Vec(v) => v.iter().map(count).sum(),
                _ => 0,
            }
        }
        output.shapes.iter().map(|s| count(&s.shape)).sum::<usize>()
    };
    assert_eq!(pins(&mut app), 1);
    app.locked = true;
    assert_eq!(pins(&mut app), 0);
}

/// [`drag`] with Alt held all the way.
fn alt_drag(ctx: &egui::Context, app: &mut DashboardApp, from: (f32, f32), to: (f32, f32)) {
    let held = |m| Event::ModifiersChanged(m);
    let origin = frame(ctx, app, vec![held(egui::Modifiers::ALT)]);
    let start = origin + Vec2::new(from.0, from.1);
    let end = origin + Vec2::new(to.0, to.1);
    frame(ctx, app, vec![Event::PointerMoved(start)]);
    frame(ctx, app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + (end - start) * (step as f32 / 8.0);
        frame(ctx, app, vec![Event::PointerMoved(at)]);
    }
    frame(ctx, app, vec![button(end, false)]);
    frame(ctx, app, vec![held(egui::Modifiers::NONE)]);
}

#[test]
fn with_alt_a_widget_goes_over_others_instead_of_pushing_them() {
    let ctx = egui::Context::default();
    let mut app = app();
    // B made two cells wide, so A can cover half of it.
    app.layout.tabs[0].grid_layout.containers[1].rect.width = 256.0;
    // Alt: A over B's left half, nothing pushed, A in front.
    alt_drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
    assert_eq!(rect_of(&app, 0), (384.0, 0.0, 128.0, 128.0));
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 256.0, 128.0), "B stayed");
    let grid = &app.layout.tabs[0].grid_layout;
    assert!(Item::Widget(0).may_overlap(grid));
    assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(0));
    assert_eq!(grid.overlap_problem(), None);
    // A click there picks A, drawn on top.
    click(&ctx, &mut app, (430.0, 60.0));
    assert_eq!(app.selected, Some(Item::Widget(0)));

    // Alt over all of B would hide it: refused, and said.
    app.layout.tabs[0].grid_layout.containers[0].rect.width = 256.0;
    alt_drag(&ctx, &mut app, (420.0, 40.0), (420.0, 40.0 + 128.0));
    alt_drag(&ctx, &mut app, (420.0, 168.0), (420.0, 40.0));
    assert_eq!(app.status, "It would hide a widget completely there");

    // Without Alt, A moved back onto B pushes B aside as before.
    let mut app = super::tests::app();
    drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
    assert_ne!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
    assert!(
        app.status.ends_with("(hold Alt to overlap instead)"),
        "{}",
        app.status
    );
}

#[test]
fn with_alt_a_widget_goes_over_a_list_not_into_it() {
    let ctx = egui::Context::default();
    let mut app = app();
    // A onto the list's top half (the list is two cells tall).
    alt_drag(&ctx, &mut app, (40.0, 40.0), (40.0, 256.0 + 40.0));
    let grid = &app.layout.tabs[0].grid_layout;
    assert!(grid.layouts[0].children.is_empty(), "not put in the list");
    assert_eq!(grid.containers.len(), 2);
    assert_eq!(rect_of(&app, 0), (0.0, 256.0, 128.0, 128.0));
    assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(0));
}

/// The texts drawn in one frame, in the order they're painted (layer
/// by layer, bottom to top).
fn painted_texts(ctx: &egui::Context, app: &mut DashboardApp) -> Vec<String> {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
        ..Default::default()
    };
    let mut output = ctx.run_ui(raw, |ui| app.grid(ui, &HashMap::new(), Instant::now()));
    output.textures_delta.clear();
    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in &output.shapes {
        texts(&s.shape, &mut out);
    }
    out
}

#[test]
fn a_widget_over_a_group_is_drawn_in_front_or_behind_its_widgets_by_its_place() {
    let ctx = egui::Context::default();
    let mut app = app();
    // A group, four cells by two, at (256, 256), with a widget inside;
    // A moved over the group's top-left cell, in front.
    let grid = &mut app.layout.tabs[0].grid_layout;
    let g = grid::add_group(grid, (256.0, 256.0), 128.0, (768.0, 512.0)).unwrap();
    let mut inside = grid.containers[1].clone();
    inside.title = "Inside".into();
    inside.rect = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: group::INNER_CELL,
        height: group::INNER_CELL,
    };
    grid.layouts[g].children.push(inside);
    let over = LayoutRect {
        x: 256.0,
        y: 256.0,
        width: 128.0,
        height: 128.0,
    };
    assert!(grid::fits_over(grid, Item::Widget(0), over));
    grid::place_over(grid, Item::Widget(0), over);
    assert_eq!(grid.overlap_problem(), None);
    let at = |texts: &[String], t: &str| {
        texts
            .iter()
            .position(|x| x == t)
            .unwrap_or_else(|| panic!("{t} not drawn: {texts:?}"))
    };
    // In front: painted after the group's widgets.
    frame(&ctx, &mut app, vec![]);
    let texts = painted_texts(&ctx, &mut app);
    assert!(at(&texts, "A") > at(&texts, "Inside"), "{texts:?}");
    // Sent back: painted before them, under the group.
    Item::Widget(0).to_front_or_back(&mut app.layout.tabs[0].grid_layout, false);
    frame(&ctx, &mut app, vec![]);
    let texts = painted_texts(&ctx, &mut app);
    assert!(at(&texts, "A") < at(&texts, "Inside"), "{texts:?}");
    // A click where it's in front of the group picks it; behind, the
    // group.
    click(&ctx, &mut app, (256.0 + 20.0, 256.0 + 60.0));
    assert_eq!(app.selected, Some(Item::List(g)));
    Item::Widget(0).to_front_or_back(&mut app.layout.tabs[0].grid_layout, true);
    click(&ctx, &mut app, (256.0 + 20.0, 256.0 + 60.0));
    assert_eq!(app.selected, Some(Item::Widget(0)));
}

#[test]
fn with_alt_a_widget_goes_over_part_of_a_group_and_a_group_over_a_widget() {
    let ctx = egui::Context::default();
    let mut app = app();
    let g = grid::add_group(
        &mut app.layout.tabs[0].grid_layout,
        (256.0, 256.0),
        128.0,
        (768.0, 512.0),
    )
    .unwrap();
    // A, Alt-dragged onto the group's top-left cell: over it, nothing
    // pushed, and not into it.
    alt_drag(&ctx, &mut app, (40.0, 40.0), (256.0 + 40.0, 256.0 + 40.0));
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(rect_of(&app, 0), (256.0, 256.0, 128.0, 128.0));
    assert!(grid.layouts[g].children.is_empty(), "not into the group");
    assert_eq!(
        (grid.layouts[g].rect.x, grid.layouts[g].rect.y),
        (256.0, 256.0)
    );
    assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(0));

    // A group two cells wide, Alt-dragged by its title over half of B
    // (two cells wide too): over it, B stays.
    let mut app = super::tests::app();
    let grid = &mut app.layout.tabs[0].grid_layout;
    grid.containers[1].rect.width = 256.0;
    let g = grid::add_group(grid, (256.0, 256.0), 128.0, (768.0, 512.0)).unwrap();
    grid.layouts[g].rect.width = 256.0;
    let b = grid.containers[1].rect;
    alt_drag(
        &ctx,
        &mut app,
        (256.0 + 40.0, 256.0 + 12.0),
        (512.0 + 40.0, 12.0),
    );
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(
        (grid.layouts[g].rect.x, grid.layouts[g].rect.y),
        (512.0, 0.0),
        "{}",
        app.status
    );
    assert_eq!(grid.containers[1].rect, b, "B stayed");
    assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::List(g));
    assert_eq!(grid.overlap_problem(), None);
}

#[test]
fn a_widget_goes_into_a_group_moves_and_resizes_there_and_comes_back_out() {
    let ctx = egui::Context::default();
    let mut app = app();
    // A group, four cells by two, at (256, 256); inside, a 4 by 2 grid.
    let g = grid::add_group(
        &mut app.layout.tabs[0].grid_layout,
        (256.0, 256.0),
        128.0,
        (768.0, 512.0),
    )
    .unwrap();
    let grid_of = |app: &DashboardApp| app.layout.tabs[0].grid_layout.clone();
    let group_rect = grid_of(&app).layouts[g].rect;
    assert_eq!((group_rect.x, group_rect.y), (256.0, 256.0));
    // Inner cells in grid coordinates (the tests' drag positions).
    let m = |app: &DashboardApp| {
        let l = &grid_of(app).layouts[g];
        let card = Rect::from_min_size(
            Pos2::new(l.rect.x as f32, l.rect.y as f32),
            egui::vec2(l.rect.width as f32, l.rect.height as f32),
        )
        .shrink(CELL_GAP);
        group::Mapping::of(card, l)
    };
    let cell = |app: &DashboardApp, c: f64, r: f64| {
        let p = m(app)
            .to_screen(&LayoutRect {
                x: c * group::INNER_CELL,
                y: r * group::INNER_CELL,
                width: group::INNER_CELL,
                height: group::INNER_CELL,
            })
            .center();
        (p.x, p.y)
    };
    let inner = |c: f64, r: f64, w: f64, h: f64| LayoutRect {
        x: c * group::INNER_CELL,
        y: r * group::INNER_CELL,
        width: w * group::INNER_CELL,
        height: h * group::INNER_CELL,
    };

    // A into the group's second cell.
    let to = cell(&app, 1.0, 0.0);
    drag(&ctx, &mut app, (40.0, 40.0), to);
    let now = grid_of(&app);
    assert_eq!(now.containers.len(), 1, "A left the grid");
    assert_eq!(now.layouts[g].children.len(), 1);
    assert_eq!(now.layouts[g].children[0].title, "A");
    assert_eq!(now.layouts[g].children[0].rect, inner(1.0, 0.0, 1.0, 1.0));

    // Moved within the group, to the last cell of the second row.
    let from = cell(&app, 1.0, 0.0);
    let to = cell(&app, 3.0, 1.0);
    drag(&ctx, &mut app, from, to);
    assert_eq!(
        grid_of(&app).layouts[g].children[0].rect,
        inner(3.0, 1.0, 1.0, 1.0)
    );
    // And back to the first cell.
    let from = cell(&app, 3.0, 1.0);
    let to = cell(&app, 0.0, 0.0);
    drag(&ctx, &mut app, from, to);
    assert_eq!(
        grid_of(&app).layouts[g].children[0].rect,
        inner(0.0, 0.0, 1.0, 1.0)
    );

    // Its corner dragged to the middle of the second row's second cell:
    // two cells by two.
    let corner = m(&app).to_screen(&inner(0.0, 0.0, 1.0, 1.0)).max - egui::vec2(3.0, 3.0);
    let to = cell(&app, 1.0, 1.0);
    drag(&ctx, &mut app, (corner.x, corner.y), to);
    assert_eq!(
        grid_of(&app).layouts[g].children[0].rect,
        inner(0.0, 0.0, 2.0, 2.0)
    );

    // Out onto the empty grid at the top right.
    let from = cell(&app, 0.0, 0.0);
    drag(&ctx, &mut app, from, (from.0 + 300.0, 20.0));
    let now = grid_of(&app);
    assert!(now.layouts[g].children.is_empty(), "out of the group");
    let a = now.containers.iter().find(|w| w.title == "A").unwrap();
    assert_eq!(
        (a.rect.width, a.rect.height),
        (256.0, 256.0),
        "two cells by two"
    );
}

#[test]
fn escape_calls_a_drag_off_and_letting_go_then_drops_nothing() {
    let escape = Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    let ctx = egui::Context::default();
    let mut app = app();
    app.selected = None;
    // Hold A over B (pushing B aside), then Escape, then let go there.
    let origin = frame(&ctx, &mut app, vec![]);
    let start = origin + Vec2::new(40.0, 40.0);
    let over_b = start + Vec2::new(384.0, 0.0);
    frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
    frame(&ctx, &mut app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + (over_b - start) * (step as f32 / 8.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    }
    assert!(app.grid.drag.is_some());
    frame(&ctx, &mut app, vec![escape.clone()]);
    assert!(app.grid.drag.is_none(), "called off");
    assert_eq!(app.status, "Drag cancelled");
    // B is drawn back in its own place at once.
    let b_x = drawn_at(&ctx, &mut app, vec![], "B").expect("B drawn") - origin.x;
    assert!(b_x >= 384.0, "B's title at {b_x}");
    frame(&ctx, &mut app, vec![button(over_b, false)]);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));

    // A resize called off the same way keeps the old size.
    let corner = origin + Vec2::new(124.0, 124.0);
    frame(&ctx, &mut app, vec![Event::PointerMoved(corner)]);
    frame(&ctx, &mut app, vec![button(corner, true)]);
    for step in 1..=8 {
        let at = corner + Vec2::new(256.0 * step as f32 / 8.0, 0.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    }
    frame(&ctx, &mut app, vec![escape]);
    frame(
        &ctx,
        &mut app,
        vec![button(corner + Vec2::new(256.0, 0.0), false)],
    );
    frame(&ctx, &mut app, vec![]);
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
}

#[test]
fn a_list_child_dragged_out_onto_a_widget_pushes_it_aside() {
    let ctx = egui::Context::default();
    let mut app = app();
    let child: WidgetContainer = serde_json::from_value(serde_json::json!({
        "title": "C", "x": 0, "y": 0, "width": 128, "height": 128,
        "type": "Text Display", "properties": { "topic": "/C" }
    }))
    .unwrap();
    app.layout.tabs[0].grid_layout.layouts[0]
        .children
        .push(child);
    let origin = frame(&ctx, &mut app, vec![]);
    let list = app.layout.tabs[0].grid_layout.layouts[0].clone();
    let card = Rect::from_min_size(
        origin + Vec2::new(list.rect.x as f32, list.rect.y as f32),
        Vec2::new(list.rect.width as f32, list.rect.height as f32),
    )
    .shrink(CELL_GAP);
    let row = list_layout::rows_on_screen(card, &list)[0].row;
    // Hold the row in its middle, and move it so its corner lands on
    // B's cell.
    let start = row.center();
    let b_corner = origin + Vec2::new(384.0, 0.0);
    let end = start + (b_corner - row.min);
    frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
    frame(&ctx, &mut app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + (end - start) * (step as f32 / 8.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    }
    assert!(app.grid.child_drag.is_some(), "the child is being dragged");
    frame(&ctx, &mut app, vec![button(end, false)]);
    frame(&ctx, &mut app, vec![]);
    let grid = &app.layout.tabs[0].grid_layout;
    assert!(grid.layouts[0].children.is_empty(), "out of the list");
    let c = grid.containers.iter().find(|w| w.title == "C").unwrap();
    assert_eq!((c.rect.x, c.rect.y), (384.0, 0.0));
    assert_ne!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0), "B moved");
}

#[test]
fn with_alt_list_children_go_over_widgets_and_lists_not_aside_or_into_them() {
    let ctx = egui::Context::default();
    let mut app = app();
    // B two cells wide, so the child can cover half of it.
    app.layout.tabs[0].grid_layout.containers[1].rect.width = 256.0;
    let child: WidgetContainer = serde_json::from_value(serde_json::json!({
        "title": "C", "x": 0, "y": 0, "width": 128, "height": 128,
        "type": "Text Display", "properties": { "topic": "/C" }
    }))
    .unwrap();
    let mut d = child.clone();
    d.title = "D".into();
    app.layout.tabs[0].grid_layout.layouts[0]
        .children
        .extend([child, d]);
    let held = |m| Event::ModifiersChanged(m);
    let origin = frame(&ctx, &mut app, vec![held(egui::Modifiers::ALT)]);
    let list = app.layout.tabs[0].grid_layout.layouts[0].clone();
    let card = Rect::from_min_size(
        origin + Vec2::new(list.rect.x as f32, list.rect.y as f32),
        Vec2::new(list.rect.width as f32, list.rect.height as f32),
    )
    .shrink(CELL_GAP);
    let row = list_layout::rows_on_screen(card, &list)[0].row;
    let start = row.center();
    let end = start + (origin + Vec2::new(384.0, 0.0) - row.min);
    frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
    frame(&ctx, &mut app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + (end - start) * (step as f32 / 8.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    }
    // Nothing drawn pushed aside while it's held over B.
    assert!(app.grid.child_drag.is_some());
    frame(&ctx, &mut app, vec![button(end, false)]);
    frame(&ctx, &mut app, vec![held(egui::Modifiers::NONE)]);
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(grid.layouts[0].children.len(), 1, "C out of the list");
    let c = grid.containers.iter().position(|w| w.title == "C").unwrap();
    assert_eq!(rect_of(&app, c), (384.0, 0.0, 128.0, 128.0));
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 256.0, 128.0), "B stayed");
    assert!(Item::Widget(c).may_overlap(grid));
    assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(c));
    assert_eq!(grid.overlap_problem(), None);
    // D, held over its own list with Alt (one cell by two): onto the
    // grid over the list's top cell, not back into the list.
    frame(&ctx, &mut app, vec![held(egui::Modifiers::ALT)]);
    let list = app.layout.tabs[0].grid_layout.layouts[0].clone();
    let card = Rect::from_min_size(
        origin + Vec2::new(list.rect.x as f32, list.rect.y as f32),
        Vec2::new(list.rect.width as f32, list.rect.height as f32),
    )
    .shrink(CELL_GAP);
    let row = list_layout::rows_on_screen(card, &list)[0].row;
    let start = row.center();
    let corner = origin + Vec2::new(list.rect.x as f32, list.rect.y as f32);
    let end = start + (corner - row.min);
    frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
    frame(&ctx, &mut app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + (end - start) * (step as f32 / 8.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    }
    frame(&ctx, &mut app, vec![button(end, false)]);
    frame(&ctx, &mut app, vec![held(egui::Modifiers::NONE)]);
    let grid = &app.layout.tabs[0].grid_layout;
    assert!(grid.layouts[0].children.is_empty(), "D out of the list");
    let d = grid.containers.iter().position(|w| w.title == "D").unwrap();
    assert_eq!(rect_of(&app, d), (list.rect.x, list.rect.y, 128.0, 128.0));
    assert_eq!(grid.overlap_problem(), None);
}

#[test]
fn widgets_in_the_way_are_drawn_where_they_will_go_during_the_drag() {
    let ctx = egui::Context::default();
    let mut app = app();
    // Press on A and hold it over B.
    let origin = frame(&ctx, &mut app, vec![]);
    let start = origin + Vec2::new(40.0, 40.0);
    frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
    frame(&ctx, &mut app, vec![button(start, true)]);
    for step in 1..=8 {
        let at = start + Vec2::new(384.0 * step as f32 / 8.0, 0.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
    }
    let window = Rect::from_min_size(origin, egui::vec2(768.0, 512.0));
    let grid_view = GridView {
        area: window,
        visible: window,
        cell: 128.0,
        room: (768.0, 512.0),
    };
    let view = |app: &DashboardApp| app.pushed_aside(&ctx, grid_view, None);
    let pushed = view(&app);
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].0, Item::Widget(1));
    assert_eq!(pushed[0].1.x, 256.0);
    // Nothing has moved yet, but B is drawn where it would go: a cell
    // and a half left of its own middle.
    assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
    let b_x = drawn_at(&ctx, &mut app, vec![], "B").expect("B drawn") - origin.x;
    assert!((256.0..384.0).contains(&b_x), "B's title at {b_x}");
    // Back off B: it stays put.
    let back = start + Vec2::new(128.0, 0.0);
    frame(&ctx, &mut app, vec![Event::PointerMoved(back)]);
    assert!(view(&app).is_empty());
    let b_x = drawn_at(&ctx, &mut app, vec![], "B").expect("B drawn") - origin.x;
    assert!(b_x >= 384.0, "B's title back at {b_x}");
    frame(&ctx, &mut app, vec![button(back, false)]);
}

#[test]
fn a_widget_dropped_on_a_list_goes_into_it() {
    let ctx = egui::Context::default();
    let mut app = app();
    drag(&ctx, &mut app, (40.0, 40.0), (40.0, 256.0 + 100.0));
    let grid = &app.layout.tabs[0].grid_layout;
    assert_eq!(grid.layouts[0].children.len(), 1);
    assert_eq!(grid.layouts[0].children[0].title, "A");
    assert_eq!(grid.containers.len(), 1);
    assert_eq!(app.selected, Some(Item::List(0)));
}

#[test]
fn clicks_select_widgets_and_empty_grid_clears_the_selection() {
    let ctx = egui::Context::default();
    let mut app = app();
    click(&ctx, &mut app, (420.0, 60.0));
    assert_eq!(app.selected, Some(Item::Widget(1)));
    click(&ctx, &mut app, (650.0, 400.0));
    assert_eq!(app.selected, None);
}

#[test]
fn nothing_moves_while_locked() {
    let ctx = egui::Context::default();
    let mut app = app();
    app.locked = true;
    drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 270.0, 40.0));
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
}

/// A graph in a Group takes input on a layer above the grid's, where it
/// would come before a widget in front of the Group.
#[test]
fn a_widget_in_front_of_a_graph_in_a_group_is_the_one_clicked_and_dragged() {
    let ctx = egui::Context::default();
    let mut app = app();
    // A group with a graph filling it, and A in front of its first cell.
    let grid = &mut app.layout.tabs[0].grid_layout;
    let g = grid::add_group(grid, (256.0, 256.0), 128.0, (1024.0, 768.0)).unwrap();
    let mut graph = grid.containers[1].clone();
    graph.widget_type = "Graph".into();
    graph.rect = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 4.0 * group::INNER_CELL,
        height: 2.0 * group::INNER_CELL,
    };
    grid.layouts[g].children.push(graph.clone());
    let over = LayoutRect {
        x: 256.0,
        y: 256.0,
        width: 128.0,
        height: 128.0,
    };
    grid::place_over(grid, Item::Widget(0), over);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);

    click(&ctx, &mut app, (256.0 + 60.0, 256.0 + 100.0));
    assert_eq!(app.selected, Some(Item::Widget(0)));
    // Beside A, the graph is still the group's to move.
    click(&ctx, &mut app, (256.0 + 300.0, 256.0 + 100.0));
    assert_eq!(app.selected, Some(Item::List(g)));

    drag(&ctx, &mut app, (256.0 + 60.0, 256.0 + 100.0), (60.0, 100.0));
    assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
    let children = &app.layout.tabs[0].grid_layout.layouts[g].children;
    assert_eq!(children.len(), 1, "the graph stays in the group");
    assert_eq!(children[0].rect, graph.rect);
}
