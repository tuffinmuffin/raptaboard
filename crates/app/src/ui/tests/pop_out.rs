//! Pop-out tabs: a tab in a window of its own. The window is a program of
//! its own in the app; here it's a second app, headless, linked to the main
//! one by pipes as the program is ([`PipeLaunch`]).

// Tests written by Claude.

use super::*;
use crate::ui::pop_out::{Launch, Launched};
use crate::window_link::{self, ToWindow};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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

/// The window ends of a window the main window started: its input and
/// output.
type WindowEnds = (String, std::io::PipeReader, std::io::PipeWriter);

/// Starts windows as pipes, keeping the window's ends for the test to make
/// a window from ([`window_harness`]).
#[derive(Clone, Default)]
pub(super) struct PipeLaunch(pub(super) Arc<Mutex<Vec<WindowEnds>>>);

impl Launch for PipeLaunch {
    fn launch(&self, tab: &str) -> std::io::Result<Launched> {
        let (window_in, to) = std::io::pipe()?;
        let (from, window_out) = std::io::pipe()?;
        self.0
            .lock()
            .unwrap()
            .push((tab.to_owned(), window_in, window_out));
        Ok(Launched {
            to: Box::new(to),
            from: Box::new(from),
            child: None,
        })
    }
}

impl PipeLaunch {
    /// The names of the tabs whose windows were started, in order.
    pub(super) fn started(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|w| w.0.clone()).collect()
    }
}

/// The main window of [`pop_out_harness`], starting windows with the
/// launcher returned.
fn main_harness(robot: &Robot) -> (Harness, PipeLaunch) {
    let mut harness = pop_out_harness(robot);
    let launch = PipeLaunch::default();
    harness
        .state_mut()
        .launch_windows_with(Box::new(launch.clone()));
    (harness, launch)
}

/// The window that `launch` last started, not drawn yet, and whether the main
/// one has closed it.
pub(super) fn window_app(launch: &PipeLaunch) -> (DashboardApp, Arc<AtomicBool>) {
    let (_, input, output) = launch.0.lock().unwrap().pop().expect("a window started");
    let mut input = std::io::BufReader::new(input);
    let showing = window_link::first_showing(&mut input).expect("told what to show");
    let gone = Arc::new(AtomicBool::new(false));
    let flag = gone.clone();
    let from = window_link::receive::<ToWindow>(
        Box::new(input),
        Box::new(|| {}),
        Box::new(move || flag.store(true, Ordering::SeqCst)),
    );
    let mut app =
        DashboardApp::new_window(StartupOptions::default(), showing, Box::new(output), from)
            .expect("the window starts");
    app.sound = crate::sound::Sound::silent();
    (app, gone)
}

/// A tab's own window: the app as `raptaboard window` runs it, for the
/// window the main window started last, connected to the robot. The flag
/// turns true when the main window has gone (its input ended).
pub(super) fn window_harness(launch: &PipeLaunch) -> (Harness, Arc<AtomicBool>) {
    let (app, gone) = window_app(launch);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .allow_missing_glyphs()
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut DashboardApp| app.show(ui), app);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !connected(harness.state()) {
        assert!(Instant::now() < deadline, "the window never connected");
        harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    settle(&mut harness);
    (harness, gone)
}

