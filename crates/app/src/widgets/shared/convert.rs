//! "Show as" (raptaboard): a number shown in another unit than the robot
//! sends it in, such as radians as degrees. Values are converted once, where
//! widgets get them ([`crate::binding::WidgetValues::of`]), so everything
//! about the widget (its scale, color thresholds and rules) is in the unit
//! shown; and back where a value it sends goes out, so the robot always gets
//! its own unit.
//!
//! The `convert` setting is `{"from": "rad", "to": "deg"}`, or a team's own
//! numbers, `{"factor": 0.0254, "offset": 0, "to": "in"}`. `from` is only for
//! when nothing else says the value's unit: the widget's `unit`, or the
//! topic's own, come first, so if robot code changes its unit the numbers
//! stay right.

use eframe::egui;
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json, json};

use super::border::{SETS, rules_in, set_rules_in};
use super::format::number_of;
use super::props::{self, set_property};
use super::scale::{MAX_VALUE, MID_VALUE, MIN_VALUE, UNIT};
use super::value_colors::{COLOR_ABOVE, COLOR_BELOW};
use crate::types::units::{self, Conversion, FRACTION, PERCENT, Unit};
use crate::widgets::builtin::number_slider::STEP;

/// The unit a number is shown in, if not the robot's (see this module).
pub const CONVERT: &str = "convert";

/// A widget's conversion, worked out from its settings and its topic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShowAs<'a> {
    /// From the robot's values to the ones shown.
    pub conversion: Conversion,
    /// The unit to write after a value shown; may be empty.
    pub label: &'a str,
}

/// The unit the value comes in: the `unit` setting, else the topic's.
fn known_unit<'a>(p: &'a Map<String, Json>, topic_unit: Option<&'a str>) -> Option<&'a str> {
    let own = props::text(p, UNIT, "").trim();
    if own.is_empty() {
        topic_unit
    } else {
        Some(own)
    }
}

/// How a widget with settings `p` converts its values, its topic's own unit
/// being `topic_unit`. `None` shows them as sent: no `convert` setting, or
/// one that doesn't fit the value's unit (degrees for a value in volts).
///
/// ```
/// use raptaboard::widgets::shared::convert::show_as;
/// let p = serde_json::json!({"convert": {"from": "rad", "to": "deg"}});
/// let p = p.as_object().unwrap();
/// assert_eq!(show_as(p, None).unwrap().conversion.shown(std::f64::consts::PI), 180.0);
/// // The topic says it's in rotations now: that wins.
/// assert_eq!(show_as(p, Some("rotations")).unwrap().conversion.shown(0.5), 180.0);
/// assert_eq!(show_as(p, Some("V")), None);
/// ```
pub fn show_as<'a>(p: &'a Map<String, Json>, topic_unit: Option<&str>) -> Option<ShowAs<'a>> {
    let set = p.get(CONVERT)?.as_object()?;
    if is_custom(set) {
        let conversion = Conversion::new(
            props::number(set, "factor", 1.0),
            props::number(set, "offset", 0.0),
        )?;
        let label = props::text(set, "to", "").trim();
        return Some(ShowAs { conversion, label });
    }
    let to = units::find(props::text(set, "to", ""))?;
    let from = known_unit(p, topic_unit).unwrap_or(props::text(set, "from", ""));
    Some(ShowAs {
        conversion: Conversion::between(units::find(from)?, to)?,
        label: to.label(),
    })
}

/// How a value with settings `p` shows, its topic's own unit being
/// `topic_unit`: converted ([`show_as`]), or as sent with its unit after it.
///
/// ```
/// use raptaboard::types::units::Conversion;
/// use raptaboard::widgets::shared::convert::shown_as;
/// let nothing_set = serde_json::Map::new();
/// let s = shown_as(&nothing_set, Some("rpm"));
/// assert_eq!((s.conversion, s.label), (Conversion::NONE, "rpm"));
/// ```
pub fn shown_as<'a>(p: &'a Map<String, Json>, topic_unit: Option<&'a str>) -> ShowAs<'a> {
    show_as(p, topic_unit).unwrap_or_else(|| ShowAs {
        conversion: Conversion::NONE,
        // Set, even to nothing, it wins over the topic's.
        label: match p.get(UNIT).and_then(Json::as_str) {
            Some(own) => own.trim(),
            None => topic_unit.unwrap_or_default(),
        },
    })
}

