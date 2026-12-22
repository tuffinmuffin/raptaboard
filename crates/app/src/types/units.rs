//! A topic's unit, as WPILib 2027 gives it: the topic property
//! `{"unit": "V"}`, set by robot code (`setProperty("unit", ...)` or the
//! telemetry logging's units). Widgets with no `unit` setting of their own
//! show it after their value.

use serde_json::{Map, Value as Json};

/// The topic property holding the unit.
pub const UNIT_PROPERTY: &str = "unit";

/// The unit in a topic's `properties`, if it gives a non-empty one.
///
/// ```
/// use raptaboard::types::units::from_properties;
/// let props = serde_json::json!({"unit": "V", "retained": true});
/// assert_eq!(from_properties(props.as_object().unwrap()), Some("V"));
/// assert_eq!(from_properties(&serde_json::Map::new()), None);
/// ```
pub fn from_properties(properties: &Map<String, Json>) -> Option<&str> {
    let unit = properties.get(UNIT_PROPERTY)?.as_str()?.trim();
    (!unit.is_empty()).then_some(unit)
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn only_a_non_empty_text_unit_counts() {
        let of = |v: Json| from_properties(v.as_object().unwrap()).map(str::to_owned);
        assert_eq!(of(serde_json::json!({"unit": " in "})), Some("in".into()));
        assert_eq!(of(serde_json::json!({"unit": ""})), None);
        assert_eq!(of(serde_json::json!({"unit": 3})), None);
    }
}
