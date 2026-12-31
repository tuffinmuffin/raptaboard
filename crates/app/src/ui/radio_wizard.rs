//! The Radio wizard (`docs/streamdeck.md` C8): a Radio group's keys made in
//! one go from a Deck tab's right-click menu ("New radio group…"), instead
//! of setting up one widget per key by hand. Asks for the topic, the type
//! to publish it as, the choices (a table of names and values) and how the
//! keys are laid out from the key clicked, shows where they'll land (past
//! the keys, in the parking area, if they don't all fit), and makes one
//! Label per choice with its Radio action. The rules are `deck/radio.rs`.
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Sense, Stroke, StrokeKind, Vec2};
use raptaboard_layout::{GridLayout, LayoutContainer, WidgetContainer};

use super::DashboardApp;
use super::deck_settings::{topic_entry, type_choice};
use crate::deck::action;
use crate::deck::model::DeckModel;
use crate::deck::radio::{self, Direction, RadioGroup};
use crate::widgets::shared::choice_table::{self, Choice};

/// The wizard while it's open: what's been entered so far.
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
    /// The choices, a name and value each.
    pub choices: Vec<Choice>,
    /// Along the row, down the column, or a block.
    pub direction: Direction,
    /// How many keys wide a block is.
    pub wide: u8,
    /// Whether the keys go in a Group (on unless unticked): in one piece,
    /// moved together, joined by an outline on the screen.
    pub grouped: bool,
    /// Whether the start is picked for it (opened from the tree, no key
    /// clicked): the first place the keys fit, until one is clicked in the
    /// picture.
    pub auto_start: bool,
    /// Fill the choices with the names found for the topic as soon as
    /// they're known, as "Use the … names" does (opened from an enum
    /// widget's key, C7).
    pub fill_names: bool,
    /// Whether the group gets a tint (on unless unticked), and its color:
    /// one no other group on the tab has, until another is picked.
    pub tinted: bool,
    pub tint: Option<Color32>,
    /// Editing a group already made: the topic its keys wrote when the
    /// wizard opened, to find and replace them ([`radio::existing`]).
    pub editing: Option<String>,
}

impl RadioWizard {
    /// A wizard for the Deck tab `tab`, starting at key `start`, with two
    /// empty choices to fill in.
    pub fn new(tab: usize, start: (u8, u8), cell: f64) -> Self {
        RadioWizard {
            tab,
            start,
            cell,
            topic: String::new(),
            nt_type: None,
            choices: vec![Choice::default(), Choice::default()],
            direction: Direction::Across,
            wide: 2,
            grouped: true,
            auto_start: false,
            fill_names: false,
            tinted: true,
            tint: None,
            editing: None,
        }
    }

    /// A wizard on the group `old` already on Deck tab `tab`, `cell` grid
    /// pixels a key, with `tint` (its tint, if it has one): its topic, type,
    /// choices, keys and Group as they are, to change and save in its place.
    pub fn editing(tab: usize, cell: f64, old: &radio::Existing, tint: Option<Color32>) -> Self {
        let direction = old.direction();
        RadioWizard {
            tab,
            start: old.start(),
            cell,
            topic: old.group.topic.clone(),
            nt_type: old.group.nt_type.clone(),
            choices: old
                .group
                .choices
                .iter()
                .map(|(name, value)| Choice::new(name, &action::value_text(value)))
                .collect(),
            direction,
            wide: match direction {
                Direction::Block(w) => w,
                _ => 2,
            },
            grouped: old.holder.is_some(),
            auto_start: false,
            fill_names: false,
            tinted: tint.is_some(),
            tint,
            editing: Some(old.group.topic.clone()),
        }
    }
}

impl DashboardApp {
    /// Open the Radio wizard on the radio group writing `topic` on the open
    /// Deck tab ("Edit radio group…"), if there is one.
    pub(super) fn edit_radio_group(&mut self, topic: &str) {
        let cell = f64::from(self.layout.grid_size());
        let Some(tab) = self.tab().filter(|t| t.deck_model().is_some()) else {
            return;
        };
        let Some(old) = radio::existing(&tab.grid_layout, topic, cell) else {
            return;
        };
        let tint = crate::deck::tint::tint_in(&crate::deck::tint::tints(tab), topic);
        self.radio_wizard = Some(RadioWizard::editing(self.current_tab, cell, &old, tint));
    }

