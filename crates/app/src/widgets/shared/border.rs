//! Border rules (`docs/streamdeck.md` D): a colored border round a widget,
//! picked by rules checked in order, each a test on the widget's own value
//! or another topic's and a color. The first rule that passes wins; if none
//! does, the default color, or no border. A rule may blink, twice a second.
//! For example a key that turns a subsystem on, outlined green once the
//! subsystem says it's on, or a position key outlined when the PID reports
//! it's there.
//!
//! Saved in the widget's settings: `border_rules`, a list of
//! `{"when": "true" | "false" | "equals" | "not_equals" | "less_than" |
//! "at_most" | "greater_than" | "at_least" | "between", "value": "…" (a
//! number for the comparisons), "min": a, "max": b, "topic": "/…", "color": ARGB,
//! "blink": true}` (`topic` left out for the widget's own value), and
//! `border_default`, an ARGB color. On every tab, and on the deck's keys,
//! where it goes inside a Radio key's lit frame.
//!
//! The same rules pick two more colors (D4), each a [`RuleSet`] saved the
//! same way: the card's background (`background_rules`,
//! `background_default`; every widget, its text turning black or white to
//! suit) and a picture's tint (`tint_rules`, `tint_default`; a Label's icon
//! and a Boolean Box's pictures, in place of their fixed tint). The card
//! works them out as it shows a widget ([`super::card::show`]).
//!
//! Written by Claude.

use crate::widgets::shared::colors;
use std::collections::HashMap;

use eframe::egui::{self, Color32, Rect};
use nt4::Value;
use serde_json::{Map, Value as Json, json};

use super::format::number_of;
use super::props;
use crate::deck::action::{parse_value, same};

/// A widget setting: its border rules, a list.
pub const BORDER_RULES: &str = "border_rules";
/// A widget setting: the border's color when no rule passes (no border if
/// unset).
pub const BORDER_DEFAULT: &str = "border_default";
/// A widget setting: its background rules, a list (D4).
pub const BACKGROUND_RULES: &str = "background_rules";
/// A widget setting: the background's color when no rule passes (the
/// card's own if unset).
pub const BACKGROUND_DEFAULT: &str = "background_default";
/// A widget setting: its pictures' tint rules, a list (D4).
pub const TINT_RULES: &str = "tint_rules";
/// A widget setting: the pictures' tint when no rule passes (their fixed
/// tint if unset).
pub const TINT_DEFAULT: &str = "tint_default";
/// The settings here, for a widget's setting keys.
pub const KEYS: [&str; 6] = [
    BORDER_RULES,
    BORDER_DEFAULT,
    BACKGROUND_RULES,
    BACKGROUND_DEFAULT,
    TINT_RULES,
    TINT_DEFAULT,
];

/// One color rules pick: where its rules and default are saved, and how
/// its section of the settings names things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleSet {
    /// The setting holding its rules.
    pub rules: &'static str,
    /// The setting holding its color when no rule passes.
    pub default: &'static str,
    /// Its settings section's heading.
    heading: &'static str,
    /// The line under the heading.
    intro: &'static str,
    /// The default's checkbox: "Otherwise a border of".
    otherwise: &'static str,
    /// What its rows' controls are named by: "Rule" ("Rule 1 test").
    rule: &'static str,
    /// The add button's text.
    add: &'static str,
}

/// The border round the card (D1–D3).
pub const BORDER: RuleSet = RuleSet {
    rules: BORDER_RULES,
    default: BORDER_DEFAULT,
    heading: "Border",
    intro: "A colored border while a rule passes: the first that does, top to bottom. On the \
            deck too, inside a Radio key's lit frame.",
    otherwise: "Otherwise a border of",
    rule: "Rule",
    add: "+ Add rule",
};

