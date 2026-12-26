//! A tab's scale: its widgets drawn larger or smaller, and everything on
//! them working where they're drawn.

// Tests written by Claude.

use super::*;
use crate::widgets::group;
use raptaboard_layout::TabScale;

/// The writing layout's widgets (a Toggle Switch first, 256 by 256 at the
/// top left; a List Layout under it) with a Group past them, at `scale`.
fn scaled(robot: &Robot, scale: TabScale, locked: bool) -> Harness {
    let mut harness = writing_harness(robot);
    let app = harness.state_mut();
    let tab = &mut app.layout.tabs[0];
    let at = |x: f64, y: f64, width: f64, height: f64| LayoutRect {
        x,
        y,
        width,
        height,
    };
    let mut group = group::new_group(at(256.0, 256.0, 512.0, 256.0));
    let inside = at(0.0, 0.0, 256.0, 256.0);
    group
        .children
        .push(widget("Toggle Button", "/Test/enabled", "boolean", inside));
    tab.grid_layout.layouts.push(group);
    tab.set_scale(scale);
    app.locked = locked;
    app.tree.shown = false;
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    settle(&mut harness);
    settle(&mut harness);
    harness
}

/// A rectangle in the grid's pixels, on the screen.
fn on_screen(harness: &Harness, r: LayoutRect) -> Rect {
    let grid = &harness.state().grid;
    let min = grid.area.min + egui::vec2(r.x as f32, r.y as f32);
    let size = egui::vec2(r.width as f32, r.height as f32);
    grid.to_screen * Rect::from_min_size(min, size)
}

fn rect_of(harness: &Harness, index: usize) -> LayoutRect {
    harness.state().layout.tabs[0].grid_layout.containers[index].rect
}

const PRIMARY: egui::PointerButton = egui::PointerButton::Primary;

#[test]
fn widgets_are_drawn_and_clicked_at_the_tabs_scale() {
    let robot = Robot::start();
    for (percent, locked) in [(50, true), (50, false), (150, true), (150, false)] {
        let mut harness = scaled(&robot, TabScale::Percent(percent), locked);
        let toggle = on_screen(&harness, rect_of(&harness, 0));
        assert_eq!(toggle.width(), 2.56 * percent as f32);
        let origin = harness.state().grid.on_screen().min;
        assert!((toggle.min - origin).length() < 0.01, "from the top left");
        let now = robot.seen_enabled.get().unwrap_or(false);
        dashboard_has(&mut harness, "/Test/enabled", nt4::Value::Boolean(now));
        click_at(&mut harness, toggle.center(), PRIMARY, Modifiers::NONE);
        server_sees(&mut harness, &robot, !now);
    }
}

#[test]
fn list_and_group_widgets_work_at_the_tabs_scale() {
    let robot = Robot::start();
    let mut harness = scaled(&robot, TabScale::Percent(50), true);
    let lists = harness.state().layout.tabs[0].grid_layout.layouts.clone();
    // The list's first child, in its upper half; the group's, at its left.
    let list = on_screen(&harness, lists[0].rect);
    let group = on_screen(&harness, lists[1].rect);
    for at in [
        list.center_top() + egui::vec2(0.0, list.height() * 0.3),
        group.left_center() + egui::vec2(group.width() * 0.2, 6.0),
    ] {
        let now = robot.seen_enabled.get().unwrap_or(false);
        dashboard_has(&mut harness, "/Test/enabled", nt4::Value::Boolean(now));
        click_at(&mut harness, at, PRIMARY, Modifiers::NONE);
        server_sees(&mut harness, &robot, !now);
    }
}

#[test]
fn widgets_move_and_resize_by_what_the_pointer_covers() {
    let robot = Robot::start();
    let mut harness = scaled(&robot, TabScale::Percent(50), false);
    // The last Text Display, past the others: its title bar, one cell (64
    // points at this scale) right and two down.
    let last = 6;
    let was = rect_of(&harness, last);
    let title = on_screen(&harness, was).center_top() + egui::vec2(0.0, 7.0);
    drag_from(&mut harness, title, title + egui::vec2(64.0, 128.0));
    let moved = LayoutRect {
        x: was.x + 128.0,
        y: was.y + 256.0,
        ..was
    };
    assert_eq!(rect_of(&harness, last), moved);
    // Its corner, one cell narrower and shorter.
    let corner = on_screen(&harness, moved).max - egui::vec2(3.0, 3.0);
    drag_from(&mut harness, corner, corner - egui::vec2(64.0, 64.0));
    let resized = LayoutRect {
        width: 128.0,
        height: 128.0,
        ..moved
    };
    assert_eq!(rect_of(&harness, last), resized);
    // Into the group, at the cell under the pointer.
    let group = harness.state().layout.tabs[0].grid_layout.layouts[1].rect;
    let to = on_screen(&harness, group).right_center() - egui::vec2(40.0, 0.0);
    let title = on_screen(&harness, resized).center_top() + egui::vec2(0.0, 7.0);
    drag_from(&mut harness, title, to);
    let group = &harness.state().layout.tabs[0].grid_layout.layouts[1];
    assert_eq!(group.children.len(), 2, "{:?}", harness.state().status);
}

#[test]
fn a_topic_from_the_tree_lands_under_the_pointer() {
    let robot = Robot::start();
    let mut harness = scaled(&robot, TabScale::Percent(50), false);
    harness.state_mut().tree.shown = true;
    settle(&mut harness);
    open_drive(&mut harness);
    open(&mut harness, "Test");
    let cell = LayoutRect {
        x: 1536.0,
        y: 256.0,
        width: 128.0,
        height: 128.0,
    };
    let to = on_screen(&harness, cell).center();
    let before = harness.state().layout.tabs[0].grid_layout.containers.len();
    drag_row(&mut harness, "count", 0, to);
    let containers = &harness.state().layout.tabs[0].grid_layout.containers;
    assert_eq!(containers.len(), before + 1);
    let new = containers.last().unwrap().rect;
    assert_eq!((new.x, new.y), (cell.x, cell.y));
}