    /// Open the Radio wizard on `topic` (from the tree's menu), on the open
    /// Deck tab from the first place its keys fit.
    pub(super) fn open_radio_wizard_on(&mut self, topic: String) {
        if self.deck_model().is_none() {
            return;
        }
        let cell = f64::from(self.layout.grid_size());
        let mut wizard = RadioWizard::new(self.current_tab, (0, 0), cell);
        wizard.topic = topic;
        wizard.auto_start = true;
        self.radio_wizard = Some(wizard);
    }

    /// The topics the open wizard reads names from, to subscribe.
    pub(super) fn radio_wizard_topics(&self) -> Vec<String> {
        self.radio_wizard
            .as_ref()
            .map(|w| radio::names_topics(&w.topic, &self.layout, &self.topic_list()))
            .unwrap_or_default()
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
        let named = self.names_to_offer(wizard, &topics);
        // Editing: the group as it is, and the tab without it, where the
        // keys made in its place go.
        let old = wizard
            .editing
            .as_ref()
            .and_then(|t| radio::existing(&tab.grid_layout, t, wizard.cell));
        if wizard.editing.is_some() && old.is_none() {
            self.status = "The radio group being edited is gone".to_owned();
            self.radio_wizard = None;
            return;
        }
        let without = old.as_ref().map(|o| radio::without(&tab.grid_layout, o));
        let grid = without.as_ref().unwrap_or(&tab.grid_layout);
        let old_title = old
            .as_ref()
            .and_then(|o| o.holder)
            .and_then(|g| tab.grid_layout.layouts.get(g))
            .map(|g| g.title.clone());
        let unused_tint = crate::deck::tint::unused_tint(tab);
        let Some(wizard) = &mut self.radio_wizard else {
            return;
        };
        let tint = *wizard.tint.get_or_insert(unused_tint);

        let mut open = true;
        let mut make = None;
        let mut cancel = false;
        let editing = wizard.editing.is_some();
        egui::Window::new(if editing {
            "Edit radio group"
        } else {
            "New radio group"
        })
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(
                "One key per choice, each writing its value to the topic and lit while the \
                     topic holds it.",
            );
            ui.add_space(4.0);
            wizard.setup(ui, &topics, model, tint);
            let group = wizard.choices(ui, &topics, named.as_ref());
            let keys = wizard.places(grid, model, group.choices.len());
            ui.add_space(6.0);
            if let Some(start) = preview(ui, grid, model, wizard, &group, keys.as_deref().ok()) {
                wizard.start = start;
                wizard.auto_start = false;
            }
            let problem = group.problem().or(keys.as_ref().err().copied());
            if let Some(problem) = problem {
                ui.colored_label(ui.visuals().warn_fg_color, problem);
            } else if let Ok(keys) = &keys {
                let parked = radio::off_deck(keys, model);
                if parked > 0 {
                    ui.label(format!(
                        "{parked} won't fit on the keys: they go past them, off the deck, \
                             to drag on later"
                    ));
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let ok = problem.is_none();
                let button = if editing { "Save keys" } else { "Make keys" };
                if ui.add_enabled(ok, egui::Button::new(button)).clicked()
                    && let Ok(keys) = &keys
                {
                    let reused = old.as_ref().map_or(&[][..], |o| &o.widgets[..]);
                    make = Some(wizard.make(&group, keys, reused, old_title.as_deref()));
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

        if let Some(made) = make {
            self.add_radio_keys(made, without);
        } else if cancel || !open {
            self.radio_wizard = None;
        }
    }

    /// The names found for the wizard's topic, unless its table already
    /// holds them.
    fn names_to_offer(
        &self,
        wizard: &RadioWizard,
        topics: &[(String, String)],
    ) -> Option<radio::Named> {
        let named = radio::named(&wizard.topic, &self.layout, topics, |t| {
            self.nt
                .client()
                .and_then(|c| c.topic(t))
                .and_then(|t| t.value)
                .map(|v| v.value)
        })?;
        let have: Vec<(String, String)> = wizard
            .choices
            .iter()
            .filter(|c| !c.is_blank())
            .map(|c| (c.name.clone(), c.value.clone()))
            .collect();
        let found: Vec<(String, String)> = named
            .choices
            .iter()
            .map(|(name, v)| (name.clone(), action::value_text(v)))
            .collect();
        (have != found).then_some(named)
    }

    /// Put the keys the open wizard made on its tab and close it. `without`
    /// is the tab's grid without the group being edited, if one is.
    fn add_radio_keys(&mut self, made: Made, without: Option<GridLayout>) {
        let Some(wizard) = self.radio_wizard.take() else {
            return;
        };
        let topic = wizard.topic.trim().to_owned();
        let Some(tab) = self.layout.tabs.get_mut(wizard.tab) else {
            return;
        };
        // Edited: the old keys out (their tint too, if the topic
        // changed), the new ones in, all in one undo step.
        if let Some(without) = without {
            tab.grid_layout = without;
        }
        let mut tints = crate::deck::tint::tints(tab);
        if let Some(was) = &wizard.editing {
            crate::deck::tint::set_tint_in(&mut tints, was, None);
        }
        if wizard.tinted {
            crate::deck::tint::set_tint_in(&mut tints, &topic, wizard.tint);
        } else if wizard.editing.is_some() {
            crate::deck::tint::set_tint_in(&mut tints, &topic, None);
        }
        crate::deck::tint::set_tints(tab, tints);
        let grid = &mut tab.grid_layout;
        let count = match made {
            Made::Keys(widgets) => {
                let count = widgets.len();
                grid.containers.extend(widgets);
                self.selected = None;
                count
            }
            Made::Group(g) => {
                let count = g.children.len();
                grid.layouts.push(*g);
                self.selected = Some(crate::grid::Item::List(grid.layouts.len() - 1));
                count
            }
        };
        let did = if wizard.editing.is_some() {
            "Saved"
        } else {
            "Made"
        };
        self.status = format!("{did} {count} radio keys on {topic}");
    }
}

impl RadioWizard {
    /// The rows above the choices: the topic, its type, which way the keys
    /// go, their tint and whether they're in a Group.
    fn setup(
        &mut self,
        ui: &mut egui::Ui,
        topics: &[(String, String)],
        model: DeckModel,
        tint: Color32,
    ) {
        egui::Grid::new("radio_wizard")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                let name = ui.label("Topic").id;
                topic_entry(ui, name, &mut self.topic, topics, "/Arm/Level");
                ui.end_row();

                let name = ui.label("If it doesn't exist").id;
                type_choice(ui, name, "radio_wizard_type", &mut self.nt_type);
                ui.end_row();

                // Each button named by its own text.
                ui.label("Keys go");
                ui.vertical(|ui| {
                    ui.radio_value(&mut self.direction, Direction::Across, "along the row");
                    ui.radio_value(&mut self.direction, Direction::Down, "down the column");
                    ui.horizontal(|ui| {
                        let block = matches!(self.direction, Direction::Block(_));
                        if ui.radio(block, "a block").clicked() {
                            self.direction = Direction::Block(self.wide);
                        }
                        let wide = ui.add_enabled(
                            block,
                            egui::DragValue::new(&mut self.wide)
                                .range(1..=model.columns)
                                .suffix(" keys wide"),
                        );
                        crate::widgets::shared::props::name_control(
                            &wide,
                            egui::accesskit::Role::SpinButton,
                            "Keys wide",
                        );
                        if matches!(self.direction, Direction::Block(_)) {
                            self.direction = Direction::Block(self.wide);
                        }
                    });
                });
                ui.end_row();

                // Named by its own text.
                ui.label("Tint");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.tinted, "Tint the keys")
                        .on_hover_text(
                            "A color over the group's keys, on the deck and here, so \
                                     they're seen as one; changed later in any key's settings",
                        );
                    if self.tinted {
                        let mut color = tint;
                        let picked = egui::color_picker::color_edit_button_srgba(
                            ui,
                            &mut color,
                            egui::color_picker::Alpha::Opaque,
                        );
                        crate::widgets::shared::props::name_control(
                            &picked,
                            egui::accesskit::Role::ColorWell,
                            "Tint color",
                        );
                        self.tint = Some(color);
                    }
                });
                ui.end_row();

                // Named by its own text.
                ui.label("Group");
                ui.checkbox(&mut self.grouped, "Put the keys in a Group")
                    .on_hover_text(
                        "In one piece, so they move together, joined by an outline on \
                                 the screen (not on the deck)",
                    );
                ui.end_row();
            });
    }

    /// The table of choices, with the button that fills it with the names
    /// found for the topic (`named`); returns the group as entered.
    fn choices(
        &mut self,
        ui: &mut egui::Ui,
        topics: &[(String, String)],
        named: Option<&radio::Named>,
    ) -> RadioGroup {
        let text_values = topics
            .iter()
            .find(|(name, _)| *name == self.topic.trim())
            .map(|(_, ty)| ty.as_str())
            .or(self.nt_type.as_deref())
            == Some("string");
        if let Some(found) = named
            && (std::mem::take(&mut self.fill_names)
                || ui
                    .button(format!(
                        "Use the {} names from {}",
                        found.choices.len(),
                        found.from
                    ))
                    .on_hover_text("Fill the choices with them, replacing what's there")
                    .clicked())
        {
            self.topic = found.topic.clone();
            if found.nt_type.is_some() {
                self.nt_type = found.nt_type.clone();
            }
            self.choices = found
                .choices
                .iter()
                .map(|(name, value)| Choice::new(name, &action::value_text(value)))
                .collect();
        }
        ui.add_space(6.0);
        ui.label("Choices: each a key's name and the value it writes")
            .on_hover_text(
                "A new row's value is filled in, its name on a string topic or the next \
                     number otherwise; type over it to change it",
            );
        choice_table::table(
            ui,
            "radio_wizard_choices",
            &mut self.choices,
            text_values,
            true,
        );
        RadioGroup {
            topic: self.topic.trim().to_owned(),
            nt_type: self.nt_type.clone(),
            choices: choice_table::values(&self.choices, text_values),
        }
    }

    /// The keys `count` choices go on, or why they can't; picks the start
    /// first while it's picked for the wizard.
    fn places(
        &mut self,
        grid: &GridLayout,
        model: DeckModel,
        count: usize,
    ) -> Result<Vec<(u8, u8)>, &'static str> {
        if self.auto_start {
            self.start = if self.grouped {
                radio::first_fit(grid, model, self.direction, count, self.cell)
            } else {
                None
            }
            .unwrap_or((0, 0));
        }
        if self.grouped {
            radio::group_keys(grid, model, self.start, self.direction, count, self.cell)
        } else {
            radio::free_keys(grid, model, self.start, self.direction, count, self.cell)
                .ok_or("Not enough free keys, even past the deck's")
        }
    }

    /// Make `group`'s widgets on `keys`, keeping the settings of `reused`
    /// (the keys being edited) and their Group's title.
    fn make(
        &self,
        group: &RadioGroup,
        keys: &[(u8, u8)],
        reused: &[WidgetContainer],
        title: Option<&str>,
    ) -> Made {
        if self.grouped {
            let mut g = group.in_group(keys, self.cell);
            radio::reuse_old(&mut g.children, reused);
            if let Some(title) = title {
                g.title = title.to_owned();
            }
            Made::Group(Box::new(g))
        } else {
            let mut widgets = group.widgets(keys, self.cell);
            radio::reuse_old(&mut widgets, reused);
            Made::Keys(widgets)
        }
    }
}

