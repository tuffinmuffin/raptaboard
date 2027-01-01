//! The checklist screen's results: the run just finished, and the runs saved
//! on this computer.

use std::path::PathBuf;

use eframe::egui::{self, RichText};

use super::{Checklists, Past, big, colored, mark, notice, outcome_color};
use crate::checklist_runs::SavedRun;
use crate::types::checklist_report::{self, Report};
use crate::types::from_robot::{About as RunAbout, Outcome};
use crate::widgets::shared::colors;

/// The most lines under a past run about what didn't pass.
const MOST_REASONS: usize = 4;

impl Checklists {
    /// How the run went, with what didn't pass first.
    pub(super) fn results_page(&mut self, ui: &mut egui::Ui) {
        let report = checklist_report::report(&self.board.lists.run, &self.board.now.state);
        self.report_heading(ui, &report);
        if !report.message.is_empty() {
            ui.label(RichText::new(&report.message).size(18.0));
        }
        let (mut again, mut web) = (false, false);
        ui.horizontal_wrapped(|ui| {
            if ui.add(colored("Done", colors::GREEN)).clicked() {
                self.showing = None;
            }
            again = ui.add(big("Do it again")).clicked();
            web = self.runs.dir().is_some() && ui.add(web_button()).clicked();
        });
        if web {
            let run = self.runs.with_id(&self.board.now.state.id);
            self.open_web_page(ui.ctx(), run.as_ref());
        }
        self.show_web_page(ui);
        if let Some(problem) = &self.board.now.problem {
            notice(ui, colors::ORANGE, problem);
        }
        report_lines(ui, &report);
        if again {
            self.showing = None;
            self.chosen = self.board.now.state.path.first().cloned();
        }
    }

    /// The top of a run's results: its title and how it ended.
    pub(super) fn report_heading(&mut self, ui: &mut egui::Ui, report: &Report) {
        ui.horizontal(|ui| {
            mark(ui, report.result, false);
            let mut title = RichText::new(format!("{}: {}", report.name, report.ended()))
                .size(28.0)
                .strong();
            if let Some(result) = report.result {
                title = title.color(outcome_color(result));
            }
            ui.label(title);
            self.corner_buttons(ui);
        });
    }

