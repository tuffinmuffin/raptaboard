//! The "Deck key" rows of a widget's settings dialog on a Deck tab
//! (`docs/streamdeck.md` C1, C2): what pressing its key does.
//!
//! Written by Claude.

use eframe::egui;
use serde_json::{Map, Value as Json, json};

use crate::deck::action::{self, DECK_ACTION, KeyAction, Kind};
use crate::widgets::shared::props;

/// The choices in the "Key press" box: a saved kind's name and its label.
const CHOICES: [(&str, &str); 8] = [
    ("none", "Nothing"),
    ("toggle", "Toggle"),
    ("set", "Set a value"),
    ("cycle", "Cycle through values"),
    ("step", "Step up or down"),
    ("momentary", "Momentary (true while held)"),
    ("radio", "Radio (one of a group)"),
    ("switch_tab", "Switch deck tab"),
];

/// Types a topic that doesn't exist yet can be published as (C3).
const TYPES: [&str; 4] = ["boolean", "double", "int", "string"];

/// The "Deck key" rows for `widget`'s settings `props`, showing `topic`
/// (the widget's own, if any). `topics` is the server's, for picking
/// another topic to write; `deck_tabs` the layout's Deck tabs' names, for
/// a key that switches the deck to one; `tints` the tab's Radio groups'
/// tints, which a Radio key's rows change for its whole group.
pub(super) fn deck_key_rows(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    widget_type: &str,
    topics: &[(String, String)],
    deck_tabs: &[String],
    tints: &mut Map<String, Json>,
) {
    let current = KeyAction::for_type(widget_type, props);
    let chosen = current.as_ref().map_or("none", |a| a.kind.name());
    let mut picked = chosen;
    ui.heading("Deck key");
    egui::Grid::new("deck_key")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            let name = ui.label("Key press").id;
            let label = |kind: &str| CHOICES.iter().find(|(k, _)| *k == kind).map_or("", |c| c.1);
            egui::ComboBox::from_id_salt("deck_key_press")
                .selected_text(label(picked))
                .show_ui(ui, |ui| {
                    for (kind, text) in CHOICES {
                        ui.selectable_value(&mut picked, kind, text);
                    }
                })
                .response
                .labelled_by(name)
                .on_hover_text("What pressing this widget's key on the Stream Deck writes");
            ui.end_row();
            if picked != chosen {
                let new = Kind::named(picked).map(|kind| KeyAction {
                    kind,
                    topic: current.as_ref().and_then(|a| a.topic.clone()),
                    nt_type: current.as_ref().and_then(|a| a.nt_type.clone()),
                });
                save(props, widget_type, new);
                return;
            }
            let Some(mut edited) = current.clone() else {
                return;
            };
            if let Kind::SwitchTab(tab) = &mut edited.kind {
                switch_tab_row(ui, tab, deck_tabs);
            } else {
                action_rows(ui, &mut edited, topics);
            }
            if Some(&edited) != current.as_ref() {
                save(props, widget_type, Some(edited.clone()));
            }
            if matches!(edited.kind, Kind::Radio(_))
                && let Some(topic) = edited
                    .topic
                    .clone()
                    .or_else(|| props.get("topic").and_then(Json::as_str).map(str::to_owned))
            {
                tint_rows(ui, props, &topic, tints);
            }
        });
}

/// Saves `action` in `props`: removed when it's the widget's default,
/// `{"kind": "none"}` to turn a toggle widget's default off.
fn save(props: &mut Map<String, Json>, widget_type: &str, action: Option<KeyAction>) {
    let default = KeyAction::for_type(widget_type, &Map::new());
    let value = match (&action, &default) {
        (a, d) if a == d => None,
        (None, Some(_)) => Some(json!({"kind": "none"})),
        (Some(a), _) => Some(a.to_json()),
        (None, None) => None,
    };
    props::set_property(props, DECK_ACTION, value);
}

/// A Radio key's tint rows: its group's (all the keys writing `topic`, kept
/// in `tints`) and whether this key takes it (in `props`).
fn tint_rows(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    topic: &str,
    tints: &mut Map<String, Json>,
) {
    use crate::deck::tint;
    // The checkboxes are named by their own text.
    ui.label("Group tint");
    ui.horizontal(|ui| {
        let mut color = tint::tint_in(tints, topic);
        let mut on = color.is_some();
        if ui
            .checkbox(&mut on, "Tint")
            .on_hover_text(
                "A color over every key writing this topic, so they're seen as one group, on the \
                 deck and here. Set once for all of them",
            )
            .changed()
        {
            color = on.then_some(tint::PALETTE[0]);
        }
        if let Some(c) = &mut color {
            let picked = egui::color_picker::color_edit_button_srgba(
                ui,
                c,
                egui::color_picker::Alpha::Opaque,
            );
            crate::widgets::shared::props::name_control(
                &picked,
                egui::accesskit::Role::ColorWell,
                "Tint color",
            );
        }
        if color != tint::tint_in(tints, topic) {
            tint::set_tint_in(tints, topic, color);
        }
    });
    ui.end_row();
    if tint::tint_in(tints, topic).is_some() {
        ui.label("This key");
        let mut takes = tint::key_takes_tint_props(props);
        if ui
            .checkbox(&mut takes, "Tinted with its group")
            .on_hover_text("Off, this key alone shows no tint")
            .changed()
        {
            props::set_property(props, tint::KEY_TINT, (!takes).then_some(false.into()));
        }
        ui.end_row();
    }
}

