//! What every widget is called, which topics it shows and which settings it
//! has, as JSON: `raptaboard-cli widgets --json`. Programs that write layouts,
//! such as robot code building its own pages (`docs/checklists.md`), check
//! against it, so a misspelled setting is caught there and not ignored here.
//!
//! It's made from the widgets themselves ([`TYPES`]), so it can't fall behind.
//!
//! Written by Claude.

use serde_json::{Value as Json, json};

use super::shared::{border, card, props, text_style};
use super::{TYPES, group, list_layout};
use crate::deck::{action, model, tint};

/// The NetworkTables types asked about: every single type, and the structs
/// raptaboard's own widgets are for.
const NT_TYPES: [&str; 34] = [
    "boolean",
    "int",
    "float",
    "double",
    "string",
    "boolean[]",
    "int[]",
    "float[]",
    "double[]",
    "string[]",
    "struct:Pose2d",
    "struct:Pose2d[]",
    "struct:Pose3d",
    "struct:Pose3d[]",
    "struct:Transform2d",
    "struct:Transform3d",
    "struct:Translation2d",
    "struct:Translation2d[]",
    "struct:Translation3d",
    "struct:Translation3d[]",
    "struct:Rotation2d",
    "struct:Rotation3d",
    "struct:Quaternion",
    "struct:ChassisSpeeds",
    "struct:ChassisVelocities",
    "struct:SwerveModuleState[]",
    "struct:SwerveModuleVelocity[]",
    "struct:SwerveModulePosition[]",
    "struct:Color",
    "struct:Color[]",
    "struct:Color8Bit",
    "struct:Color8Bit[]",
    ANY_STRUCT,
    ANY_STRUCT_ARRAY,
];
/// Stands for every struct, a team's own included.
const ANY_STRUCT: &str = "struct:*";
/// Stands for an array of any struct.
const ANY_STRUCT_ARRAY: &str = "struct:*[]";

/// The settings every widget has.
fn common() -> Vec<&'static str> {
    let mut keys = vec!["topic", "data_type", "struct_meta", props::PERIOD];
    keys.extend(text_style::TITLE_KEYS);
    keys.push(card::TITLE_PLACE);
    keys.extend(border::KEYS);
    keys.extend(PLACING);
    keys.push(group::USE_SHARED);
    keys.push(list_layout::HIDDEN);
    keys
}

/// How a widget or container is placed among others.
const PLACING: [&str; 3] = [
    crate::grid::PINNED,
    raptaboard_layout::overlap::MAY_OVERLAP,
    raptaboard_layout::overlap::Z,
];

/// A List Layout's own settings.
const LIST_SETTINGS: [&str; 5] = [
    list_layout::LABEL_POSITION,
    list_layout::LABEL_INSIDE,
    list_layout::DIVIDERS,
    group::SHARED,
    group::SHARED_ON,
];
/// A Group's own settings.
const GROUP_SETTINGS: [&str; 5] = [
    group::ROWS,
    group::GRID_LINES,
    group::KEYS,
    group::SHARED,
    group::SHARED_ON,
];

/// The catalog.
///
/// ```
/// let catalog = raptaboard::widgets::catalog::catalog();
/// let widgets = catalog["widgets"].as_array().unwrap();
/// let gauge = widgets.iter().find(|w| w["name"] == "Radial Gauge").unwrap();
/// assert!(gauge["settings"].as_array().unwrap().contains(&"max_value".into()));
/// assert!(gauge["topic_types"].as_array().unwrap().contains(&"double".into()));
/// ```
pub fn catalog() -> Json {
    let widgets: Vec<Json> = TYPES
        .iter()
        .map(|ty| {
            let mut settings: Vec<&str> = ty.setting_keys().to_vec();
            settings.extend(ty.kept_keys());
            settings.sort_unstable();
            settings.dedup();
            let shown: Vec<&str> = NT_TYPES.into_iter().filter(|t| ty.shows(t)).collect();
            json!({
                "name": ty.names()[0],
                "also": ty.names()[1..],
                "needs_topic": ty.bound(),
                "topic_types": shown,
                "table_types": ty.table_types(),
                "settings": settings,
            })
        })
        .collect();
    let decks: Vec<Json> = model::MODELS
        .iter()
        .map(|m| json!({"model": m.id, "name": m.name, "columns": m.columns, "rows": m.rows}))
        .collect();
    json!({
        "raptaboard": env!("CARGO_PKG_VERSION"),
        "common_settings": common(),
        "widgets": widgets,
        "containers": [
            {"name": list_layout::TYPE_NAME, "settings": LIST_SETTINGS},
            {"name": group::TYPE_NAME, "settings": GROUP_SETTINGS},
        ],
        "deck": {
            "models": decks,
            "actions": action::Kind::NAMES,
            "settings": [action::DECK_ACTION, action::DECK_LONG_ACTION, action::DECK_HOLD_MS, tint::KEY_TINT],
        },
    })
}