/// The card's background (D4).
pub const BACKGROUND: RuleSet = RuleSet {
    rules: BACKGROUND_RULES,
    default: BACKGROUND_DEFAULT,
    heading: "Background rules",
    intro: "The card's color while a rule passes, the first that does, its text black or white \
            to suit. A widget filling its card with color of its own (a Boolean Box) covers it.",
    otherwise: "Otherwise a background of",
    rule: "Background rule",
    add: "+ Add background rule",
};

/// The widget's pictures' tint (D4).
pub const TINT: RuleSet = RuleSet {
    rules: TINT_RULES,
    default: TINT_DEFAULT,
    heading: "Picture tint rules",
    intro: "The pictures' color while a rule passes, the first that does, in place of their \
            tint: white icons (Tabler's) take it exactly.",
    otherwise: "Otherwise a tint of",
    rule: "Tint rule",
    add: "+ Add tint rule",
};

/// Every set of color rules.
pub const SETS: [RuleSet; 3] = [BORDER, BACKGROUND, TINT];

/// How wide the border is, in grid pixels: 6 pixels on a 72-pixel key, a
/// key being 128 grid pixels.
pub const WIDTH: f32 = 6.0 * 128.0 / 72.0;

/// How many times a second a blinking border comes on.
pub const BLINK_HZ: f64 = 2.0;

/// What a rule checks.
#[derive(Debug, Clone, PartialEq)]
pub enum Test {
    /// The value is `true`.
    True,
    /// The value is `false`.
    False,
    /// The value is this (a number, `true`/`false`, or text), numbers of
    /// any type compared as numbers.
    Equals(String),
    /// The value isn't this.
    NotEquals(String),
    /// A number less than this.
    LessThan(f64),
    /// A number no more than this.
    AtMost(f64),
    /// A number more than this.
    GreaterThan(f64),
    /// A number no less than this.
    AtLeast(f64),
    /// A number from `min` up to, not including, `max`.
    Between(f64, f64),
}

impl Test {
    /// Its name in a layout file.
    pub fn name(&self) -> &'static str {
        match self {
            Test::True => "true",
            Test::False => "false",
            Test::Equals(_) => "equals",
            Test::NotEquals(_) => "not_equals",
            Test::LessThan(_) => "less_than",
            Test::AtMost(_) => "at_most",
            Test::GreaterThan(_) => "greater_than",
            Test::AtLeast(_) => "at_least",
            Test::Between(..) => "between",
        }
    }

    /// The number a comparison compares with.
    fn limit_mut(&mut self) -> Option<&mut f64> {
        match self {
            Test::LessThan(x) | Test::AtMost(x) | Test::GreaterThan(x) | Test::AtLeast(x) => {
                Some(x)
            }
            _ => None,
        }
    }

    /// Changes the numbers it compares with by `change` (the widget shows
    /// another unit). Text and `true`/`false` stay.
    pub(super) fn map_numbers(&mut self, change: impl Fn(f64) -> f64) {
        match self {
            Test::Equals(text) | Test::NotEquals(text) => {
                if let Ok(n) = text.trim().parse::<f64>() {
                    *text = change(n).to_string();
                }
            }
            Test::Between(min, max) => (*min, *max) = (change(*min), change(*max)),
            other => {
                if let Some(limit) = other.limit_mut() {
                    *limit = change(*limit);
                }
            }
        }
    }

    /// Whether `value` passes. No value passes nothing.
    ///
    /// ```
    /// use nt4::Value;
    /// use raptaboard::widgets::shared::border::Test;
    /// assert!(Test::True.passes(Some(&Value::Boolean(true))));
    /// assert!(Test::Equals("2".into()).passes(Some(&Value::Int(2))));
    /// assert!(Test::Equals("Amp".into()).passes(Some(&Value::String("Amp".into()))));
    /// assert!(Test::Between(0.0, 1.0).passes(Some(&Value::Double(0.5))));
    /// assert!(!Test::Between(0.0, 1.0).passes(Some(&Value::Double(1.0))));
    /// assert!(!Test::NotEquals("2".into()).passes(None));
    /// assert!(Test::LessThan(1.5).passes(Some(&Value::Int(1))));
    /// assert!(!Test::LessThan(1.5).passes(Some(&Value::Double(1.5))));
    /// assert!(Test::AtLeast(1.5).passes(Some(&Value::Float(1.5))));
    /// assert!(!Test::GreaterThan(0.0).passes(Some(&Value::String("1".into()))));
    /// ```
    pub fn passes(&self, value: Option<&Value>) -> bool {
        let Some(v) = value else { return false };
        match self {
            Test::True => *v == Value::Boolean(true),
            Test::False => *v == Value::Boolean(false),
            Test::Equals(text) => same(&parse_value(text), v),
            Test::NotEquals(text) => !same(&parse_value(text), v),
            Test::LessThan(x) => number_of(v).is_some_and(|n| n < *x),
            Test::AtMost(x) => number_of(v).is_some_and(|n| n <= *x),
            Test::GreaterThan(x) => number_of(v).is_some_and(|n| n > *x),
            Test::AtLeast(x) => number_of(v).is_some_and(|n| n >= *x),
            Test::Between(min, max) => number_of(v).is_some_and(|n| *min <= n && n < *max),
        }
    }
}

