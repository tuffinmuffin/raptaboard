//! Pop-out tabs: a tab in a window of its own (drawn inside the main window
//! here, as egui does without a native window per viewport).

// Tests written by Claude.

use super::*;

/// Tabs "Main" (a Text Display on `/Test/count`) and "Pit" (one on
/// `/Test/number`), the main window showing Main.
fn pop_out_harness(robot: &Robot) -> Harness {
    let mut harness = harness_for(robot);
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 256.0,
        height: 128.0,
    };
    let mut main = Tab::new("Main");
    main.grid_layout.containers = vec![widget("Text Display", "/Test/count", "int", at)];
    let mut pit = Tab::new("Pit");
    pit.grid_layout.containers = vec![widget("Text Display", "/Test/number", "double", at)];
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: vec![main, pit],
        ..ElasticLayout::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    app.locked = false;
    settle(&mut harness);
    harness
}

/// The tab bar's tab `name` (a popped-out tab's window also shows its
/// name, as text).
fn tab_button<'h>(harness: &'h Harness, name: &'h str) -> egui_kittest::Node<'h> {
    use egui_kittest::kittest::NodeT;
    harness
        .get_all_by_label_contains(name)
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::Button)
        .expect("the tab is in the bar")
}

/// Right-click the tab bar's tab `name` and pick `item` from its menu.
fn tab_menu(harness: &mut Harness, name: &str, item: &str) {
    tab_button(harness, name).click_secondary();
    settle(harness);
    harness.get_by_label(item).click();
    settle(harness);
}

/// The topics the app asks the server for, every period together.
fn wanted(harness: &Harness) -> Vec<String> {
    let app = harness.state();
    let topics = app.nt.topics();
    app.tab_topics(&topics)
        .into_iter()
        .flat_map(|(_, names)| names)
        .collect()
}

#[test]
fn a_tab_pops_out_into_its_own_window_and_goes_back() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    assert!(!wanted(&harness).contains(&"/Test/number".to_owned()));
    tab_menu(&mut harness, "Pit", "Pop out");
    let app = harness.state();
    let window = app.layout.tabs[1].window().expect("Pit has a window");
    // The size of the main window's grid.
    assert!(window.width > 500.0 && window.height > 500.0);
    assert_eq!(app.current_tab, 0, "the main window keeps its tab");
    // Its window draws its grid, with its own grid state, and its topics
    // are asked for beside the open tab's.
    assert!(app.pop_outs["Pit"].grid_seen().is_positive());
    let topics = wanted(&harness);
    assert!(topics.contains(&"/Test/number".to_owned()));
    assert!(topics.contains(&"/Test/count".to_owned()));
    // Its bar's Close closes it; the main window stays as it was.
    harness.get_by_label("Close").click();
    settle(&mut harness);
    let app = harness.state();
    assert_eq!(app.layout.tabs[1].window(), None);
    assert_eq!(app.current_tab, 0);
    assert!(app.pop_outs.is_empty());
}

#[test]
fn the_main_window_goes_on_as_before_beside_a_pop_out() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    // Popping out the open tab: the main window still shows it.
    tab_menu(&mut harness, "Main", "Pop out");
    let app = harness.state();
    assert_eq!(app.current_tab, 0);
    assert!(
        app.grid.visible.is_positive(),
        "the main window draws its grid"
    );
    assert!(app.pop_outs["Main"].grid_seen().is_positive());
    assert_eq!(app.shown_tabs(), vec![0]);
    // Clicking a popped-out tab shows it in the main window too: two views,
    // each scrolled and picked on its own. (Here the window is drawn over
    // the tab bar, so not from the bar.)
    harness.state_mut().pop_out(1);
    harness
        .state_mut()
        .run_tab_action(crate::tabs::TabAction::Select(1));
    settle(&mut harness);
    let app = harness.state();
    assert_eq!(app.current_tab, 1);
    assert_eq!(app.shown_tabs(), vec![1, 0]);
    assert!(app.pop_outs["Pit"].grid_seen().is_positive());
    assert!(app.grid.visible.is_positive());
}

