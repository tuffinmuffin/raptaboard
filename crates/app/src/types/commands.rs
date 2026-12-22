//! WPILib's command-based tables, as robot code publishes them: a
//! command, a subsystem, and the command scheduler. Each is a table with a
//! `.type`, in either year's format:
//!
//! - **WPILib 2027**, logged with `telemetry.log` (under `/Telemetry/`): a
//!   command (`.type` `"Command"`) has `name`, `running`, `runsWhenDisabled`,
//!   `interruptBehavior` and `isParented`; a subsystem (`"Subsystem"`)
//!   `.command` and `.default` (the commands' names), `.hasCommand` and
//!   `.hasDefault`; the scheduler (`"Scheduler"`) `Names` and `Ids` of the
//!   running commands. Robot code doesn't read these back.
//! - **WPILib 2027**, published with `tunables.publish` (under
//!   `/Tunables/`): a command's `name` and `running`, and the scheduler's
//!   `Names`, `Ids` and `Cancel`, which robot code does read: a dashboard
//!   writing a command's `running` false cancels it (its subsystem goes back
//!   to its default command) and true schedules it, and writing a command's
//!   id to `Cancel` cancels it. A subsystem can't be published this way.
//! - **WPILib 2026** (SmartDashboard Sendables): the same as 2027's
//!   tunables, except that a command's name is `.name`.
//!
//! [`is_controllable`] says whether a table takes those writes.
//!
//! This is commands2's (v2) format; WPILib's Java-only Commands v3 isn't
//! read.

use std::collections::HashMap;

use nt4::Value;

/// A command's table's `.type`.
pub const COMMAND_TYPE: &str = "Command";
/// A subsystem's table's `.type`.
pub const SUBSYSTEM_TYPE: &str = "Subsystem";
/// The command scheduler's table's `.type`.
pub const SCHEDULER_TYPE: &str = "Scheduler";

/// A command's topic that says whether it's scheduled; writing it starts
/// or cancels the command, on a table that [`is_controllable`].
pub const RUNNING: &str = "running";
/// The scheduler's topic that cancels the commands whose ids are written
/// to it.
pub const CANCEL: &str = "Cancel";
/// The scheduler's running commands' ids, in the order of their names.
const SCHEDULER_IDS: &str = "Ids";

/// Whether robot code reads a dashboard's writes to the command-based table
/// at `table`: not for one logged with `telemetry.log` (under
/// `/Telemetry/`), yes for a tunable or a 2026 SmartDashboard one.
///
/// ```
/// use raptaboard::types::commands::is_controllable;
/// assert!(is_controllable("/Tunables/Intake/Run"));
/// assert!(is_controllable("/SmartDashboard/Run"));
/// assert!(!is_controllable("/Telemetry/Intake/Run"));
/// ```
pub fn is_controllable(table: &str) -> bool {
    !(table == "/Telemetry" || table.starts_with("/Telemetry/"))
}

/// A command's topics, under its table: 2027's name, 2026's, and the rest.
const COMMAND_TOPICS: [&str; 4] = ["name", ".name", "running", "runsWhenDisabled"];
/// A subsystem's topics, under its table.
const SUBSYSTEM_TOPICS: [&str; 4] = [".command", ".default", ".hasCommand", ".hasDefault"];
/// The scheduler's running commands' names, under its table.
const SCHEDULER_NAMES: &str = "Names";

/// A command, as its table says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    /// Its name (empty if not published).
    pub name: String,
    /// Whether it's scheduled now.
    pub running: bool,
    /// Whether it keeps running while the robot is disabled (2027 only).
    pub runs_when_disabled: bool,
}

/// A subsystem, as its table says: the command using it now and its
/// default command, each `None` when it has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Subsystem {
    /// The command using the subsystem now.
    pub command: Option<String>,
    /// The command that runs when no other uses it.
    pub default: Option<String>,
}

impl Subsystem {
    /// Whether the command running is its default command.
    pub fn running_default(&self) -> bool {
        self.command.is_some() && self.command == self.default
    }
}

/// The topics a command's table at `table` is read from.
pub fn command_topics(table: &str) -> Vec<String> {
    under(table, &COMMAND_TOPICS)
}

/// The topics a subsystem's table at `table` is read from.
pub fn subsystem_topics(table: &str) -> Vec<String> {
    under(table, &SUBSYSTEM_TOPICS)
}

/// The topics the scheduler's table at `table` is read from.
pub fn scheduler_topics(table: &str) -> Vec<String> {
    under(table, &[SCHEDULER_NAMES])
}