/// Frames of both windows until `done` (messages cross on threads), for
/// up to 10 s.
pub(super) fn pump(
    main: &mut Harness,
    window: &mut Harness,
    done: impl Fn(&Harness, &Harness) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(main, window) {
        assert!(Instant::now() < deadline, "the windows never agreed");
        main.step();
        window.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    main.step();
    window.step();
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
fn a_tab_pops_out_into_a_window_of_its_own_and_goes_back() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    tab_menu(&mut main, "Pit", "Pop out");
    let app = main.state();
    let window = app.layout.tabs[1].window().expect("Pit has a window");
    // The size of the main window's grid.
    assert!(window.width > 500.0 && window.height > 500.0);
    assert_eq!(app.current_tab, 0, "the main window keeps its tab");
    assert_eq!(launch.started(), vec!["Pit".to_owned()]);
    // The window shows Pit alone: no tab bar, its topics asked for there;
    // the main window goes on showing Main.
    let (mut window, main_gone) = window_harness(&launch);
    assert_eq!(window.state().current_tab, 1);
    assert!(window.state().grid.visible.is_positive());
    assert!(window.query_by_label_contains("Main").is_none());
    assert!(wanted(&window).contains(&"/Test/number".to_owned()));
    assert!(!wanted(&main).contains(&"/Test/number".to_owned()));
    // Its bar's Close: the tab goes back, and the window's input ends.
    window.get_by_label("Close").click();
    pump(&mut main, &mut window, |m, _| m.state().pop_outs.is_empty());
    let app = main.state();
    assert_eq!(app.layout.tabs[1].window(), None);
    assert_eq!(app.current_tab, 0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !main_gone.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the window's input never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn closing_the_main_window_closes_the_tabs_windows() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    tab_menu(&mut main, "Pit", "Pop out");
    let (_window, main_gone) = window_harness(&launch);
    assert!(!main_gone.load(Ordering::SeqCst));
    drop(main);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !main_gone.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the window's input never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn edits_cross_between_the_windows_and_undo_is_the_main_windows() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    tab_menu(&mut main, "Pit", "Pop out");
    let (mut window, _) = window_harness(&launch);
    // An edit in the window reaches the main window, as an edit there.
    window.state_mut().layout.tabs[1]
        .grid_layout
        .containers
        .clear();
    pump(&mut main, &mut window, |m, _| {
        m.state().layout.tabs[1].grid_layout.containers.is_empty()
    });
    assert!(main.state().layout.tabs[1].window().is_some());
    // Undo in the window is the main window's: the widget comes back to both.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    pump(&mut main, &mut window, |m, w| {
        m.state().layout.tabs[1].grid_layout.containers.len() == 1
            && w.state().layout.tabs[1].grid_layout.containers.len() == 1
    });
    assert!(
        main.state().layout.tabs[1].window().is_some(),
        "undo closed the window"
    );
    // An edit in the main window reaches the window.
    main.state_mut().layout.tabs[1].grid_layout.containers[0].title = "Renamed".into();
    pump(&mut main, &mut window, |_, w| {
        w.state().layout.tabs[1].grid_layout.containers[0].title == "Renamed"
    });
}

