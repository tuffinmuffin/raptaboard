//! WPILib's PID controllers, as robot code publishes them: a table whose
//! `.type` is `PIDController` or `ProfiledPIDController`, in either year's
//! format:
//!
//! - **WPILib 2027** splits a controller over two tables. `telemetry.log`
//!   puts everything it's doing under `/Telemetry/` (`p`, `i`, `d`, `izone`,
//!   `setpoint`, `measurement`, `error`), which robot code doesn't read
//!   back. `tunables.publish` puts the gains, `izone` and `setpoint` under
//!   `/Tunables/`, which it does read, but no measurement. Robot code that
//!   does both by one name makes a pair, `/Telemetry/Lift` and
//!   `/Tunables/Lift`, read here as one controller.
//! - **WPILib 2026** (SmartDashboard): one table with all of it, read back.
//!
//! A 2027 profiled controller has its gains in a table inside its own,
//! `controller`, and a `goal`: where it's going, with the setpoint on the
//! way there. 2026's has them all in one table.

use std::collections::HashMap;

use nt4::Value;

/// A PID controller's table's `.type`.
pub const PID_TYPE: &str = "PIDController";
/// A profiled PID controller's table's `.type`.
pub const PROFILED_TYPE: &str = "ProfiledPIDController";

/// What 2027 robot code logs is under this.
const LOGGED: &str = "/Telemetry/";
/// What 2027 robot code reads from a dashboard is under this.
const TUNED: &str = "/Tunables/";
/// The table in a 2027 profiled controller's that has its gains.
const INNER: &str = "controller/";

/// One of a controller's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// The proportional gain: output per unit of error.
    P,
    /// The integral gain: output per unit of error added up over time.
    I,
    /// The derivative gain: output per unit of error's change a second.
    D,
    /// How small the error must be for I to add up (infinite: always).
    IZone,
    /// Where a profiled controller is going in the end.
    Goal,
    /// Where the controller wants to be now.
    Setpoint,
    /// Where it is.
    Measurement,
    /// Setpoint less measurement.
    Error,
}

impl Part {
    /// Every part, in the order a widget lists them.
    pub const ALL: [Part; 8] = [
        Part::P,
        Part::I,
        Part::D,
        Part::IZone,
        Part::Goal,
        Part::Setpoint,
        Part::Measurement,
        Part::Error,
    ];

    /// Its topic's name in the controller's table.
    fn topic(self) -> &'static str {
        match self {
            Part::P => "p",
            Part::I => "i",
            Part::D => "d",
            Part::IZone => "izone",
            Part::Goal => "goal",
            Part::Setpoint => "setpoint",
            Part::Measurement => "measurement",
            Part::Error => "error",
        }
    }

    /// Whether it's one of the controller's settings, not a position.
    pub fn is_gain(self) -> bool {
        matches!(self, Part::P | Part::I | Part::D | Part::IZone)
    }

    /// Whether `value` is one WPILib takes for this part: no negative
    /// gains, and only `izone` can be infinite.
    ///
    /// ```
    /// use raptaboard::types::pid::Part;
    /// assert!(Part::P.accepts(4.0));
    /// assert!(!Part::P.accepts(-4.0));
    /// assert!(Part::Setpoint.accepts(-4.0));
    /// assert!(Part::IZone.accepts(f64::INFINITY));
    /// ```
    pub fn accepts(self, value: f64) -> bool {
        let finite = value.is_finite() || (self == Part::IZone && value == f64::INFINITY);
        finite && (!self.is_gain() || value >= 0.0)
    }
}

/// The table a controller's numbers are logged to, given either of a 2027
/// pair; any other table is its own.
///
/// ```
/// use raptaboard::types::pid::logged_table;
/// assert_eq!(logged_table("/Tunables/Lift"), "/Telemetry/Lift");
/// assert_eq!(logged_table("/SmartDashboard/Lift"), "/SmartDashboard/Lift");
/// ```
pub fn logged_table(table: &str) -> String {
    swapped(table, TUNED, LOGGED)
}