fn is_custom(set: &Map<String, Json>) -> bool {
    set.contains_key("factor")
}

/// How `widget` converts its values, if its type can
/// ([`WidgetType::converts`](crate::widgets::WidgetType::converts)) and it's
/// set to.
fn of<'a>(widget: &'a WidgetContainer, topic_unit: Option<&str>) -> Option<Conversion> {
    let set: Option<ShowAs<'a>> = show_as(&widget.properties, topic_unit);
    let set = set?;
    crate::widgets::find(&widget.widget_type)?
        .converts()
        .then_some(set.conversion)
}

/// The robot's `value` as `widget` shows it: a number in the unit it's set
/// to, anything else as it is.
pub fn shown(widget: &WidgetContainer, topic_unit: Option<&str>, value: Value) -> Value {
    match (of(widget, topic_unit), number_of(&value)) {
        (Some(c), Some(n)) => {
            let n = c.shown(n);
            // A float has about 7 digits; more would be noise.
            Value::Double(if matches!(value, Value::Float(_)) {
                units::round_digits(n, 7)
            } else {
                n
            })
        }
        _ => value,
    }
}

/// What to send the robot for `value` from `widget`: a number (or one typed
/// as text) back in the robot's own unit, anything else as it is.
pub fn sent(widget: &WidgetContainer, topic_unit: Option<&str>, value: Value) -> Value {
    let Some(c) = of(widget, topic_unit) else {
        return value;
    };
    let number = match &value {
        Value::String(text) => text.trim().parse().ok(),
        other => number_of(other),
    };
    number.map_or(value, |n| Value::Double(c.sent(n)))
}

/// Settings holding a value on the widget's scale.
const POINTS: [&str; 5] = [MIN_VALUE, MAX_VALUE, MID_VALUE, COLOR_BELOW, COLOR_ABOVE];

/// Puts the numbers set in `p` that are values the widget shows (the ends of
/// its scale, its step, color thresholds, rules on its own value) from the
/// unit it showed (`was`) into the one it shows `now`, so it looks the same.
/// Numbers that aren't set keep their defaults. Nothing changes if one unit
/// runs the other way (a negative factor): the ends and tests would swap.
fn move_settings(p: &mut Map<String, Json>, was: Conversion, now: Conversion) {
    let scale = now.factor / was.factor;
    if was == now || scale <= 0.0 {
        return;
    }
    let point = |n: f64| units::round_digits(now.shown(was.sent(n)), 6);
    for key in POINTS {
        if let Some(n) = p.get(key).and_then(Json::as_f64) {
            p.insert(key.into(), point(n).into());
        }
    }
    if let Some(n) = p.get(STEP).and_then(Json::as_f64) {
        p.insert(STEP.into(), units::round_digits(n * scale, 6).into());
    }
    for set in &SETS {
        let mut rules = rules_in(p, set);
        let own = rules.iter_mut().filter(|r| r.topic.is_none());
        if own.map(|r| r.test.map_numbers(point)).count() > 0 {
            set_rules_in(p, set, &rules);
        }
    }
}