/// One border rule: what it reads, its test, and the color it gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    /// Another topic to read, or `None` for the widget's own value.
    pub topic: Option<String>,
    /// What the value must be.
    pub test: Test,
    /// The border's color while it passes.
    pub color: Color32,
    /// Whether the border blinks while it passes.
    pub blink: bool,
}

impl Rule {
    /// A rule read from a layout file, if it makes sense.
    fn from_json(j: &Json) -> Option<Rule> {
        let text = |k: &str| j.get(k).and_then(Json::as_str).map(str::to_owned);
        let number = |k: &str| j.get(k).and_then(Json::as_f64);
        let value = || {
            j.get("value").map(|v| match v {
                Json::String(s) => s.clone(),
                other => other.to_string(),
            })
        };
        let test = match text("when")?.as_str() {
            "true" => Test::True,
            "false" => Test::False,
            "equals" => Test::Equals(value().unwrap_or_default()),
            "not_equals" => Test::NotEquals(value().unwrap_or_default()),
            "less_than" => Test::LessThan(number("value").unwrap_or(0.0)),
            "at_most" => Test::AtMost(number("value").unwrap_or(0.0)),
            "greater_than" => Test::GreaterThan(number("value").unwrap_or(0.0)),
            "at_least" => Test::AtLeast(number("value").unwrap_or(0.0)),
            "between" => Test::Between(number("min").unwrap_or(0.0), number("max").unwrap_or(1.0)),
            _ => return None,
        };
        let color = j
            .as_object()
            .and_then(|o| props::color_property(o, "color"))?;
        Some(Rule {
            // Kept even while empty (being typed): it reads nothing then.
            topic: text("topic"),
            test,
            color,
            blink: j.get("blink").and_then(Json::as_bool).unwrap_or(false),
        })
    }

    /// The rule as saved in a layout file.
    fn to_json(&self) -> Json {
        let mut o = Map::new();
        o.insert("when".into(), self.test.name().into());
        match &self.test {
            Test::Equals(v) | Test::NotEquals(v) => {
                o.insert("value".into(), v.clone().into());
            }
            Test::LessThan(x) | Test::AtMost(x) | Test::GreaterThan(x) | Test::AtLeast(x) => {
                o.insert("value".into(), json!(x));
            }
            Test::Between(min, max) => {
                o.insert("min".into(), json!(min));
                o.insert("max".into(), json!(max));
            }
            Test::True | Test::False => {}
        }
        if let Some(t) = &self.topic {
            o.insert("topic".into(), t.clone().into());
        }
        o.insert("color".into(), props::color_json(self.color));
        if self.blink {
            o.insert("blink".into(), true.into());
        }
        Json::Object(o)
    }
}

