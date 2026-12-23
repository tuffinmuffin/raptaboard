//! A topic's unit, as WPILib 2027 gives it: the topic property
//! `{"unit": "V"}`, set by robot code (`setProperty("unit", ...)` or the
//! telemetry logging's units). Widgets with no `unit` setting of their own
//! show it after their value.
//!
//! Also the units raptaboard can change into each other ([`UNITS`], such as
//! radians into degrees) and how ([`Conversion`]). Two units convert if they
//! measure the same [`Kind`] of thing. Every one is a factor and, for
//! temperatures, an offset, so a team's own conversion is those two numbers.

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

/// What a unit measures. Units of one kind convert into each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An angle.
    Angle,
    /// A distance.
    Length,
    /// How fast something moves.
    Speed,
    /// How fast something turns.
    Spin,
    /// How fast a speed changes.
    Acceleration,
    /// A temperature.
    Temperature,
    /// A mass.
    Mass,
    /// A time.
    Time,
    /// A part of a whole: 0 to 1, or a percentage.
    Fraction,
}

/// A unit raptaboard can convert.
#[derive(Debug, PartialEq)]
pub struct Unit {
    /// How raptaboard writes it, and its name in a layout file.
    pub symbol: &'static str,
    /// What it measures.
    pub kind: Kind,
    /// How many of its kind's base unit (radians, meters, kelvin…) one is.
    factor: f64,
    /// What 0 of it is in the base unit: 0 but for temperatures.
    zero: f64,
    /// Other ways robot code writes it, in lower case with no spaces.
    also: &'static [&'static str],
}

impl Unit {
    /// What's written after a value in this unit: its symbol, or nothing for
    /// a plain 0 to 1.
    pub fn label(&self) -> &'static str {
        if self.symbol == FRACTION {
            ""
        } else {
            self.symbol
        }
    }
}

/// The symbol of a plain part of a whole, 0 to 1, which has no unit to
/// write.
pub const FRACTION: &str = "0 to 1";
/// The symbol of a percentage.
pub const PERCENT: &str = "%";

const fn unit(
    symbol: &'static str,
    kind: Kind,
    factor: f64,
    also: &'static [&'static str],
) -> Unit {
    Unit {
        symbol,
        kind,
        factor,
        zero: 0.0,
        also,
    }
}

const TURN: f64 = std::f64::consts::TAU;
const INCH: f64 = 0.0254;
const FOOT: f64 = 0.3048;

/// Every unit raptaboard can convert, in the order it offers them.
#[rustfmt::skip]
pub const UNITS: &[Unit] = &[
    unit("deg", Kind::Angle, TURN / 360.0, &["°", "degree", "degrees"]),
    unit("rad", Kind::Angle, 1.0, &["radian", "radians"]),
    unit("rot", Kind::Angle, TURN, &["r", "rev", "revs", "turn", "turns", "rotation", "rotations", "revolution", "revolutions"]),
    unit("m", Kind::Length, 1.0, &["meter", "meters", "metre", "metres"]),
    unit("cm", Kind::Length, 0.01, &["centimeter", "centimeters", "centimetre", "centimetres"]),
    unit("mm", Kind::Length, 0.001, &["millimeter", "millimeters", "millimetre", "millimetres"]),
    unit("in", Kind::Length, INCH, &["\"", "inch", "inches"]),
    unit("ft", Kind::Length, FOOT, &["'", "foot", "feet"]),
    unit("m/s", Kind::Speed, 1.0, &["mps", "meter/second", "meters/second", "metres/second"]),
    unit("ft/s", Kind::Speed, FOOT, &["fps", "foot/second", "feet/second"]),
    unit("in/s", Kind::Speed, INCH, &["ips", "inch/second", "inches/second"]),
    unit("mph", Kind::Speed, FOOT * 5280.0 / 3600.0, &["mi/h", "miles/hour"]),
    unit("km/h", Kind::Speed, 1000.0 / 3600.0, &["kph", "kmh", "kilometers/hour", "kilometres/hour"]),
    unit("rpm", Kind::Spin, TURN / 60.0, &["r/min", "rot/min", "rev/min", "rotations/minute", "revolutions/minute"]),
    unit("rot/s", Kind::Spin, TURN, &["rps", "r/s", "rev/s", "rotations/second", "revolutions/second"]),
    unit("rad/s", Kind::Spin, 1.0, &["rad/sec", "radians/second"]),
    unit("deg/s", Kind::Spin, TURN / 360.0, &["°/s", "deg/sec", "dps", "degrees/second"]),
    unit("m/s²", Kind::Acceleration, 1.0, &["m/s^2", "m/s2", "m/s/s", "mps2", "meters/second^2"]),
    unit("ft/s²", Kind::Acceleration, FOOT, &["ft/s^2", "ft/s2", "ft/s/s", "feet/second^2"]),
    unit("g", Kind::Acceleration, 9.80665, &["gs", "g-force"]),
    Unit { zero: 273.15, ..unit("°C", Kind::Temperature, 1.0, &["c", "degc", "celsius"]) },
    Unit { zero: 273.15 - 32.0 * 5.0 / 9.0, ..unit("°F", Kind::Temperature, 5.0 / 9.0, &["f", "degf", "fahrenheit"]) },
    unit("K", Kind::Temperature, 1.0, &["kelvin"]),
    unit("kg", Kind::Mass, 1.0, &["kilogram", "kilograms"]),
    unit("lb", Kind::Mass, 0.45359237, &["lbs", "pound", "pounds"]),
    unit("s", Kind::Time, 1.0, &["sec", "secs", "second", "seconds"]),
    unit("ms", Kind::Time, 0.001, &["millisecond", "milliseconds"]),
    unit("min", Kind::Time, 60.0, &["mins", "minute", "minutes"]),
    unit(FRACTION, Kind::Fraction, 1.0, &["fraction", "ratio"]),
    unit(PERCENT, Kind::Fraction, 0.01, &["percent"]),
];