/// The "Deck tab" row of a key that switches the deck to `tab`.
fn switch_tab_row(ui: &mut egui::Ui, tab: &mut String, deck_tabs: &[String]) {
    let name = ui.label("Deck tab").id;
    let shown = if tab.is_empty() {
        "pick one".to_owned()
    } else {
        tab.clone()
    };
    egui::ComboBox::from_id_salt("deck_key_tab")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for t in deck_tabs {
                ui.selectable_value(tab, t.clone(), t);
            }
        })
        .response
        .labelled_by(name)
        .on_hover_text("The Deck tab the deck shows after this key is pressed");
    ui.end_row();
}

/// A topic typed or picked from the server's `topics` (name, NT type), in
/// the row labelled `name`; `hint` shows while it's empty. Returns whether
/// it changed. Shared with the Radio wizard.
pub(super) fn topic_entry(
    ui: &mut egui::Ui,
    name: egui::Id,
    topic: &mut String,
    topics: &[(String, String)],
    hint: &str,
) -> bool {
    ui.horizontal(|ui| {
        let typed = ui
            .add(
                egui::TextEdit::singleline(topic)
                    .hint_text(hint)
                    .desired_width(200.0),
            )
            .labelled_by(name)
            .changed();
        let mut picked = false;
        ui.menu_button("Pick a topic", |ui| {
            ui.set_max_height(300.0);
            let mut sorted: Vec<&(String, String)> = topics.iter().collect();
            sorted.sort();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (name, ty) in sorted {
                    if ui.button(format!("{name}  ({ty})")).clicked() {
                        *topic = name.clone();
                        picked = true;
                        ui.close();
                    }
                }
            });
        })
        .response
        .on_hover_text("One of the server's topics");
        typed || picked
    })
    .inner
}

/// The type to publish a topic as if nobody has (`None`: don't write it),
/// in the row labelled `name`. Shared with the Radio wizard.
pub(super) fn type_choice(
    ui: &mut egui::Ui,
    name: egui::Id,
    id: &str,
    nt_type: &mut Option<String>,
) {
    let shown = nt_type
        .as_deref()
        .map_or("don't write".to_owned(), |t| format!("publish it as {t}"));
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(nt_type, None, "don't write");
            for t in TYPES {
                ui.selectable_value(nt_type, Some(t.to_owned()), format!("publish it as {t}"));
            }
        })
        .response
        .labelled_by(name)
        .on_hover_text("A topic nobody has published yet is published by raptaboard as this type");
}

/// The rows for the action's topic, its type, and its kind's values.
fn action_rows(ui: &mut egui::Ui, a: &mut KeyAction, topics: &[(String, String)]) {
    let name = ui.label("Writes to").id;
    let mut topic = a.topic.clone().unwrap_or_default();
    if topic_entry(ui, name, &mut topic, topics, "this widget's topic") {
        a.topic = (!topic.trim().is_empty()).then(|| topic.trim().to_owned());
    }
    ui.end_row();

    let name = ui.label("If it doesn't exist").id;
    type_choice(ui, name, "deck_key_type", &mut a.nt_type);
    ui.end_row();

    let radio = matches!(a.kind, Kind::Radio(_));
    match &mut a.kind {
        Kind::Set(value) | Kind::Radio(value) => {
            let name = ui.label("Value to write").id;
            let mut text = action::value_text(value);
            let hint = if radio {
                "true, false, a number or text. Keys writing to the same topic are a group: \
                 the key is lit while the topic holds its value"
            } else {
                "true, false, a number or text"
            };
            if ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(200.0))
                .labelled_by(name)
                .on_hover_text(hint)
                .changed()
            {
                *value = action::parse_value(&text);
            }
            ui.end_row();
        }
        Kind::Cycle { values, ping_pong } => {
            let name = ui.label("Values").id;
            let id = ui.make_persistent_id("deck_key_values");
            let mut text = ui.data_mut(|d| {
                d.get_temp::<String>(id).unwrap_or_else(|| {
                    values
                        .iter()
                        .map(action::value_text)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            });
            if ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(200.0))
                .labelled_by(name)
                .on_hover_text("In order, with commas between: 1, 0.5, 0.25")
                .changed()
            {
                let parsed: Vec<_> = text
                    .split(',')
                    .filter(|t| !t.trim().is_empty())
                    .map(action::parse_value)
                    .collect();
                if !parsed.is_empty() {
                    *values = parsed;
                }
            }
            ui.data_mut(|d| d.insert_temp(id, text));
            ui.end_row();
            ui.label("");
            ui.checkbox(ping_pong, "Turn back at the ends")
                .on_hover_text("Off, it goes back to the first value after the last");
            ui.end_row();
        }
        Kind::Step { by, min, max } => {
            for (label, n) in [("Step by", by), ("Lowest", min), ("Highest", max)] {
                let name = ui.label(label).id;
                let mut shown = if n.is_finite() { *n } else { 0.0 };
                if ui
                    .add(egui::DragValue::new(&mut shown).speed(0.1))
                    .labelled_by(name)
                    .changed()
                {
                    *n = shown;
                }
                ui.end_row();
            }
        }
        Kind::Toggle | Kind::Momentary | Kind::SwitchTab(_) => {}
    }
}
