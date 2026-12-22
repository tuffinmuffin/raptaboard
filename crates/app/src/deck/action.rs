//! What pressing a Stream Deck key does (`docs/streamdeck.md` C1–C3): a
//! widget on a Deck tab can have one press action, kept in its settings as
//! `"deck_action"`. Plain rules here, no egui or NetworkTables connection:
//! [`KeyAction::press`] and [`KeyAction::release`] say what to write, and
//! the app writes it.
//!
//! ```json
//! "deck_action": {"kind": "cycle", "topic": "/Drive/Sensitivity",
//!                 "values": [1, 0.5, 0.25], "type": "double"}
//! ```
//!
//! Written by Claude.

use nt4::{NtType, Value};
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json, json};

/// The setting holding a widget's press action.
pub const DECK_ACTION: &str = "deck_action";

/// The setting holding a widget's long-press action (C6), saved as
/// [`DECK_ACTION`] is; none set, a key has no long press.
pub const DECK_LONG_ACTION: &str = "deck_long_action";

/// The setting holding how long a key with a long-press action is held for
/// it, in milliseconds ([`HOLD_MS`] if not set).
pub const DECK_HOLD_MS: &str = "deck_hold_ms";

/// How long a key is held for its long press unless set, milliseconds.
pub const HOLD_MS: u64 = 500;

/// The shortest and longest hold a key can ask for, milliseconds.
pub const HOLD_RANGE: std::ops::RangeInclusive<u64> = 200..=5000;

/// What a press writes.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// The opposite of the topic's boolean (true if it has none yet).
    Toggle,
    /// A fixed value.
    Set(Value),
    /// The value after the topic's in a list (the first if it's not in
    /// it), wrapping round to the first, or with `ping_pong` turning back
    /// at either end.
    Cycle {
        /// The values in order, at least one.
        values: Vec<Value>,
        /// Turn back at the ends instead of wrapping.
        ping_pong: bool,
    },
    /// The topic's number plus `by` (negative to count down), kept within
    /// `min` to `max`.
    Step {
        /// How much each press adds.
        by: f64,
        /// The lowest value written.
        min: f64,
        /// The highest value written.
        max: f64,
    },
    /// `true` while the key is held, `false` when it comes up.
    Momentary,
    /// Show the Deck tab with this name on the deck (C2): writes nothing
    /// itself, but the choice is published on the A4 topic.
    SwitchTab(String),
    /// One of a group of keys sharing a topic (C2), each writing its own
    /// value: the key is lit while the topic holds this value
    /// ([`KeyAction::lit`]). For picking one of several, like a target.
    Radio(Value),
    /// An enum widget's next state (C7), as a click on it picks: its
    /// names from wherever the widget gets them (its list, a string[]
    /// topic, a chooser), so it follows the robot's list as it changes.
    /// Written where the widget writes ([`enum_step`]).
    CycleEnum,
    /// A plugin widget's press goes to the plugin (G5), which does as it
    /// likes: it's told which of its keys went down, and when it's let go.
    /// Writes nothing itself.
    Plugin,
}

impl Kind {
    /// The names kinds are saved as, in the settings dialog's order.
    pub const NAMES: [&str; 9] = [
        "plugin",
        "toggle",
        "set",
        "cycle",
        "cycle_enum",
        "step",
        "momentary",
        "radio",
        "switch_tab",
    ];

    /// The name this kind is saved as.
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Toggle => "toggle",
            Kind::Set(_) => "set",
            Kind::Cycle { .. } => "cycle",
            Kind::Step { .. } => "step",
            Kind::Momentary => "momentary",
            Kind::SwitchTab(_) => "switch_tab",
            Kind::Radio(_) => "radio",
            Kind::CycleEnum => "cycle_enum",
            Kind::Plugin => "plugin",
        }
    }

    /// A new action of the kind saved as `name`, with starting values.
    pub fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "toggle" => Kind::Toggle,
            "set" => Kind::Set(Value::Boolean(true)),
            "cycle" => Kind::Cycle {
                values: vec![Value::Double(1.0), Value::Double(0.5), Value::Double(0.25)],
                ping_pong: false,
            },
            "step" => Kind::Step {
                by: 1.0,
                min: 0.0,
                max: 10.0,
            },
            "momentary" => Kind::Momentary,
            "switch_tab" => Kind::SwitchTab(String::new()),
            "radio" => Kind::Radio(Value::Double(1.0)),
            "cycle_enum" => Kind::CycleEnum,
            "plugin" => Kind::Plugin,
            _ => return None,
        })
    }
}

