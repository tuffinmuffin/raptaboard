//! Helpers for NT topic paths.
//!
//! NT has no real folders; a "table" is just a shared path prefix. These
//! helpers turn flat topic names into the parent/child view the tree and
//! plugin matching need.

/// Split a topic name into its parts, ignoring empty segments.
///
/// ```
/// use raptaboard_plugin_host::path::segments;
/// assert_eq!(segments("/Drive/Module/frontLeft/"), vec!["Drive", "Module", "frontLeft"]);
/// ```
pub fn segments(name: &str) -> Vec<&str> {
    name.split('/').filter(|s| !s.is_empty()).collect()
}

/// Join a table path and a relative key with exactly one slash.
///
/// ```
/// use raptaboard_plugin_host::path::join;
/// assert_eq!(join("/Arm/", "angle_rad"), "/Arm/angle_rad");
/// assert_eq!(join("/Arm", "/angle_rad"), "/Arm/angle_rad");
/// ```
pub fn join(table: &str, key: &str) -> String {
    format!(
        "{}/{}",
        table.trim_end_matches('/'),
        key.trim_start_matches('/')
    )
}

/// The table a topic sits in, or `None` for a topic at the root.
///
/// ```
/// use raptaboard_plugin_host::path::parent;
/// assert_eq!(parent("/Arm/angle_rad"), Some("/Arm"));
/// assert_eq!(parent("/angle"), None);
/// ```
pub fn parent(name: &str) -> Option<&str> {
    let trimmed = name.trim_end_matches('/');
    let idx = trimmed.rfind('/')?;
    if idx == 0 {
        None
    } else {
        Some(&trimmed[..idx])
    }
}

/// True if a key is hidden metadata (starts with a dot), like `.type` or `.name`.
pub fn is_metadata(key: &str) -> bool {
    key.starts_with('.')
}
