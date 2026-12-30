//! Changing values in the tree, while its **Edit values** box is ticked: a
//! boolean is a checkbox, and a click on a number or text opens a box to type
//! a new one in (`shared/entry.rs`: the ✓ or Enter sends, Escape doesn't). A chooser, and
//! text or an int whose names are in a list beside it (`types/enums.rs`'s
//! `guess`), is a dropdown.
//!
//! A row is clicked and dragged as a whole, by an area over all of it, so it
//! only leaves room for its value ([`Edits::room`]) and the control goes there
//! after the row, on top ([`Edits::control`]).
//!
//! Written by Claude.

use std::collections::HashMap;

use eframe::egui::{self, Rect, UiBuilder};
use nt4::Value;
use nt4::proto::NtType;

use super::TopicEntry;
use super::format::format_value;
use crate::types::chooser::{self, Chooser};
use crate::types::enums::{self, State};
use crate::types::tunables;
use crate::widgets::shared::entry;

/// The narrowest box to type in, in points.
const BOX_WIDTH: f32 = 140.0;
/// The widest dropdown, in points: longer names are cut short.
const WIDEST: f32 = 240.0;
/// Said about every value that can be changed.
const HINT: &str = "If robot code sends this value itself, it may change it back at once.";

/// The tree's editing.
#[derive(Debug, Default)]
pub struct Edits {
    /// Values can be changed. Off when raptaboard starts, so none is by
    /// accident.
    pub on: bool,
    /// The topic whose box is open.
    typing: Option<String>,
    /// Values to send, for the window to take.
    pub send: Vec<Change>,
    /// The server's string[] topics, as (name, NT type), and what's in those
    /// whose values are known: where states' names may be.
    lists: Vec<(String, String)>,
    names: HashMap<String, Vec<String>>,
}

/// A value to send.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The topic's full name.
    pub topic: String,
    /// Its new value.
    pub value: Value,
    /// What to publish it as if nobody has: a chooser's pick only.
    pub publish: Option<NtType>,
}

/// Whether the tree can change `topic`: a boolean, a number or a line of text
/// that has come from the server, and isn't marked read-only. Not what describes other topics (`.type`)
/// or the server itself (`$clients`).
fn editable(topic: &TopicEntry) -> bool {
    let key = topic.name.rsplit('/').next().unwrap_or_default();
    let about_others = key.starts_with('.') || topic.name.starts_with('$');
    let one_line = |text: &String| !text.contains('\n');
    !about_others
        && !tunables::read_only(&topic.properties)
        && match &topic.value {
            Some(Value::Boolean(_) | Value::Double(_) | Value::Float(_) | Value::Int(_)) => true,
            Some(Value::String(text)) => topic.ty == "string" && one_line(text),
            _ => false,
        }
}

/// What's typed, as a value like `now`. `None` if it can't be one.
///
/// ```
/// use nt4::Value;
/// use raptaboard::tree::edit::typed;
/// assert_eq!(typed("2.5", &Value::Double(1.0)), Some(Value::Double(2.5)));
/// assert_eq!(typed(" 3 ", &Value::Int(1)), Some(Value::Int(3)));
/// assert_eq!(typed("2.5", &Value::Int(1)), None);
/// assert_eq!(typed("", &Value::Double(1.0)), None);
/// assert_eq!(typed("", &Value::String("a".into())), Some(Value::String("".into())));
/// ```
pub fn typed(text: &str, now: &Value) -> Option<Value> {
    let number = text.trim();
    match now {
        Value::Int(_) => number.parse().ok().map(Value::Int),
        Value::Double(_) => number
            .parse()
            .ok()
            .filter(|n: &f64| n.is_finite())
            .map(Value::Double),
        Value::Float(_) => number
            .parse()
            .ok()
            .filter(|n: &f32| n.is_finite())
            .map(Value::Float),
        Value::String(_) => Some(Value::String(text.to_owned())),
        _ => None,
    }
}

/// A chooser's table, for its row.
pub(super) struct Table {
    /// The table's full path.
    path: String,
    chooser: Chooser,
    /// Where a pick goes, under the table.
    pick_key: &'static str,
}