/// A widget's border rules, from its settings `p` (any it can't read left
/// out).
pub fn rules(p: &Map<String, Json>) -> Vec<Rule> {
    rules_in(p, &BORDER)
}

/// A widget's rules of `set`, from its settings `p` (any it can't read
/// left out).
pub fn rules_in(p: &Map<String, Json>, set: &RuleSet) -> Vec<Rule> {
    p.get(set.rules)
        .and_then(Json::as_array)
        .map(|list| list.iter().filter_map(Rule::from_json).collect())
        .unwrap_or_default()
}

/// Saves `rules` as a widget's border rules in its settings `p`, leaving
/// the setting out when there are none.
pub fn set_rules(p: &mut Map<String, Json>, rules: &[Rule]) {
    set_rules_in(p, &BORDER, rules);
}

/// Saves `rules` as a widget's rules of `set` in its settings `p`, leaving
/// the setting out when there are none.
pub fn set_rules_in(p: &mut Map<String, Json>, set: &RuleSet, rules: &[Rule]) {
    let value = (!rules.is_empty()).then(|| Json::Array(rules.iter().map(Rule::to_json).collect()));
    props::set_property(p, set.rules, value);
}

/// Whether a widget with settings `p` has any rules or a default color of
/// `set`.
pub fn has_any(p: &Map<String, Json>, set: &RuleSet) -> bool {
    p.contains_key(set.rules) || p.contains_key(set.default)
}

/// The other topics a widget's color rules (all of [`SETS`]) read, to
/// subscribe.
///
/// ```
/// use raptaboard::widgets::shared::border::topics;
/// let p = serde_json::json!({"border_rules": [
///     {"when": "true", "topic": "/Intake/on", "color": 4283215696u32},
///     {"when": "false", "color": 4294198070u32},
/// ]});
/// assert_eq!(topics(p.as_object().unwrap()), ["/Intake/on"]);
/// ```
pub fn topics(p: &Map<String, Json>) -> Vec<String> {
    SETS.iter()
        .flat_map(|set| rules_in(p, set))
        .filter_map(|r| r.topic)
        .filter(|t| !t.trim().is_empty())
        .collect()
}

/// The border for a widget with settings `p` whose own value is `own`,
/// other topics' newest values being `others`: the first passing rule's
/// color and whether it blinks, else the default color, else none.
///
/// ```
/// use eframe::egui::Color32;
/// use nt4::Value;
/// use raptaboard::widgets::shared::border::border;
/// use std::collections::HashMap;
/// let p = serde_json::json!({
///     "border_rules": [
///         {"when": "false", "topic": "/Drive/FieldRelative", "color": 4294198070u32, "blink": true},
///         {"when": "equals", "value": "1", "color": 4283215696u32},
///     ],
///     "border_default": 4294951175u32,
/// });
/// let p = p.as_object().unwrap();
/// let (no, one) = (Value::Boolean(false), Value::Double(1.0));
/// let field = HashMap::from([("/Drive/FieldRelative", &no)]);
/// assert_eq!(border(p, Some(&one), &field), Some((Color32::from_rgb(0xF4, 0x43, 0x36), true)));
/// let none = HashMap::new();
/// assert_eq!(border(p, Some(&one), &none), Some((Color32::from_rgb(0x4C, 0xAF, 0x50), false)));
/// assert_eq!(border(p, None, &none), Some((Color32::from_rgb(0xFF, 0xC1, 0x07), false)));
/// ```
pub fn border(
    p: &Map<String, Json>,
    own: Option<&Value>,
    others: &HashMap<&str, &Value>,
) -> Option<(Color32, bool)> {
    color_in(p, &BORDER, own, others)
}