/// A widget's press action: what it writes, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyAction {
    /// What a press writes.
    pub kind: Kind,
    /// The topic written; `None` for the widget's own.
    pub topic: Option<String>,
    /// The NT type to publish the topic as if nobody has yet (C3), like
    /// `"double"`; `None` to write only a topic the server already has.
    pub nt_type: Option<String>,
}

/// The widgets that act on a press with no action set: the ones a click
/// toggles on screen.
const TOGGLES: [&str; 2] = ["Toggle Switch", "Toggle Button"];

/// How long `props`' key is held for its long press (C6): its
/// [`DECK_HOLD_MS`], kept within [`HOLD_RANGE`], else [`HOLD_MS`].
///
/// ```
/// use raptaboard::deck::action::hold_time;
/// let props = serde_json::json!({"deck_hold_ms": 800});
/// assert_eq!(hold_time(props.as_object().unwrap()).as_millis(), 800);
/// assert_eq!(hold_time(&Default::default()).as_millis(), 500);
/// ```
pub fn hold_time(props: &Map<String, Json>) -> std::time::Duration {
    let ms = props
        .get(DECK_HOLD_MS)
        .and_then(Json::as_f64)
        .map_or(HOLD_MS, |ms| ms.max(0.0) as u64)
        .clamp(*HOLD_RANGE.start(), *HOLD_RANGE.end());
    std::time::Duration::from_millis(ms)
}

/// Whether widgets of type `widget_type` have an enum's states to step
/// through or pick from (Enum Dropdown, Enum Toggle: C7).
pub fn has_enum(widget_type: &str) -> bool {
    crate::widgets::builtin::enums::is_enum(widget_type)
}

/// Whether widgets of type `widget_type` are a plugin's, whose keys can go
/// to it ([`Kind::Plugin`]).
pub fn is_plugin(widget_type: &str) -> bool {
    widget_type.starts_with(crate::plugins::TYPE_PREFIX)
}

/// What a press on enum `widget`'s key writes ([`Kind::CycleEnum`]): the
/// topic, the next state's value, and the type to publish it as if nobody
/// has. `values` are the topics' values now (the widget's, its options
/// topic's or chooser's). `None` when there's nothing to send (no states
/// yet, not editable).
pub fn enum_step(
    widget: &WidgetContainer,
    values: &std::collections::HashMap<&str, &Value>,
) -> Option<(String, Value, Option<NtType>)> {
    use crate::widgets::builtin::enums;
    let (topic, ty) = enums::sends_to(widget, &|t| values.contains_key(t))?;
    let value = enums::next_on_key(
        widget,
        widget.topic().and_then(|t| values.get(t).copied()),
        values,
    )?;
    Some((topic, value, ty))
}

/// An enum `widget`'s states now, as (name, value), to fill a Cycle's
/// values from ("Fill from the enum"); `None` if it isn't an enum widget
/// or has none yet.
pub fn enum_choices(
    widget: &WidgetContainer,
    values: &std::collections::HashMap<&str, &Value>,
) -> Option<Vec<(String, Value)>> {
    use crate::widgets::builtin::enums;
    if !enums::is_enum(&widget.widget_type) {
        return None;
    }
    let value = widget.topic().and_then(|t| values.get(t).copied());
    enums::states_now(widget, value, values)
        .ok()
        .filter(|s| !s.is_empty())
}

impl KeyAction {
    /// `widget`'s press action: the one in its settings, else a toggle of
    /// its own topic for a Toggle Switch or Toggle Button, the next state
    /// for an Enum Toggle or Enum Dropdown (C7), the plugin's own for a
    /// plugin's widget (G5), else none.
    ///
    /// ```
    /// use raptaboard::deck::action::{KeyAction, Kind};
    /// let mut w: raptaboard_layout::WidgetContainer = serde_json::from_value(serde_json::json!({
    ///     "title": "Intake", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
    ///     "type": "Toggle Button", "properties": {"topic": "/Intake/on"}
    /// })).unwrap();
    /// assert_eq!(KeyAction::of(&w).unwrap().kind, Kind::Toggle);
    /// w.widget_type = "Text Display".into();
    /// assert_eq!(KeyAction::of(&w), None);
    /// ```
    pub fn of(widget: &WidgetContainer) -> Option<KeyAction> {
        KeyAction::for_type(&widget.widget_type, &widget.properties)
    }