impl Table {
    /// The table at `path` with `.type` `ty` and these topics in it. With no
    /// options unless it's a chooser.
    pub(super) fn of(path: &str, ty: &str, parts: &[(String, &TopicEntry)]) -> Table {
        let mut values = HashMap::new();
        if chooser::CHOOSER_TYPES.contains(&ty) {
            let known = parts
                .iter()
                .filter_map(|(_, t)| Some((&*t.name, t.value.as_ref()?)));
            values.extend(known);
        }
        Table {
            path: path.to_owned(),
            chooser: Chooser::read(path, &values),
            // By its type, as the filter may hide the topics that tell.
            pick_key: if ty == chooser::SELECTABLE_TYPE {
                chooser::SELECTED_TUNE
            } else {
                chooser::SELECTED
            },
        }
    }
}

/// The box to type in: there's one at a time.
fn box_id() -> egui::Id {
    egui::Id::unique("tree value typed")
}

/// All of a value, to change part of it: [`format_value`] rounds and shortens.
fn whole(value: &Value) -> String {
    match value {
        Value::Double(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Int(n) => n.to_string(),
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

/// A state as its dropdown shows it: an int's has its number too.
fn state_text(state: &State) -> String {
    match &state.value {
        Value::Int(n) => format!("{} ({n})", state.name),
        _ => state.name.clone(),
    }
}

/// The value's text laid out as a row shows it, to measure it.
fn width_of(ui: &egui::Ui, text: String) -> f32 {
    let text = egui::WidgetText::from(egui::RichText::new(text).monospace());
    let mode = Some(egui::TextWrapMode::Extend);
    text.into_galley(ui, mode, f32::INFINITY, egui::TextStyle::Monospace)
        .size()
        .x
}

/// Room for a dropdown of `texts`: as wide whichever is picked, so what's
/// after it stays put.
fn dropdown_room(ui: &mut egui::Ui, texts: impl Iterator<Item = String>) -> Rect {
    let widest = texts.map(|t| width_of(ui, t)).fold(0.0, f32::max);
    let spacing = ui.spacing();
    let rest = 2.0 * spacing.button_padding.x + spacing.icon_width + spacing.icon_spacing;
    let size = egui::vec2((widest + rest).min(WIDEST), spacing.interact_size.y);
    ui.allocate_space(size).1
}

/// A dropdown in `rect` for `topic`, showing `shown`, with `items` in it.
fn dropdown(
    ui: &mut egui::Ui,
    rect: Rect,
    topic: &str,
    shown: &str,
    items: impl FnOnce(&mut egui::Ui),
) {
    let salt = ("tree value", topic);
    let mut inside = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(salt));
    let r = egui::ComboBox::from_id_salt("states")
        .width(rect.width())
        .truncate()
        .selected_text(egui::RichText::new(shown).monospace())
        .show_ui(&mut inside, items)
        .response;
    r.widget_info(|| {
        let name = format!("Change {topic}");
        let mut info = egui::WidgetInfo::labeled(egui::accesskit::Role::ComboBox, true, name);
        info.current_text_value = Some(shown.to_owned());
        info
    });
    r.on_hover_text(HINT);
}

impl Edits {
    /// Before drawing the tree: where states' names may be, among `topics`.
    pub fn find_lists(&mut self, topics: &[nt4::Topic]) {
        self.lists.clear();
        self.names.clear();
        if !self.on {
            return;
        }
        for topic in topics {
            let ty = topic.ty.to_string();
            if ty != "string[]" {
                continue;
            }
            self.lists.push((topic.name.to_string(), ty));
            if let Some(Value::StringArray(names)) = topic.value.as_ref().map(|v| &v.value) {
                self.names.insert(topic.name.to_string(), names.clone());
            }
        }
    }

    /// The states `topic` can be in, if there's a list of them beside it. Its
    /// row shows whenever `topic`'s does, as its name starts the same, so its
    /// value is there too.
    fn states(&self, topic: &TopicEntry) -> Vec<State> {
        let whole = match &topic.value {
            Some(Value::Int(_)) => true,
            Some(Value::String(_)) => false,
            _ => return Vec::new(),
        };
        let list = enums::guess(&topic.name, &self.lists).1;
        let names = list.and_then(|list| self.names.get(&list));
        names.map_or_else(Vec::new, |names| enums::named_states(names, whole))
    }

    fn is_typing(&self, topic: &TopicEntry) -> bool {
        self.typing.as_deref() == Some(&*topic.name)
    }

    /// In a chooser's row, leaves room to pick in. `None` if it can't be: it
    /// isn't a chooser, or its options aren't known.
    pub(super) fn chooser_room(&self, ui: &mut egui::Ui, table: &Table) -> Option<Rect> {
        let options = &table.chooser.options;
        (self.on && !options.is_empty()).then(|| dropdown_room(ui, options.iter().cloned()))
    }

    /// The dropdown for a chooser, in the room its row left.
    pub(super) fn chooser_control(&mut self, ui: &mut egui::Ui, room: Option<Rect>, table: &Table) {
        let Some(rect) = room else {
            return;
        };
        let pick = table.chooser.pick();
        dropdown(ui, rect, &table.path, pick.unwrap_or("…"), |ui| {
            for option in &table.chooser.options {
                let clicked = ui.selectable_label(pick == Some(option), option).clicked();
                // Picking the pick again sends nothing.
                if clicked && table.chooser.selected.as_ref() != Some(option) {
                    self.send.push(Change {
                        topic: chooser::under(&table.path, table.pick_key),
                        value: Value::String(option.clone()),
                        publish: Some(NtType::String),
                    });
                }
            }
        });
    }

    /// The dropdown for `topic`, which has `states`.
    fn states_control(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        topic: &TopicEntry,
        states: &[State],
    ) {
        let (current, unnamed) = enums::locate(states, topic.value.as_ref());
        let shown = current.map(|i| state_text(&states[i])).or(unnamed);
        dropdown(ui, rect, &topic.name, &shown.unwrap_or_default(), |ui| {
            for (i, state) in states.iter().enumerate() {
                let picked = current == Some(i);
                if ui.selectable_label(picked, state_text(state)).clicked() && !picked {
                    self.change(topic, state.value.clone());
                }
            }
            ui.separator();
            // The list was found by its name, and may not be all there is.
            if ui.button("Type another…").clicked()
                && let Some(value) = &topic.value
            {
                self.open(ui, topic, value);
            }
        });
    }

    fn change(&mut self, topic: &TopicEntry, value: Value) {
        self.send.push(Change {
            topic: topic.name.clone(),
            value,
            publish: None,
        });
    }

    /// Open the box to type `topic`'s new value in.
    fn open(&mut self, ui: &egui::Ui, topic: &TopicEntry, value: &Value) {
        entry::open(ui, box_id(), whole(value));
        self.typing = Some(topic.name.clone());
    }

    /// Turn it on or off. Off, an open box is closed.
    pub fn set(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.typing = None;
        }
    }

    /// In a row, leaves room for `topic`'s value to be changed in. `None` if
    /// it can't be: the row shows it as usual.
    pub(super) fn room(&self, ui: &mut egui::Ui, topic: &TopicEntry) -> Option<Rect> {
        let value = topic
            .value
            .as_ref()
            .filter(|_| self.on && editable(topic))?;
        let states = self.states(topic);
        if !states.is_empty() && !self.is_typing(topic) {
            // One that isn't in the list says so, which is longer.
            let unnamed = enums::locate(&states, Some(value)).1;
            let texts = states.iter().map(state_text).chain(unnamed);
            return Some(dropdown_room(ui, texts));
        }
        let text = match value {
            // As wide either way, so what's after it stays put.
            Value::Boolean(_) => "false".to_owned(),
            other => format_value(other),
        };
        let text = width_of(ui, text);
        let spacing = ui.spacing();
        let mut width = text + 2.0 * spacing.button_padding.x;
        if let Value::Boolean(_) = value {
            width += spacing.icon_width + spacing.icon_spacing;
        }
        if self.is_typing(topic) {
            width = width.max(BOX_WIDTH);
        }
        let size = egui::vec2(width, spacing.interact_size.y);
        Some(ui.allocate_space(size).1)
    }

    /// The control for `topic`'s value, in the room its row left.
    pub(super) fn control(&mut self, ui: &mut egui::Ui, room: Option<Rect>, topic: &TopicEntry) {
        let (Some(rect), Some(value)) = (room, &topic.value) else {
            return;
        };
        let states = self.states(topic);
        if !states.is_empty() && !self.is_typing(topic) {
            self.states_control(ui, rect, topic, &states);
            return;
        }
        let name = format!("Change {}", topic.name);
        let salt = ("tree value", &topic.name);
        let mut inside = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(salt));
        let ui = &mut inside;
        if let Value::Boolean(now) = value {
            let mut ticked = *now;
            let text = egui::RichText::new(now.to_string()).monospace();
            let r = ui.put(rect, egui::Checkbox::new(&mut ticked, text));
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, true, *now, &name)
            });
            if r.on_hover_text(HINT).changed() {
                self.change(topic, Value::Boolean(ticked));
            }
            return;
        }
        let id = box_id();
        if self.is_typing(topic) {
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let accept = |text: &str| typed(text, value).is_some();
            if let Some(new) = entry::show(ui, id, rect, font, accept)
                && let Some(new) = typed(&new, value)
            {
                self.change(topic, new);
            }
            if !entry::is_open(ui, id) {
                self.typing = None;
            }
            return;
        }
        let text = egui::RichText::new(format_value(value)).monospace();
        let r = ui.put(rect, egui::Button::new(text));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, &name));
        let hint = format!("Click to type a new value, then click ✔ or press Enter.\n{HINT}");
        if r.on_hover_text(hint).clicked() {
            self.open(ui, topic, value);
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn topic(name: &str, ty: &str, value: Option<Value>) -> TopicEntry {
        TopicEntry {
            name: name.into(),
            ty: ty.into(),
            value,
            properties: Default::default(),
        }
    }

    #[test]
    fn only_single_values_robot_code_reads_can_be_changed() {
        let text = |t: &str| Some(Value::String(t.into()));
        assert!(editable(&topic(
            "/a",
            "boolean",
            Some(Value::Boolean(true))
        )));
        assert!(editable(&topic("/a", "int", Some(Value::Int(1)))));
        assert!(editable(&topic("/a", "string", text("x"))));
        for no in [
            topic("/a", "double", None),
            topic("/a", "string", text("two\nlines")),
            topic("/a", "json", text("{}")),
            topic("/a/.type", "string", text("Gyro")),
            topic("$clients", "string", text("x")),
            topic("/a", "int[]", Some(Value::IntArray(vec![1]))),
            topic("/a", "raw", Some(Value::Raw(vec![1]))),
        ] {
            assert!(!editable(&no), "{no:?}");
        }
        let mut marked = topic("/a", "int", Some(Value::Int(1)));
        marked.properties.insert("mutable".into(), true.into());
        assert!(editable(&marked));
        marked.properties.insert("mutable".into(), false.into());
        assert!(!editable(&marked), "read-only");
    }

    #[test]
    fn a_value_opens_whole_and_reads_back() {
        for value in [
            Value::Double(1.0 / 3.0),
            Value::Float(0.1),
            Value::Int(-7),
            Value::String("x".repeat(90)),
        ] {
            assert_eq!(typed(&whole(&value), &value), Some(value));
        }
        for bad in ["nan", "inf", "1,5", "1e999", "two"] {
            assert_eq!(typed(bad, &Value::Double(0.0)), None, "{bad}");
        }
    }

    /// The row of a 2027 chooser with only its options showing, as a filter
    /// can leave it, still sends where robot code reads.
    #[test]
    fn a_pick_goes_where_that_kind_of_chooser_reads_it() {
        let options = Value::StringArray(vec!["A".into(), "B".into()]);
        let options = topic("/T/Auto/options", "string[]", Some(options));
        let parts = [("options".to_owned(), &options)];
        let of = |ty| Table::of("/T/Auto", ty, &parts);
        assert_eq!(of(chooser::SELECTABLE_TYPE).pick_key, "selected/tune");
        assert_eq!(of(chooser::CHOOSER_TYPE).pick_key, "selected");
        assert_eq!(of(chooser::CHOOSER_TYPE).chooser.options, ["A", "B"]);
        assert!(of("Gyro").chooser.options.is_empty());
    }
}