/// The color `set`'s rules give a widget with settings `p` whose own value
/// is `own`, other topics' newest values being `others`: the first passing
/// rule's color and whether it blinks, else its default color, else none.
pub fn color_in(
    p: &Map<String, Json>,
    set: &RuleSet,
    own: Option<&Value>,
    others: &HashMap<&str, &Value>,
) -> Option<(Color32, bool)> {
    rules_in(p, set)
        .into_iter()
        .find(|r| {
            let value = match &r.topic {
                Some(t) => others.get(t.trim()).copied(),
                None => own,
            };
            r.test.passes(value)
        })
        .map(|r| (r.color, r.blink))
        .or_else(|| props::color_property(p, set.default).map(|c| (c, false)))
}

/// A rule's color as shown now on `ctx`: `None` while a blinking one is
/// off, asking to be drawn again at its next change.
pub fn shown_now(ctx: &egui::Context, (color, blink): (Color32, bool)) -> Option<Color32> {
    if blink {
        let now = ctx.input(|i| i.time);
        // Back at the next change, on or off.
        let half = 0.5 / BLINK_HZ;
        let next = half - now.rem_euclid(half);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(next.max(0.01)));
        if !blink_on(now) {
            return None;
        }
    }
    Some(color)
}

/// Whether a blinking border shows at `seconds` (on for the first half of
/// each blink).
pub fn blink_on(seconds: f64) -> bool {
    (seconds * BLINK_HZ).fract() < 0.5
}

/// Draws a widget's border for its card at `rect`, if it has one now, with
/// `painter` (asking to be drawn again while it blinks).
pub fn draw_on(
    painter: &egui::Painter,
    rect: Rect,
    p: &Map<String, Json>,
    own: Option<&Value>,
    others: &HashMap<&str, &Value>,
) {
    let Some(color) = border(p, own, others).and_then(|c| shown_now(painter.ctx(), c)) else {
        return;
    };
    painter.rect_stroke(
        rect,
        super::card::CORNER_RADIUS,
        egui::Stroke::new(WIDTH, color),
        egui::StrokeKind::Inside,
    );
}

/// The tests offered, by name, in the order shown.
const TESTS: [(&str, &str); 9] = [
    ("true", "is true"),
    ("false", "is false"),
    ("equals", "equals"),
    ("not_equals", "doesn't equal"),
    ("less_than", "is less than"),
    ("at_most", "is at most"),
    ("greater_than", "is more than"),
    ("at_least", "is at least"),
    ("between", "is from"),
];

/// A new rule's color: green, as "on" or "there" mostly is.
const NEW_RULE_COLOR: Color32 = colors::GREEN;

/// The settings dialog's "Border" section for a widget's settings `p`: its
/// rules, each read from its own value or a topic (picked from the server's
/// `topics`, (name, NT type)), with a test, a color and whether it blinks;
/// "+ Add rule"; and the color when none passes. Then "Background rules"
/// the same way, and with `pictures` (a widget showing pictures, or one with
/// tint rules already), "Picture tint rules".
pub fn settings(
    ui: &mut egui::Ui,
    p: &mut Map<String, Json>,
    topics: &[(String, String)],
    pictures: bool,
) {
    rule_settings(ui, p, topics, &BORDER);
    rule_settings(ui, p, topics, &BACKGROUND);
    if pictures || has_any(p, &TINT) {
        rule_settings(ui, p, topics, &TINT);
    }
}

