//! The "Deck key" rows of a widget's settings dialog on a Deck tab
//! (`docs/streamdeck.md` C1, C2): what pressing its key does.
//!
//! Written by Claude.

use eframe::egui;
use serde_json::{Map, Value as Json, json};

use crate::deck::action::{self, DECK_ACTION, KeyAction, Kind};
use crate::widgets::shared::props;

/// The choices in the "Key press" box: a saved kind's name and its label.
/// `cycle_enum` is offered on enum widgets only, and `plugin` on plugins'.
const CHOICES: [(&str, &str); 10] = [
    ("none", "Nothing"),
    ("plugin", "Send to the plugin"),
    ("toggle", "Toggle"),
    ("set", "Set a value"),
    ("cycle", "Cycle through values"),
    ("cycle_enum", "Next name (from its enum)"),
    ("step", "Step up or down"),
    ("momentary", "Momentary (true while held)"),
    ("radio", "Radio (one of a group)"),
    ("switch_tab", "Switch deck tab"),
];

/// Types a topic that doesn't exist yet can be published as (C3).
const TYPES: [&str; 4] = ["boolean", "double", "int", "string"];

/// What a key's rows need from the rest of the layout.
pub(super) struct DeckKey<'a> {
    /// The layout's Deck tabs' names, for a key that switches the deck to
    /// one.
    pub tabs: &'a [String],
    /// An enum widget's states now (C7), for "Fill from the enum" and the
    /// names a "Next name" key steps through; `None` on other widgets.
    pub enum_states: Option<EnumStates>,
}

/// An enum widget's states now, and where it writes them.
pub(super) struct EnumStates {
    /// Each state's name and the value written for it, in order (empty
    /// before the names have arrived).
    pub states: Vec<(String, nt4::Value)>,
    /// Where the widget writes, if it isn't its own topic (a chooser's
    /// `selected`), and the type to publish it as.
    pub sends_to: Option<(String, String)>,
}

/// The "Deck key" rows for `widget`'s settings `props`, showing `topic`
/// (the widget's own, if any). `topics` is the server's, for picking
/// another topic to write; `key` the rest of the layout's facts the rows
/// use (Deck tabs, an enum's names); `tints` the tab's Radio groups'
/// tints, which a Radio key's rows change for its whole group.
pub(super) fn deck_key_rows(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    widget_type: &str,
    topics: &[(String, String)],
    key: &DeckKey<'_>,
    tints: &mut Map<String, Json>,
) {
    egui::Grid::new("deck_key")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            let current = KeyAction::for_type(widget_type, props);
            if let Some(new) = action_section(ui, Press::Short, widget_type, topics, key, &current)
            {
                save(props, widget_type, new);
            }
            let current = KeyAction::for_type(widget_type, props);
            if let Some(a) = &current
                && matches!(a.kind, Kind::Radio(_))
                && let Some(topic) = a
                    .topic
                    .clone()
                    .or_else(|| props.get("topic").and_then(Json::as_str).map(str::to_owned))
            {
                tint_rows(ui, props, &topic, tints);
            }
        });
    // The long press (C6): not on a momentary key, whose hold is its press.
    if KeyAction::for_type(widget_type, props).is_some_and(|a| a.kind == Kind::Momentary) {
        return;
    }
    ui.add_space(4.0);
    egui::Grid::new("deck_key_long")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            let current = KeyAction::long_for_type(widget_type, props);
            if let Some(new) = action_section(ui, Press::Long, widget_type, topics, key, &current) {
                let value = new.as_ref().map(KeyAction::to_json);
                if value.is_none() {
                    props::set_property(props, action::DECK_HOLD_MS, None);
                }
                props::set_property(props, action::DECK_LONG_ACTION, value);
            }
            if KeyAction::long_for_type(widget_type, props).is_some() {
                hold_row(ui, props);
            }
        });
}

/// Which of a key's actions a section of rows sets.
#[derive(Clone, Copy, PartialEq)]
enum Press {
    /// Its press (C1).
    Short,
    /// Its long press (C6).
    Long,
}