/// A choice in the "Show as" list.
#[derive(Clone, Copy, PartialEq)]
enum Choice {
    AsSent,
    In(&'static Unit),
    Custom,
}

/// The settings rows: "Show as", and a custom conversion's numbers.
/// `topic_unit` is the topic's own unit, `default_unit` the widget type's.
pub fn rows(
    ui: &mut egui::Ui,
    p: &mut Map<String, Json>,
    topic_unit: Option<&str>,
    default_unit: &str,
) {
    let set = p.get(CONVERT).and_then(Json::as_object);
    let custom = set.is_some_and(is_custom);
    let saved_from = set.map_or("", |s| props::text(s, "from", "")).to_owned();
    let to = set.and_then(|s| units::find(props::text(s, "to", "")));
    let current = match to {
        _ if custom => Choice::Custom,
        Some(to) => Choice::In(to),
        None => Choice::AsSent,
    };
    let known = known_unit(p, topic_unit)
        .or((!default_unit.is_empty()).then_some(default_unit))
        .map(str::to_owned);
    // What it comes in: with no unit known, what was picked for before, or
    // the one guess that needs none, a 0 to 1.
    let from = match &known {
        Some(unit) => units::find(unit),
        None => units::find(&saved_from).or(units::find(FRACTION)),
    };
    let name = |c: Choice| match c {
        Choice::AsSent => match &known {
            Some(unit) => format!("As sent ({unit})"),
            None => "As sent".to_owned(),
        },
        Choice::In(u) if u.symbol == PERCENT && known.is_none() => "% (from 0 to 1)".to_owned(),
        Choice::In(u) => u.symbol.to_owned(),
        Choice::Custom => "Custom".to_owned(),
    };
    let row_name = ui.label("Show as").id;
    let mut picked = current;
    ui.vertical(|ui| {
        egui::ComboBox::from_id_salt(CONVERT)
            .selected_text(name(current))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut picked, Choice::AsSent, name(Choice::AsSent));
                for unit in from.into_iter().flat_map(units::others) {
                    ui.selectable_value(&mut picked, Choice::In(unit), name(Choice::In(unit)));
                }
                ui.selectable_value(&mut picked, Choice::Custom, "Custom")
                    .on_hover_text("Your own numbers, such as a wheel's distance per turn");
            })
            .response
            .labelled_by(row_name)
            .on_hover_text(
                "Another unit to show the value in. The robot's own value doesn't change.",
            );
        if let (Choice::In(_), Some(unit)) = (current, &known)
            && show_as(p, topic_unit).is_none()
        {
            ui.weak(format!(
                "The value is in {unit} now, so it's shown as sent."
            ));
        } else if known.is_none() {
            ui.weak("For more, say above what unit the value is in.");
        }
    });
    ui.end_row();
    if picked != current {
        let was = show_as(p, topic_unit).map_or(Conversion::NONE, |s| s.conversion);
        let label = show_as(p, topic_unit).map_or("", |s| s.label).to_owned();
        let value = match picked {
            Choice::AsSent => None,
            Choice::In(to) => Some(json!({
                "from": from.map_or("", |u| u.symbol),
                "to": to.symbol,
            })),
            // Starts as what's shown now, to change.
            Choice::Custom => {
                Some(json!({"factor": was.factor, "offset": was.offset, "to": label}))
            }
        };
        set_property(p, CONVERT, value);
        let now = show_as(p, topic_unit).map_or(Conversion::NONE, |s| s.conversion);
        move_settings(p, was, now);
    }
    if let Some(set) = p.get_mut(CONVERT).and_then(Json::as_object_mut)
        && is_custom(set)
    {
        custom_rows(ui, set);
    }
}