#[test]
fn a_popped_out_tab_is_saved_and_undo_leaves_its_window() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    tab_menu(&mut harness, "Pit", "Pop out");
    // A change to save, like moving a window.
    assert!(harness.state().unsaved());
    let text = serde_json::to_string(&harness.state().layout).unwrap();
    let opened: ElasticLayout = serde_json::from_str(&text).unwrap();
    assert!(opened.tabs[1].window().is_some());
    // An edit, then undoing it: the window stays.
    harness
        .state_mut()
        .run_tab_action(crate::tabs::TabAction::New);
    settle(&mut harness);
    assert_eq!(harness.state().layout.tabs.len(), 3);
    let app = harness.state_mut();
    assert!(app.history.undo(&mut app.layout));
    settle(&mut harness);
    let app = harness.state();
    assert_eq!(app.layout.tabs.len(), 2);
    assert!(
        app.layout.tabs[1].window().is_some(),
        "undo closed the window"
    );
}

#[test]
fn a_layout_with_a_popped_out_tab_opens_its_window() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    let app = harness.state_mut();
    app.layout.tabs[1].set_window(Some(raptaboard_layout::TabWindow {
        x: Some(40.0),
        y: Some(60.0),
        width: 640.0,
        height: 400.0,
        locked: false,
    }));
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    settle(&mut harness);
    assert!(harness.state().pop_outs.contains_key("Pit"));
    // Its Size menu makes its grid an exact size, for pictures.
    harness.get_by_label("Size").click();
    settle(&mut harness);
    harness.get_by_label("1280 × 720").click();
    settle(&mut harness);
    let window = harness.state().layout.tabs[1].window().unwrap();
    assert_eq!((window.width, window.height), (1280.0, 720.0));
    assert_eq!((window.x, window.y), (Some(40.0), Some(60.0)));
}

#[test]
fn a_pop_out_has_its_own_lock_and_locked_has_no_bar() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    // Popped out from an unlocked main window: unlocked, with its full bar.
    tab_menu(&mut harness, "Pit", "Pop out");
    assert!(harness.query_by_label("Size").is_some());
    // Its lock button (after the main window's).
    harness
        .get_all_by_label("🔓 Unlocked")
        .last()
        .expect("the window's lock")
        .click();
    settle(&mut harness);
    let app = harness.state();
    assert!(
        app.layout.tabs[1].window().unwrap().locked,
        "locked, and saved so"
    );
    assert!(!app.locked, "the main window stays unlocked");
    // Locked: no bar, and the lock shows only with the pointer at the
    // window's top left corner.
    assert!(harness.query_by_label("Size").is_none());
    assert!(harness.query_by_label("Close").is_none());
    assert!(
        harness.query_by_label("🔒").is_none(),
        "hidden till pointed at"
    );
    let corner = harness.state().pop_outs["Pit"].grid_seen().min;
    harness.hover_at(corner + egui::vec2(2.0, 2.0));
    settle(&mut harness);
    harness.get_by_label("🔒").click();
    settle(&mut harness);
    assert!(!harness.state().layout.tabs[1].window().unwrap().locked);
    assert!(harness.query_by_label("Size").is_some());
}

#[test]
fn a_tabs_picture_shows_the_tab_then_is_taken() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    let dir = std::env::temp_dir().join(format!("raptaboard-tab-picture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pit.png");
    harness.state_mut().picture_of(1, path.clone());
    // The tab shows in the main window first.
    harness.step();
    assert_eq!(harness.state().current_tab, 1);
    assert!(harness.state().pictures.pending());
    settle(&mut harness);
    assert!(
        !harness.state().pictures.pending(),
        "the picture was asked for"
    );
    // Where the harness can draw (a GPU), the picture is the grid's size.
    if path.exists() {
        let grid = harness.state().grid.visible;
        let saved = image::open(&path).unwrap();
        let ppp = harness.ctx.pixels_per_point();
        assert_eq!(saved.width(), (grid.width() * ppp).round() as u32);
        assert!(harness.state().status.starts_with("Saved a picture"));
    }
    std::fs::remove_dir_all(&dir).ok();
}