/// The catalog to read in a terminal: a line for each widget.
pub fn listing() -> String {
    let catalog = catalog();
    let words = |v: &Json| -> String {
        let words = v.as_array().into_iter().flatten().filter_map(Json::as_str);
        words.collect::<Vec<_>>().join(", ")
    };
    let mut out = String::new();
    for w in catalog["widgets"].as_array().into_iter().flatten() {
        let settings = match words(&w["settings"]) {
            none if none.is_empty() => "no settings of its own".to_owned(),
            some => some,
        };
        out += &format!("{}: {settings}\n", w["name"].as_str().unwrap_or_default());
    }
    out + &format!("Every widget: {}\n", words(&catalog["common_settings"]))
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use raptaboard_layout::ElasticLayout;
    use std::collections::BTreeSet;

    fn strings(v: &Json) -> BTreeSet<String> {
        let all = v.as_array().expect("a list").iter();
        all.map(|s| s.as_str().expect("text").to_owned()).collect()
    }

    /// The settings `name` can have on a tab or a deck.
    fn settings_of(catalog: &Json, name: &str) -> BTreeSet<String> {
        let all = ["widgets", "containers"].map(|k| catalog[k].as_array().unwrap());
        let mut entries = all.into_iter().flatten();
        let entry = entries
            .find(|w| {
                w["name"] == name || (w["also"].is_array() && strings(&w["also"]).contains(name))
            })
            .unwrap_or_else(|| panic!("{name} isn't in the catalog"));
        let mut keys = strings(&entry["settings"]);
        keys.extend(strings(&catalog["common_settings"]));
        keys.extend(strings(&catalog["deck"]["settings"]));
        keys
    }

    #[test]
    fn every_setting_in_the_sim_layout_is_in_the_catalog() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../layouts/robot2027_sim.json"
        );
        let layout = ElasticLayout::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let catalog = catalog();
        let mut missing = BTreeSet::new();
        let mut check = |name: &str, props: &serde_json::Map<String, Json>| {
            let known = settings_of(&catalog, name);
            for key in props.keys().filter(|k| !known.contains(*k)) {
                missing.insert(format!("{name}: {key}"));
            }
        };
        for tab in &layout.tabs {
            for w in &tab.grid_layout.containers {
                check(&w.widget_type, &w.properties);
            }
            for l in &tab.grid_layout.layouts {
                check(&l.layout_type, &l.properties);
                for w in &l.children {
                    check(&w.widget_type, &w.properties);
                }
            }
        }
        assert!(missing.is_empty(), "not in the catalog: {missing:#?}");
    }

    #[test]
    fn every_setting_in_the_spec_is_in_the_catalog() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/spec.md");
        let spec = std::fs::read_to_string(path).unwrap();
        let catalog = catalog();
        let mut known = strings(&catalog["common_settings"]);
        known.extend(strings(&catalog["deck"]["settings"]));
        for w in ["widgets", "containers"].map(|k| catalog[k].as_array().unwrap()) {
            w.iter().for_each(|w| known.extend(strings(&w["settings"])));
        }
        let table = spec.split("### raptaboard widget settings").nth(1).unwrap();
        let table = table.split("**Showing another unit**").next().unwrap();
        let rows = table.lines().filter(|l| l.starts_with("| `"));
        let keys: Vec<&str> = rows
            .filter_map(|l| l.split('|').nth(1))
            // "`fps`, `resolution` (Elastic; older `visibleTime`)": not the note.
            .flat_map(|cell| {
                cell.split(" (")
                    .next()
                    .unwrap()
                    .split('`')
                    .skip(1)
                    .step_by(2)
            })
            .collect();
        assert!(keys.len() > 100, "the table wasn't read: {}", keys.len());
        let missing: BTreeSet<&str> = keys.into_iter().filter(|k| !known.contains(*k)).collect();
        assert!(missing.is_empty(), "not in the catalog: {missing:#?}");
    }

    #[test]
    fn a_widget_that_converts_units_lists_the_settings_for_it() {
        let catalog = catalog();
        for ty in TYPES.iter().filter(|t| t.converts()) {
            let keys = settings_of(&catalog, ty.names()[0]);
            assert!(
                keys.contains("convert") && keys.contains("unit"),
                "{}",
                ty.names()[0]
            );
        }
    }

    #[test]
    fn widgets_say_what_they_show() {
        let catalog = catalog();
        let of = |name: &str| {
            let all = catalog["widgets"].as_array().unwrap();
            all.iter().find(|w| w["name"] == name).unwrap().clone()
        };
        assert!(strings(&of("Struct")["topic_types"]).contains(ANY_STRUCT));
        let table = strings(&of("Table")["topic_types"]).clone();
        assert!(table.contains(ANY_STRUCT_ARRAY) && !table.contains(ANY_STRUCT));
        assert!(!strings(&of("Radial Gauge")["topic_types"]).contains("string"));
        assert_eq!(of("Label")["needs_topic"], false);
        assert!(!strings(&of("PIDController")["table_types"]).is_empty());
        assert_eq!(catalog["deck"]["models"][0]["columns"], 5);
    }

    #[test]
    fn the_listing_has_a_line_for_each_widget() {
        let text = listing();
        assert_eq!(text.lines().count(), TYPES.len() + 1);
        assert!(text.contains("Toggle Switch: no settings of its own"));
    }
}
