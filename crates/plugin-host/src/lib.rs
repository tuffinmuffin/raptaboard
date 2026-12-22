//! Plugin manifests and table matching for raptaboard.
//!
//! A plugin is a folder holding `plugin.toml` and `widget.wasm`. This crate
//! reads the manifest and decides which NT tables a plugin can draw. Running
//! the WASM itself (wasmtime, time and memory limits) comes next (`docs/spec.md`,
//! "Plugin system"); the interface it implements is `wit/dashboard.wit` at the
//! repo root.
//!
//! ```
//! use raptaboard_plugin_host::{Manifest, TableInfo};
//! let manifest = Manifest::from_toml(r#"
//!     name = "arm"
//!     version = "0.1.0"
//!     api = "0.3"
//!     [match]
//!     type = "Arm"
//! "#).unwrap();
//! let table = TableInfo { path: "/Telemetry/Arm", type_tag: Some("Arm"), keys: &["angle_rad"] };
//! assert!(manifest.matches(&table).is_some());
//! ```

pub mod dev;
pub mod path;
pub mod runtime;
pub mod store;

use std::collections::BTreeMap;

use serde::Deserialize;

/// Host API version this build of raptaboard implements.
pub const HOST_API: &str = "0.3";

/// The most memory a plugin may ask for (`[limits] memory_mb`), in MiB.
pub const MAX_MEMORY_MB: u32 = 512;

/// The longest a plugin may ask each call to take (`[limits] call_ms`), in
/// milliseconds.
pub const MAX_CALL_MS: u32 = 1000;

/// The setting that tells a plugin on a Stream Deck how many keys it has, as
/// text: `"2x3"` is 2 across and 3 down. The dashboard sets it; it isn't in
/// plugin.toml, and a plugin that isn't on a deck doesn't have it.
pub const DECK_KEYS: &str = "deck_keys";

/// The name of a Stream Deck key in a plugin's input: `key` counts from 0 at
/// the top left of the plugin's own `columns` by `rows` keys, along each row,
/// wherever on the deck they are. The plugin SDK's `deck_key` reads it.
///
/// ```
/// use raptaboard_plugin_host::deck_key_name;
/// assert_eq!(deck_key_name(5, 3, 7), "Deck 5x3 key 7");
/// assert_eq!(deck_key_name(1, 1, 0), "Deck 1x1 key 0");
/// ```
pub fn deck_key_name(columns: u8, rows: u8, key: u8) -> String {
    format!("Deck {columns}x{rows} key {key}")
}

/// Errors reading a plugin manifest.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("plugin.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("bad path pattern {0:?}: {1}")]
    Pattern(String, glob::PatternError),
    #[error("plugin needs host API {needed}, this dashboard has {HOST_API}")]
    Api { needed: String },
    #[error(
        "[match] needs topic_types, or at least one of type, path or has (or the plugin claims a tab: tab = \"Doom\")"
    )]
    EmptyMatch,
    #[error("a plugin that claims a tab (tab = …) isn't a widget too: leave out [match]")]
    TabAndMatch,
    #[error("tab needs a name")]
    EmptyTab,
    #[error("capture_mouse is for a plugin that fills a tab (tab = …)")]
    CaptureNeedsTab,
    #[error("[limits] memory_mb must be 1 to {MAX_MEMORY_MB}")]
    Memory,
    #[error("[limits] call_ms must be 1 to {MAX_CALL_MS}")]
    CallTime,
    #[error("[limits] storage_kb must be 1 to {}", store::MAX_STORAGE_KB)]
    Storage,
    #[error("[match] has topic_types and table rules: a plugin shows a topic or a table, not both")]
    MixedMatch,
}