/// One set of rules' section of the settings dialog.
fn rule_settings(
    ui: &mut egui::Ui,
    p: &mut Map<String, Json>,
    topics: &[(String, String)],
    set: &RuleSet,
) {
    let mut list = rules_in(p, set);
    let before = list.clone();
    egui::CollapsingHeader::new(set.heading)
        .id_salt(set.rules)
        .default_open(has_any(p, set))
        .show(ui, |ui| {
            ui.weak(set.intro);
            let mut remove = None;
            egui::Grid::new((set.rules, "rows"))
                .num_columns(6)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    for (i, rule) in list.iter_mut().enumerate() {
                        rule_row(ui, set, i + 1, rule, topics, &mut remove);
                        ui.end_row();
                    }
                });
            if let Some(i) = remove {
                list.remove(i);
            }
            if ui.button(set.add).clicked() {
                list.push(Rule {
                    topic: None,
                    test: Test::True,
                    color: NEW_RULE_COLOR,
                    blink: false,
                });
            }
            ui.horizontal(|ui| {
                let mut color = props::color_property(p, set.default);
                let mut on = color.is_some();
                if ui
                    .checkbox(&mut on, set.otherwise)
                    .on_hover_text("The color while no rule passes; none if unticked")
                    .changed()
                {
                    color = on.then_some(Color32::GRAY);
                }
                if let Some(c) = &mut color {
                    let picked = egui::color_picker::color_edit_button_srgba(
                        ui,
                        c,
                        egui::color_picker::Alpha::Opaque,
                    );
                    let name = match set.rule {
                        "Rule" => "Otherwise color".to_owned(),
                        rule => format!("{rule}s' otherwise color"),
                    };
                    props::name_control(&picked, egui::accesskit::Role::ColorWell, &name);
                }
                if color != props::color_property(p, set.default) {
                    props::set_property(p, set.default, color.map(props::color_json));
                }
            });
        });
    if list != before {
        set_rules_in(p, set, &list);
    }
}