/// The unit robot code (or a person) means by `text`, by its symbol or
/// another common way to write it, in any case; `None` for one raptaboard
/// can't convert.
///
/// ```
/// use raptaboard::types::units::find;
/// assert_eq!(find("RPM").unwrap().symbol, "rpm");
/// assert_eq!(find("Meters per second").unwrap().symbol, "m/s");
/// assert_eq!(find("°").unwrap().symbol, "deg");
/// assert!(find("V").is_none());
/// ```
pub fn find(text: &str) -> Option<&'static Unit> {
    let text = text.trim().to_lowercase().replace(" per ", "/");
    let spaceless = text.replace(' ', "");
    UNITS.iter().find(|u| {
        u.symbol.to_lowercase() == text
            || u.also.contains(&spaceless.as_str())
            || u.symbol.to_lowercase() == spaceless
    })
}

/// The units a value in `unit` can be shown in: the others of its kind.
///
/// ```
/// use raptaboard::types::units::{find, others};
/// let symbols: Vec<&str> = others(find("rad").unwrap()).map(|u| u.symbol).collect();
/// assert_eq!(symbols, ["deg", "rot"]);
/// ```
pub fn others(unit: &'static Unit) -> impl Iterator<Item = &'static Unit> {
    UNITS
        .iter()
        .filter(move |u| u.kind == unit.kind && *u != unit)
}

/// How a robot's value becomes the one shown: times `factor`, then plus
/// `offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conversion {
    /// What the robot's value is multiplied by. Never 0.
    pub factor: f64,
    /// What's added after that.
    pub offset: f64,
}

impl Conversion {
    /// Shows the robot's value as it is.
    pub const NONE: Conversion = Conversion {
        factor: 1.0,
        offset: 0.0,
    };

    /// A conversion by these numbers, or `None` if they can't be undone (a
    /// factor of 0) or aren't numbers.
    pub fn new(factor: f64, offset: f64) -> Option<Conversion> {
        (factor.is_finite() && factor != 0.0 && offset.is_finite())
            .then_some(Conversion { factor, offset })
    }

    /// From a value in `from` to one in `to`; `None` if they measure
    /// different things.
    ///
    /// ```
    /// use raptaboard::types::units::{find, Conversion};
    /// let between = |a, b| Conversion::between(find(a).unwrap(), find(b).unwrap());
    /// let degrees = between("rad", "deg").unwrap();
    /// assert_eq!(degrees.shown(std::f64::consts::PI), 180.0);
    /// assert_eq!(between("°C", "°F").unwrap().shown(100.0), 212.0);
    /// assert_eq!(between("m", "deg"), None);
    /// ```
    pub fn between(from: &Unit, to: &Unit) -> Option<Conversion> {
        if from.kind != to.kind {
            return None;
        }
        Conversion::new(from.factor / to.factor, (from.zero - to.zero) / to.factor)
    }

    /// The value shown for the robot's `value`, as calculated: quick, for a
    /// graph's many points.
    pub fn apply(self, value: f64) -> f64 {
        value * self.factor + self.offset
    }

