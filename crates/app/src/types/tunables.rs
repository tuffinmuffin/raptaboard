//! WPILib 2027's tunables: values robot code publishes for a dashboard to
//! change. Two things about them are in the topic's properties:
//!
//! - `"mutable": false`: read-only. Robot code doesn't listen for changes.
//! - `"robust": true`: robot code publishes `<name>/value` and listens on
//!   `<name>/tune`, so a change and the robot's answer to it stay apart. A
//!   value sent to `value` itself does nothing.
//!
//! Any other tunable is one topic, read and written.
//!
//! Written by Claude.

use nt4::Properties;
use serde_json::Value as Json;

/// Whether robot code marked the topic with these properties read-only.
///
/// ```
/// use raptaboard::types::tunables::read_only;
/// let marked = serde_json::json!({"mutable": false});
/// assert!(read_only(marked.as_object().unwrap()));
/// assert!(!read_only(&Default::default()));
/// ```
pub fn read_only(properties: &Properties) -> bool {
    properties.get("mutable").and_then(Json::as_bool) == Some(false)
}

/// Where a new value for the topic `name` goes, if not to `name` itself: a
/// robust tunable's `tune`, beside its `value`.
///
/// ```
/// use raptaboard::types::tunables::tune_topic;
/// let robust = serde_json::json!({"mutable": true, "robust": true});
/// let robust = robust.as_object().unwrap();
/// assert_eq!(tune_topic("/Tunables/kP/value", robust).as_deref(), Some("/Tunables/kP/tune"));
/// assert_eq!(tune_topic("/Tunables/kP", &Default::default()), None);
/// ```
pub fn tune_topic(name: &str, properties: &Properties) -> Option<String> {
    let robust = properties.get("robust").and_then(Json::as_bool) == Some(true);
    let tunable = name.strip_suffix("/value").filter(|_| robust)?;
    Some(format!("{tunable}/tune"))
}