/// The table robot code reads a dashboard's writes from, given either of a
/// 2027 pair; any other table is its own.
///
/// ```
/// use raptaboard::types::pid::tuned_table;
/// assert_eq!(tuned_table("/Telemetry/Lift"), "/Tunables/Lift");
/// ```
pub fn tuned_table(table: &str) -> String {
    swapped(table, LOGGED, TUNED)
}

fn swapped(table: &str, from: &str, to: &str) -> String {
    match table.strip_prefix(from) {
        Some(name) => format!("{to}{name}"),
        None => table.to_owned(),
    }
}

/// The names a `part` may have under a controller's table: 2027's profiled
/// controllers' first.
fn names(part: Part) -> [String; 2] {
    [format!("{INNER}{}", part.topic()), part.topic().to_owned()]
}

/// The topics a controller's table at `table` is read from: every part, in
/// both of a 2027 pair's tables, wherever it may be in them.
pub fn pid_topics(table: &str) -> Vec<String> {
    let (logged, tuned) = (logged_table(table), tuned_table(table));
    let mut topics: Vec<String> = [&logged, &tuned]
        .into_iter()
        .flat_map(|t| Part::ALL.map(|part| names(part).map(|n| format!("{t}/{n}"))))
        .flatten()
        .collect();
    // One table, not a pair: the second half is the first again.
    if logged == tuned {
        topics.truncate(topics.len() / 2);
    }
    topics
}

/// The topics `part` may be logged to, for recording it over time before
/// knowing which the server has.
pub fn logged_topics(table: &str, part: Part) -> [String; 2] {
    let logged = logged_table(table);
    names(part).map(|n| format!("{logged}/{n}"))
}

/// A controller's numbers, from the server's `values` (which need its
/// [`pid_topics`]).
///
/// ```
/// use std::collections::HashMap;
/// use nt4::Value;
/// use raptaboard::types::pid::{Part, Pid};
/// let (p, position) = (Value::Double(4.0), Value::Double(1.2));
/// let values = HashMap::from([
///     ("/Tunables/Lift/p", &p),
///     ("/Telemetry/Lift/measurement", &position),
/// ]);
/// // Either table of the pair gives the whole controller.
/// let lift = Pid::new("/Tunables/Lift", &values);
/// assert_eq!(lift.get(Part::P), Some(4.0));
/// assert_eq!(lift.get(Part::Measurement), Some(1.2));
/// assert_eq!(lift.write_topic(Part::P).as_deref(), Some("/Tunables/Lift/p"));
/// ```
pub struct Pid<'a> {
    logged: String,
    tuned: String,
    values: &'a HashMap<&'a str, &'a Value>,
}

