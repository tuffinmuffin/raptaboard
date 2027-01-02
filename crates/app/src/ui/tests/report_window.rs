//! The notice after a crash, and the window that saves a problem report.

// Tests written by Claude.

use super::robot_page::click;
use super::*;
use crate::run_log::{CutShort, Kind};

/// A window started after `cut_short`, with logs in `logs`.
fn started_after(logs: Option<std::path::PathBuf>, cut_short: Vec<CutShort>) -> Harness {
    let mut app = DashboardApp::new(StartupOptions {
        logs_dir: logs,
        cut_short,
        ..StartupOptions::default()
    })
    .expect("app starts");
    app.sound = crate::sound::Sound::silent();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .allow_missing_glyphs()
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut DashboardApp| app.show(ui), app);
    settle(&mut harness);
    harness
}

fn crash(kind: Kind) -> CutShort {
    CutShort {
        kind,
        crash: Some("index out of bounds (grid.rs:12)".into()),
    }
}

const FROZE: CutShort = CutShort {
    kind: Kind::Main,
    crash: None,
};

#[test]
fn a_start_after_a_normal_end_says_nothing() {
    let harness = started_after(None, vec![]);
    assert!(harness.query_by_label("Save a report…").is_none());
}

#[test]
fn a_crash_is_told_until_it_is_hidden() {
    // The crash is what's told, whatever else there was.
    let mut harness = started_after(None, vec![FROZE, crash(Kind::Main), FROZE]);
    harness.get_by_label("raptaboard crashed the last time");
    click(&mut harness, "Hide this notice");
    let gone = harness.query_by_label("raptaboard crashed the last time");
    assert!(gone.is_none());

    let harness = started_after(None, vec![crash(Kind::Window)]);
    harness.get_by_label("A window of raptaboard's crashed the last time");
    let harness = started_after(None, vec![FROZE]);
    harness.get_by_label("raptaboard didn't close normally the last time");
}

#[test]
fn nothing_is_told_while_the_robot_is_enabled() {
    use crate::types::robot_state::Mode;
    for (mode, told) in [(Mode::Teleop, false), (Mode::Disabled, true)] {
        let app = started_after(None, vec![crash(Kind::Main)]).into_state();
        // Only the notice, as the whole window would see there's no robot.
        let notice = move |ui: &mut egui::Ui, app: &mut DashboardApp| {
            app.robot.mode = Some(mode);
            app.cut_short_notice(ui);
        };
        let harness = egui_kittest::Harness::new_ui_state(notice, app);
        let shown = harness.query_by_label("Save a report…").is_some();
        assert_eq!(shown, told, "{mode:?}");
    }
}

#[test]
fn a_report_has_the_logs_and_what_is_ticked() {
    let dir = std::env::temp_dir().join(format!("raptaboard-report-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.log"), "connected").unwrap();
    std::fs::write(dir.join("a.crash.txt"), "index out of bounds").unwrap();
    let mut harness = started_after(Some(dir.clone()), vec![crash(Kind::Main)]);
    click(&mut harness, "Save a report…");
    harness.get_by_label("Save…");
    harness.state_mut().report.story = "It closed when I moved a widget".into();

    let names = |harness: &Harness| -> Vec<String> {
        let report = harness.state().problem_report();
        report.files.into_iter().map(|(name, _)| name).collect()
    };
    let all = [
        "report.txt",
        "what-happened.txt",
        "layout.json",
        "settings.toml",
        "logs/a.log",
        "logs/a.crash.txt",
    ];
    assert_eq!(names(&harness), all);
    let about = &harness.state().problem_report().files[0].1;
    assert!(
        about.contains("index out of bounds (grid.rs:12)"),
        "{about}"
    );
    click(&mut harness, "The open layout");
    click(&mut harness, "Settings");
    let without = names(&harness);
    assert_eq!(without.len(), 4, "{without:?}");

    // Saved, the notice goes: they know.
    let path = dir.join("report.zip");
    harness.state_mut().save_report(&path);
    settle(&mut harness);
    assert!(path.exists());
    assert!(
        harness
            .query_by_label("raptaboard crashed the last time")
            .is_none()
    );
    harness.get_by_label(&format!("Saved {}", path.display()));

    // Somewhere it can't be.
    harness
        .state_mut()
        .save_report(&dir.join("no/such/report.zip"));
    settle(&mut harness);
    let why = harness.query_all_by_label_contains("Couldn't save").count();
    assert_eq!(why, 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_report_says_which_library_the_robot_has() {
    use crate::types::from_robot::{FORMAT_TOPIC, LIBRARY_TOPIC};
    let robot = Robot::start();
    let mut harness = harness_for(&robot);
    let about = |harness: &Harness| harness.state().problem_report().files[0].1.clone();
    assert!(!about(&harness).contains("The robot's library"));
    let format = robot._server.publish::<i64>(FORMAT_TOPIC);
    format.set(2);
    let library = robot._server.publish::<String>(LIBRARY_TOPIC);
    library.set("raptaboardlib 0.1.0 (C++)".to_owned());
    let says = "The robot's library: raptaboardlib 0.1.0 (C++) (format 2)\n";
    let end = Instant::now() + Duration::from_secs(5);
    while !about(&harness).contains(says) {
        assert!(Instant::now() < end, "{}", about(&harness));
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
}

#[test]
fn the_menu_opens_it_without_a_crash() {
    let mut harness = started_after(None, vec![]);
    click(&mut harness, crate::ui::panels::APP_MENU);
    click(&mut harness, "Save a problem report…");
    harness.get_by_label("Save…");
}

/// The book's picture: `book/src/images/window/problem-report.png`.
#[test]
#[ignore = "saves a picture; needs a GPU"]
fn record_problem_report_picture() {
    let robot = Robot::start();
    let mut app = app_for(&robot);
    app.tree.shown = false;
    let logs = Some("logs".into());
    app.report = crate::ui::report_window::ReportWindow::new(logs, vec![crash(Kind::Main)]);
    let mut harness = super::clips::drawn_harness(app, egui::vec2(900.0, 500.0), 1.0);
    settle(&mut harness);
    click(&mut harness, "Save a report…");
    harness.state_mut().report.story = "The window closed by itself when I moved the graph.".into();
    harness.hover_at(egui::pos2(700.0, 60.0));
    settle(&mut harness);
    let image = harness.render().expect("drawn");
    super::clips::save_png(&image, "book/src/images/window/problem-report.png");
}