    /// `widget`'s long-press action (C6), if it has one: none on a key whose
    /// press is momentary (held is its press), and never momentary or a
    /// plugin's itself (a plugin times its own holds).
    ///
    /// ```
    /// use raptaboard::deck::action::{KeyAction, Kind};
    /// let w: raptaboard_layout::WidgetContainer = serde_json::from_value(serde_json::json!({
    ///     "title": "Speed", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
    ///     "type": "Text Display", "properties": {"topic": "/Speed",
    ///         "deck_action": {"kind": "set", "value": 1},
    ///         "deck_long_action": {"kind": "set", "value": 0}}
    /// })).unwrap();
    /// let long = KeyAction::long_of(&w).unwrap();
    /// assert_eq!(long.kind, Kind::Set(nt4::Value::Double(0.0)));
    /// ```
    pub fn long_of(widget: &WidgetContainer) -> Option<KeyAction> {
        KeyAction::long_for_type(&widget.widget_type, &widget.properties)
    }

    /// The long-press action of a widget of type `widget_type` with
    /// settings `props`, as [`KeyAction::long_of`].
    pub fn long_for_type(widget_type: &str, props: &Map<String, Json>) -> Option<KeyAction> {
        let short = KeyAction::for_type(widget_type, props);
        if short.is_some_and(|a| a.kind == Kind::Momentary) {
            return None;
        }
        KeyAction::from_json(props.get(DECK_LONG_ACTION)?)
            .filter(|a| !matches!(a.kind, Kind::Momentary | Kind::Plugin))
    }

    /// The press action of a widget of type `widget_type` with settings
    /// `props`, as [`KeyAction::of`].
    pub fn for_type(widget_type: &str, props: &Map<String, Json>) -> Option<KeyAction> {
        match props.get(DECK_ACTION) {
            Some(saved) => KeyAction::from_json(saved),
            None if TOGGLES.contains(&widget_type) => Some(KeyAction {
                kind: Kind::Toggle,
                topic: None,
                nt_type: None,
            }),
            None if has_enum(widget_type) => Some(KeyAction {
                kind: Kind::CycleEnum,
                topic: None,
                nt_type: None,
            }),
            None if is_plugin(widget_type) => Some(KeyAction {
                kind: Kind::Plugin,
                topic: None,
                nt_type: None,
            }),
            None => None,
        }
    }