/// The rows of a custom conversion: its factor, offset and unit.
fn custom_rows(ui: &mut egui::Ui, set: &mut Map<String, Json>) {
    for (label, key, default, hover) in [
        (
            "Multiply by",
            "factor",
            1.0,
            "The robot's value times this. 0 shows the value as sent.",
        ),
        ("Then add", "offset", 0.0, "Added after multiplying"),
    ] {
        let name = ui.label(label).id;
        let mut n = props::number(set, key, default);
        if ui
            .add(egui::DragValue::new(&mut n).speed(0.01).max_decimals(9))
            .labelled_by(name)
            .on_hover_text(hover)
            .changed()
        {
            set.insert(key.into(), n.into());
        }
        ui.end_row();
    }
    let name = ui.label("Shown unit").id;
    let mut unit = props::text(set, "to", "").to_owned();
    if ui
        .add(
            egui::TextEdit::singleline(&mut unit)
                .hint_text("none")
                .desired_width(80.0),
        )
        .labelled_by(name)
        .on_hover_text("Written after the converted value")
        .changed()
    {
        set.insert("to".into(), unit.into());
    }
    ui.end_row();
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::widgets::shared::border::{BORDER, BORDER_RULES};
    use egui_kittest::kittest::Queryable;

    fn widget(ty: &str, properties: Json) -> WidgetContainer {
        serde_json::from_value(json!({
            "title": "w", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
            "type": ty, "properties": properties,
        }))
        .unwrap()
    }

    #[test]
    fn numbers_convert_there_and_back_and_nothing_else_does() {
        let w = widget("Number Bar", json!({"convert": {"from": "in", "to": "ft"}}));
        assert_eq!(shown(&w, None, Value::Int(18)), Value::Double(1.5));
        assert_eq!(shown(&w, None, Value::Float(0.6)), Value::Double(0.05));
        let text = Value::String("kStow".into());
        assert_eq!(shown(&w, None, text.clone()), text);
        assert_eq!(sent(&w, None, Value::Double(1.5)), Value::Double(18.0));
        assert_eq!(
            sent(&w, None, Value::String(" 2 ".into())),
            Value::Double(24.0)
        );
        // Not a number: left for the send to refuse.
        assert_eq!(sent(&w, None, text.clone()), text);
        // A type that doesn't convert, or no conversion: as it is.
        for w in [
            widget("Battery", json!({"convert": {"from": "in", "to": "ft"}})),
            widget("Number Bar", json!({"unit": "in"})),
            widget("Number Bar", json!({"convert": {"factor": 0, "to": "ft"}})),
            widget(
                "Number Bar",
                json!({"convert": {"from": "in", "to": "furlong"}}),
            ),
        ] {
            assert_eq!(shown(&w, None, Value::Int(18)), Value::Int(18));
            assert_eq!(sent(&w, None, Value::Double(1.5)), Value::Double(1.5));
        }
    }

    #[test]
    fn the_widgets_unit_comes_first_then_the_topics_then_the_one_saved() {
        let by = |p: Json, topic: Option<&str>| {
            show_as(p.as_object().unwrap(), topic).map(|s| s.conversion.shown(1.0))
        };
        let to_cm = json!({"from": "mm", "to": "cm"});
        assert_eq!(by(json!({"convert": to_cm}), None), Some(0.1));
        assert_eq!(by(json!({"convert": to_cm}), Some("m")), Some(100.0));
        let own = json!({"convert": to_cm, "unit": "in"});
        assert_eq!(by(own, Some("m")), Some(2.54));
        // Set empty (no unit written): the topic's still says what it is.
        let blank = json!({"convert": to_cm, "unit": ""});
        assert_eq!(by(blank, Some("m")), Some(100.0));
        // A team's own numbers don't ask.
        let custom = json!({"convert": {"factor": 3.0, "offset": 1.0, "to": "in"}});
        let custom = custom.as_object().unwrap();
        let s = show_as(custom, Some("rad")).unwrap();
        assert_eq!((s.conversion.shown(2.0), s.label), (7.0, "in"));
        // 0 to 1 has nothing to write.
        let part = json!({"convert": {"from": "%", "to": "0 to 1"}});
        assert_eq!(show_as(part.as_object().unwrap(), None).unwrap().label, "");
    }

    #[test]
    fn numbers_already_set_move_to_the_new_unit() {
        let color = 4283215696u32;
        let mut p = json!({
            "min_value": 0, "max_value": 100, "step": 10, "color_below": 32.0,
            "border_rules": [
                {"when": "greater_than", "value": 50.0, "color": color},
                {"when": "between", "min": 0.0, "max": 10.0, "color": color},
                {"when": "equals", "value": "100", "color": color},
                {"when": "less_than", "value": 5.0, "topic": "/Other", "color": color},
            ],
        });
        let p = p.as_object_mut().unwrap();
        let to_f = |a: &str, b: &str| {
            Conversion::between(units::find(a).unwrap(), units::find(b).unwrap()).unwrap()
        };
        let before = p.clone();
        move_settings(p, Conversion::NONE, to_f("C", "F"));
        assert_eq!(p[MIN_VALUE], 32.0);
        assert_eq!(p[MAX_VALUE], 212.0);
        // A step is a distance: no offset.
        assert_eq!(p[STEP], 18.0);
        assert_eq!(p[COLOR_BELOW], 89.6);
        assert!(!p.contains_key(COLOR_ABOVE), "defaults aren't written");
        let rules = p[BORDER_RULES].as_array().unwrap();
        assert_eq!(rules[0]["value"], 122.0);
        assert_eq!(
            (&rules[1]["min"], &rules[1]["max"]),
            (&json!(32.0), &json!(50.0))
        );
        assert_eq!(rules[2]["value"], "212");
        assert_eq!(rules[3]["value"], 5.0, "another topic's value");
        // And back again.
        move_settings(p, to_f("C", "F"), Conversion::NONE);
        assert_eq!(p[MAX_VALUE], 100.0);
        let was = before.clone();
        assert_eq!(rules_in(p, &BORDER), rules_in(&was, &BORDER));
        // The other way round: left alone.
        let mut flipped = before.clone();
        move_settings(
            &mut flipped,
            Conversion::NONE,
            Conversion::new(-1.0, 0.0).unwrap(),
        );
        assert_eq!(flipped, before);
    }

    /// The rows for `p` on a topic whose own unit is `topic_unit`.
    fn dialog(
        p: Json,
        topic_unit: Option<&'static str>,
    ) -> egui_kittest::Harness<'static, Map<String, Json>> {
        let p = p.as_object().unwrap().clone();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(500.0, 600.0))
            .build_ui_state(
                move |ui, p: &mut Map<String, Json>| {
                    egui::Grid::new("rows").show(ui, |ui| rows(ui, p, topic_unit, ""));
                },
                p,
            );
        harness.run();
        harness
    }

    fn pick(harness: &mut egui_kittest::Harness<'static, Map<String, Json>>, choice: &str) {
        harness.get_by_label("Show as").click();
        harness.run();
        harness.get_by_label(choice).click();
        harness.run();
    }

    #[test]
    fn the_list_offers_units_that_fit_and_custom_starts_from_whats_shown() {
        let mut h = dialog(json!({"max_value": 3.0}), Some("ft"));
        h.get_by_label("Show as").click();
        h.run();
        for want in ["As sent (ft)", "in", "m", "Custom"] {
            assert!(h.query_by_label(want).is_some(), "{want}");
        }
        assert!(h.query_by_label("deg").is_none());
        h.get_by_label("in").click();
        h.run();
        assert_eq!(h.state()[CONVERT], json!({"from": "ft", "to": "in"}));
        assert_eq!(h.state()[MAX_VALUE], 36.0);
        pick(&mut h, "Custom");
        let set = &h.state()[CONVERT];
        assert!((set["factor"].as_f64().unwrap() - 12.0).abs() < 1e-9);
        assert_eq!((&set["offset"], &set["to"]), (&json!(0.0), &json!("in")));
        assert_eq!(h.state()[MAX_VALUE], 36.0);
        for row in ["Multiply by", "Then add", "Shown unit"] {
            assert!(h.query_by_label(row).is_some(), "{row}");
        }
        pick(&mut h, "As sent (ft)");
        assert_eq!(*h.state(), *json!({"max_value": 3.0}).as_object().unwrap());
    }

    #[test]
    fn with_no_unit_known_it_offers_percent_and_says_how_to_get_more() {
        let mut h = dialog(json!({}), None);
        let hint = "For more, say above what unit the value is in.";
        assert!(h.query_by_label(hint).is_some());
        pick(&mut h, "% (from 0 to 1)");
        assert_eq!(h.state()[CONVERT], json!({"from": "0 to 1", "to": "%"}));
        // A unit that can't convert: only custom numbers.
        let mut h = dialog(json!({}), Some("V"));
        h.get_by_label("Show as").click();
        h.run();
        assert!(h.query_by_label("Custom").is_some());
        assert!(h.query_by_label_contains("%").is_none());
        // The robot's unit no longer fits what was picked.
        let h = dialog(json!({"convert": {"from": "rad", "to": "deg"}}), Some("V"));
        let note = "The value is in V now, so it's shown as sent.";
        assert!(h.query_by_label(note).is_some());
    }
}