impl<'a> Pid<'a> {
    /// The controller whose table (either of a 2027 pair) is `table`.
    pub fn new(table: &str, values: &'a HashMap<&'a str, &'a Value>) -> Pid<'a> {
        Pid {
            logged: logged_table(table),
            tuned: tuned_table(table),
            values,
        }
    }

    /// `part`'s topic and value in `table`, if the server has it.
    fn find(&self, table: &str, part: Part) -> Option<(String, f64)> {
        names(part).into_iter().find_map(|name| {
            let topic = format!("{table}/{name}");
            let value = match self.values.get(topic.as_str())? {
                Value::Double(n) => *n,
                Value::Float(n) => f64::from(*n),
                Value::Int(n) => *n as f64,
                _ => return None,
            };
            Some((topic, value))
        })
    }

    /// `part` as robot code last said: what it logged, else what it
    /// published to be tuned. `None` if it did neither.
    pub fn get(&self, part: Part) -> Option<f64> {
        self.find(&self.logged, part)
            .or_else(|| self.find(&self.tuned, part))
            .map(|(_, n)| n)
    }

    /// Whether the server has any of the controller's numbers.
    pub fn exists(&self) -> bool {
        Part::ALL.into_iter().any(|part| self.get(part).is_some())
    }

    /// The topic to write a new value for `part` to: `None` if robot code
    /// doesn't read one (only logged, or worked out by the controller, as a
    /// profiled one's setpoint is).
    pub fn write_topic(&self, part: Part) -> Option<String> {
        let worked_out = match part {
            Part::Measurement | Part::Error => true,
            Part::Setpoint => self.get(Part::Goal).is_some(),
            _ => false,
        };
        if worked_out || self.tuned.starts_with(LOGGED) {
            return None;
        }
        self.find(&self.tuned, part).map(|(topic, _)| topic)
    }

    /// The gain a dashboard has asked for, while the robot logs that it's
    /// using another: on its way, or robot code sets its own.
    pub fn asked(&self, part: Part) -> Option<f64> {
        if !part.is_gain() {
            return None;
        }
        let (_, asked) = self.find(&self.tuned, part)?;
        let (_, used) = self.find(&self.logged, part)?;
        (asked != used).then_some(asked)
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn refs(owned: &[(&'static str, Value)]) -> HashMap<&'static str, Value> {
        owned.iter().cloned().collect()
    }

    fn check<R>(owned: &[(&'static str, Value)], table: &str, f: impl FnOnce(Pid<'_>) -> R) -> R {
        let owned = refs(owned);
        let values: HashMap<&str, &Value> = owned.iter().map(|(k, v)| (*k, v)).collect();
        f(Pid::new(table, &values))
    }

    #[test]
    fn a_logged_controller_alone_cant_be_written() {
        let logged = [
            ("/Telemetry/Lift/p", Value::Double(4.0)),
            ("/Telemetry/Lift/measurement", Value::Double(1.0)),
        ];
        check(&logged, "/Telemetry/Lift", |pid| {
            assert!(pid.exists());
            assert_eq!(pid.get(Part::P), Some(4.0));
            assert_eq!(pid.write_topic(Part::P), None);
        });
        check(&logged, "/Telemetry/Other", |pid| assert!(!pid.exists()));
    }

    #[test]
    fn a_gain_asked_for_shows_until_the_robot_uses_it() {
        let pair = |used: f64| {
            [
                ("/Telemetry/Lift/p", Value::Double(used)),
                ("/Tunables/Lift/p", Value::Double(6.0)),
                ("/Telemetry/Lift/setpoint", Value::Double(1.0)),
                ("/Tunables/Lift/setpoint", Value::Double(2.0)),
            ]
        };
        check(&pair(4.0), "/Tunables/Lift", |pid| {
            assert_eq!(pid.get(Part::P), Some(4.0));
            assert_eq!(pid.asked(Part::P), Some(6.0));
            // Robot code moves the setpoint itself, so it's not compared.
            assert_eq!(pid.asked(Part::Setpoint), None);
        });
        check(&pair(6.0), "/Telemetry/Lift", |pid| {
            assert_eq!(pid.asked(Part::P), None);
        });
    }

    #[test]
    fn a_profiled_controller_takes_a_goal_not_a_setpoint() {
        let arm = [
            ("/Tunables/Arm/controller/p", Value::Double(1.0)),
            ("/Tunables/Arm/controller/setpoint", Value::Double(0.5)),
            ("/Tunables/Arm/goal", Value::Double(2.0)),
        ];
        check(&arm, "/Tunables/Arm", |pid| {
            assert_eq!(pid.get(Part::Setpoint), Some(0.5));
            assert_eq!(
                pid.write_topic(Part::P).as_deref(),
                Some("/Tunables/Arm/controller/p")
            );
            assert_eq!(
                pid.write_topic(Part::Goal).as_deref(),
                Some("/Tunables/Arm/goal")
            );
            assert_eq!(pid.write_topic(Part::Setpoint), None);
        });
    }

    #[test]
    fn a_smartdashboard_controller_is_one_table() {
        let old = [
            ("/SmartDashboard/Lift/p", Value::Double(4.0)),
            ("/SmartDashboard/Lift/measurement", Value::Double(1.0)),
        ];
        check(&old, "/SmartDashboard/Lift", |pid| {
            assert_eq!(pid.get(Part::Measurement), Some(1.0));
            assert_eq!(
                pid.write_topic(Part::P).as_deref(),
                Some("/SmartDashboard/Lift/p")
            );
            assert_eq!(pid.write_topic(Part::Measurement), None);
        });
        let topics = pid_topics("/SmartDashboard/Lift");
        let unique: std::collections::HashSet<&String> = topics.iter().collect();
        assert_eq!(unique.len(), topics.len());
        assert_eq!(pid_topics("/Tunables/Lift").len(), 2 * topics.len());
    }
}
