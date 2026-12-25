//! Which Deck tab the Stream Deck shows (`docs/streamdeck.md` A3, A4): the
//! top bar's `Deck: [tab ▾]` dropdown with "Follow robot", the choice
//! published on its topic, and the robot's writes to that topic. The rules
//! are [`crate::deck::choice`]'s; this is the app's side.
//!
//! Written by Claude.

use eframe::egui;
use egui::Color32;
use nt4::{NtType, Value};

use super::DashboardApp;
use crate::deck::choice::{self, DeckChoice};

/// What the app keeps for the Deck tab choice's topic.
#[derive(Default)]
pub(super) struct Selection {
    /// The topic and the name last published on it, so it's published again
    /// only when the choice or the topic changes, or after reconnecting.
    published: Option<(String, String)>,
    /// The topic's value when last looked at, to notice the robot's writes.
    pub(super) seen: Option<Value>,
    /// A value the robot wrote that matches no Deck tab, for the warning.
    pub(super) unknown: Option<String>,
    /// When the robot's last write was set, on this client's clock: an
    /// answer is stamped later, so the server never drops it as older.
    robot_at: Option<i64>,
}

impl DashboardApp {
    /// The layout's Deck tab choice ([`DeckChoice`]).
    pub(super) fn deck_choice(&self) -> DeckChoice {
        DeckChoice::of(&self.layout)
    }

    /// Changes the layout's Deck tab choice as a setting, not an edit: undo
    /// and redo leave it alone.
    fn set_deck_choice(&mut self, choice: &DeckChoice) {
        self.history
            .set_everywhere(&mut self.layout, |l| choice.write_to(l));
    }

    /// Shows Deck tab `index` (in `layout.tabs`) on the deck. The choice is
    /// published on the topic on the next frame.
    pub(super) fn select_deck_tab(&mut self, index: usize) {
        let Some(name) = self.layout.tabs.get(index).map(|t| t.name.clone()) else {
            return;
        };
        let mut choice = self.deck_choice();
        if choice.active(&self.layout) != Some(index) || choice.active_tab.is_none() {
            // The latest choice has the deck, over a robot's page.
            self.take_deck_from_page();
            choice.active_tab = Some(name);
            self.set_deck_choice(&choice);
            // A ping-pong key's direction belongs to the tab it was on.
            self.deck_out.backwards.clear();
        }
        self.deck_out.select.unknown = None;
    }

    /// Shows the Deck tab named `name`, if the layout has one.
    pub(super) fn select_deck_tab_named(&mut self, name: &str) {
        let found = choice::deck_tabs(&self.layout)
            .into_iter()
            .find(|&i| self.layout.tabs[i].name == name);
        match found {
            Some(i) => {
                self.take_deck_from_page();
                self.select_deck_tab(i);
            }
            None => self.status = format!("Stream Deck: there's no Deck tab named \"{name}\""),
        }
    }

    /// The topic the Deck tab choice is published on, while the layout has
    /// a Deck tab: to subscribe, so the robot's writes arrive.
    pub(super) fn deck_selection_topic(&self) -> Option<String> {
        let layout = &self.layout;
        (!choice::deck_tabs(layout).is_empty()).then(|| self.deck_choice().topic().to_owned())
    }

    /// Once a frame: a robot's write to the topic chooses the Deck tab (if
    /// following the robot), and the choice is published when it changed.
    /// Nothing while NetworkTables isn't connected; the choice is published
    /// again after reconnecting.
    pub(super) fn sync_deck_selection(&mut self) {
        let Some(topic) = self.deck_selection_topic() else {
            return;
        };
        if !self.nt_connected() {
            self.deck_out.select.published = None;
            self.deck_out.select.seen = None;
            self.deck_out.select.robot_at = None;
            return;
        }
        let choice = self.deck_choice();
        let current = self
            .nt
            .client()
            .and_then(|c| c.topic(&topic))
            .and_then(|t| t.value);
        let at = current.as_ref().map(|v| v.local_time_us);
        let now = current.map(|v| v.value);
        if now != self.deck_out.select.seen {
            self.deck_out.select.seen = now.clone();
            let ours = self
                .deck_out
                .select
                .published
                .as_ref()
                .filter(|(t, _)| *t == topic)
                .map(|(_, name)| name.as_str());
            let robot = now.filter(|v| !matches!(v, Value::String(s) if Some(s.as_str()) == ours));
            if let Some(value) = robot {
                self.deck_out.select.robot_at = at;
                if choice.follows_robot() {
                    match choice::requested(&value, &self.layout) {
                        Ok(i) => self.select_deck_tab(i),
                        Err(asked) => self.deck_out.select.unknown = Some(asked),
                    }
                }
                // Answered with the choice, chosen or kept, unless the robot
                // wrote the name shown now: the topic says it already. (An
                // answer that isn't needed could also reach the server after
                // the robot's next write and hide it.)
                let shown = self.deck_tab().map(|i| self.layout.tabs[i].name.clone());
                self.deck_out.select.published = match (&value, shown) {
                    (Value::String(s), Some(name)) if *s == name => Some((topic.clone(), name)),
                    _ => None,
                };
            }
        }
        let Some(active) = self.deck_tab() else {
            return;
        };
        let name = self.layout.tabs[active].name.clone();
        let wanted = (topic.clone(), name.clone());
        if self.deck_out.select.published.as_ref() == Some(&wanted) {
            return;
        }
        // A topic of another type (the robot published an index as an int)
        // can't take the name: then it's only read.
        let _ = match self.deck_out.select.robot_at {
            Some(after) => self
                .nt
                .answer(&topic, Value::String(name), NtType::String, after),
            None => self
                .nt
                .write_or_publish(&topic, Value::String(name), NtType::String),
        };
        self.deck_out.select.published = Some(wanted);
    }