    /// The action saved as `json`, if it's one.
    pub fn from_json(json: &Json) -> Option<KeyAction> {
        let o = json.as_object()?;
        let text = |key: &str| {
            o.get(key)
                .and_then(Json::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let number = |key: &str, default: f64| o.get(key).and_then(Json::as_f64).unwrap_or(default);
        let kind = match o.get("kind")?.as_str()? {
            "toggle" => Kind::Toggle,
            "set" => Kind::Set(value_of(o.get("value")?)?),
            "cycle" => {
                let values: Vec<Value> = o
                    .get("values")?
                    .as_array()?
                    .iter()
                    .filter_map(value_of)
                    .collect();
                if values.is_empty() {
                    return None;
                }
                Kind::Cycle {
                    values,
                    ping_pong: o.get("ping_pong").and_then(Json::as_bool).unwrap_or(false),
                }
            }
            "step" => Kind::Step {
                by: number("by", 1.0),
                min: number("min", f64::NEG_INFINITY),
                max: number("max", f64::INFINITY),
            },
            "momentary" => Kind::Momentary,
            "switch_tab" => Kind::SwitchTab(text("tab").unwrap_or_default()),
            "radio" => Kind::Radio(value_of(o.get("value")?)?),
            "cycle_enum" => Kind::CycleEnum,
            "plugin" => Kind::Plugin,
            _ => return None,
        };
        Some(KeyAction {
            kind,
            topic: text("topic"),
            nt_type: text("type"),
        })
    }

    /// The action as it's saved.
    pub fn to_json(&self) -> Json {
        let mut o = Map::new();
        o.insert("kind".into(), self.kind.name().into());
        match &self.kind {
            Kind::Set(v) | Kind::Radio(v) => {
                o.insert("value".into(), json_of(v));
            }
            Kind::Cycle { values, ping_pong } => {
                o.insert("values".into(), values.iter().map(json_of).collect());
                if *ping_pong {
                    o.insert("ping_pong".into(), true.into());
                }
            }
            Kind::Step { by, min, max } => {
                o.insert("by".into(), json!(by));
                for (key, n) in [("min", min), ("max", max)] {
                    if n.is_finite() {
                        o.insert(key.into(), json!(n));
                    }
                }
            }
            Kind::SwitchTab(tab) => {
                o.insert("tab".into(), tab.clone().into());
            }
            Kind::Toggle | Kind::Momentary | Kind::CycleEnum | Kind::Plugin => {}
        }
        if let Some(topic) = &self.topic {
            o.insert("topic".into(), topic.clone().into());
        }
        if let Some(ty) = &self.nt_type {
            o.insert("type".into(), ty.clone().into());
        }
        Json::Object(o)
    }

    /// The topic a press writes: the action's, else `widget`'s own; none
    /// for [`Kind::SwitchTab`] and [`Kind::Plugin`], which write no topic of
    /// their own.
    pub fn target<'a>(&'a self, widget: &'a WidgetContainer) -> Option<&'a str> {
        if matches!(self.kind, Kind::SwitchTab(_) | Kind::Plugin) {
            return None;
        }
        self.topic.as_deref().or(widget.topic())
    }

    /// The Deck tab a press switches the deck to, for [`Kind::SwitchTab`].
    ///
    /// ```
    /// use raptaboard::deck::action::{KeyAction, Kind};
    /// let json = serde_json::json!({"kind": "switch_tab", "tab": "Pit"});
    /// assert_eq!(KeyAction::from_json(&json).unwrap().switches_to(), Some("Pit"));
    /// ```
    pub fn switches_to(&self) -> Option<&str> {
        match &self.kind {
            Kind::SwitchTab(tab) => Some(tab),
            _ => None,
        }
    }

    /// The type to publish the topic as if nobody has yet, if the action
    /// says to.
    pub fn publish_as(&self) -> Option<NtType> {
        self.nt_type.as_deref().map(NtType::from)
    }

    /// What a key going down writes, given the topic's value now
    /// (`current`). `backwards` is the key's own state, for a ping-pong
    /// cycle's direction: start it `false` and keep it between presses.
    ///
    /// ```
    /// use nt4::Value;
    /// use raptaboard::deck::action::{KeyAction, Kind};
    /// let speeds = KeyAction {
    ///     kind: Kind::Cycle {
    ///         values: vec![Value::Double(1.0), Value::Double(0.5), Value::Double(0.25)],
    ///         ping_pong: false,
    ///     },
    ///     topic: None,
    ///     nt_type: None,
    /// };
    /// let mut back = false;
    /// assert_eq!(speeds.press(Some(&Value::Double(0.5)), &mut back), Some(Value::Double(0.25)));
    /// assert_eq!(speeds.press(Some(&Value::Double(0.25)), &mut back), Some(Value::Double(1.0)));
    /// ```
    pub fn press(&self, current: Option<&Value>, backwards: &mut bool) -> Option<Value> {
        match &self.kind {
            Kind::Toggle => Some(Value::Boolean(!matches!(
                current,
                Some(Value::Boolean(true))
            ))),
            Kind::Set(v) | Kind::Radio(v) => Some(v.clone()),
            Kind::Momentary => Some(Value::Boolean(true)),
            // The widget's states are needed: see `enum_step`.
            Kind::SwitchTab(_) | Kind::CycleEnum | Kind::Plugin => None,
            Kind::Step { by, min, max } => {
                let now = current.and_then(number).unwrap_or(0.0);
                Some(Value::Double((now + by).clamp(*min, *max)))
            }
            Kind::Cycle { values, ping_pong } => {
                let at = current.and_then(|c| values.iter().position(|v| same(v, c)));
                let Some(at) = at else {
                    *backwards = false;
                    return values.first().cloned();
                };
                let last = values.len() - 1;
                let next = if !*ping_pong {
                    if at == last { 0 } else { at + 1 }
                } else {
                    if last == 0 {
                        0
                    } else {
                        if at == last {
                            *backwards = true;
                        } else if at == 0 {
                            *backwards = false;
                        }
                        if *backwards { at - 1 } else { at + 1 }
                    }
                };
                values.get(next).cloned()
            }
        }
    }

    /// Whether the key is lit: a [`Kind::Radio`] key whose topic holds its
    /// value now (`current`). Other kinds never are.
    ///
    /// ```
    /// use nt4::Value;
    /// use raptaboard::deck::action::KeyAction;
    /// let json = serde_json::json!({"kind": "radio", "topic": "/Scoring/Level", "value": 3});
    /// let level_3 = KeyAction::from_json(&json).unwrap();
    /// assert!(level_3.lit(Some(&Value::Int(3))));
    /// assert!(!level_3.lit(Some(&Value::Int(2))));
    /// ```
    pub fn lit(&self, current: Option<&Value>) -> bool {
        match (&self.kind, current) {
            (Kind::Radio(v), Some(c)) => same(v, c),
            _ => false,
        }
    }

    /// What a key coming up writes: `false` for a momentary key, else
    /// nothing.
    pub fn release(&self) -> Option<Value> {
        matches!(self.kind, Kind::Momentary).then_some(Value::Boolean(false))
    }
}

/// A saved setting's value as an NT value: a boolean, a number (sent in
/// the topic's type) or text.
fn value_of(json: &Json) -> Option<Value> {
    match json {
        Json::Bool(b) => Some(Value::Boolean(*b)),
        Json::Number(n) => n.as_f64().map(Value::Double),
        Json::String(s) => Some(Value::String(s.clone())),
        _ => None,
    }
}

/// An NT value as it's saved in a setting.
fn json_of(value: &Value) -> Json {
    match value {
        Value::Boolean(b) => (*b).into(),
        Value::String(s) => s.clone().into(),
        other => number(other).map_or(Json::Null, |n| json!(n)),
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Double(n) => Some(*n),
        Value::Float(n) => Some(f64::from(*n)),
        Value::Int(n) => Some(*n as f64),
        _ => None,
    }
}

/// Whether a list's value and the topic's are the same: numbers of any
/// type within 1e-9 of each other relatively (C2), else equal.
///
/// ```
/// use nt4::Value;
/// use raptaboard::deck::action::same;
/// assert!(same(&Value::Double(3.0), &Value::Int(3)));
/// assert!(!same(&Value::Boolean(true), &Value::Boolean(false)));
/// ```
pub fn same(listed: &Value, current: &Value) -> bool {
    match (number(listed), number(current)) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
        _ => listed == current,
    }
}

/// Parses what's typed for a value: `true`, `false`, a number, or else text.
///
/// ```
/// use nt4::Value;
/// use raptaboard::deck::action::parse_value;
/// assert_eq!(parse_value("0.5"), Value::Double(0.5));
/// assert_eq!(parse_value("true"), Value::Boolean(true));
/// assert_eq!(parse_value("Amp"), Value::String("Amp".into()));
/// ```
pub fn parse_value(text: &str) -> Value {
    let t = text.trim();
    match t {
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        _ => t
            .parse::<f64>()
            .map_or_else(|_| Value::String(t.to_owned()), Value::Double),
    }
}

/// A value as it's typed in the settings dialog ([`parse_value`] reads it
/// back).
pub fn value_text(value: &Value) -> String {
    match value {
        Value::Boolean(b) => b.to_string(),
        Value::String(s) => s.clone(),
        other => number(other).map_or_else(String::new, |n| n.to_string()),
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn cycle(values: &[f64], ping_pong: bool) -> KeyAction {
        KeyAction {
            kind: Kind::Cycle {
                values: values.iter().copied().map(Value::Double).collect(),
                ping_pong,
            },
            topic: None,
            nt_type: None,
        }
    }

    fn action(kind: Kind) -> KeyAction {
        KeyAction {
            kind,
            topic: None,
            nt_type: None,
        }
    }

    #[test]
    fn toggle_writes_the_opposite_and_true_to_start() {
        let a = action(Kind::Toggle);
        let mut b = false;
        assert_eq!(
            a.press(Some(&Value::Boolean(true)), &mut b),
            Some(Value::Boolean(false))
        );
        assert_eq!(
            a.press(Some(&Value::Boolean(false)), &mut b),
            Some(Value::Boolean(true))
        );
        assert_eq!(a.press(None, &mut b), Some(Value::Boolean(true)));
        assert_eq!(a.release(), None);
    }

    #[test]
    fn cycle_wraps_and_starts_from_the_first_when_lost() {
        let a = cycle(&[1.0, 0.5, 0.25], false);
        let mut b = false;
        let press = |v: f64, b: &mut bool| a.press(Some(&Value::Double(v)), b);
        assert_eq!(press(1.0, &mut b), Some(Value::Double(0.5)));
        assert_eq!(press(0.25, &mut b), Some(Value::Double(1.0)));
        assert_eq!(
            press(0.7, &mut b),
            Some(Value::Double(1.0)),
            "not in the list"
        );
        assert_eq!(a.press(None, &mut b), Some(Value::Double(1.0)));
        // Close enough counts (a float topic's 0.5), and an int topic too.
        assert_eq!(press(0.5 + 1e-12, &mut b), Some(Value::Double(0.25)));
        let ints = cycle(&[1.0, 2.0], false);
        assert_eq!(
            ints.press(Some(&Value::Int(2)), &mut b),
            Some(Value::Double(1.0))
        );
    }

    #[test]
    fn ping_pong_turns_back_at_the_ends() {
        let a = cycle(&[1.0, 2.0, 3.0], true);
        let mut back = false;
        let mut now = 1.0;
        let mut seen = Vec::new();
        for _ in 0..6 {
            let Some(Value::Double(n)) = a.press(Some(&Value::Double(now)), &mut back) else {
                panic!("a number");
            };
            now = n;
            seen.push(n);
        }
        assert_eq!(seen, [2.0, 3.0, 2.0, 1.0, 2.0, 3.0]);
        // One value: always it.
        let one = cycle(&[4.0], true);
        assert_eq!(
            one.press(Some(&Value::Double(4.0)), &mut back),
            Some(Value::Double(4.0))
        );
    }

    #[test]
    fn step_adds_within_its_range() {
        let a = action(Kind::Step {
            by: -0.25,
            min: 0.0,
            max: 1.0,
        });
        let mut b = false;
        assert_eq!(
            a.press(Some(&Value::Double(0.5)), &mut b),
            Some(Value::Double(0.25))
        );
        assert_eq!(
            a.press(Some(&Value::Double(0.1)), &mut b),
            Some(Value::Double(0.0))
        );
        assert_eq!(
            a.press(Some(&Value::Int(3)), &mut b),
            Some(Value::Double(1.0))
        );
        assert_eq!(a.press(None, &mut b), Some(Value::Double(0.0)));
    }

    #[test]
    fn momentary_is_true_while_held() {
        let a = action(Kind::Momentary);
        let mut b = false;
        assert_eq!(
            a.press(Some(&Value::Boolean(true)), &mut b),
            Some(Value::Boolean(true))
        );
        assert_eq!(a.release(), Some(Value::Boolean(false)));
        assert_eq!(
            action(Kind::Set(Value::Int(3))).press(None, &mut b),
            Some(Value::Int(3))
        );
    }

    #[test]
    fn every_kind_saves_and_reads_back() {
        for name in Kind::NAMES {
            let mut a = action(Kind::named(name).unwrap());
            a.topic = Some("/Drive/Speed".into());
            a.nt_type = Some("double".into());
            assert_eq!(a.kind.name(), name);
            let back = KeyAction::from_json(&a.to_json()).unwrap();
            assert_eq!(back, a, "{name}");
        }
        assert_eq!(Kind::named("nope"), None);
        // A step with no range is unbounded.
        let open = action(Kind::Step {
            by: 2.0,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
        });
        assert_eq!(KeyAction::from_json(&open.to_json()), Some(open));
    }

    #[test]
    fn a_switch_tab_key_writes_no_topic() {
        let w: WidgetContainer = serde_json::from_value(json!({
            "title": "Pit", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
            "type": "Text Display", "properties": {"topic": "/Pit/ready",
                "deck_action": {"kind": "switch_tab", "tab": "Pit"}}
        }))
        .unwrap();
        let a = KeyAction::of(&w).unwrap();
        assert_eq!(a.switches_to(), Some("Pit"));
        assert_eq!(a.target(&w), None);
        assert_eq!(a.press(None, &mut false), None);
        assert_eq!(a.release(), None);
        assert_eq!(action(Kind::Toggle).switches_to(), None);
    }

    #[test]
    fn a_radio_key_writes_its_value_and_is_lit_while_the_topic_holds_it() {
        let a = action(Kind::Radio(Value::Double(2.0)));
        assert_eq!(
            a.press(Some(&Value::Double(1.0)), &mut false),
            Some(Value::Double(2.0))
        );
        assert_eq!(a.release(), None);
        assert!(a.lit(Some(&Value::Int(2))));
        assert!(!a.lit(Some(&Value::Double(1.0))));
        assert!(!a.lit(None));
        // Text values too, and other kinds never light.
        let named = action(Kind::Radio(Value::String("Amp".into())));
        assert!(named.lit(Some(&Value::String("Amp".into()))));
        assert!(!action(Kind::Set(Value::Double(2.0))).lit(Some(&Value::Double(2.0))));
    }

    #[test]
    fn bad_saved_actions_are_none() {
        for bad in [
            json!("toggle"),
            json!({"kind": "jump"}),
            json!({"kind": "set"}),
            json!({"kind": "set", "value": [1]}),
            json!({"kind": "cycle", "values": []}),
            json!({"kind": "cycle"}),
            json!({"kind": "radio"}),
        ] {
            assert_eq!(KeyAction::from_json(&bad), None, "{bad}");
        }
        // An empty topic or type is the default.
        let a = KeyAction::from_json(&json!({"kind": "toggle", "topic": "", "type": ""})).unwrap();
        assert_eq!((a.topic, a.nt_type), (None, None));
    }

    #[test]
    fn the_target_is_the_actions_topic_or_the_widgets() {
        let w: WidgetContainer = serde_json::from_value(json!({
            "title": "T", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
            "type": "Text Display", "properties": {"topic": "/Own",
                "deck_action": {"kind": "set", "value": "Amp", "type": "string"}}
        }))
        .unwrap();
        let a = KeyAction::of(&w).unwrap();
        assert_eq!(a.target(&w), Some("/Own"));
        assert_eq!(a.publish_as(), Some(NtType::String));
        let other = KeyAction {
            topic: Some("/Other".into()),
            ..a
        };
        assert_eq!(other.target(&w), Some("/Other"));
    }

    #[test]
    fn typed_values_read_back() {
        for v in [
            Value::Boolean(false),
            Value::Double(0.25),
            Value::String("Amp".into()),
        ] {
            assert_eq!(parse_value(&value_text(&v)), v);
        }
        assert_eq!(value_text(&Value::Int(3)), "3");
        assert_eq!(json_of(&Value::Raw(vec![1])), Json::Null);
        assert_eq!(value_of(&Json::Null), None);
    }

    fn enum_widget(widget_type: &str, properties: Json) -> WidgetContainer {
        serde_json::from_value(json!({
            "title": "Mode", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
            "type": widget_type, "properties": properties
        }))
        .unwrap()
    }

    #[test]
    fn enum_widgets_step_to_their_next_name_by_default() {
        for t in ["Enum Toggle", "Enum Dropdown"] {
            let w = enum_widget(t, json!({"topic": "/Mode"}));
            assert_eq!(KeyAction::of(&w).unwrap().kind, Kind::CycleEnum, "{t}");
            assert!(has_enum(t));
        }
        assert!(!has_enum("Text Display"));
        // Saved only when it isn't the default, and read back.
        let a = action(Kind::CycleEnum);
        assert_eq!(a.to_json(), json!({"kind": "cycle_enum"}));
        assert_eq!(KeyAction::from_json(&a.to_json()), Some(a.clone()));
        assert_eq!(Kind::named("cycle_enum"), Some(Kind::CycleEnum));
        assert_eq!(Kind::CycleEnum.name(), "cycle_enum");
        // It needs the widget's states: `press` alone writes nothing.
        assert_eq!(a.press(None, &mut false), None);
    }

    #[test]
    fn an_enum_key_steps_through_a_listed_enum() {
        let w = enum_widget(
            "Enum Toggle",
            json!({"topic": "/Arm/level", "data_type": "int",
                   "enum_values": ["Low", "Mid", "5 = High"]}),
        );
        let step = |now: Value| {
            let values = std::collections::HashMap::from([("/Arm/level", &now)]);
            enum_step(&w, &values)
        };
        assert_eq!(
            step(Value::Int(0)),
            Some(("/Arm/level".to_owned(), Value::Int(1), None))
        );
        // From the last, round to the first.
        assert_eq!(step(Value::Int(5)).unwrap().1, Value::Int(0));
        let values = std::collections::HashMap::new();
        let names: Vec<String> = enum_choices(&w, &values)
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(names, ["Low", "Mid", "High"]);
        // Watch-only widgets aren't stepped.
        let watch = enum_widget(
            "Enum Toggle",
            json!({"topic": "/Arm/level", "data_type": "int", "editable": false,
                   "enum_values": ["Low", "Mid"]}),
        );
        let now = Value::Int(0);
        let values = std::collections::HashMap::from([("/Arm/level", &now)]);
        assert_eq!(enum_step(&watch, &values), None);
    }

    #[test]
    fn an_enum_key_follows_a_topic_of_names() {
        let w = enum_widget(
            "Enum Dropdown",
            json!({"topic": "/Intake/mode", "enum_source": "topic",
                   "options_topic": "/Intake/modeOptions"}),
        );
        let now = Value::String("Out".into());
        let two = Value::StringArray(vec!["In".into(), "Out".into()]);
        let three = Value::StringArray(vec!["In".into(), "Out".into(), "Hold".into()]);
        let step = |names: &Value| {
            let values = std::collections::HashMap::from([
                ("/Intake/mode", &now),
                ("/Intake/modeOptions", names),
            ]);
            enum_step(&w, &values).map(|(_, v, _)| v)
        };
        assert_eq!(step(&two), Some(Value::String("In".into())));
        // The robot's list grew: the key follows it.
        assert_eq!(step(&three), Some(Value::String("Hold".into())));
        // No names yet: nothing to write.
        let values = std::collections::HashMap::from([("/Intake/mode", &now)]);
        assert_eq!(enum_step(&w, &values), None);
    }

    #[test]
    fn an_enum_key_on_a_chooser_writes_its_selected() {
        let w = enum_widget(
            "Enum Toggle",
            json!({"topic": "/SmartDashboard/Auto", "enum_source": "chooser"}),
        );
        let options = Value::StringArray(vec!["Left".into(), "Right".into()]);
        let active = Value::String("Left".into());
        let values = std::collections::HashMap::from([
            ("/SmartDashboard/Auto/options", &options),
            ("/SmartDashboard/Auto/active", &active),
        ]);
        assert_eq!(
            enum_step(&w, &values),
            Some((
                "/SmartDashboard/Auto/selected".to_owned(),
                Value::String("Right".into()),
                Some(NtType::String)
            ))
        );
    }

    #[test]
    fn an_enum_key_on_a_2027_selectable_writes_its_tune() {
        let w = enum_widget(
            "Enum Toggle",
            json!({"topic": "/Tunables/Auto", "enum_source": "chooser"}),
        );
        let options = Value::StringArray(vec!["Left".into(), "Right".into()]);
        let value = Value::String("Left".into());
        let values = std::collections::HashMap::from([
            ("/Tunables/Auto/options", &options),
            ("/Tunables/Auto/selected/value", &value),
        ]);
        assert_eq!(
            enum_step(&w, &values),
            Some((
                "/Tunables/Auto/selected/tune".to_owned(),
                Value::String("Right".into()),
                Some(NtType::String)
            ))
        );
    }

    #[test]
    fn an_enum_toggle_key_switches_between_its_two() {
        let w = enum_widget(
            "Enum Toggle",
            json!({"topic": "/Mode", "enum_values": ["A", "B", "C"],
                   "switches_between": ["A", "C"]}),
        );
        let step = |now: &str| {
            let now = Value::String(now.into());
            let values = std::collections::HashMap::from([("/Mode", &now)]);
            enum_step(&w, &values).map(|(_, v, _)| v)
        };
        assert_eq!(step("A"), Some(Value::String("C".into())));
        assert_eq!(step("C"), Some(Value::String("A".into())));
    }

    #[test]
    fn a_long_press_is_read_unless_the_press_is_momentary() {
        let with = |props: Json| enum_widget("Text Display", props);
        let set = |v: f64| json!({"kind": "set", "value": v});
        let w = with(json!({"topic": "/S", "deck_action": set(1.0), "deck_long_action": set(0.0)}));
        assert_eq!(
            KeyAction::long_of(&w).unwrap().kind,
            Kind::Set(Value::Double(0.0))
        );
        // None set, none.
        assert_eq!(KeyAction::long_of(&with(json!({"topic": "/S"}))), None);
        // A momentary press is held already: no long press.
        let w = with(json!({"topic": "/S", "deck_action": {"kind": "momentary"},
                            "deck_long_action": set(0.0)}));
        assert_eq!(KeyAction::long_of(&w), None);
        // And a long press is never momentary.
        let w = with(json!({"topic": "/S", "deck_long_action": {"kind": "momentary"}}));
        assert_eq!(KeyAction::long_of(&w), None);
        // A toggle's default press keeps a long press.
        let w = enum_widget(
            "Toggle Button",
            json!({"topic": "/S", "deck_long_action": set(2.0)}),
        );
        assert!(KeyAction::long_of(&w).is_some());
    }

    #[test]
    fn the_hold_time_is_kept_within_its_range() {
        let time = |v: Json| {
            let props = json!({ DECK_HOLD_MS: v });
            hold_time(props.as_object().unwrap()).as_millis()
        };
        assert_eq!(time(json!(800)), 800);
        assert_eq!(time(json!(10)), 200);
        assert_eq!(time(json!(-5)), 200);
        assert_eq!(time(json!(60_000)), 5000);
        assert_eq!(time(json!("soon")), 500);
    }
}