#[test]
fn a_popped_out_tab_is_saved_and_ctrl_s_in_its_window_saves() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    tab_menu(&mut main, "Pit", "Pop out");
    // A change to save, like moving a window.
    assert!(main.state().unsaved());
    let dir = std::env::temp_dir().join(format!("raptaboard-pop-out-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("layout.json");
    main.state_mut().file.path = Some(path.clone());
    let (mut window, _) = window_harness(&launch);
    window.key_press_modifiers(Modifiers::COMMAND, Key::S);
    pump(&mut main, &mut window, |m, _| !m.state().unsaved());
    let saved = crate::layout_file::load(&path).unwrap();
    assert!(saved.tabs[1].window().is_some());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_layout_with_a_popped_out_tab_opens_its_window_where_it_was() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    let app = main.state_mut();
    app.layout.tabs[1].set_window(Some(raptaboard_layout::TabWindow {
        x: Some(40.0),
        y: Some(60.0),
        width: 640.0,
        height: 400.0,
        locked: true,
    }));
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    settle(&mut main);
    assert_eq!(launch.started(), vec!["Pit".to_owned()]);
    // Its native window: the tab's name, its grid's size (no bar: locked),
    // where it was.
    let showing = {
        let ends = launch.0.lock().unwrap();
        let mut input = std::io::BufReader::new(ends[0].1.try_clone().unwrap());
        window_link::first_showing(&mut input).unwrap()
    };
    let viewport = crate::ui::window_viewport(&showing);
    assert_eq!(viewport.title.as_deref(), Some("Pit - raptaboard"));
    assert_eq!(viewport.inner_size, Some(egui::vec2(640.0, 400.0)));
    assert_eq!(viewport.position, Some(egui::pos2(40.0, 60.0)));
}

#[test]
fn a_window_has_its_own_lock_and_locked_has_no_bar() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    // Popped out from an unlocked main window: unlocked, with its bar.
    tab_menu(&mut main, "Pit", "Pop out");
    let (mut window, _) = window_harness(&launch);
    assert!(window.query_by_label("Size").is_some());
    // Its Size menu makes its grid an exact size, for pictures.
    window.get_by_label("Size").click();
    settle(&mut window);
    window.get_by_label("1280 × 720").click();
    pump(&mut main, &mut window, |m, _| {
        m.state().layout.tabs[1]
            .window()
            .is_some_and(|w| (w.width, w.height) == (1280.0, 720.0))
    });
    window.get_by_label("🔓 Unlocked").click();
    pump(&mut main, &mut window, |m, _| {
        m.state().layout.tabs[1].window().unwrap().locked
    });
    assert!(!main.state().locked, "the main window stays unlocked");
    // Locked: no bar, and the lock shows only with the pointer at the
    // window's top left corner.
    assert!(window.query_by_label("Size").is_none());
    assert!(window.query_by_label("Close").is_none());
    assert!(
        window.query_by_label("🔒").is_none(),
        "hidden till pointed at"
    );
    let corner = window.state().grid.visible.min;
    window.hover_at(corner + egui::vec2(2.0, 2.0));
    settle(&mut window);
    window.get_by_label("🔒").click();
    pump(&mut main, &mut window, |m, _| {
        !m.state().layout.tabs[1].window().unwrap().locked
    });
    assert!(window.query_by_label("Size").is_some());
}

#[test]
fn show_its_window_asks_the_window_to_come_forward() {
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    tab_menu(&mut main, "Pit", "Pop out");
    let ends = launch.0.lock().unwrap().pop().unwrap();
    tab_menu(&mut main, "Pit", "Show its window");
    let mut input = std::io::BufReader::new(ends.1);
    let mut line = String::new();
    // The first Show, then the Focus.
    use std::io::BufRead;
    input.read_line(&mut line).unwrap();
    line.clear();
    input.read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<ToWindow>(&line).unwrap(),
        ToWindow::Focus
    );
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
    // The screenshot needs a GPU (the harness draws it with wgpu): without
    // one (Linux CI), the rest is left out.
    if !has_gpu() {
        std::fs::remove_dir_all(&dir).ok();
        return;
    }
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

/// Whether wgpu finds a graphics adapter here (none on Linux CI).
fn has_gpu() -> bool {
    std::panic::catch_unwind(|| {
        egui_kittest::wgpu::create_render_state(
            egui_kittest::wgpu::default_wgpu_setup(),
            Default::default(),
        )
    })
    .is_ok()
}

#[test]
fn a_window_draws_its_tab_at_the_tabs_scale() {
    use raptaboard_layout::TabScale;
    let robot = Robot::start();
    let (mut main, launch) = main_harness(&robot);
    main.state_mut().layout.tabs[1].set_scale(TabScale::Percent(75));
    settle(&mut main);
    tab_menu(&mut main, "Pit", "Pop out");
    let (mut window, _) = window_harness(&launch);
    let drawn = |h: &Harness| h.state().grid.to_screen.scaling;
    assert_eq!((drawn(&main), drawn(&window)), (1.0, 0.75));
    // Changed in either, it changes in both.
    main.state_mut().layout.tabs[1].set_scale(TabScale::Percent(150));
    pump(&mut main, &mut window, |_, w| drawn(w) == 1.5);
    window.state_mut().layout.tabs[1].set_scale(TabScale::Percent(50));
    pump(&mut main, &mut window, |m, _| {
        m.state().layout.tabs[1].scale() == TabScale::Percent(50)
    });
}