/// Contents of a plugin's `plugin.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// Host API version the plugin was built against, like `"0.3"`.
    pub api: String,
    /// What it shows as a widget: a topic of some types, or a table. Left
    /// out for a plugin that claims a tab.
    #[serde(rename = "match", default)]
    pub match_rules: MatchRules,
    /// A tab the plugin fills (`tab = "Doom"`): an empty tab of this name
    /// shows the plugin, filling it, instead of the grid. Such a plugin isn't
    /// a widget (no `[match]`).
    pub tab: Option<String>,
    /// A tab plugin that holds the mouse while it has the keyboard (a game
    /// turning with it): the cursor hidden and kept still, and its movement
    /// sent as `mouse-motion`. Only with `tab`.
    #[serde(default)]
    pub capture_mouse: bool,
    #[serde(default)]
    pub size: Size,
    /// Settings shown in the widget's edit dialog, by name.
    #[serde(default)]
    pub properties: BTreeMap<String, PropertySpec>,
    #[serde(default)]
    pub permissions: Permissions,
    /// Sample values for the sandbox window (`raptaboard plugin dev`), so the
    /// plugin shows something there at once.
    #[serde(default)]
    pub sandbox: SandboxValues,
    /// More than the usual resources, if the plugin needs them.
    #[serde(default)]
    pub limits: LimitsSpec,
}

/// What a plugin asks for beyond the usual limits, from `[limits]`:
///
/// ```toml
/// [limits]
/// memory_mb = 192   # a game's data; 64 unless given, at most 512
/// call_ms = 500     # a game loading a level; 100 unless given, at most 1000
/// storage_kb = 256  # its saved values (storage-set); 64 unless given, at most 1024
/// ```
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitsSpec {
    /// Memory, in MiB.
    pub memory_mb: Option<u32>,
    /// The longest each call may take, in milliseconds (a game loads a
    /// level whenever one ends).
    pub call_ms: Option<u32>,
    /// How much its saved values (`storage-set`) may take in all, in KiB.
    pub storage_kb: Option<u32>,
}

/// A plugin's sample values for the sandbox window, from `[sandbox]`:
///
/// ```toml
/// [sandbox]
/// value = 1.5                  # a topic plugin: its topic's value
///
/// [sandbox.values]             # a table plugin: keys under its table
/// errors = ["Encoder lost"]
/// warnings = []
/// ```
///
/// A TOML float is a double, an integer an int, text a string, and a list a
/// list of those (an empty list a string list).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxValues {
    /// A topic plugin's value.
    pub value: Option<toml::Value>,
    /// A table plugin's keys and values.
    #[serde(default)]
    pub values: BTreeMap<String, toml::Value>,
}

/// What a plugin can draw: one topic of the given types, or a table that passes
/// every table rule given.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchRules {
    /// NT types of a single topic the plugin can show, like `["double", "int"]`.
    /// A plugin with these is bound to a topic, not a table.
    #[serde(default)]
    pub topic_types: Vec<String>,
    /// The table's `.type` string must equal this.
    #[serde(rename = "type")]
    pub type_tag: Option<String>,
    /// The table path must match this glob, like `/Drive/Module/*`.
    pub path: Option<String>,
    /// The table must have all of these child keys.
    #[serde(default)]
    pub has: Vec<String>,
}

/// Default and minimum size in grid cells, as `[width, height]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    #[serde(default = "one_by_one")]
    pub default: [u32; 2],
    #[serde(default = "one_by_one")]
    pub min: [u32; 2],
}

fn one_by_one() -> [u32; 2] {
    [1, 1]
}

impl Default for Size {
    fn default() -> Self {
        Size {
            default: one_by_one(),
            min: one_by_one(),
        }
    }
}

/// One user-editable setting of a plugin widget.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PropertySpec {
    Number {
        default: f64,
    },
    Bool {
        default: bool,
    },
    String {
        default: String,
    },
    /// A color as `#RRGGBB` or `#RRGGBBAA`.
    Color {
        default: String,
    },
    Enum {
        default: String,
        options: Vec<String>,
    },
    /// A sound from the shared sound picker, like `"fire 1"` or
    /// `"pack:fan-clips/disabled"`; `""` for none.
    Sound {
        default: String,
    },
}

