//! What kind of value each widget setting takes: `period` a number,
//! `show_legend` true or false. A setting of another kind does nothing, as
//! its widget uses the default, so the check
//! ([`crate::checkout_check`]) says so.
//!
//! In tests, the helpers in [`props`](super::shared::props) compare each
//! setting they read with this table, so it can't disagree with the widgets.
//!
//! Written by Claude.

use serde_json::Value as Json;

/// What a setting's value has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    /// `true` or `false`.
    Flag,
    /// Any number.
    Number,
    /// A number with no fraction, 0 or more.
    Whole,
    /// A color as a 32-bit ARGB number.
    Color,
    /// Text.
    Text,
    /// A list.
    List,
    /// An object, with keys of its own.
    Object,
}

use SettingKind::{Color, Flag, List, Number, Object, Text, Whole};

/// Every setting in the catalog ([`super::catalog`]), by its kind.
const KINDS: [(SettingKind, &[&str]); 7] = [
    (
        Flag,
        &[
            "all_groups",
            "allow_control",
            "autoscale",
            "autoscale_keep_range",
            "click_target",
            "clockwise",
            "copy_button",
            "counter_clockwise_positive",
            "deck_tint",
            "dividers",
            "editable",
            "fit_text",
            "font_bold",
            "font_italic",
            "gradient",
            "grid_lines",
            "hidden",
            "inverted",
            "keys",
            "label_inside",
            "may_overlap",
            "pinned",
            "publish_all",
            "pulse",
            "same_scale",
            "shared_on",
            "show_alliance",
            "show_connections",
            "show_event",
            "show_game_data",
            "show_graph",
            "show_hover",
            "show_icon",
            "show_labels",
            "show_legend",
            "show_match",
            "show_name",
            "show_op_mode",
            "show_other_objects",
            "show_pause",
            "show_pointer",
            "show_rate",
            "show_replay",
            "show_robot_rotation",
            "show_state",
            "show_station",
            "show_stats",
            "show_tags",
            "show_text",
            "show_ticks",
            "show_trajectories",
            "show_unit",
            "show_value",
            "sort_options",
            "sound",
            "stripe_columns",
            "stripe_rows",
            "tap_low_rate",
            "text_backing",
            "title_bold",
            "title_italic",
            "use_shared",
            "wrap_value",
        ],
    ),
    (
        Number,
        &[
            "color_above",
            "color_below",
            "compression",
            "deck_hold_ms",
            "divisions",
            "end_angle",
            "field_rotation",
            "font_size",
            "fps",
            "history_kept",
            "line_width",
            "low_below",
            "low_fps",
            "max_distance",
            "max_speed",
            "max_spin",
            "max_value",
            "mid_value",
            "min_value",
            "number_of_labels",
            "period",
            "pulse_seconds",
            "red_start_time",
            "robot_length",
            "robot_width",
            "rotation_turns",
            "rows",
            "start_angle",
            "stats_window",
            "step",
            "thickness",
            "time_displayed",
            "title_font_size",
            "trail_time",
            "volume",
            "warn_below",
            "x_max",
            "x_min",
            "y_max",
            "y_min",
            "yellow_start_time",
            "z",
        ],
    ),
    (Whole, &["decimal_places", "int_digits"]),
    (
        Color,
        &[
            "background_color",
            "background_default",
            "border_default",
            "color",
            "false_color",
            "false_image_tint",
            "false_text_color",
            "fill_color",
            "font_color",
            "high_color",
            "icon_tint",
            "low_color",
            "mid_color",
            "robot_color",
            "stripe_color",
            "tint_default",
            "title_color",
            "trail_color",
            "true_color",
            "true_image_tint",
            "true_text_color",
        ],
    ),
    (
        Text,
        &[
            "angle_unit",
            "color_by",
            "command_label",
            "data_type",
            "enum_display",
            "enum_source",
            "false_icon",
            "false_image",
            "false_text",
            "field",
            "field_game",
            "fit",
            "font_family",
            "heading_topic",
            "icon",
            "int_format",
            "label_position",
            "min_level",
            "options_topic",
            "orientation",
            "origin",
            "rotation_unit",
            "setpoint_topic",
            "sound_autonomous",
            "sound_disabled",
            "sound_ds_lost",
            "sound_estop",
            "sound_fms_lost",
            "sound_robot_connected",
            "sound_robot_lost",
            "sound_teleop",
            "sound_test",
            "speeds_setpoint_topic",
            "speeds_topic",
            "stream_type",
            "target_topic",
            "text_position",
            "time_display_mode",
            "title_font_family",
            "title_place",
            "tone",
            "topic",
            "true_icon",
            "true_image",
            "true_text",
            "unit",
            "view_name",
            "view_topic",
            "zero_at",
        ],
    ),
    (
        List,
        &[
            "attachments",
            "background_rules",
            "border_rules",
            "enum_values",
            "layers",
            "pairs",
            "resolution",
            "series",
            "switches_between",
            "tint_rules",
            "views",
        ],
    ),
    (
        Object,
        &[
            "convert",
            "deck_action",
            "deck_long_action",
            "shared",
            "struct_meta",
        ],
    ),
];

