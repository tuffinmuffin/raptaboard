//! What robot code puts in the bars above the tabs (`docs/checklists.md` "In
//! the bars"): menus, checkboxes and labels, such as the auto to run or which
//! code the robot has.
//!
//! They go in a row of the robot's own, or in one of raptaboard's two if robot
//! code asks for it. The robot's row is there only once something is in it,
//! and then stays until the robot disconnects: items may come and go as the
//! robot is enabled, and the tabs must not move under a click.
//!
//! Written by Claude.

use std::collections::HashMap;

use eframe::egui::{self, RichText};
use nt4::Value;
use nt4::proto::NtType;
use serde_json::{Map, json};

use super::DashboardApp;
use super::panels::{together, wrapped_row};
use crate::types::chooser::{self, Chooser};
use crate::types::from_robot::{BarItem, BarKind};
use crate::widgets::builtin::text_display;
use crate::widgets::shared::colors;

/// The longest title, choice and label shown, in characters. All of it is on
/// hover.
const LONGEST: [usize; 3] = [24, 32, 48];

/// A value to send, and where.
struct Send {
    topic: String,
    value: Value,
    /// The type to publish it as, if nobody has.
    publish: Option<NtType>,
}

/// `text`, cut to `most` characters.
fn cut(text: &str, most: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    if text.chars().count() <= most && line.len() == text.len() {
        return text.to_owned();
    }
    let kept: String = line.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Draw `item` with the server's `values`. What to send, if it was changed.
fn draw(ui: &mut egui::Ui, item: &BarItem, values: &HashMap<&str, &Value>) -> Option<Send> {
    let title = cut(&item.title, LONGEST[0]);
    let orange = match ui.visuals().dark_mode {
        true => colors::ORANGE,
        false => colors::DARK_ORANGE,
    };
    let colored = |text: String| match item.warn {
        true => RichText::new(text).color(orange),
        false => RichText::new(text),
    };
    // What it is, then whatever there is to say about it now.
    let hover = |now: &str| {
        let parts = [&item.title, item.hint.as_str(), now, "From robot code"];
        let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        parts.join("\n")
    };
    match item.kind {
        BarKind::Choices => {
            let table = Chooser::read(&item.topic, values);
            let pick = table.pick().map(str::to_owned);
            let waiting = table.waiting();
            let now = match (&table.active, waiting) {
                (Some(active), true) => format!("The robot still has: {active}"),
                (None, true) => "The robot hasn't taken it yet".to_owned(),
                _ if table.options.is_empty() => "The robot has no choices for it".to_owned(),
                _ => pick.clone().unwrap_or_default(),
            };
            let shown = cut(pick.as_deref().unwrap_or("none"), LONGEST[1]);
            let shown = match waiting {
                true => RichText::new(shown).color(orange),
                false => RichText::new(shown),
            };
            let name = ui.label(colored(format!("{title}:"))).id;
            let mut chosen = None;
            ui.add_enabled_ui(!table.options.is_empty(), |ui| {
                egui::ComboBox::from_id_salt(("robot_bar", &item.id))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for option in &table.options {
                            let on = pick.as_ref() == Some(option);
                            if ui.selectable_label(on, option).clicked() {
                                chosen = Some(option.clone());
                            }
                        }
                    })
                    .response
                    .labelled_by(name)
                    .on_hover_text(hover(&now))
                    .on_disabled_hover_text(hover(&now));
            });
            // A pick sends, unless it's the one already sent.
            let chosen = chosen.filter(|c| table.selected.as_ref() != Some(c))?;
            let key = chooser::pick_key(&item.topic, |t| values.contains_key(t));
            Some(Send {
                topic: chooser::under(&item.topic, key),
                value: Value::String(chosen),
                publish: Some(NtType::String),
            })
        }
        BarKind::Checkbox => {
            let value = match values.get(item.topic.as_str()) {
                Some(Value::Boolean(on)) => Some(*on),
                _ => None,
            };
            let mut on = value.unwrap_or(false);
            let changed = ui
                .add_enabled(
                    value.is_some(),
                    egui::Checkbox::new(&mut on, colored(title)),
                )
                .on_hover_text(hover(""))
                .on_disabled_hover_text(hover("The robot has no true or false value for it"))
                .changed();
            changed.then(|| Send {
                topic: item.topic.clone(),
                value: Value::Boolean(on),
                publish: None,
            })
        }
        BarKind::Info => {
            let mut props = Map::new();
            props.insert("decimal_places".into(), json!(2));
            let value = values.get(item.topic.as_str()).copied();
            let text = match text_display::text(&props, value) {
                Ok(text) => text,
                Err(why) => why.to_owned(),
            };
            let shown = format!("{title}: {}", cut(&text, LONGEST[2]));
            ui.label(colored(shown)).on_hover_text(hover(&text));
            None
        }
        BarKind::Other => None,
    }
}

impl DashboardApp {
    /// The topics the robot's items show, to ask for their values.
    pub(super) fn robot_bar_topics(&self) -> Vec<String> {
        if !self.bar.robot {
            return Vec::new();
        }
        let items = self.checklists.robot.bar.values();
        items
            .flat_map(|item| match item.kind {
                BarKind::Choices => chooser::chooser_topics(&item.topic),
                _ => vec![item.topic.clone()],
            })
            .collect()
    }

    /// The robot's items for `row`, after what's in it already.
    pub(super) fn robot_bar_items(
        &mut self,
        ui: &mut egui::Ui,
        values: &HashMap<&str, &Value>,
        row: usize,
    ) {
        if !self.bar.robot || !self.nt_connected() {
            return;
        }
        let (shown, rest) = self.checklists.robot.bar_row(row);
        let mut send = None;
        for (i, item) in shown.into_iter().enumerate() {
            together(ui, &format!("robot {row} {}", item.id), |ui| {
                if i == 0 && row != BarItem::OWN_ROW {
                    ui.separator();
                }
                send = draw(ui, item, values).or(send.take());
            });
        }
        if !rest.is_empty() {
            let titles: Vec<&str> = rest.iter().map(|i| i.title.as_str()).collect();
            ui.weak(format!("+{}", rest.len())).on_hover_text(format!(
                "Robot code put more here than fits. Not shown: {}",
                titles.join(", ")
            ));
        }
        let Some(send) = send else { return };
        let sent = match send.publish {
            Some(ty) => self.nt.write_or_publish(&send.topic, send.value, ty),
            None => self.nt.write(&send.topic, send.value),
        };
        if let Err(why) = sent {
            self.status = why.to_string();
            if self.alert_sound {
                self.sound.play();
            }
        }
    }

    /// The robot's own row, under raptaboard's two.
    pub(super) fn robot_row(&mut self, ui: &mut egui::Ui, values: &HashMap<&str, &Value>) {
        if !self.bar.robot || !self.nt_connected() {
            self.robot_row_used = false;
            return;
        }
        let (items, _) = self.checklists.robot.bar_row(BarItem::OWN_ROW);
        self.robot_row_used |= !items.is_empty();
        if !self.robot_row_used {
            return;
        }
        wrapped_row(ui, |ui| {
            ui.weak("Robot")
                .on_hover_text("What robot code put here. ⚙ Settings, Top bar can hide it");
            ui.separator();
            self.robot_bar_items(ui, values, BarItem::OWN_ROW);
        });
    }
}
