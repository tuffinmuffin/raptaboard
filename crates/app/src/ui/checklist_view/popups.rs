//! The checklist screen's pop-ups: reasons to skip, names, notes and what's
//! said about a run, typed on keys on the screen.

use std::time::Instant;

use eframe::egui::{self, RichText};
use serde_json::json;

use super::{About, Checklists, Entry, Popup, Surroundings, TEXT_LENGTH, Typing, big, colored};
use crate::types::from_robot::Phase;
use crate::widgets::shared::colors;

/// The most letters in a name, as in the format's schema.
const NAME_LENGTH: usize = 64;
/// The most letters in a reason to skip.
const REASON_LENGTH: usize = 80;

impl Checklists {
    /// Type the event, the match or the notes. Saving nothing clears it.
    pub(super) fn about_popup(&mut self, ui: &mut egui::Ui, around: &Surroundings, which: About) {
        let (heading, hint, most) = match which {
            About::Event => (
                "Which event?",
                "Kept for the next runs, until you change it.",
                NAME_LENGTH,
            ),
            About::Match => (
                "Which match?",
                "Such as Q42. Kept for the next runs, until you change it.",
                NAME_LENGTH,
            ),
            About::Notes => (
                "Notes about this run",
                "Such as why it's done. Only for this run.",
                TEXT_LENGTH,
            ),
        };
        ui.heading(heading);
        ui.weak(hint);
        self.typing(ui, around, most);
        ui.horizontal(|ui| {
            if ui.add(colored("Save", colors::GREEN)).clicked() {
                *self.about(which) = self.typed.text.trim().to_owned();
                self.popup = None;
            }
            if ui.add(big("Cancel")).clicked() {
                self.popup = None;
            }
        });
    }

    pub(super) fn popups(&mut self, ctx: &egui::Context, around: &Surroundings, now: Instant) {
        let Some(popup) = self.popup.clone() else {
            return;
        };
        let ready = self.ready(now);
        let modal = egui::Modal::new(egui::Id::unique("checklist_popup")).show(ctx, |ui| {
            ui.set_width(640.0_f32.min(ctx.content_rect().width() - 48.0));
            match popup {
                Popup::Skip { list } => self.skip_popup(ui, list, ready),
                Popup::Reason { list } => {
                    ui.heading("Why is it skipped?");
                    self.typing(ui, around, REASON_LENGTH);
                    self.save_or_back(ui, "Skip", ready, |me, text| me.skip(list, text));
                }
                Popup::Name { back } => {
                    ui.heading("Who is doing it?");
                    if back.is_some() {
                        let names = self.board.now.names.clone();
                        ui.horizontal_wrapped(|ui| {
                            for name in names.iter().take(8) {
                                if ui.add(big(name)).clicked() {
                                    self.set_name(name.clone(), back);
                                }
                            }
                        });
                    }
                    if self.popup == Some(Popup::Name { back }) {
                        self.typing(ui, around, NAME_LENGTH);
                        self.save_or_back(ui, "Use this name", true, |me, text| {
                            me.set_name(text, back);
                        });
                    }
                }
                Popup::Note => {
                    ui.heading("A note about this step");
                    ui.weak("It's kept with the step's result.");
                    self.typing(ui, around, TEXT_LENGTH);
                    self.save_or_back(ui, "Save the note", ready, |me, text| {
                        let mut request = me.board.now.state.request("note");
                        request.insert("note".into(), json!(text));
                        me.send(request);
                    });
                }
                Popup::About(which) => self.about_popup(ui, around, which),
                Popup::End => {
                    ui.heading("End this run?");
                    ui.label("What's done so far stays in the log. The rest isn't checked.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let end = colored("End the run", colors::RED);
                        if ui.add_enabled(ready, end).clicked() {
                            self.act("end");
                        }
                        if ui.add(big("Keep going")).clicked() {
                            self.popup = None;
                        }
                    });
                }
            }
        });
        if modal.should_close() {
            self.popup = None;
        }
    }

    /// Pick a reason to skip the step, or a list the run is in.
    pub(super) fn skip_popup(&mut self, ui: &mut egui::Ui, list: Option<usize>, ready: bool) {
        ui.heading("Skip");
        let step = self.board.step().map(|(_, s)| s.title.clone());
        let failed = self.board.now.state.phase == Phase::Failed;
        let path = self.board.now.state.path.clone();
        if path.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                if !failed {
                    let which = if self.board.next_list().is_some() {
                        "All of"
                    } else {
                        "Only"
                    };
                    let this = format!("{which} \"{}\"", step.unwrap_or_default());
                    if ui.add(big(&this).selected(list.is_none())).clicked() {
                        self.popup = Some(Popup::Skip { list: None });
                    }
                }
                for depth in (1..path.len()).rev() {
                    let all = format!("The rest of \"{}\"", self.board.title(&path[depth]));
                    if ui.add(big(&all).selected(list == Some(depth))).clicked() {
                        self.popup = Some(Popup::Skip { list: Some(depth) });
                    }
                }
            });
        } else {
            ui.label(RichText::new(step.unwrap_or_default()).size(18.0));
        }
        ui.horizontal(|ui| {
            let doer = self.doer();
            ui.label(if doer.is_empty() {
                "No name".to_owned()
            } else {
                format!("By {doer}")
            });
            if ui.button("Change").clicked() {
                self.typed = Entry::default();
                self.popup = Some(Popup::Name { back: Some(list) });
            }
        });
        ui.separator();
        ui.label(RichText::new("Pick a reason to skip it:").size(18.0));
        let reasons = self.board.skip_reasons().to_vec();
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal_wrapped(|ui| {
                for reason in &reasons {
                    if ui.add(big(reason)).clicked() {
                        self.skip(list, reason.clone());
                    }
                }
                if ui.add(big("Other…")).clicked() {
                    self.typed = Entry::default();
                    self.popup = Some(Popup::Reason { list });
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.add(big("Cancel")).clicked() {
                self.popup = None;
            }
        });
    }

    pub(super) fn skip(&mut self, list: Option<usize>, reason: String) {
        let request = match list {
            None => Some(self.board.now.state.request("skip")),
            Some(depth) => self.board.now.state.skip_list(&self.board.lists.run, depth),
        };
        match request {
            Some(mut request) => {
                request.insert("reason".into(), json!(reason));
                self.send(request);
            }
            None => {
                self.popup = None;
                self.problem = Some("That list isn't known, so it can't be skipped".into());
            }
        }
    }

    /// Use `name` for the next run, or for the one going on (`back` is the
    /// skip pop-up it was asked from).
    pub(super) fn set_name(&mut self, name: String, back: Option<Option<usize>>) {
        match (back, self.board.now.state.run) {
            (Some(list), Some(run)) => {
                self.by = Some((run, name));
                self.popup = Some(Popup::Skip { list });
            }
            _ => {
                self.name = Some(name);
                self.popup = None;
            }
        }
    }

    /// The pop-up's box and keys.
    pub(super) fn typing(&mut self, ui: &mut egui::Ui, around: &Surroundings, most: usize) {
        let keys = std::mem::take(&mut self.keys);
        type_box(ui, &mut self.typed, keys, around, false, most);
    }

    /// Under them: do it with the text (not while it's empty), or go back.
    pub(super) fn save_or_back(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        ready: bool,
        done: impl FnOnce(&mut Self, String),
    ) {
        ui.horizontal(|ui| {
            let text = self.typed.text.trim().to_owned();
            let can = ready && !text.is_empty();
            if ui.add_enabled(can, colored(label, colors::GREEN)).clicked() {
                done(self, text);
            }
            if ui.add(big("Cancel")).clicked() {
                self.popup = match self.popup {
                    Some(Popup::Reason { list }) | Some(Popup::Name { back: Some(list) }) => {
                        Some(Popup::Skip { list })
                    }
                    _ => None,
                };
            }
        });
    }
}