/// The kind of value setting `key` takes; `None` if raptaboard has no such
/// setting, or it's inside another.
///
/// ```
/// use raptaboard::widgets::setting_kinds::{SettingKind, kind_of};
/// assert_eq!(kind_of("period"), Some(SettingKind::Number));
/// assert_eq!(kind_of("perid"), None);
/// ```
pub fn kind_of(key: &str) -> Option<SettingKind> {
    let row = KINDS.iter().find(|(_, keys)| keys.contains(&key));
    row.map(|(kind, _)| *kind)
}

impl SettingKind {
    /// Whether `value` is of this kind. `null` always is, as it's the same
    /// as leaving the setting out.
    ///
    /// ```
    /// use raptaboard::widgets::setting_kinds::SettingKind;
    /// assert!(SettingKind::Number.fits(&0.06.into()));
    /// assert!(!SettingKind::Number.fits(&"fast".into()));
    /// ```
    pub fn fits(self, value: &Json) -> bool {
        value.is_null()
            || match self {
                Flag => value.is_boolean(),
                Number => value.is_number(),
                Whole => value.is_u64(),
                Color => value.as_u64().is_some_and(|n| u32::try_from(n).is_ok()),
                Text => value.is_string(),
                List => value.is_array(),
                Object => value.is_object(),
            }
    }

    /// In words, after "has to be".
    pub fn words(self) -> &'static str {
        match self {
            Flag => "true or false",
            Number => "a number",
            Whole => "a whole number, 0 or more",
            Color => "a color as a number, such as 4283215696",
            Text => "text",
            List => "a list",
            Object => "an object",
        }
    }
}

/// In tests, fails if a widget reads setting `key` as another kind than the
/// table says.
#[cfg(test)]
pub(super) fn read_as(key: &str, kind: SettingKind) {
    if let Some(ours) = kind_of(key) {
        assert_eq!(ours, kind, "{key:?} is read as another kind than KINDS has");
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::widgets::catalog::catalog;
    use raptaboard_layout::ElasticLayout;
    use std::collections::BTreeSet;

    #[test]
    fn every_setting_in_the_catalog_has_one_kind() {
        let catalog = catalog();
        let mut keys = BTreeSet::new();
        let mut add = |list: &Json| {
            let list = list.as_array().unwrap().iter();
            keys.extend(list.map(|k| k.as_str().unwrap().to_owned()));
        };
        add(&catalog["common_settings"]);
        add(&catalog["deck"]["settings"]);
        for kind in ["widgets", "containers"] {
            for each in catalog[kind].as_array().unwrap() {
                add(&each["settings"]);
            }
        }
        let ours: Vec<&str> = KINDS.iter().flat_map(|(_, keys)| *keys).copied().collect();
        let set: BTreeSet<String> = ours.iter().map(|k| (*k).to_owned()).collect();
        assert_eq!(set, keys);
        assert_eq!(set.len(), ours.len(), "one is in it twice");
    }

    #[test]
    fn real_layouts_have_the_right_kinds() {
        let ours = include_str!("../../../../layouts/robot2027_sim.json");
        let elastics = include_str!("../../../layout/tests/data/elastic_sample.json");
        for layout in [ours, elastics] {
            let layout = ElasticLayout::from_json(layout).unwrap();
            let groups = layout.tabs.iter().flat_map(|t| &t.grid_layout.layouts);
            let settings = layout.widgets().map(|w| &w.properties);
            for (key, value) in settings.chain(groups.map(|l| &l.properties)).flatten() {
                if let Some(kind) = kind_of(key) {
                    assert!(kind.fits(value), "{key}: {value} isn't {}", kind.words());
                }
            }
        }
    }
}
