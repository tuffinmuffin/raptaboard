//! The Radio wizard (`docs/streamdeck.md` C8): a Radio group's keys made in
//! one go from a Deck tab's right-click menu ("New radio group…"), instead
//! of setting up one widget per key by hand. Asks for the topic, the type
//! to publish it as, the choices and which way the keys go from the key
//! clicked, shows where they'll land, and makes one Label per choice with
//! its Radio action. The rules are `deck/radio.rs`.
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Sense, Stroke, StrokeKind, Vec2};

use super::DashboardApp;
use super::deck_settings::{topic_entry, type_choice};
use crate::deck::model::DeckModel;
use crate::deck::radio::{self, Direction, RadioGroup};

/// The wizard while it's open: what's been typed so far.
pub(super) struct RadioWizard {
    /// The Deck tab the keys go on.
    pub tab: usize,
    /// The key it was started from: (column, row), where the group starts.
    pub start: (u8, u8),
    /// The grid's cell size, grid pixels (one key).
    pub cell: f64,
    /// The topic every key writes.
    pub topic: String,
    /// The type to publish the topic as if nobody has.
    pub nt_type: Option<String>,
    /// The choices, one a line: `label` or `label = value`.
    pub choices: String,
    /// Along the row or down the column.
    pub direction: Direction,
}

impl RadioWizard {
    /// A wizard for the Deck tab `tab`, starting at key `start`.
    pub fn new(tab: usize, start: (u8, u8), cell: f64) -> Self {
        RadioWizard {
            tab,
            start,
            cell,
            topic: String::new(),
            nt_type: None,
            choices: String::new(),
            direction: Direction::Across,
        }
    }
}

/// The color of a key the wizard will make, in its picture of the deck.
const NEW_KEY: Color32 = Color32::from_rgb(60, 160, 90);

impl DashboardApp {
    /// The Radio wizard's window, if it's open; "Make keys" adds the group
    /// to its tab, Cancel (or closing it) changes nothing.
    pub(super) fn radio_wizard_window(&mut self, ctx: &egui::Context) {
        let Some(wizard) = &self.radio_wizard else {
            return;
        };
        let Some(tab) = self.layout.tabs.get(wizard.tab) else {
            self.radio_wizard = None;
            return;
        };
        let Some(model) = DeckModel::of_tab(tab) else {
            self.radio_wizard = None;
            return;
        };
        let topics = self.topic_list();
        let grid = &tab.grid_layout;
        let Some(wizard) = &mut self.radio_wizard else {
            return;
        };

        let mut open = true;
        let mut make = None;
        let mut cancel = false;
        egui::Window::new("New radio group")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(
                    "One key per choice, each writing its value to the topic and lit while the \
                     topic holds it.",
                );
                ui.add_space(4.0);
                egui::Grid::new("radio_wizard")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        let name = ui.label("Topic").id;
                        topic_entry(ui, name, &mut wizard.topic, &topics, "/Arm/Level");
                        ui.end_row();

                        let name = ui.label("If it doesn't exist").id;
                        type_choice(ui, name, "radio_wizard_type", &mut wizard.nt_type);
                        ui.end_row();

                        let name = ui.label("Choices").id;
                        ui.add(
                            egui::TextEdit::multiline(&mut wizard.choices)
                                .hint_text("Low\nMid\nHigh = 2")
                                .desired_rows(5)
                                .desired_width(200.0),
                        )
                        .labelled_by(name)
                        .on_hover_text(
                            "One a line: a key's name, or name = value. With no value a key writes \
                             its place in the list from 0 (its name on a string topic)",
                        );
                        ui.end_row();

                        // Each button named by its own text.
                        ui.label("Keys go");
                        ui.horizontal(|ui| {
                            ui.radio_value(
                                &mut wizard.direction,
                                Direction::Across,
                                "along the row",
                            );
                            ui.radio_value(
                                &mut wizard.direction,
                                Direction::Down,
                                "down the column",
                            );
                        });
                        ui.end_row();
                    });

                let text_values = topics
                    .iter()
                    .find(|(name, _)| *name == wizard.topic.trim())
                    .map(|(_, ty)| ty.as_str())
                    .or(wizard.nt_type.as_deref())
                    == Some("string");
                let group = RadioGroup {
                    topic: wizard.topic.trim().to_owned(),
                    nt_type: wizard.nt_type.clone(),
                    choices: radio::parse_choices(&wizard.choices, text_values),
                };
                let keys = radio::free_keys(
                    grid,
                    model,
                    wizard.start,
                    wizard.direction,
                    group.choices.len(),
                    wizard.cell,
                );
                ui.add_space(6.0);
                preview(ui, grid, model, wizard, &group, keys.as_deref());
                let problem = group.problem().or(match keys {
                    None => Some("Not enough free keys from here to the deck's end"),
                    Some(_) => None,
                });
                if let Some(problem) = problem {
                    ui.colored_label(ui.visuals().warn_fg_color, problem);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let ok = problem.is_none();
                    if ui.add_enabled(ok, egui::Button::new("Make keys")).clicked()
                        && let Some(keys) = &keys
                    {
                        make = Some(group.widgets(keys, wizard.cell));
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if let Some(widgets) = make {
            let tab = wizard.tab;
            let count = widgets.len();
            self.status = format!("Made {count} radio keys on {}", wizard.topic.trim());
            self.layout.tabs[tab].grid_layout.containers.extend(widgets);
            self.selected = None;
            self.radio_wizard = None;
        } else if cancel || !open {
            self.radio_wizard = None;
        }
    }
}

/// A small picture of the deck: keys taken in grey, the keys the group will
/// get in green with their names, the key it starts from outlined.
fn preview(
    ui: &mut egui::Ui,
    grid: &raptaboard_layout::GridLayout,
    model: DeckModel,
    wizard: &RadioWizard,
    group: &RadioGroup,
    keys: Option<&[(u8, u8)]>,
) {
    const KEY: f32 = 44.0;
    const GAP: f32 = 4.0;
    let size = Vec2::new(
        f32::from(model.columns) * (KEY + GAP),
        f32::from(model.rows) * (KEY + GAP),
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    // Every free key, to tell the taken ones apart.
    let free: Vec<(u8, u8)> = (0..model.rows)
        .flat_map(|r| (0..model.columns).map(move |c| (c, r)))
        .filter(|&k| {
            radio::free_keys(grid, model, k, Direction::Across, 1, wizard.cell)
                .is_some_and(|f| f[0] == k)
        })
        .collect();
    for r in 0..model.rows {
        for c in 0..model.columns {
            let min = rect.min + Vec2::new(f32::from(c), f32::from(r)) * (KEY + GAP);
            let key = egui::Rect::from_min_size(min, Vec2::splat(KEY));
            let new = keys.and_then(|k| k.iter().position(|&x| x == (c, r)));
            let fill = match new {
                Some(_) => NEW_KEY,
                None if free.contains(&(c, r)) => Color32::from_gray(25),
                None => Color32::from_gray(90),
            };
            painter.rect_filled(key, 4.0, fill);
            if let Some(i) = new
                && let Some((name, _)) = group.choices.get(i)
            {
                painter.text(
                    key.center(),
                    egui::Align2::CENTER_CENTER,
                    name,
                    egui::FontId::proportional(11.0),
                    Color32::WHITE,
                );
            }
            if (c, r) == wizard.start {
                painter.rect_stroke(
                    key,
                    4.0,
                    Stroke::new(2.0, Color32::WHITE),
                    StrokeKind::Inside,
                );
            }
        }
    }
}