    /// The runs saved on this computer, or the one picked.
    pub(super) fn past_page(&mut self, ui: &mut egui::Ui) {
        let Some(mut past) = self.past.take() else {
            return;
        };
        let mut back = false;
        if let Some(run) = past.open.and_then(|i| past.runs.get(i)) {
            self.report_heading(ui, &run.report);
            let mut about = with_match(&run.about);
            about += &run.when();
            if !run.report.people.is_empty() {
                about += &format!(", by {}", run.report.people.join(", "));
            }
            about += &format!(", run {}", run.run);
            if !run.robot.is_empty() {
                about += &format!(" at {}", run.robot);
            }
            ui.label(RichText::new(about).size(16.0));
            for (name, value) in run.made_of() {
                ui.label(RichText::new(format!("{name}: {value}")).size(16.0));
            }
            if !run.about.notes.is_empty() {
                ui.label(RichText::new(format!("Notes: {}", run.about.notes)).size(16.0));
            }
            if !run.report.message.is_empty() {
                ui.label(RichText::new(&run.report.message).size(18.0));
            }
            ui.horizontal_wrapped(|ui| {
                back = ui.add(big("Back")).clicked();
                if ui.add(web_button()).clicked() {
                    self.open_web_page(ui.ctx(), Some(run));
                }
            });
            self.show_web_page(ui);
            report_lines(ui, &run.report);
            if back {
                past.open = None;
                self.web_page = None;
            }
            self.past = Some(past);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Past runs").size(28.0).strong());
            self.corner_buttons(ui);
        });
        if past.deleting {
            self.ask_to_delete(ui, &mut past);
        } else {
            ui.horizontal_wrapped(|ui| {
                back = ui.add(big("Back")).clicked();
                if past.runs.is_empty() {
                    return;
                }
                let some = past.ticked.len();
                let which = |all: &str| match some {
                    0 => all.to_owned(),
                    n => format!("{n} ticked"),
                };
                let export = format!("Export {}", which("all"));
                let hint = "One web page with these runs, to sort, filter, print or send";
                if ui.add(big(&export)).on_hover_text(hint).clicked() {
                    self.web_page = Some(open_in_browser(ui.ctx(), self.runs.export(&past.ticked)));
                }
                if ui.add(big(&format!("Delete {}…", which("all")))).clicked() {
                    past.deleting = true;
                    self.web_page = None;
                }
                if some > 0 && ui.add(big("Untick all")).clicked() {
                    past.ticked.clear();
                }
            });
        }
        self.show_web_page(ui);
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if past.runs.is_empty() {
                    ui.label(RichText::new("No runs are saved on this computer yet.").size(18.0));
                }
                for (i, run) in past.runs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        tick_box(ui, &mut past.ticked, run);
                        mark(ui, run.report.result, false);
                        let title = RichText::new(format!("{}, {}", run.report.name, run.when()));
                        let button = egui::Button::new(title.size(18.0));
                        if ui.add(button.min_size(egui::vec2(300.0, 40.0))).clicked() {
                            past.open = Some(i);
                        }
                        let ended = RichText::new(run.report.ended()).size(16.0);
                        ui.label(match run.report.result {
                            Some(result) => ended.color(outcome_color(result)),
                            None => ended,
                        });
                    });
                    let about = with_match(&run.about) + &run.about.notes;
                    let about = about.trim_end_matches(", ");
                    if !about.is_empty() {
                        ui.indent(("about", i), |ui| {
                            ui.label(RichText::new(about).size(15.0));
                        });
                    }
                    // What failed, stopped or was skipped, and why: not all
                    // of it may fit, so the failed ones first.
                    let wrong = run.report.wrong.iter();
                    let mut found: Vec<_> = wrong.filter(|l| l.result.is_some()).collect();
                    found.sort_by_key(|l| match l.result {
                        Some(Outcome::Fail) => 0,
                        Some(Outcome::Stopped) => 1,
                        _ => 2,
                    });
                    ui.indent(("why", i), |ui| {
                        for line in found.iter().take(MOST_REASONS) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&line.place).size(15.0));
                                ui.label(RichText::new(line.text()).size(15.0).weak());
                            });
                        }
                        let more = found.len().saturating_sub(MOST_REASONS);
                        if more > 0 {
                            ui.label(RichText::new(format!("and {more} more")).size(15.0).weak());
                        }
                    });
                    ui.add_space(8.0);
                }
                if past.older > 0 {
                    ui.label(format!("{} older ones are in the folder.", past.older));
                }
                ui.weak("They're files in .raptaboard/checklists, in your home folder.");
            });
        if !back {
            self.past = Some(past);
        }
    }

    /// In place of the buttons over the past runs: really delete them?
    pub(super) fn ask_to_delete(&mut self, ui: &mut egui::Ui, past: &mut Past) {
        let what = match past.ticked.len() {
            0 => match past.runs.len() + past.older {
                1 => "the only run".to_owned(),
                n => format!("all {n} runs"),
            },
            1 => "1 run".to_owned(),
            n => format!("{n} runs"),
        };
        ui.label(
            RichText::new(format!("Delete {what} from this computer?"))
                .size(20.0)
                .strong(),
        );
        ui.label(
            "It can't be undone. Their web pages here go too. The robot's own log isn't changed.",
        );
        ui.horizontal(|ui| {
            if ui.add(colored("Delete", colors::RED)).clicked() {
                let done = self.runs.delete(&past.ticked);
                // What's left, also if it stopped halfway.
                let (runs, older) = self.runs.saved();
                *past = Past {
                    runs,
                    older,
                    ..Past::default()
                };
                if let Err(why) = done {
                    self.web_page = Some(Err(format!("Not all of them could be deleted: {why}")));
                }
            }
            if ui.add(big("Keep them")).clicked() {
                past.deleting = false;
            }
        });
    }

    /// Write `run`'s web page and open it in the browser.
    pub(super) fn open_web_page(&mut self, ctx: &egui::Context, run: Option<&SavedRun>) {
        self.web_page = Some(match run {
            Some(run) => open_in_browser(ctx, run.save_web_page()),
            None => Err("The run isn't saved on this computer yet. Try again in a moment.".into()),
        });
    }

    /// Where the web page is, to find it again or send it.
    pub(super) fn show_web_page(&self, ui: &mut egui::Ui) {
        match &self.web_page {
            Some(Ok(path)) => {
                ui.label(format!("Opened in your browser. The file is {path}"));
            }
            Some(Err(why)) => notice(ui, colors::ORANGE, why),
            None => {}
        }
    }
}

/// Open the web page just written. Gives where it is, or why it isn't.
pub(super) fn open_in_browser(
    ctx: &egui::Context,
    page: std::io::Result<PathBuf>,
) -> Result<String, String> {
    let path = page.map_err(|why| format!("The web page couldn't be saved: {why}"))?;
    let path = path.display().to_string();
    ctx.open_url(egui::OpenUrl::new_tab(&path));
    Ok(path)
}

/// "Utah Regional, Q42, ", as much of it as was entered.
pub(super) fn with_match(about: &RunAbout) -> String {
    let parts = [&about.event, &about.match_name];
    let entered = parts.into_iter().filter(|p| !p.is_empty());
    entered.map(|p| format!("{p}, ")).collect()
}

/// A box to pick `run`, large enough for a thumb.
pub(super) fn tick_box(ui: &mut egui::Ui, ticked: &mut Vec<PathBuf>, run: &SavedRun) {
    let was = ticked.contains(&run.path);
    let mut on = was;
    ui.scope(|ui| {
        ui.spacing_mut().icon_width = 28.0;
        ui.spacing_mut().interact_size.y = 40.0;
        let name = format!("Pick {}, {}", run.report.name, run.when());
        ui.checkbox(&mut on, ()).widget_info(|| {
            egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, true, on, name.as_str())
        });
    });
    if on && !was {
        ticked.push(run.path.clone());
    } else if was && !on {
        ticked.retain(|p| *p != run.path);
    }
}

pub(super) fn web_button() -> egui::Button<'static> {
    big("Open as web page")
}

/// A run's lines: what to look at, then what passed.
pub(super) fn report_lines(ui: &mut egui::Ui, report: &Report) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for (heading, lines) in [("Look at these", &report.wrong), ("Passed", &report.right)] {
                if lines.is_empty() {
                    continue;
                }
                ui.add_space(12.0);
                ui.label(RichText::new(heading).size(18.0).strong());
                for line in lines {
                    ui.horizontal_wrapped(|ui| {
                        mark(ui, line.result, false);
                        ui.label(RichText::new(&line.place).size(16.0));
                        ui.label(RichText::new(line.text()).size(16.0).weak());
                    });
                }
            }
        });
}
