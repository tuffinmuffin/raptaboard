//! The checklist screen's run page: the steps' column, and the step with its
//! widgets, answers and boxes.

use std::time::Instant;

use eframe::egui::{self, Color32, RichText, Vec2};
use serde_json::json;

use super::popups::type_box;
use super::{
    CORNER, Checklists, Entry, Popup, Surroundings, TEXT_LENGTH, big, colored, mark, notice,
};
use crate::types::from_robot::{self, ControllerButton, Kind, Phase, Step};
use crate::types::hid::Input;
use crate::widgets::builtin::controller;
use crate::widgets::shared::colors;

/// The size of a `run` step's picture of the controller, points.
const BUTTON_PICTURE: Vec2 = egui::vec2(224.0, 140.0);
/// The steps' column, and the narrowest window it's shown in (points).
const COLUMN: f32 = 320.0;
const COLUMN_FROM: f32 = 760.0;
/// How small a step's widgets are drawn to keep its buttons on the screen,
/// of their full size (a cell is 128 points). Past that the step scrolls.
const LEAST_SCALE: f32 = 0.4;

impl Checklists {
    /// The run going on: its steps at the side, and the one to do.
    pub(super) fn run_page(&mut self, ui: &mut egui::Ui, around: &Surroundings, now: Instant) {
        let top = self
            .board
            .now
            .state
            .path
            .first()
            .cloned()
            .unwrap_or_default();
        ui.horizontal(|ui| {
            let names: Vec<String> = self
                .board
                .now
                .state
                .path
                .iter()
                .map(|id| self.board.title(id))
                .collect();
            ui.label(RichText::new(names.join(" > ")).size(20.0).strong());
            if let Some((at, of)) = self.board.progress() {
                ui.label(RichText::new(format!("Step {at} of {of}")).size(16.0));
            }
            let doer = self.doer();
            if !doer.is_empty() {
                ui.weak(format!("by {doer}"));
            }
            self.corner_buttons(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(CORNER);
                if ui.button(RichText::new("End run…").size(16.0)).clicked() {
                    self.popup = Some(Popup::End);
                }
            });
        });
        ui.separator();
        if ui.available_width() >= COLUMN_FROM {
            let scroll = std::mem::take(&mut self.scroll);
            egui::Panel::left("checklist_steps")
                .resizable(false)
                .exact_size(COLUMN)
                .show(ui, |ui| self.steps_column(ui, &top, scroll));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.step_card(ui, around, now));
        });
    }

    /// Every step of the run, with how each went.
    pub(super) fn steps_column(&self, ui: &mut egui::Ui, top: &str, scroll: bool) {
        let state = &self.board.now.state;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for row in from_robot::rows(&self.board.lists.run, top) {
                    let current = row.path == state.path && row.step.id == state.step;
                    let last = state.last(&row.path, &row.step.id).map(|r| r.result);
                    let line = ui
                        .horizontal(|ui| {
                            ui.add_space(16.0 * (row.path.len() - 1) as f32);
                            mark(ui, last, current);
                            let mut text = RichText::new(&row.step.title).size(15.0);
                            if current || row.is_heading() {
                                text = text.strong();
                            } else if last.is_some() {
                                text = text.weak();
                            }
                            ui.add(egui::Label::new(text).wrap().selectable(false));
                        })
                        .response;
                    if current && scroll {
                        line.scroll_to_me(Some(egui::Align::Center));
                    }
                }
            });
    }

    /// The step to do now: what to do, what the robot says, and the answers.
    pub(super) fn step_card(&mut self, ui: &mut egui::Ui, around: &Surroundings, now: Instant) {
        let phase = self.board.now.state.phase;
        let message = self.board.now.state.message.clone();
        let step = match self.board.step() {
            Some((_, step)) => step.clone(),
            // The robot is at a step it didn't publish: show what's known.
            None => Step {
                title: self.board.now.state.step.clone(),
                ..Step::default()
            },
        };
        ui.add(egui::Label::new(RichText::new(&step.title).size(30.0).strong()).wrap());
        // In front of a list: what it's for, and what's in it.
        let list = self.board.next_list().cloned();
        let text = match &list {
            Some(list) if step.text.is_empty() => &list.text,
            _ => &step.text,
        };
        if !text.is_empty() {
            ui.add(egui::Label::new(RichText::new(text).size(18.0).strong()).wrap());
        }
        if let Some(list) = &list {
            ui.add_space(8.0);
            for inside in &list.steps {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("• {}", inside.title)).size(16.0));
                });
            }
        }
        if self.board.now.state.tries > 1 {
            ui.weak(format!("Try {}", self.board.now.state.tries));
        }
        if !around.live.is_empty() {
            ui.add_space(8.0);
            egui::Grid::new("checklist_live")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for (name, value) in &around.live {
                        ui.label(RichText::new(name).size(16.0));
                        ui.label(RichText::new(value).size(20.0).strong());
                        ui.end_row();
                    }
                });
        }
        // Asks the robot nothing, so it can always be tapped.
        if let Some(page) = self.board.page(&self.robot.pages) {
            ui.add_space(8.0);
            let button = ui
                .add(big(&format!("Open page: {}", page.title)))
                .on_hover_text("Shows the robot's page for this step in the main window");
            if button.clicked() {
                self.open_page = Some(page.id.clone());
            }
        }
        let widgets_end = self.widget_area(ui, &step, around);
        ui.add_space(12.0);
        match (phase, step.kind) {
            (Phase::Failed, _) => {
                let why = if message.is_empty() {
                    "Failed".to_owned()
                } else {
                    format!("Failed: {message}")
                };
                notice(ui, colors::RED, &why);
            }
            // It passed, and waits for the operator to have looked.
            (Phase::Judging, _) if self.passed(&step) => {
                let what = if message.is_empty() {
                    "Passed".to_owned()
                } else {
                    format!("Passed: {message}")
                };
                notice(ui, colors::GREEN, &what);
            }
            (Phase::Judging, _) => {
                if !message.is_empty() {
                    notice(ui, colors::BLUE, &message);
                }
                ui.add(egui::Label::new(RichText::new(&step.ask).size(24.0).strong()).wrap());
            }
            (Phase::Waiting, Kind::Watch) => {
                let text = if message.is_empty() {
                    "The robot is watching for it."
                } else {
                    &message
                };
                notice(ui, colors::BLUE, text);
            }
            // The robot is off, or not connected.
            (Phase::Blocked, Kind::Watch) => notice(ui, colors::ORANGE, &message),
            (Phase::Blocked | Phase::Ready | Phase::Running, Kind::Run)
                if step.controller.is_some() =>
            {
                let color = match phase {
                    Phase::Blocked => colors::ORANGE,
                    Phase::Running => colors::GREEN,
                    _ => colors::BLUE,
                };
                notice(ui, color, &message);
                // Once it runs, the step's widgets are what to look at, and
                // they get the picture's room.
                let running = phase == Phase::Running;
                if let Some(button) = &step.controller
                    && !(running && !step.widgets.is_empty())
                {
                    button_picture(ui, button, running);
                }
            }
            (_, Kind::Other | Kind::Run) | (Phase::Other, _) => notice(
                ui,
                colors::ORANGE,
                "This raptaboard can't do this kind of step yet. Skip it, or update raptaboard.",
            ),
            _ if !message.is_empty() => notice(ui, colors::BLUE, &message),
            _ => {}
        }
        self.show_problem(ui);
        ui.add_space(8.0);
        let ready = self.ready(now);
        if phase == Phase::Waiting && step.kind == Kind::Enter {
            self.enter_box(ui, &step, around, ready);
        }
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal_wrapped(|ui| self.answers(ui, phase, &step));
            ui.add_space(24.0);
            ui.horizontal_wrapped(|ui| self.side_actions(ui, phase));
        });
        if let Some(end) = widgets_end {
            let below = ui.min_rect().bottom() - end;
            if (below - self.below).abs() > 1.0 {
                self.below = below;
                ui.ctx().request_repaint();
            }
        }
    }

    /// The step's widgets, as large as fits with the buttons still on the
    /// screen. Returns where they end, if it has any.
    pub(super) fn widget_area(
        &self,
        ui: &mut egui::Ui,
        step: &Step,
        around: &Surroundings,
    ) -> Option<f32> {
        let size = step.widgets.iter().fold(Vec2::ZERO, |size, w| {
            let end = Vec2::new(
                (w.rect.x + w.rect.width) as f32,
                (w.rect.y + w.rect.height) as f32,
            );
            size.max(end)
        });
        if size == Vec2::ZERO {
            return None;
        }
        ui.add_space(8.0);
        // What the step takes above them, and took below them last frame.
        let above = ui.cursor().top() - ui.min_rect().top();
        let room = ui.clip_rect().height() - above - self.below - 16.0;
        let scale = (room / size.y)
            .clamp(LEAST_SCALE, 1.0)
            .min(ui.available_width() / size.x);
        let (area, _) = ui.allocate_exact_size(size * scale, egui::Sense::hover());
        (around.draw)(ui, area, scale, &step.widgets);
        Some(area.bottom())
    }

    /// Whether what's being judged only waits for Next: it never had a
    /// question, or that's answered.
    pub(super) fn passed(&self, step: &Step) -> bool {
        step.ask.is_empty() || self.board.now.state.passed
    }

    /// The step's main buttons.
    pub(super) fn answers(&mut self, ui: &mut egui::Ui, phase: Phase, step: &Step) {
        let passed = self.passed(step);
        let mut button = |ui: &mut egui::Ui, text: &str, color: Color32, action: &str| {
            if ui.add(colored(text, color)).clicked() {
                self.act(action);
            }
        };
        match (phase, step.kind) {
            (Phase::Judging, _) if passed => {
                button(ui, "Next", colors::GREEN, "pass");
                button(ui, "It doesn't work", colors::RED, "fail");
                button(ui, "Start over", colors::GREY, "retry");
            }
            (Phase::Judging, _) => {
                button(ui, "Yes", colors::GREEN, "pass");
                button(ui, "No", colors::RED, "fail");
            }
            (Phase::Failed, _) => {
                button(ui, "Try again", colors::BLUE, "retry");
                button(ui, "Go on", colors::GREY, "next");
            }
            (Phase::Waiting, Kind::Confirm) => {
                button(ui, "Pass", colors::GREEN, "pass");
                button(ui, "Fail", colors::RED, "fail");
            }
            (Phase::Waiting, Kind::Watch) => {
                button(ui, "It doesn't work", colors::RED, "fail");
                button(ui, "Start over", colors::GREY, "retry");
            }
            (Phase::Blocked | Phase::Ready | Phase::Running, Kind::Run) => {
                button(ui, "It doesn't work", colors::RED, "fail");
            }
            (Phase::Waiting, Kind::List) => {
                button(ui, "Start", colors::GREEN, "start");
                if ui.add(colored("Skip all of it…", colors::GREY)).clicked() {
                    self.popup = Some(Popup::Skip { list: None });
                }
            }
            _ => {}
        }
    }

    /// The smaller buttons under them: back, skip, a note.
    pub(super) fn side_actions(&mut self, ui: &mut egui::Ui, phase: Phase) {
        let first = self.board.at_start();
        if ui.add_enabled(!first, big("Back")).clicked() {
            self.act("back");
        }
        let state = &self.board.now.state;
        let done = state.last(&state.path, &state.step).is_some();
        if done && phase != Phase::Failed && phase != Phase::Judging {
            let keep = ui.add(big("Keep the last result"));
            if keep
                .on_hover_text("Go on without doing this step again")
                .clicked()
            {
                self.act("next");
                return;
            }
        }
        // In front of a list: it's skipped above, and has nothing to note.
        if self.board.next_list().is_some() {
            return;
        }
        // A failed step is done, but the rest of its list can be skipped.
        let inside = self.board.now.state.path.len() > 1;
        if (phase != Phase::Failed || inside) && ui.add(big("Skip…")).clicked() {
            let list = (phase == Phase::Failed).then(|| self.board.now.state.path.len() - 1);
            self.popup = Some(Popup::Skip { list });
        }
        if ui.add(big("Add a note…")).clicked() {
            self.typed = Entry::default();
            self.popup = Some(Popup::Note);
        }
    }

    /// What an `enter` step takes: choices, a number or words.
    pub(super) fn enter_box(
        &mut self,
        ui: &mut egui::Ui,
        step: &Step,
        around: &Surroundings,
        ready: bool,
    ) {
        let mut entered = None;
        if step.value == "choice" {
            ui.add_enabled_ui(ready, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for choice in &step.choices {
                        if ui.add(big(choice)).clicked() {
                            entered = Some(json!(choice));
                        }
                    }
                });
            });
        } else {
            let number = step.value == "number";
            if number && let Some(range) = range_text(step) {
                ui.label(RichText::new(range).size(16.0));
            }
            let keys = if self.popup.is_none() {
                std::mem::take(&mut self.keys)
            } else {
                Vec::new()
            };
            type_box(ui, &mut self.value, keys, around, number, TEXT_LENGTH);
            let text = self.value.text.trim();
            let value = if number {
                text.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .map(|n| json!(n))
            } else {
                (!text.is_empty()).then(|| json!(text))
            };
            let label = match &value {
                Some(_) if number => format!("Save {text} {}", step.unit),
                _ => "Save".to_owned(),
            };
            let button = colored(label.trim_end(), colors::GREEN);
            ui.horizontal(|ui| {
                if ui.add_enabled(ready && value.is_some(), button).clicked() {
                    entered = value;
                }
            });
        }
        if let Some(value) = entered {
            let mut request = self.board.now.state.request("enter");
            request.insert("value".into(), value);
            self.send(request);
        }
    }
}

