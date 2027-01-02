//! Telling the user that raptaboard didn't end well the last time, and the
//! "Save a problem report" window, which makes a file with the logs
//! (`crate::problem_report`) for them to look at and send if they want.
//!
//! The notice is a line in the bar, never a pop-up: raptaboard may have just
//! been started again in the middle of a match.
//!
//! Written by Claude.

use std::fmt::Write as _;

use eframe::egui;

use super::DashboardApp;
use crate::problem_report::Report;
use crate::run_log::{self, CutShort, Kind};
use crate::startup_error::ISSUES_URL;

/// The window's state.
pub(super) struct ReportWindow {
    pub(super) open: bool,
    /// The earlier runs that were cut short; emptied once the user knows.
    pub(super) cut_short: Vec<CutShort>,
    /// Where the logs are; `None` for none.
    pub(super) logs: Option<std::path::PathBuf>,
    /// What the user says happened.
    pub(super) story: String,
    /// Put the open layout in.
    pub(super) layout: bool,
    /// Put the settings in.
    pub(super) settings: bool,
    /// How saving went.
    said: Option<Result<String, String>>,
}

impl ReportWindow {
    pub(super) fn new(logs: Option<std::path::PathBuf>, cut_short: Vec<CutShort>) -> Self {
        ReportWindow {
            open: false,
            cut_short,
            logs,
            story: String::new(),
            layout: true,
            settings: true,
            said: None,
        }
    }

    /// What happened to the earlier runs, in a line, and more about it.
    fn notice(&self) -> Option<(&'static str, String)> {
        // A crash says more than one that only never ended.
        let worst = self.cut_short.iter().max_by_key(|c| c.crash.is_some())?;
        Some(match (&worst.crash, worst.kind) {
            (Some(why), Kind::Main) => ("raptaboard crashed the last time", why.clone()),
            (Some(why), Kind::Window) => (
                "A window of raptaboard's crashed the last time",
                why.clone(),
            ),
            (None, _) => (
                "raptaboard didn't close normally the last time",
                "It crashed or froze, or it was ended while it was open, such as by \
                 turning the computer off."
                    .to_owned(),
            ),
        })
    }
}

impl DashboardApp {
    /// The raptaboard menu's item.
    pub(super) fn report_menu_item(&mut self, ui: &mut egui::Ui) {
        let item = ui.button("Save a problem report…").on_hover_text(
            "Makes a file with raptaboard's logs, to send to whoever helps you. \
             Nothing is sent by itself",
        );
        if item.clicked() {
            self.open_report();
        }
    }

    fn open_report(&mut self) {
        self.report.open = true;
        self.report.said = None;
    }

    /// The notice in the bar after a run that was cut short. Not while the
    /// robot is enabled.
    pub(super) fn cut_short_notice(&mut self, ui: &mut egui::Ui) {
        if self.robot_running() {
            return;
        }
        let Some((says, more)) = self.report.notice() else {
            return;
        };
        ui.separator();
        ui.colored_label(ui.visuals().warn_fg_color, says)
            .on_hover_text(more);
        if ui
            .small_button("Save a report…")
            .on_hover_text("Make a file with what raptaboard noted, to send to whoever helps you")
            .clicked()
        {
            self.open_report();
        }
        let hide = ui.small_button("×").on_hover_text("Hide this");
        hide.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "Hide this notice")
        });
        if hide.clicked() {
            self.report.cut_short.clear();
        }
    }

    /// What goes in the report, as it's ticked now.
    pub(super) fn problem_report(&self) -> Report {
        let mut about = format!("{}\n", run_log::about_this_program());
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(about, "Saved {now}, this computer's time");
        for cut in &self.report.cut_short {
            let how = cut.crash.as_deref().unwrap_or("it never got to its end");
            let _ = writeln!(
                about,
                "An earlier run was cut short ({:?}): {how}",
                cut.kind
            );
        }
        if let Some(content) = &self.packs.store {
            for pack in content.all_installed() {
                let _ = writeln!(
                    about,
                    "Content pack: {} {}",
                    pack.pack.id, pack.pack.version
                );
            }
        }
        if let Some(library) = self.checklists.robot.about_library() {
            let _ = writeln!(about, "The robot's library: {library}");
        }
        let mut report = Report::default();
        report.add("report.txt", &about);
        report.add("what-happened.txt", &self.report.story);
        if self.report.layout {
            report.add("layout.json", &self.layout.to_json());
        }
        if self.report.settings {
            report.add("settings.toml", &self.current_settings(None).to_toml());
        }
        if let Some(logs) = &self.report.logs {
            report.add_logs(logs);
        }
        report
    }

    /// The window, while it's open.
    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        if !self.report.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Save a problem report")
            .id(egui::Id::unique("report_window"))
            .open(&mut open)
            // Below the bars, so it doesn't cover the notice that opened it.
            .default_pos([16.0, super::settings_window::SETTINGS_TOP])
            .default_width(460.0)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| self.report_contents(ui));
        self.report.open = open;
    }

    fn report_contents(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "This makes a zip file about raptaboard for whoever helps you. Nothing is sent: \
             you choose where to save it and who gets it.",
        );
        ui.add_space(6.0);
        let name = ui.label("What happened, and what were you doing?").id;
        ui.add(
            egui::TextEdit::multiline(&mut self.report.story)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(name);
        ui.add_space(6.0);
        ui.label("In the file:");
        ui.label(
            "• The versions of raptaboard, your system, the content packs and the robot's library",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("• The logs of the last few times raptaboard ran");
            if let Some(logs) = &self.report.logs
                && ui
                    .small_button("Look at them")
                    .on_hover_text(logs.display().to_string())
                    .clicked()
            {
                let folder = logs.display().to_string();
                ui.ctx().open_url(egui::OpenUrl::new_tab(folder));
            }
        });
        ui.checkbox(&mut self.report.layout, "The open layout");
        ui.checkbox(&mut self.report.settings, "Settings")
            .on_hover_text("Such as the team number and the robot's address");
        ui.weak("Checklist results and the names in them are never in it.");
        ui.add_space(6.0);
        if ui.button("Save…").clicked() {
            let day = chrono::Local::now().format("%Y-%m-%d_%H-%M");
            let path = rfd::FileDialog::new()
                .add_filter("Zip file", &["zip"])
                .set_file_name(format!("raptaboard-report-{day}.zip"))
                .save_file();
            if let Some(path) = path {
                self.save_report(&path);
            }
        }
        match &self.report.said {
            Some(Ok(saved)) => {
                ui.label(saved);
                ui.horizontal_wrapped(|ui| {
                    ui.label("To report it to raptaboard's makers, attach it at");
                    ui.hyperlink_to("raptaboard's issues", ISSUES_URL);
                });
                ui.weak("Anyone can read what's posted there, so look inside the file first.");
            }
            Some(Err(why)) => {
                ui.colored_label(ui.visuals().error_fg_color, why);
            }
            None => {}
        }
    }

    /// Saves the report as `path`.
    pub(super) fn save_report(&mut self, path: &std::path::Path) {
        self.report.said = Some(match self.problem_report().save(path) {
            Ok(()) => {
                // They know now.
                self.report.cut_short.clear();
                Ok(format!("Saved {}", path.display()))
            }
            Err(why) => Err(format!("Couldn't save {}: {why}", path.display())),
        });
    }
}