/// The topics needed to cancel a command through a scheduler
/// ([`cancel_target`]), of the server's `topics` (their full names): the
/// `.type`, names and ids of each table with a `Cancel` that robot code
/// reads.
///
/// ```
/// use raptaboard::types::commands::cancel_topics;
/// let topics = ["/Tunables/Scheduler/Cancel", "/Telemetry/Scheduler/Names"];
/// assert_eq!(
///     cancel_topics(topics),
///     ["/Tunables/Scheduler/.type", "/Tunables/Scheduler/Names", "/Tunables/Scheduler/Ids"]
/// );
/// ```
pub fn cancel_topics<'a>(topics: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    topics
        .into_iter()
        .filter_map(|t| t.strip_suffix(CANCEL)?.strip_suffix('/'))
        .filter(|table| is_controllable(table))
        .flat_map(|table| under(table, &[".type", SCHEDULER_NAMES, SCHEDULER_IDS]))
        .collect()
}

fn under(table: &str, names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("{table}/{n}")).collect()
}

/// The values the server has under `table`, by name in the table.
struct Table<'a> {
    table: &'a str,
    values: &'a HashMap<&'a str, &'a Value>,
}

impl Table<'_> {
    fn get(&self, name: &str) -> Option<&Value> {
        self.values
            .get(format!("{}/{name}", self.table).as_str())
            .copied()
    }

    fn text(&self, name: &str) -> Option<String> {
        match self.get(name) {
            Some(Value::String(s)) => Some(s.clone()),
            _ => None,
        }
    }

    fn flag(&self, name: &str) -> Option<bool> {
        match self.get(name) {
            Some(Value::Boolean(b)) => Some(*b),
            _ => None,
        }
    }
}

/// The command in `table`, from the server's `values`; `None` until its
/// `running` has arrived.
///
/// ```
/// use std::collections::HashMap;
/// use nt4::Value;
/// use raptaboard::types::commands::read_command;
/// let (name, running) = (Value::String("Intake".into()), Value::Boolean(true));
/// let values = HashMap::from([("/C/name", &name), ("/C/running", &running)]);
/// let command = read_command("/C", &values).unwrap();
/// assert_eq!((command.name.as_str(), command.running), ("Intake", true));
/// ```
pub fn read_command(table: &str, values: &HashMap<&str, &Value>) -> Option<Command> {
    let t = Table { table, values };
    let running = t.flag("running")?;
    Some(Command {
        name: t
            .text("name")
            .or_else(|| t.text(".name"))
            .unwrap_or_default(),
        running,
        runs_when_disabled: t.flag("runsWhenDisabled").unwrap_or(false),
    })
}

/// The subsystem in `table`, from the server's `values`; `None` until any
/// of its topics has arrived. A command is shown only while its `.has*`
/// says there is one (and when that isn't published, while its name isn't
/// empty).
pub fn read_subsystem(table: &str, values: &HashMap<&str, &Value>) -> Option<Subsystem> {
    let t = Table { table, values };
    if SUBSYSTEM_TOPICS.iter().all(|n| t.get(n).is_none()) {
        return None;
    }
    let named = |name: &str, has: &str| {
        let text = t.text(name).filter(|s| !s.is_empty() && s != "none");
        match t.flag(has) {
            Some(false) => None,
            _ => text,
        }
    };
    Some(Subsystem {
        command: named(".command", ".hasCommand"),
        default: named(".default", ".hasDefault"),
    })
}

/// The names of the commands the scheduler in `table` is running, from the
/// server's `values`; `None` until they've arrived.
pub fn read_scheduler(table: &str, values: &HashMap<&str, &Value>) -> Option<Vec<String>> {
    let t = Table { table, values };
    match t.get(SCHEDULER_NAMES) {
        Some(Value::StringArray(names)) => Some(names.clone()),
        _ => None,
    }
}