/// One rule's row: what it reads, its test and values, its color, whether
/// it blinks, and ×. Controls are named "Rule `n` …".
fn rule_row(
    ui: &mut egui::Ui,
    set: &RuleSet,
    n: usize,
    rule: &mut Rule,
    topics: &[(String, String)],
    remove: &mut Option<usize>,
) {
    use egui::accesskit::Role;
    // What it reads.
    let mut other = rule.topic.is_some();
    let reads = egui::ComboBox::from_id_salt((set.rules, "reads", n))
        .selected_text(if other { "topic" } else { "its value" })
        .width(80.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut other, false, "its value");
            ui.selectable_value(&mut other, true, "topic");
        })
        .response;
    props::name_control(&reads, Role::ComboBox, &format!("{} {n} reads", set.rule));
    if other != rule.topic.is_some() {
        rule.topic = other.then(String::new);
    }
    ui.horizontal(|ui| {
        if let Some(topic) = &mut rule.topic {
            let typed = ui.add(
                egui::TextEdit::singleline(topic)
                    .hint_text("/Intake/Enabled")
                    .desired_width(150.0),
            );
            props::name_control(&typed, Role::TextInput, &format!("{} {n} topic", set.rule));
            if let Some(name) =
                props::topic_menu(ui, "…", "Pick one of the server's topics", topics, topic)
            {
                *topic = name;
            }
        }
    });
    // Its test and values.
    ui.horizontal(|ui| {
        let mut picked = rule.test.name();
        let label = |name: &str| TESTS.iter().find(|t| t.0 == name).map_or("", |t| t.1);
        let test = egui::ComboBox::from_id_salt((set.rules, "test", n))
            .selected_text(label(picked))
            .width(100.0)
            .show_ui(ui, |ui| {
                for (name, text) in TESTS {
                    ui.selectable_value(&mut picked, name, text);
                }
            })
            .response;
        props::name_control(&test, Role::ComboBox, &format!("{} {n} test", set.rule));
        if picked != rule.test.name() {
            // A value typed or a number set is kept when the test changes.
            let kept = match &mut rule.test {
                Test::Equals(v) | Test::NotEquals(v) => v.clone(),
                Test::Between(min, _) => min.to_string(),
                other => other
                    .limit_mut()
                    .map_or_else(String::new, |x| x.to_string()),
            };
            let number = kept.trim().parse::<f64>().unwrap_or(0.0);
            rule.test = match picked {
                "true" => Test::True,
                "false" => Test::False,
                "equals" => Test::Equals(kept),
                "not_equals" => Test::NotEquals(kept),
                "less_than" => Test::LessThan(number),
                "at_most" => Test::AtMost(number),
                "greater_than" => Test::GreaterThan(number),
                "at_least" => Test::AtLeast(number),
                _ => Test::Between(number, number + 1.0),
            };
        }
        match &mut rule.test {
            Test::Equals(v) | Test::NotEquals(v) => {
                let typed = ui.add(
                    egui::TextEdit::singleline(v)
                        .hint_text("1, true or text")
                        .desired_width(80.0),
                );
                props::name_control(&typed, Role::TextInput, &format!("{} {n} value", set.rule));
            }
            Test::Between(min, max) => {
                let from = ui.add(egui::DragValue::new(min).speed(0.1));
                props::name_control(&from, Role::SpinButton, &format!("{} {n} from", set.rule));
                ui.label("up to");
                let to = ui.add(egui::DragValue::new(max).speed(0.1));
                props::name_control(&to, Role::SpinButton, &format!("{} {n} up to", set.rule));
            }
            Test::True | Test::False => {}
            other => {
                if let Some(x) = other.limit_mut() {
                    let typed = ui.add(egui::DragValue::new(x).speed(0.1));
                    props::name_control(
                        &typed,
                        Role::SpinButton,
                        &format!("{} {n} value", set.rule),
                    );
                }
            }
        }
    });
    let color = egui::color_picker::color_edit_button_srgba(
        ui,
        &mut rule.color,
        egui::color_picker::Alpha::Opaque,
    );
    props::name_control(&color, Role::ColorWell, &format!("{} {n} color", set.rule));
    let blink = ui
        .checkbox(&mut rule.blink, "blinks")
        .on_hover_text("Blinks twice a second while the rule passes, to get attention");
    props::name_control(&blink, Role::CheckBox, &format!("{} {n} blinks", set.rule));
    let x = ui.small_button("×").on_hover_text("Remove this rule");
    props::name_control(
        &x,
        Role::Button,
        &format!("Remove {} {n}", set.rule.to_lowercase()),
    );
    if x.clicked() {
        *remove = Some(n - 1);
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn rules_are_saved_and_read_back_and_unreadable_ones_left_out() {
        let red = Color32::from_rgb(200, 30, 30);
        let all = vec![
            Rule {
                topic: None,
                test: Test::True,
                color: red,
                blink: false,
            },
            Rule {
                topic: Some("/A".into()),
                test: Test::False,
                color: red,
                blink: true,
            },
            Rule {
                topic: None,
                test: Test::Equals("Amp".into()),
                color: red,
                blink: false,
            },
            Rule {
                topic: Some(String::new()),
                test: Test::NotEquals("2".into()),
                color: red,
                blink: false,
            },
            Rule {
                topic: None,
                test: Test::Between(-1.5, 2.0),
                color: red,
                blink: false,
            },
            Rule {
                topic: None,
                test: Test::LessThan(0.25),
                color: red,
                blink: false,
            },
            Rule {
                topic: None,
                test: Test::AtMost(-3.0),
                color: red,
                blink: false,
            },
            Rule {
                topic: None,
                test: Test::GreaterThan(98.5),
                color: red,
                blink: false,
            },
            Rule {
                topic: None,
                test: Test::AtLeast(12.0),
                color: red,
                blink: false,
            },
        ];
        let mut p = Map::new();
        set_rules(&mut p, &all);
        assert_eq!(rules(&p), all);
        assert_eq!(
            p[BORDER_RULES][5],
            json!({"when": "less_than", "value": 0.25, "color": props::color_json(red)})
        );
        assert!(has_any(&p, &BORDER));
        // The empty topic, being typed, isn't subscribed.
        assert_eq!(topics(&p), ["/A"]);
        // A rule with no test or no color is skipped; a number value reads as text.
        p.insert(
            BORDER_RULES.into(),
            json!([{"when": "maybe", "color": 1}, {"when": "true"}, {"when": "equals", "value": 3, "color": 4283215696u32}]),
        );
        assert_eq!(rules(&p).len(), 1);
        assert_eq!(rules(&p)[0].test, Test::Equals("3".into()));
        set_rules(&mut p, &[]);
        assert!(!has_any(&p, &BORDER));
    }

    #[test]
    fn each_set_keeps_its_own_rules_and_default_and_all_their_topics_are_read() {
        let (red, blue) = (
            Color32::from_rgb(200, 30, 30),
            Color32::from_rgb(30, 30, 200),
        );
        let rule = |topic: &str, color| Rule {
            topic: Some(topic.into()),
            test: Test::True,
            color,
            blink: false,
        };
        let mut p = Map::new();
        set_rules_in(&mut p, &BORDER, &[rule("/A", red)]);
        set_rules_in(&mut p, &BACKGROUND, &[rule("/B", blue)]);
        set_rules_in(&mut p, &TINT, &[rule("/C", red)]);
        p.insert(TINT_DEFAULT.into(), props::color_json(blue));
        assert_eq!(rules_in(&p, &BACKGROUND), [rule("/B", blue)]);
        assert!(p.contains_key(BACKGROUND_RULES) && p.contains_key(TINT_RULES));
        assert_eq!(topics(&p), ["/A", "/B", "/C"]);
        let on = Value::Boolean(true);
        let only_b = HashMap::from([("/B", &on)]);
        assert_eq!(color_in(&p, &BORDER, None, &only_b), None);
        assert_eq!(
            color_in(&p, &BACKGROUND, None, &only_b),
            Some((blue, false))
        );
        // No tint rule passes: its default.
        assert_eq!(color_in(&p, &TINT, None, &only_b), Some((blue, false)));
        // Every set's keys are reset with the widget's settings.
        for set in &SETS {
            assert!(KEYS.contains(&set.rules) && KEYS.contains(&set.default));
        }
        set_rules_in(&mut p, &TINT, &[]);
        assert!(has_any(&p, &TINT), "its default is left");
        p.remove(TINT_DEFAULT);
        assert!(!has_any(&p, &TINT));
    }

    #[test]
    fn a_rule_reading_an_empty_or_missing_topic_never_passes_and_blinks_twice_a_second() {
        let p = json!({"border_rules": [
            {"when": "not_equals", "value": "1", "topic": "", "color": 4283215696u32},
            {"when": "not_equals", "value": "1", "topic": "/Gone", "color": 4283215696u32},
        ]});
        let p = p.as_object().unwrap();
        let one = Value::Double(2.0);
        assert_eq!(border(p, Some(&one), &HashMap::new()), None);
        assert!(Test::False.passes(Some(&Value::Boolean(false))));
        assert!(!Test::True.passes(Some(&Value::Double(1.0))));
        assert!(!Test::Between(0.0, 1.0).passes(Some(&Value::String("x".into()))));
        assert!(blink_on(0.1) && !blink_on(0.3) && blink_on(0.6));
    }

    #[test]
    fn comparisons_pass_numbers_of_any_type_on_the_right_side_and_nothing_else() {
        let at = |t: &Test, v: Value| t.passes(Some(&v));
        // A PID's error under a tolerance, read as a float, double or int.
        let close = Test::LessThan(0.5);
        assert!(at(&close, Value::Float(0.25)));
        assert!(at(&close, Value::Double(-3.0)));
        assert!(at(&close, Value::Int(0)));
        assert!(!at(&close, Value::Double(0.5)));
        assert!(at(&Test::AtMost(0.5), Value::Double(0.5)));
        assert!(!at(&Test::AtMost(0.5), Value::Double(0.51)));
        let hot = Test::GreaterThan(80.0);
        assert!(at(&hot, Value::Int(81)));
        assert!(!at(&hot, Value::Int(80)));
        assert!(at(&Test::AtLeast(80.0), Value::Int(80)));
        assert!(!at(&Test::AtLeast(80.0), Value::Float(79.9)));
        // Not a number: never passes.
        for t in [&close, &hot] {
            assert!(!at(t, Value::Boolean(true)));
            assert!(!at(t, Value::String("1".into())));
            assert!(!t.passes(None));
        }
    }
}