/// The keys on the screen, row by row.
pub(super) const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];

pub(super) const DIGITS: [&str; 4] = ["789", "456", "123", "-0."];

/// A box with what's typed so far, and keys under it. The real keyboard
/// (`keys`) works too, but only while the robot is disabled: the Driver
/// Station listens to it as well, and Space is its e-stop.
pub(super) fn type_box(
    ui: &mut egui::Ui,
    entry: &mut Entry,
    keys: Vec<Typing>,
    around: &Surroundings,
    number: bool,
    most: usize,
) {
    if !around.enabled {
        for key in keys {
            match key {
                Typing::Text(text) => text.chars().for_each(|c| entry.add(c, number, most)),
                Typing::Backspace => {
                    entry.text.pop();
                }
            }
        }
    }
    egui::Frame::canvas(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(560.0));
            let shown = format!("{}|", entry.text);
            ui.add(
                egui::Label::new(RichText::new(shown).size(22.0))
                    .wrap()
                    .selectable(false),
            );
        });
    ui.weak(if around.enabled {
        "Robot enabled: use the keys on the screen"
    } else {
        "Tap the keys, or type"
    });
    let key = |ui: &mut egui::Ui, text: &str, width: f32| {
        let button = egui::Button::new(RichText::new(text).size(20.0));
        ui.add(button.min_size(egui::vec2(width, 44.0))).clicked()
    };
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
    let capital = !number && (entry.shift || entry.text.is_empty());
    let rows = if number { DIGITS } else { LETTERS };
    for (i, row) in rows.iter().enumerate() {
        ui.horizontal(|ui| {
            for c in row.chars() {
                let c = if capital { c.to_ascii_uppercase() } else { c };
                if key(ui, &c.to_string(), if number { 72.0 } else { 48.0 }) {
                    entry.add(c, number, most);
                }
            }
            // Beside the digits: a row less, so the step's buttons fit too.
            if number && i == 0 && key(ui, "Delete", 96.0) {
                entry.text.pop();
            }
            if number && i == 1 && key(ui, "Clear", 96.0) {
                *entry = Entry::default();
            }
        });
    }
    if number {
        ui.add_space(8.0);
        return;
    }
    ui.horizontal(|ui| {
        let shift = egui::Button::new(RichText::new("Shift").size(18.0))
            .selected(capital)
            .min_size(egui::vec2(96.0, 44.0));
        if ui.add(shift).clicked() {
            entry.shift = !entry.shift;
        }
        if key(ui, "Space", 240.0) {
            entry.add(' ', number, most);
        }
        if key(ui, "Delete", 96.0) {
            entry.text.pop();
        }
        if key(ui, "Clear", 96.0) {
            *entry = Entry::default();
        }
    });
    ui.add_space(8.0);
}

impl Entry {
    /// Add `c`, if it belongs there and there's room.
    pub(super) fn add(&mut self, c: char, number: bool, most: usize) {
        let c = if number && c == ',' { '.' } else { c };
        let fits = if number {
            match c {
                '-' => self.text.is_empty(),
                '.' => !self.text.contains('.'),
                _ => c.is_ascii_digit(),
            }
        } else {
            !c.is_control()
        };
        if fits && self.text.chars().count() < most {
            self.text.push(c);
            self.shift = false;
        }
    }
}