/// Where to cancel the running command named `name`, and how: a
/// controllable scheduler's `Cancel` topic and the command's id, from the
/// server's `values` (which need [`cancel_topics`] for each scheduler).
/// `None` if no such scheduler is running it, or if it's running two by that
/// name: the wrong one might be cancelled.
///
/// ```
/// use std::collections::HashMap;
/// use nt4::Value;
/// use raptaboard::types::commands::cancel_target;
/// let ty = Value::String("Scheduler".into());
/// let names = Value::StringArray(vec!["Drive".into(), "Shoot".into()]);
/// let ids = Value::IntArray(vec![11, 22]);
/// let values = HashMap::from([
///     ("/Tunables/Scheduler/.type", &ty),
///     ("/Tunables/Scheduler/Names", &names),
///     ("/Tunables/Scheduler/Ids", &ids),
/// ]);
/// assert_eq!(
///     cancel_target("Shoot", &values),
///     Some(("/Tunables/Scheduler/Cancel".to_string(), 22))
/// );
/// ```
pub fn cancel_target(name: &str, values: &HashMap<&str, &Value>) -> Option<(String, i64)> {
    let mut schedulers: Vec<&str> = values
        .iter()
        .filter(|(_, v)| matches!(v, Value::String(t) if t == SCHEDULER_TYPE))
        .filter_map(|(k, _)| k.strip_suffix("/.type"))
        .filter(|t| is_controllable(t))
        .collect();
    schedulers.sort_unstable();
    schedulers.into_iter().find_map(|table| {
        let t = Table { table, values };
        let (Some(Value::StringArray(names)), Some(Value::IntArray(ids))) =
            (t.get(SCHEDULER_NAMES), t.get(SCHEDULER_IDS))
        else {
            return None;
        };
        let mut found = (0..names.len()).filter(|&i| names[i] == name);
        let (at, None) = (found.next()?, found.next()) else {
            return None;
        };
        Some((format!("{table}/{CANCEL}"), *ids.get(at)?))
    })
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn values(pairs: &[(&'static str, Value)]) -> HashMap<&'static str, Value> {
        pairs.iter().cloned().collect()
    }

    fn refs<'a>(owned: &'a HashMap<&'static str, Value>) -> HashMap<&'a str, &'a Value> {
        owned.iter().map(|(k, v)| (*k, v)).collect()
    }

    #[test]
    fn a_command_reads_in_either_years_names() {
        let s = |t: &str| Value::String(t.into());
        let new = values(&[
            ("/C/name", s("IntakeRun")),
            ("/C/running", Value::Boolean(true)),
            ("/C/runsWhenDisabled", Value::Boolean(true)),
        ]);
        assert_eq!(
            read_command("/C", &refs(&new)),
            Some(Command {
                name: "IntakeRun".into(),
                running: true,
                runs_when_disabled: true,
            })
        );
        let old = values(&[
            ("/C/.name", s("Shoot")),
            ("/C/running", Value::Boolean(false)),
        ]);
        let command = read_command("/C", &refs(&old)).unwrap();
        assert_eq!((command.name.as_str(), command.running), ("Shoot", false));
        assert_eq!(read_command("/C", &HashMap::new()), None);
    }

    #[test]
    fn a_subsystem_shows_its_commands_only_while_it_has_them() {
        let s = |t: &str| Value::String(t.into());
        let b = Value::Boolean;
        let busy = values(&[
            ("/S/.command", s("IntakeRun")),
            ("/S/.default", s("IntakeIdle")),
            ("/S/.hasCommand", b(true)),
            ("/S/.hasDefault", b(true)),
        ]);
        let read = read_subsystem("/S", &refs(&busy)).unwrap();
        assert_eq!(read.command.as_deref(), Some("IntakeRun"));
        assert_eq!(read.default.as_deref(), Some("IntakeIdle"));
        assert!(!read.running_default());
        // Idle on its default.
        let idle = values(&[
            ("/S/.command", s("IntakeIdle")),
            ("/S/.default", s("IntakeIdle")),
        ]);
        assert!(
            read_subsystem("/S", &refs(&idle))
                .unwrap()
                .running_default()
        );
        // Nothing: `.has*` false, or 2026's "none".
        let none = values(&[
            ("/S/.command", s("Old")),
            ("/S/.hasCommand", b(false)),
            ("/S/.default", s("none")),
        ]);
        assert_eq!(
            read_subsystem("/S", &refs(&none)),
            Some(Subsystem::default())
        );
        assert_eq!(read_subsystem("/S", &HashMap::new()), None);
    }

    #[test]
    fn a_command_is_cancelled_through_a_controllable_scheduler_only() {
        let ty = || Value::String(SCHEDULER_TYPE.into());
        let names = || Value::StringArray(vec!["Run".into()]);
        let ids = || Value::IntArray(vec![7]);
        let logged = values(&[
            ("/Telemetry/Scheduler/.type", ty()),
            ("/Telemetry/Scheduler/Names", names()),
            ("/Telemetry/Scheduler/Ids", ids()),
        ]);
        assert_eq!(cancel_target("Run", &refs(&logged)), None, "read-only");
        let tuned = values(&[
            ("/Tunables/Scheduler/.type", ty()),
            ("/Tunables/Scheduler/Names", names()),
            ("/Tunables/Scheduler/Ids", ids()),
        ]);
        assert_eq!(
            cancel_target("Run", &refs(&tuned)),
            Some(("/Tunables/Scheduler/Cancel".into(), 7))
        );
        assert_eq!(cancel_target("Other", &refs(&tuned)), None);
        let twice = values(&[
            ("/Tunables/Scheduler/.type", ty()),
            (
                "/Tunables/Scheduler/Names",
                Value::StringArray(vec!["Run".into(), "Run".into()]),
            ),
            ("/Tunables/Scheduler/Ids", Value::IntArray(vec![7, 8])),
        ]);
        assert_eq!(cancel_target("Run", &refs(&twice)), None, "which one?");
    }

    #[test]
    fn the_scheduler_lists_its_running_commands() {
        let names = values(&[(
            "/Sch/Names",
            Value::StringArray(vec!["IntakeRun".into(), "Drive".into()]),
        )]);
        assert_eq!(
            read_scheduler("/Sch", &refs(&names)),
            Some(vec!["IntakeRun".into(), "Drive".into()])
        );
        assert_eq!(read_scheduler("/Sch", &HashMap::new()), None);
        assert_eq!(scheduler_topics("/Sch"), ["/Sch/Names"]);
    }
}