/// What "Make keys" makes: loose keys, or a Group holding them.
enum Made {
    Keys(Vec<WidgetContainer>),
    Group(Box<LayoutContainer>),
}

/// A small picture of the deck and its parking area: keys taken in grey,
/// free keys dark (parking spots only outlined), the keys the group will
/// get in its tint (green with none) with their names, and the key it starts from outlined white.
/// Clicking or dragging in it moves the start: returns the key pressed.
fn preview(
    ui: &mut egui::Ui,
    grid: &GridLayout,
    model: DeckModel,
    wizard: &RadioWizard,
    group: &RadioGroup,
    keys: Option<&[(u8, u8)]>,
) -> Option<(u8, u8)> {
    const KEY: f32 = 40.0;
    const GAP: f32 = 4.0;
    let park = model.parking();
    let size = Vec2::new(
        f32::from(park.columns) * (KEY + GAP),
        f32::from(park.rows) * (KEY + GAP),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    crate::widgets::shared::props::name_control(
        &response,
        egui::accesskit::Role::Image,
        "Where the keys go",
    );
    let response = response
        .on_hover_text("Click or drag to move where the keys start")
        .on_hover_cursor(egui::CursorIcon::Grab);
    let pressed = (response.is_pointer_button_down_on() || response.clicked())
        .then(|| response.interact_pointer_pos())
        .flatten()
        .map(|p| {
            let at = (p - rect.min) / (KEY + GAP);
            let clamp = |v: f32, n: u8| (v.max(0.0) as u8).min(n - 1);
            (clamp(at.x, park.columns), clamp(at.y, park.rows))
        });
    let painter = ui.painter_at(rect);
    // The new keys' fill: the group's tint, if it has one.
    let fill = wizard.tint.filter(|_| wizard.tinted).unwrap_or(NEW_KEY);
    for r in 0..park.rows {
        for c in 0..park.columns {
            let min = rect.min + Vec2::new(f32::from(c), f32::from(r)) * (KEY + GAP);
            let key = egui::Rect::from_min_size(min, Vec2::splat(KEY));
            let on_deck = c < model.columns && r < model.rows;
            let taken = radio::taken(grid, (c, r), wizard.cell);
            let new = keys.and_then(|k| k.iter().position(|&x| x == (c, r)));
            match (new, taken, on_deck) {
                (Some(_), _, _) => {
                    painter.rect_filled(key, 4.0, fill);
                }
                (None, true, _) => {
                    painter.rect_filled(key, 4.0, Color32::from_gray(90));
                }
                (None, false, true) => {
                    painter.rect_filled(key, 4.0, Color32::from_gray(25));
                }
                (None, false, false) => {
                    painter.rect_stroke(
                        key,
                        4.0,
                        Stroke::new(1.0, Color32::from_gray(70)),
                        StrokeKind::Inside,
                    );
                }
            }
            if let Some(i) = new
                && let Some((name, _)) = group.choices.get(i)
            {
                painter.text(
                    key.center(),
                    egui::Align2::CENTER_CENTER,
                    name,
                    egui::FontId::proportional(11.0),
                    crate::widgets::shared::props::text_color_on(fill),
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
    // In a Group: an outline round the keys, as the screen shows it.
    if wizard.grouped
        && let Some(keys) = keys.filter(|k| !k.is_empty())
    {
        let corner = |c: u8, r: u8| rect.min + Vec2::new(f32::from(c), f32::from(r)) * (KEY + GAP);
        let (c0, r0) = (
            keys.iter().map(|k| k.0).min().unwrap_or(0),
            keys.iter().map(|k| k.1).min().unwrap_or(0),
        );
        let (c1, r1) = (
            keys.iter().map(|k| k.0).max().unwrap_or(0),
            keys.iter().map(|k| k.1).max().unwrap_or(0),
        );
        let outline = egui::Rect::from_min_max(corner(c0, r0), corner(c1, r1) + Vec2::splat(KEY))
            .expand(GAP / 2.0);
        painter.rect_stroke(
            outline,
            6.0,
            Stroke::new(2.0, ui.visuals().selection.stroke.color),
            StrokeKind::Middle,
        );
    }
    pressed
}