    /// The value shown for the robot's `value`, without the last digits'
    /// float noise (90, not 90.00000000000001).
    pub fn shown(self, value: f64) -> f64 {
        sum(value * self.factor, self.offset, 12)
    }

    /// The robot's value for the one `shown`: what to send.
    ///
    /// ```
    /// use raptaboard::types::units::Conversion;
    /// let feet = Conversion::new(3.0, 1.0).unwrap();
    /// assert_eq!(feet.shown(2.0), 7.0);
    /// assert_eq!(feet.sent(7.0), 2.0);
    /// ```
    pub fn sent(self, shown: f64) -> f64 {
        sum(shown / self.factor, -self.offset / self.factor, 15)
    }
}

/// `a + b` to `digits` significant digits. When they cancel out but for
/// float noise (32 °F is 0 °C, not 0.000000000000008), 0.
fn sum(a: f64, b: f64, digits: usize) -> f64 {
    let total = a + b;
    if total.abs() < a.abs().max(b.abs()) * 1e-14 {
        0.0
    } else {
        round_digits(total, digits)
    }
}

/// `value` rounded to `digits` significant digits.
///
/// ```
/// use raptaboard::types::units::round_digits;
/// assert_eq!(round_digits(123.456, 4), 123.5);
/// assert_eq!(round_digits(0.0, 4), 0.0);
/// ```
pub fn round_digits(value: f64, digits: usize) -> f64 {
    if !value.is_finite() {
        return value;
    }
    // Through text, which rounds exactly in decimal.
    let places = digits.saturating_sub(1);
    format!("{value:.places$e}").parse().unwrap_or(value)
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

    #[test]
    fn every_name_means_one_unit() {
        let mut names: Vec<String> = UNITS
            .iter()
            .flat_map(|u| {
                let also = u.also.iter().map(|a| (*a).to_owned());
                also.chain([u.symbol.to_lowercase()])
            })
            .collect();
        for name in &names {
            assert!(find(name).is_some(), "{name}");
        }
        for u in UNITS {
            assert_eq!(find(u.symbol), Some(u));
            assert!(others(u).count() > 0, "{} converts to nothing", u.symbol);
        }
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "a name is listed twice");
    }

    #[test]
    fn known_conversions_and_back() {
        for (from, value, to, want) in [
            ("rotations", 0.25, "deg", 90.0),
            ("deg", 180.0, "rad", std::f64::consts::PI),
            ("ft", 1.0, "cm", 30.48),
            ("in", 12.0, "ft", 1.0),
            ("m/s", 1.0, "ft/s", 3.28084),
            ("mph", 60.0, "ft/s", 88.0),
            ("km/h", 36.0, "m/s", 10.0),
            ("RPM", 6000.0, "rot/s", 100.0),
            ("rad/s", std::f64::consts::TAU, "rpm", 60.0),
            ("g", 1.0, "m/s^2", 9.80665),
            ("C", -40.0, "F", -40.0),
            ("K", 273.15, "Celsius", 0.0),
            ("F", 32.0, "K", 273.15),
            ("lb", 125.0, "kg", 56.69904625),
            ("ms", 20.0, "s", 0.02),
            ("min", 2.5, "s", 150.0),
            ("fraction", 0.5, "%", 50.0),
        ] {
            let c = Conversion::between(find(from).unwrap(), find(to).unwrap()).unwrap();
            let shown = c.shown(value);
            assert!(
                (shown - want).abs() < 1e-5,
                "{value} {from} is {shown} {to}"
            );
            assert!((c.sent(shown) - value).abs() < 1e-9, "{to} back to {from}");
        }
    }

    #[test]
    fn a_conversion_must_be_one_that_can_be_undone() {
        assert_eq!(Conversion::new(0.0, 1.0), None);
        assert_eq!(Conversion::new(f64::NAN, 0.0), None);
        assert_eq!(Conversion::new(1.0, f64::INFINITY), None);
        assert!(Conversion::NONE.shown(f64::NAN).is_nan());
    }

    #[test]
    fn a_value_sent_and_shown_again_is_the_same() {
        // The Number Slider waits for the topic to have what it sent.
        let f = Conversion::between(find("C").unwrap(), find("F").unwrap()).unwrap();
        assert_eq!(f.sent(32.0), 0.0);
        for u in UNITS {
            for to in others(u) {
                let c = Conversion::between(u, to).unwrap();
                for shown in [0.0, 45.0, 0.1, -7.25, 1234.5] {
                    assert_eq!(c.shown(c.sent(shown)), shown, "{} {}", u.symbol, to.symbol);
                }
            }
        }
    }
}