/// The rows for one of a key's actions, `current`: its kind, then that
/// kind's rows. The action changed, if it was (`Some(None)`: none now).
fn action_section(
    ui: &mut egui::Ui,
    press: Press,
    widget_type: &str,
    topics: &[(String, String)],
    key: &DeckKey<'_>,
    current: &Option<KeyAction>,
) -> Option<Option<KeyAction>> {
    let has_enum = action::has_enum(widget_type);
    let chosen = current.as_ref().map_or("none", |a| a.kind.name());
    let mut picked = chosen;
    let (label, salt, hover) = match press {
        Press::Short => (
            "Key press",
            "deck_key",
            "What pressing this widget's key on the Stream Deck writes",
        ),
        Press::Long => (
            "Long press",
            "deck_long",
            "What holding this widget's key down writes, once held long enough; with one set, \
             the key's press happens when it's let go sooner",
        ),
    };
    let name = ui.label(label).id;
    let text_of = |kind: &str| CHOICES.iter().find(|(k, _)| *k == kind).map_or("", |c| c.1);
    egui::ComboBox::from_id_salt((salt, "press"))
        .selected_text(text_of(picked))
        .show_ui(ui, |ui| {
            for (kind, text) in CHOICES {
                let offered = match kind {
                    "cycle_enum" => has_enum || chosen == kind,
                    "momentary" => press == Press::Short,
                    "plugin" => press == Press::Short && action::is_plugin(widget_type),
                    _ => true,
                };
                if offered {
                    ui.selectable_value(&mut picked, kind, text);
                }
            }
        })
        .response
        .labelled_by(name)
        .on_hover_text(hover);
    ui.end_row();
    if picked != chosen {
        // A "Next name" key writes where its enum does, and a plugin's where
        // the plugin says: no topic of their own.
        let keep = !matches!(picked, "cycle_enum" | "plugin");
        return Some(Kind::named(picked).map(|kind| {
            KeyAction {
                kind,
                topic: current
                    .as_ref()
                    .and_then(|a| a.topic.clone())
                    .filter(|_| keep),
                nt_type: current
                    .as_ref()
                    .and_then(|a| a.nt_type.clone())
                    .filter(|_| keep),
            }
        }));
    }
    let mut edited = current.clone()?;
    match &mut edited.kind {
        Kind::SwitchTab(tab) => switch_tab_row(ui, salt, tab, key.tabs),
        Kind::CycleEnum => enum_names_row(ui, key.enum_states.as_ref()),
        Kind::Plugin => {}
        _ => action_rows(ui, salt, &mut edited, topics, key.enum_states.as_ref()),
    }
    (Some(&edited) != current.as_ref()).then_some(Some(edited))
}

/// The "Hold for" row: how long the key is held for its long press (C6).
fn hold_row(ui: &mut egui::Ui, props: &mut Map<String, Json>) {
    let name = ui.label("Hold for").id;
    let mut ms = action::hold_time(props).as_millis() as u64;
    if ui
        .add(
            egui::DragValue::new(&mut ms)
                .range(action::HOLD_RANGE)
                .speed(10.0)
                .suffix(" ms"),
        )
        .labelled_by(name)
        .on_hover_text("How long the key is held down for its long press")
        .changed()
    {
        let value = (ms != action::HOLD_MS).then(|| Json::from(ms));
        props::set_property(props, action::DECK_HOLD_MS, value);
    }
    ui.end_row();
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

/// The "Names" row of a key stepping through its enum's names (C7): what
/// it steps through now, as they come from the robot.
fn enum_names_row(ui: &mut egui::Ui, states: Option<&EnumStates>) {
    ui.label("Names");
    let names: Vec<&str> = states
        .map(|s| s.states.iter().map(|(n, _)| n.as_str()).collect())
        .unwrap_or_default();
    let text = if names.is_empty() {
        "none yet: they come from the widget's enum".to_owned()
    } else {
        names.join(", ")
    };
    ui.weak(text).on_hover_text(
        "A press writes the next one, as clicking the widget does, from wherever the widget \
         gets its names now",
    );
    ui.end_row();
}

/// The "Deck tab" row of a key that switches the deck to `tab`.
fn switch_tab_row(ui: &mut egui::Ui, salt: &str, tab: &mut String, deck_tabs: &[String]) {
    let name = ui.label("Deck tab").id;
    let shown = if tab.is_empty() {
        "pick one".to_owned()
    } else {
        tab.clone()
    };
    egui::ComboBox::from_id_salt((salt, "tab"))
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
        let picked = props::topic_menu(
            ui,
            "Pick a topic",
            "One of the server's topics",
            topics,
            topic,
        );
        if let Some(name) = &picked {
            *topic = name.clone();
        }
        typed || picked.is_some()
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
/// `enum_states` are an enum widget's, for "Fill from the enum".
fn action_rows(
    ui: &mut egui::Ui,
    salt: &str,
    a: &mut KeyAction,
    topics: &[(String, String)],
    enum_states: Option<&EnumStates>,
) {
    let name = ui.label("Writes to").id;
    let mut topic = a.topic.clone().unwrap_or_default();
    if topic_entry(ui, name, &mut topic, topics, "this widget's topic") {
        a.topic = (!topic.trim().is_empty()).then(|| topic.trim().to_owned());
    }
    ui.end_row();

    let name = ui.label("If it doesn't exist").id;
    type_choice(ui, name, &format!("{salt}_type"), &mut a.nt_type);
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
            let id = ui.make_persistent_id((salt, "values"));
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
            ui.end_row();
            if let Some(e) = enum_states {
                ui.label("");
                if ui
                    .add_enabled(
                        !e.states.is_empty(),
                        egui::Button::new("Fill from the enum"),
                    )
                    .on_hover_text(
                        "The enum's names now, in order. They stay as they are here if the \
                         robot's list changes later: \"Next name\" follows it",
                    )
                    .clicked()
                {
                    *values = e.states.iter().map(|(_, v)| v.clone()).collect();
                    text = values
                        .iter()
                        .map(action::value_text)
                        .collect::<Vec<_>>()
                        .join(", ");
                    if let Some((topic, ty)) = &e.sends_to {
                        a.topic = Some(topic.clone());
                        a.nt_type = Some(ty.clone());
                    }
                }
                ui.end_row();
            }
            ui.data_mut(|d| d.insert_temp(id, text));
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
        Kind::Toggle | Kind::Momentary | Kind::SwitchTab(_) | Kind::CycleEnum | Kind::Plugin => {}
    }
}