/// The numbers an `enter` step takes, in words.
pub(super) fn range_text(step: &Step) -> Option<String> {
    let number = crate::types::format_number;
    let text = match (step.min, step.max) {
        (Some(low), Some(high)) => format!("From {} to {}", number(low), number(high)),
        (Some(low), None) => format!("At least {}", number(low)),
        (None, Some(high)) => format!("At most {}", number(high)),
        (None, None) if step.unit.is_empty() => return None,
        (None, None) => "In".to_owned(),
    };
    Some(format!("{text} {}", step.unit).trim_end().to_owned())
}

/// Where the controller's button for a `run` step is, lit while the robot runs
/// the motors, or a hint's button is down. Nothing for a button that isn't on the picture: the message
/// names it too.
pub(super) fn button_picture(ui: &mut egui::Ui, which: &ControllerButton, running: bool) {
    button_picture_sized(ui, which, running, BUTTON_PICTURE);
}

/// The same, as large as asked for.
pub(in crate::ui) fn button_picture_sized(
    ui: &mut egui::Ui,
    which: &ControllerButton,
    running: bool,
    size: Vec2,
) {
    let Some(input) = Input::named(&which.button) else {
        return;
    };
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let lit = if running { ", lit" } else { "" };
    let says = format!("{}{lit}", which.says());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, says.as_str())
    });
    controller::draw_button(
        ui.painter(),
        ui.visuals(),
        rect,
        input,
        &which.label,
        running,
    );
}