/// What a plugin is allowed to do beyond drawing.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    /// May write NT values inside its bound table.
    #[serde(default)]
    pub publish: bool,
    /// May play sounds (`play-sound`).
    #[serde(default)]
    pub sound: bool,
    /// Keeps getting values, and so setting its tab's mark, while its tab is
    /// closed.
    #[serde(default)]
    pub background: bool,
    /// May save small values on this computer between runs (`storage-set`):
    /// a setting, a recent file's path.
    #[serde(default)]
    pub storage: bool,
}

impl Permissions {
    /// The permissions asked for, by their names in `plugin.toml`.
    ///
    /// ```
    /// use raptaboard_plugin_host::Permissions;
    /// let p = Permissions { sound: true, background: true, storage: true, ..Default::default() };
    /// assert_eq!(p.names(), ["sound", "background", "storage"]);
    /// ```
    pub fn names(&self) -> Vec<&'static str> {
        [
            (self.publish, "publish"),
            (self.sound, "sound"),
            (self.background, "background"),
            (self.storage, "storage"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect()
    }
}

/// What the dashboard knows about one NT table when matching plugins.
#[derive(Debug, Clone, Copy)]
pub struct TableInfo<'a> {
    /// Full table path, like `/Telemetry/Arm`.
    pub path: &'a str,
    /// Value of the table's `.type` topic, if it has one.
    pub type_tag: Option<&'a str>,
    /// Names of the table's direct children.
    pub keys: &'a [&'a str],
}

/// How well a plugin matched; higher wins when several plugins fit a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Specificity(pub u32);

impl Manifest {
    /// Parse and check a `plugin.toml`.
    pub fn from_toml(text: &str) -> Result<Self, ManifestError> {
        let manifest: Manifest = toml::from_str(text)?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        let m = &self.match_rules;
        let table_rules = m.type_tag.is_some() || m.path.is_some() || !m.has.is_empty();
        let any_match = table_rules || !m.topic_types.is_empty();
        match &self.tab {
            Some(tab) if tab.trim().is_empty() => return Err(ManifestError::EmptyTab),
            Some(_) if any_match => return Err(ManifestError::TabAndMatch),
            Some(_) => {}
            None if !any_match => return Err(ManifestError::EmptyMatch),
            None => {}
        }
        if table_rules && !m.topic_types.is_empty() {
            return Err(ManifestError::MixedMatch);
        }
        if self.capture_mouse && self.tab.is_none() {
            return Err(ManifestError::CaptureNeedsTab);
        }
        if self
            .limits
            .memory_mb
            .is_some_and(|mb| mb == 0 || mb > MAX_MEMORY_MB)
        {
            return Err(ManifestError::Memory);
        }
        if self
            .limits
            .call_ms
            .is_some_and(|ms| ms == 0 || ms > MAX_CALL_MS)
        {
            return Err(ManifestError::CallTime);
        }
        if self
            .limits
            .storage_kb
            .is_some_and(|kb| kb == 0 || kb > store::MAX_STORAGE_KB)
        {
            return Err(ManifestError::Storage);
        }
        if let Some(p) = &m.path {
            glob::Pattern::new(p).map_err(|e| ManifestError::Pattern(p.clone(), e))?;
        }
        if !api_compatible(&self.api) {
            return Err(ManifestError::Api {
                needed: self.api.clone(),
            });
        }
        Ok(())
    }

    /// Check a table against the match rules. Returns how specific the match
    /// is, or `None` if any rule fails. A `.type` match counts most, then a
    /// path pattern, then each required key.
    pub fn matches(&self, table: &TableInfo<'_>) -> Option<Specificity> {
        let m = &self.match_rules;
        if !m.topic_types.is_empty() {
            return None;
        }
        let mut score = 0;
        if let Some(t) = &m.type_tag {
            if table.type_tag != Some(t.as_str()) {
                return None;
            }
            score += 100;
        }
        if let Some(p) = &m.path {
            let pattern = glob::Pattern::new(p).ok()?;
            if !pattern.matches(table.path.trim_end_matches('/')) {
                return None;
            }
            score += 10;
        }
        for key in &m.has {
            if !table.keys.contains(&key.as_str()) {
                return None;
            }
            score += 1;
        }
        Some(Specificity(score))
    }
}