#[test]
fn fit_shows_every_widget_and_shrink_never_enlarges() {
    let robot = Robot::start();
    for scale in [TabScale::Fit, TabScale::Shrink] {
        let harness = scaled(&robot, scale, true);
        let shown = harness.state().grid.on_screen();
        let mut all = Rect::NOTHING;
        for (_, r) in crate::grid::items(&harness.state().layout.tabs[0].grid_layout) {
            all = all.union(on_screen(&harness, r));
        }
        assert!(shown.expand(1.0).contains_rect(all), "{shown:?} {all:?}");
    }
    // Two widgets only: fitted they're large, shrunk the usual size.
    for (scale, larger) in [(TabScale::Fit, true), (TabScale::Shrink, false)] {
        let mut harness = scaled(&robot, scale, true);
        let grid = &mut harness.state_mut().layout.tabs[0].grid_layout;
        grid.containers.truncate(2);
        grid.layouts.clear();
        settle(&mut harness);
        assert_eq!(harness.state().grid.to_screen.scaling > 1.5, larger);
    }
    // Nothing on it: the usual size.
    let mut harness = scaled(&robot, TabScale::Fit, true);
    harness.state_mut().layout.tabs[0].grid_layout = Default::default();
    settle(&mut harness);
    assert_eq!(harness.state().grid.to_screen.scaling, 1.0);
}

#[test]
fn the_tabs_menu_and_ctrl_wheel_set_the_scale() {
    let robot = Robot::start();
    let mut harness = scaled(&robot, TabScale::Percent(100), false);
    let scale = |h: &Harness| h.state().layout.tabs[0].scale();
    let tab = harness.get_by_label("Writing").rect().center();
    click_at(
        &mut harness,
        tab,
        egui::PointerButton::Secondary,
        Modifiers::NONE,
    );
    let entry = harness
        .get_all_by_label_contains("Scale")
        .next()
        .expect("Scale")
        .rect();
    click_at(&mut harness, entry.center(), PRIMARY, Modifiers::NONE);
    harness.get_by_label("Fit to window").click();
    settle(&mut harness);
    assert_eq!(scale(&harness), TabScale::Fit);
    press(&mut harness, Key::Escape);
    harness.state_mut().layout.tabs[0].set_scale(TabScale::Percent(100));
    settle(&mut harness);
    // Ctrl and the wheel, over the grid: a step at a time.
    let over = harness.state().grid.on_screen().center();
    let turn = |h: &mut Harness, by: f32| {
        h.hover_at(over);
        h.step();
        h.event(Event::Zoom(by));
        settle(h);
    };
    turn(&mut harness, 0.97);
    assert_eq!(scale(&harness), TabScale::Percent(100), "not far enough");
    turn(&mut harness, 0.85);
    assert_eq!(scale(&harness), TabScale::Percent(90));
    turn(&mut harness, 1.2);
    turn(&mut harness, 1.2);
    assert_eq!(scale(&harness), TabScale::Percent(110));
    assert!(harness.state().history.can_undo());
    harness.state_mut().locked = true;
    turn(&mut harness, 1.2);
    assert_eq!(scale(&harness), TabScale::Percent(110), "locked");
}

#[test]
fn a_deck_tab_keeps_the_usual_size() {
    let robot = Robot::start();
    let mut harness = scaled(&robot, TabScale::Percent(50), false);
    harness.state_mut().layout.tabs[0].set_deck_model("mk2");
    settle(&mut harness);
    assert_eq!(harness.state().grid.to_screen.scaling, 1.0);
}

/// The book's picture of the Scale menu, on a tab at 75%. With
/// RAPTABOARD_LOOK, the tab at a few scales too, into that folder.
#[test]
#[ignore = "makes the book's picture of the Scale menu: needs a GPU; run with --ignored"]
fn record_scale_picture() {
    let robot = Robot::start();
    let mut app = app_for(&robot);
    app.layout = scaled(&robot, TabScale::Fit, false).state().layout.clone();
    app.tree.shown = false;
    let mut harness = super::clips::drawn_harness(app, egui::vec2(1000.0, 640.0), 1.0);
    let folder = std::env::var("RAPTABOARD_LOOK").ok();
    for (name, scale) in [
        ("fit", TabScale::Fit),
        ("60", TabScale::Percent(60)),
        ("175", TabScale::Percent(175)),
        ("75", TabScale::Percent(75)),
    ] {
        harness.state_mut().layout.tabs[0].set_scale(scale);
        for _ in 0..30 {
            settle(&mut harness);
        }
        if let Some(folder) = &folder {
            let image = harness.render().expect("render");
            super::clips::save_png(&image, &format!("{folder}/scale-{name}.png"));
        }
    }
    let tab = harness.get_by_label("Writing").rect().center();
    let secondary = egui::PointerButton::Secondary;
    click_at(&mut harness, tab, secondary, Modifiers::NONE);
    let entry = harness.get_all_by_label_contains("Scale").next();
    let entry = entry.expect("Scale").rect().center();
    click_at(&mut harness, entry, PRIMARY, Modifiers::NONE);
    settle(&mut harness);
    let image = harness.render().expect("render");
    super::clips::save_png(&image, "book/src/images/window/tab-scale.png");
}
