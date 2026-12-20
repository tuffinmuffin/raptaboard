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
    // Its bar puts it back, and the main window shows it.
    harness.get_by_label("Back to the main window").click();
    settle(&mut harness);
    let app = harness.state();
    assert_eq!(app.layout.tabs[1].window(), None);
    assert_eq!(app.current_tab, 1);
    assert!(app.pop_outs.is_empty());
}

#[test]
fn popping_out_the_open_tab_moves_the_main_window_to_another() {
    let robot = Robot::start();
    let mut harness = pop_out_harness(&robot);
    tab_menu(&mut harness, "Main", "Pop out");
    assert_eq!(harness.state().current_tab, 1);
    // Clicking a popped-out tab brings its window forward; the main window
    // stays on its tab.
    tab_button(&harness, "Main").click();
    settle(&mut harness);
    assert_eq!(harness.state().current_tab, 1);
    // With every tab out, the main window says where its tab is. (Here
    // the first window is drawn over the tab bar, so not from its menu.)
    harness.state_mut().pop_out(1);
    settle(&mut harness);
    assert!(
        harness
            .query_by_label("\"Pit\" is in its own window.")
            .is_some()
    );
    assert_eq!(harness.state().shown_tabs(), vec![0, 1]);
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