    /// The top bar's `Deck:` dropdown and "Follow robot", shown while the
    /// layout has a Deck tab, a robot's page has keys or a deck is plugged in, unless Settings hides
    /// them.
    pub(super) fn deck_choice_bar(&mut self, ui: &mut egui::Ui) {
        let decks = choice::deck_tabs(&self.layout);
        let pages = !self.pages_with_keys().is_empty();
        if decks.is_empty() && !pages && self.deck_out.keys.is_none() {
            return;
        }
        if self.bar.deck {
            super::panels::together(ui, "deck_choice", |ui| {
                self.deck_choice_controls(ui, &decks)
            });
        }
        // A tab that can't be shown is said even with the rest hidden.
        if let Some(asked) = &self.deck_out.select.unknown {
            ui.label(egui::RichText::new("⚠").color(Color32::from_rgb(230, 160, 40)))
                .on_hover_text(format!(
                    "The robot asked for Deck tab \"{asked}\", which this layout doesn't have"
                ));
        }
    }

    /// The dropdown of `decks` (their places in `layout.tabs`) and "Follow
    /// robot".
    fn deck_choice_controls(&mut self, ui: &mut egui::Ui, decks: &[usize]) {
        ui.separator();
        let name = ui.label("Deck:").id;
        // A robot's page can have the deck: then none of these does.
        let pages = self.pages_with_keys();
        let page = self.page_on_deck();
        let active = self.deck_tab().filter(|_| page.is_none());
        let on_page = pages.iter().find(|(id, _)| page.as_ref() == Some(id));
        let shown = match (on_page, active) {
            (Some((_, name)), _) => name.as_str(),
            (None, Some(i)) => self.layout.tabs[i].name.as_str(),
            (None, None) => "no Deck tab",
        };
        // What was clicked: one of the layout's tabs or a page.
        let mut tab = None;
        let mut keys = None;
        ui.add_enabled_ui(!decks.is_empty() || !pages.is_empty(), |ui| {
            egui::ComboBox::from_id_salt("deck_active_tab")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for &i in decks {
                        let name = &self.layout.tabs[i].name;
                        if ui.selectable_label(active == Some(i), name).clicked() {
                            tab = Some(i);
                        }
                    }
                    // As in the tab bar: a line, then the robot's.
                    if !decks.is_empty() && !pages.is_empty() {
                        ui.separator();
                    }
                    for (id, name) in &pages {
                        let on = page.as_ref() == Some(id);
                        if ui
                            .selectable_label(on, name)
                            .on_hover_text("A page's Stream Deck keys, from robot code")
                            .clicked()
                        {
                            keys = Some(id.clone());
                        }
                    }
                })
                .response
                .labelled_by(name)
                .on_hover_text("The Deck tab, or robot page, the Stream Deck shows")
                .on_disabled_hover_text(
                    "Add a Deck tab: right-click the tab bar's + and pick New Deck tab",
                );
        });
        if let Some(i) = tab
            && active != Some(i)
        {
            self.take_deck_from_page();
            self.select_deck_tab(i);
        }
        if let Some(id) = keys {
            self.pick_page_keys(id);
        }
        let mut choice = self.deck_choice();
        let mut follow = choice.follows_robot();
        if ui
            .checkbox(&mut follow, "Follow robot")
            .on_hover_text(format!(
                "On, robot code chooses the Deck tab by writing its name or number (0 for the \
                 first Deck tab) to {}. Off, the choice here stays, as during a match.",
                choice.topic()
            ))
            .changed()
        {
            choice.follow_robot = (!follow).then_some(false);
            self.set_deck_choice(&choice);
        }
    }

    /// The Settings window's row for the topic the choice is published on.
    pub(super) fn deck_topic_row(&mut self, ui: &mut egui::Ui) {
        let mut choice = self.deck_choice();
        // Kept as typed, and used once done (Enter or a click elsewhere), so
        // a half-typed name is never published.
        let id = egui::Id::unique("deck_topic_typed");
        let mut topic = ui
            .data(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| choice.topic().to_owned());
        ui.horizontal(|ui| {
            let name = ui.label("Deck tab topic").id;
            let response = ui
                .add(egui::TextEdit::singleline(&mut topic).desired_width(230.0))
                .labelled_by(name)
                .on_hover_text(
                    "The string topic the deck's tab is published on, and robot code writes \
                     to choose one. Kept in the layout file.",
                );
            if response.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, topic.clone()));
            }
            // Or one of the server's string topics, found by typing part of
            // its name.
            let strings: Vec<(String, String)> = self
                .topic_list()
                .into_iter()
                .filter(|(_, ty)| ty == "string")
                .collect();
            let picked = crate::widgets::shared::props::topic_menu(
                ui,
                "…",
                "Pick one of the server's string topics",
                &strings,
                &topic,
            );
            if let Some(name) = &picked {
                topic = name.clone();
            }
            if response.lost_focus() || picked.is_some() {
                ui.data_mut(|d| d.remove::<String>(id));
                let topic = topic.trim();
                choice.topic =
                    (!topic.is_empty() && topic != choice::DEFAULT_TOPIC).then(|| topic.to_owned());
                self.set_deck_choice(&choice);
            }
        });
    }
}