impl Manifest {
    /// Whether this plugin shows single topics (rather than tables).
    ///
    /// ```
    /// use raptaboard_plugin_host::Manifest;
    /// let m = Manifest::from_toml(
    ///     "name='n'\nversion='0'\napi='0.3'\n[match]\ntopic_types=['double']\n",
    /// ).unwrap();
    /// assert!(m.shows_topics());
    /// assert!(m.matches_topic("double"));
    /// assert!(!m.matches_topic("string"));
    /// ```
    pub fn shows_topics(&self) -> bool {
        !self.match_rules.topic_types.is_empty()
    }

    /// Whether this plugin can show a topic of this NT type, like `"double"`.
    pub fn matches_topic(&self, nt_type: &str) -> bool {
        self.match_rules.topic_types.iter().any(|t| t == nt_type)
    }
}

/// Whether a plugin built for host API `needed` runs here: the same major
/// version and a minor version no newer than ours; before 1.0, the same
/// minor version (each 0.x may change the interface, and a plugin built for
/// another imports interfaces this host doesn't have).
fn api_compatible(needed: &str) -> bool {
    let parse = |s: &str| -> Option<(u32, u32)> {
        let (a, b) = s.split_once('.')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    };
    match (parse(needed), parse(HOST_API)) {
        (Some((0, nmin)), Some((0, hmin))) => nmin == hmin,
        (Some((nmaj, nmin)), Some((hmaj, hmin))) => nmaj == hmaj && nmin <= hmin,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    const ARM: &str = include_str!("../../../plugins/arm/plugin.toml");

    #[test]
    fn example_arm_manifest_loads() {
        let m = Manifest::from_toml(ARM).unwrap();
        assert_eq!(m.name, "arm");
        assert_eq!(m.size.default, [2, 2]);
        assert!(
            matches!(m.properties["length_m"], PropertySpec::Number { default } if default == 0.8)
        );
        assert!(!m.permissions.publish);
    }

    #[test]
    fn type_match_beats_key_match() {
        let by_type = Manifest::from_toml(ARM).unwrap();
        let by_keys =
            Manifest::from_toml("name='k'\nversion='0'\napi='0.3'\n[match]\nhas=['angle_rad']\n")
                .unwrap();
        let table = TableInfo {
            path: "/Arm",
            type_tag: Some("Arm"),
            keys: &["angle_rad"],
        };
        assert!(by_type.matches(&table) > by_keys.matches(&table));
    }

    #[test]
    fn path_glob_and_keys_must_all_pass() {
        let m = Manifest::from_toml(
            "name='m'\nversion='0'\napi='0.3'\n[match]\npath='/Drive/Module/*'\nhas=['drive_velocity_mps']\n",
        )
        .unwrap();
        let ok = TableInfo {
            path: "/Drive/Module/frontLeft",
            type_tag: None,
            keys: &["drive_velocity_mps"],
        };
        let wrong_path = TableInfo {
            path: "/Drive/Gyro",
            ..ok
        };
        let missing_key = TableInfo { keys: &[], ..ok };
        assert_eq!(m.matches(&ok), Some(Specificity(11)));
        assert_eq!(m.matches(&wrong_path), None);
        assert_eq!(m.matches(&missing_key), None);
    }

    #[test]
    fn a_topic_plugin_matches_topics_not_tables() {
        let m = Manifest::from_toml(
            "name='n'\nversion='0'\napi='0.3'\n[match]\ntopic_types=['double','int']\n",
        )
        .unwrap();
        assert!(m.matches_topic("int"));
        let table = TableInfo {
            path: "/Arm",
            type_tag: Some("Arm"),
            keys: &[],
        };
        assert_eq!(m.matches(&table), None);
        let mixed = Manifest::from_toml(
            "name='n'\nversion='0'\napi='0.3'\n[match]\ntopic_types=['double']\ntype='Arm'\n",
        );
        assert!(matches!(mixed, Err(ManifestError::MixedMatch)));
    }

    #[test]
    fn sound_properties_and_permissions_load() {
        let m = Manifest::from_toml(
            "name='a'\nversion='0'\napi='0.3'\n[match]\ntype='Alerts'\n\
             [properties]\ntone={type='sound',default='fire 1'}\n\
             [permissions]\nsound=true\nbackground=true\n",
        )
        .unwrap();
        assert!(
            matches!(&m.properties["tone"], PropertySpec::Sound { default } if default == "fire 1")
        );
        assert!(m.permissions.sound && m.permissions.background && !m.permissions.publish);
    }

    #[test]
    fn rejects_empty_match_and_another_api() {
        let empty = Manifest::from_toml("name='e'\nversion='0'\napi='0.3'\n[match]\n");
        assert!(matches!(empty, Err(ManifestError::EmptyMatch)));
        // Before 1.0, only the same minor version: newer and older alike.
        for api in ["0.9", "0.2", "1.0"] {
            let other = Manifest::from_toml(&format!(
                "name='n'\nversion='0'\napi='{api}'\n[match]\ntype='X'\n"
            ));
            assert!(matches!(other, Err(ManifestError::Api { .. })), "{api}");
        }
    }

    #[test]
    fn a_plugin_may_ask_for_more_memory_up_to_a_cap() {
        let with = |limits: &str| {
            Manifest::from_toml(&format!(
                "name='g'\nversion='0'\napi='0.3'\ntab='Game'\n{limits}"
            ))
        };
        assert_eq!(with("").unwrap().limits.memory_mb, None);
        assert_eq!(
            with("[limits]\nmemory_mb=192\n").unwrap().limits.memory_mb,
            Some(192)
        );
        for bad in ["[limits]\nmemory_mb=0\n", "[limits]\nmemory_mb=4096\n"] {
            assert!(matches!(with(bad), Err(ManifestError::Memory)), "{bad}");
        }
        assert!(
            with("[limits]\ncpu=2\n").is_err(),
            "only memory, call time and storage"
        );
        assert_eq!(
            with("[limits]\ncall_ms=500\n").unwrap().limits.call_ms,
            Some(500)
        );
        for bad in ["[limits]\ncall_ms=0\n", "[limits]\ncall_ms=5000\n"] {
            assert!(matches!(with(bad), Err(ManifestError::CallTime)), "{bad}");
        }
        assert_eq!(
            with("[limits]\nstorage_kb=256\n")
                .unwrap()
                .limits
                .storage_kb,
            Some(256)
        );
        for bad in ["[limits]\nstorage_kb=0\n", "[limits]\nstorage_kb=2048\n"] {
            assert!(matches!(with(bad), Err(ManifestError::Storage)), "{bad}");
        }
    }

    #[test]
    fn a_tab_plugin_claims_a_tab_and_isnt_a_widget() {
        let m = Manifest::from_toml("name='doom'\nversion='0'\napi='0.3'\ntab='Doom'\n").unwrap();
        assert_eq!(m.tab.as_deref(), Some("Doom"));
        assert!(!m.shows_topics() && m.match_rules.type_tag.is_none());
        let both = Manifest::from_toml(
            "name='d'\nversion='0'\napi='0.3'\ntab='Doom'\n[match]\ntype='X'\n",
        );
        assert!(matches!(both, Err(ManifestError::TabAndMatch)));
        let blank = Manifest::from_toml("name='d'\nversion='0'\napi='0.3'\ntab=' '\n");
        assert!(matches!(blank, Err(ManifestError::EmptyTab)));
        // Holding the mouse is for a tab plugin only.
        let game = Manifest::from_toml(
            "name='d'\nversion='0'\napi='0.3'\ntab='Doom'\ncapture_mouse=true\n",
        )
        .unwrap();
        assert!(game.capture_mouse);
        let widget = Manifest::from_toml(
            "name='w'\nversion='0'\napi='0.3'\ncapture_mouse=true\n[match]\ntype='X'\n",
        );
        assert!(matches!(widget, Err(ManifestError::CaptureNeedsTab)));
    }
}
