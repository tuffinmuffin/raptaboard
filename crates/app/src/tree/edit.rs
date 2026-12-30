//! Changing values in the tree, while its **Edit values** box is ticked: a
//! boolean is a checkbox, and a click on a number or text opens a box to type
//! a new one in (`shared/entry.rs`: Enter sends, Escape doesn't).
//!
//! A row is clicked and dragged as a whole, by an area over all of it, so it
//! only leaves room for its value ([`Edits::room`]) and the control goes there
//! after the row, on top ([`Edits::control`]).
//!
//! Written by Claude.

use eframe::egui::{self, Rect, UiBuilder};
use nt4::Value;

use super::TopicEntry;
use super::format::format_value;
use crate::widgets::shared::entry;

/// The narrowest box to type in, in points.
const BOX_WIDTH: f32 = 140.0;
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
    /// Values to send, by topic, for the window to take.
    pub send: Vec<(String, Value)>,
}

/// Whether the tree can change `topic`: a boolean, a number or a line of text
/// that has come from the server. Not what describes other topics (`.type`)
/// or the server itself (`$clients`).
fn editable(topic: &TopicEntry) -> bool {
    let key = topic.name.rsplit('/').next().unwrap_or_default();
    let about_others = key.starts_with('.') || topic.name.starts_with('$');
    let one_line = |text: &String| !text.contains('\n');
    !about_others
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

impl Edits {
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
        let text = match value {
            // As wide either way, so what's after it stays put.
            Value::Boolean(_) => "false".to_owned(),
            other => format_value(other),
        };
        let text = egui::WidgetText::from(egui::RichText::new(text).monospace());
        let text = text.into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Monospace,
        );
        let spacing = ui.spacing();
        let mut width = text.size().x + 2.0 * spacing.button_padding.x;
        if let Value::Boolean(_) = value {
            width += spacing.icon_width + spacing.icon_spacing;
        }
        if self.typing.as_deref() == Some(&*topic.name) {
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
                self.send.push((topic.name.clone(), Value::Boolean(ticked)));
            }
            return;
        }
        let id = egui::Id::unique("tree value typed");
        if self.typing.as_deref() == Some(&*topic.name) {
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let accept = |text: &str| typed(text, value).is_some();
            if let Some(new) = entry::show(ui, id, rect, font, accept)
                && let Some(new) = typed(&new, value)
            {
                self.send.push((topic.name.clone(), new));
            }
            if !entry::is_open(ui, id) {
                self.typing = None;
            }
            return;
        }
        let text = egui::RichText::new(format_value(value)).monospace();
        let r = ui.put(rect, egui::Button::new(text));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, &name));
        let hint = format!("Click to type a new value, then press Enter.\n{HINT}");
        if r.on_hover_text(hint).clicked() {
            entry::open(ui, id, whole(value));
            self.typing = Some(topic.name.clone());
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
}
