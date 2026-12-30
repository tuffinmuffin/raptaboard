//! Settings many widgets share: update period, text size and colors, and
//! reading and writing a widget's `properties`.
//!
//! Settings live in each widget's `properties` object in the layout file.
//! Readers here never fail: a missing, wrong-typed or out-of-range value
//! gives the default or the nearest allowed value.

use eframe::egui::{self, Color32};
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

#[cfg(test)]
use crate::widgets::setting_kinds;

/// Update period in seconds (Elastic).
pub const PERIOD: &str = "period";
/// The NT type of the value shown, such as `"double"` (Elastic).
pub const DATA_TYPE: &str = "data_type";
/// Value text size in points (raptaboard).
pub const FONT_SIZE: &str = "font_size";
/// Values can be changed from the widget (raptaboard's). Off, a widget
/// that writes only shows its value: a Text Display is off unless set, the
/// choosers and enum widgets are on unless set.
pub const EDITABLE: &str = "editable";

/// Elastic's default widget update period, in seconds.
pub const DEFAULT_PERIOD_S: f64 = 0.06;
/// The shortest update period used, in seconds. A saved period of 0 would
/// ask for every change, so shorter ones are raised to this.
pub const MIN_PERIOD_S: f64 = 0.01;
/// The longest update period the settings dialog offers, in seconds.
pub const MAX_PERIOD_S: f64 = 5.0;
/// The longest update period used, in seconds, for one set in a file or by
/// robot code: an hour. A number too large for a time would stop raptaboard.
pub const LONGEST_PERIOD_S: f64 = 3600.0;

/// Size of value text when `font_size` isn't set, in points.
pub const DEFAULT_FONT_SIZE: f32 = 16.0;
/// The smallest `font_size` used, in points.
pub const MIN_FONT_SIZE: f32 = 8.0;
/// The largest `font_size` used, in points.
pub const MAX_FONT_SIZE: f32 = 96.0;

/// Set the property `key` to `value`, or remove it if `value` is `None`.
///
/// ```
/// use raptaboard::widgets::shared::props::set_property;
/// let mut props = serde_json::Map::new();
/// set_property(&mut props, "font_size", Some(20.0.into()));
/// assert_eq!(props["font_size"], 20.0);
/// set_property(&mut props, "font_size", None);
/// assert!(props.is_empty());
/// ```
pub fn set_property(props: &mut Map<String, Json>, key: &str, value: Option<Json>) {
    match value {
        Some(value) => {
            props.insert(key.to_owned(), value);
        }
        None => {
            props.remove(key);
        }
    }
}

/// How often `widget` updates, in seconds: its `period`, or its type's
/// default ([`WidgetType::default_period`]; [`DEFAULT_PERIOD_S`] for most)
/// if not set, from [`MIN_PERIOD_S`] to [`LONGEST_PERIOD_S`].
///
/// [`WidgetType::default_period`]: crate::widgets::WidgetType::default_period
///
/// ```
/// use raptaboard::widgets::for_topic;
/// use raptaboard::widgets::shared::props::period_s;
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 0.0, y: 0.0, width: 128.0, height: 128.0 };
/// let mut w = for_topic("/Sine", "double", None, at).unwrap();
/// assert_eq!(period_s(&w), 0.06);
/// w.properties.insert("period".into(), 0.0.into());
/// assert_eq!(period_s(&w), 0.01);
/// ```
pub fn period_s(widget: &WidgetContainer) -> f64 {
    let default =
        crate::widgets::find(&widget.widget_type).map_or(DEFAULT_PERIOD_S, |t| t.default_period());
    let period = widget.period().unwrap_or(default);
    if period.is_finite() {
        period.clamp(MIN_PERIOD_S, LONGEST_PERIOD_S)
    } else {
        default
    }
}

/// The `font_size` setting in points, kept between [`MIN_FONT_SIZE`] and
/// [`MAX_FONT_SIZE`]; [`DEFAULT_FONT_SIZE`] if not set.
///
/// ```
/// use raptaboard::widgets::shared::props::{font_size, DEFAULT_FONT_SIZE};
/// let props = serde_json::json!({"font_size": 30.0});
/// assert_eq!(font_size(props.as_object().unwrap()), 30.0);
/// assert_eq!(font_size(&serde_json::Map::new()), DEFAULT_FONT_SIZE);
/// ```
pub fn font_size(props: &Map<String, Json>) -> f32 {
    props
        .get(FONT_SIZE)
        .and_then(Json::as_f64)
        .filter(|f| f.is_finite())
        .map_or(DEFAULT_FONT_SIZE, |f| {
            (f as f32).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
        })
}

/// The `font_size` setting, if one is set (`None` for widgets that fit
/// their text when it isn't).
pub fn font_size_set(props: &Map<String, Json>) -> Option<f32> {
    props.contains_key(FONT_SIZE).then(|| font_size(props))
}

/// The "Text size" row of the settings dialog, for `font_size`.
pub fn text_size_row(ui: &mut egui::Ui, props: &mut Map<String, Json>) {
    let name = ui.label("Text size").id;
    ui.horizontal(|ui| {
        if is_controlled(ui, FONT_SIZE) {
            ui.disable();
        }
        let mut size = font_size(props);
        if ui
            .add(
                egui::DragValue::new(&mut size)
                    .range(MIN_FONT_SIZE..=MAX_FONT_SIZE)
                    .speed(0.5)
                    .fixed_decimals(0)
                    .suffix(" pt"),
            )
            .labelled_by(name)
            .changed()
        {
            let value = (size != DEFAULT_FONT_SIZE).then(|| f64::from(size).into());
            set_property(props, FONT_SIZE, value);
        }
        if ui
            .add_enabled(props.contains_key(FONT_SIZE), egui::Button::new("Reset"))
            .clicked()
        {
            set_property(props, FONT_SIZE, None);
        }
    });
    ui.end_row();
}

/// Name a control `name` for screen readers (and tests), for one sharing
/// its row's label with others (a layer's kind and its topic).
pub fn name_control(response: &egui::Response, role: egui::accesskit::Role, name: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(role, response.enabled(), name));
}

/// What a greyed-out setting says on hover: a group or list sets it.
pub const SET_BY_SHARED: &str =
    "Set by its group or list; untick \"Use the shared settings\" to set it here";

fn controlled_id() -> egui::Id {
    egui::Id::unique("raptaboard settings set by a group")
}

/// Say which settings the settings dialog being drawn shows greyed out,
/// as a group or list sets them ([`is_controlled`]); `&[]` for none. Set
/// around drawing one widget's settings.
pub fn set_controlled(ctx: &egui::Context, keys: &[&str]) {
    let keys: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
    ctx.data_mut(|d| d.insert_temp(controlled_id(), keys));
}

/// Whether the settings dialog being drawn shows `key` greyed out
/// ([`set_controlled`]).
pub fn is_controlled(ui: &egui::Ui, key: &str) -> bool {
    ui.ctx().data(|d| {
        d.get_temp::<Vec<String>>(controlled_id())
            .is_some_and(|keys| keys.iter().any(|k| k == key))
    })
}

/// A number setting, or `default` if it's not set or not a number.
///
/// ```
/// use raptaboard::widgets::shared::props::number;
/// let props = serde_json::json!({"max_value": 13});
/// let props = props.as_object().unwrap();
/// assert_eq!(number(props, "max_value", 1.0), 13.0);
/// assert_eq!(number(props, "min_value", -1.0), -1.0);
/// ```
pub fn number(props: &Map<String, Json>, key: &str, default: f64) -> f64 {
    #[cfg(test)]
    setting_kinds::read_as(key, setting_kinds::SettingKind::Number);
    props
        .get(key)
        .and_then(Json::as_f64)
        .filter(|n| n.is_finite())
        .unwrap_or(default)
}

/// A yes/no setting, or `default` if it's not set or not a boolean.
pub fn flag(props: &Map<String, Json>, key: &str, default: bool) -> bool {
    #[cfg(test)]
    setting_kinds::read_as(key, setting_kinds::SettingKind::Flag);
    props.get(key).and_then(Json::as_bool).unwrap_or(default)
}

/// A text setting, or `default` if it's not set or not text.
pub fn text<'a>(props: &'a Map<String, Json>, key: &str, default: &'a str) -> &'a str {
    #[cfg(test)]
    setting_kinds::read_as(key, setting_kinds::SettingKind::Text);
    props.get(key).and_then(Json::as_str).unwrap_or(default)
}

/// A settings dialog row editing a number setting. Back at `default`, the
/// setting is removed. `range` limits what can be typed.
pub fn number_row(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    label: &str,
    key: &str,
    default: f64,
    range: std::ops::RangeInclusive<f64>,
) {
    let name = ui.label(label).id;
    let mut value = number(props, key, default);
    if ui
        .add(egui::DragValue::new(&mut value).range(range).speed(0.1))
        .labelled_by(name)
        .changed()
    {
        set_property(props, key, (value != default).then(|| value.into()));
    }
    ui.end_row();
}

/// A settings dialog row editing a whole-number setting, saved as an
/// integer. Back at `default`, the setting is removed.
pub fn whole_row(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    label: &str,
    key: &str,
    default: i64,
    range: std::ops::RangeInclusive<i64>,
) {
    let name = ui.label(label).id;
    let mut value = number(props, key, default as f64).round() as i64;
    if ui
        .add(egui::DragValue::new(&mut value).range(range))
        .labelled_by(name)
        .changed()
    {
        set_property(props, key, (value != default).then(|| value.into()));
    }
    ui.end_row();
}

/// A settings dialog row with a checkbox for a yes/no setting. Back at
/// `default`, the setting is removed.
pub fn flag_row(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    label: &str,
    text: &str,
    key: &str,
    default: bool,
) {
    ui.label(label);
    let mut on = flag(props, key, default);
    if ui.checkbox(&mut on, text).changed() {
        set_property(props, key, (on != default).then(|| on.into()));
    }
    ui.end_row();
}

/// A settings dialog row choosing one of `choices` for a text setting.
/// Back at `default`, the setting is removed.
pub fn choice_row(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    label: &str,
    key: &str,
    default: &str,
    choices: &[&str],
) {
    let name = ui.label(label).id;
    let current = text(props, key, default).to_owned();
    let mut picked = current.clone();
    egui::ComboBox::from_id_salt(key)
        .selected_text(&picked)
        .show_ui(ui, |ui| {
            for choice in choices {
                ui.selectable_value(&mut picked, (*choice).to_owned(), *choice);
            }
        })
        .response
        .labelled_by(name);
    if picked != current {
        set_property(props, key, (picked != default).then(|| picked.into()));
    }
    ui.end_row();
}

/// A topic picker: one of the server's `topics` (name, NT type) of the
/// types `fits` says, or none (an empty `topic`). Returns whether it
/// changed. `label` is its row label's id (its name for screen readers);
/// `id` tells pickers in one dialog apart.
pub fn topic_picker(
    ui: &mut egui::Ui,
    label: egui::Id,
    id: impl std::hash::Hash + std::fmt::Debug,
    topic: &mut String,
    topics: &[(String, String)],
    fits: impl Fn(&str) -> bool,
) -> bool {
    let mut changed = false;
    let shown = if topic.is_empty() {
        "(none)"
    } else {
        topic.as_str()
    };
    let list_id = ui.make_persistent_id(&id);
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(220.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            if ui.selectable_label(topic.is_empty(), "(none)").clicked() {
                topic.clear();
                changed = true;
                ui.close();
            }
            if let Some((name, _)) = topic_list(ui, list_id, topics, &fits, topic) {
                *topic = name.clone();
                changed = true;
                ui.close();
            }
        })
        .response
        .labelled_by(label);
    changed
}

/// The most rows a topic list shows before scrolling, in points high.
const TOPIC_LIST_HEIGHT: f32 = 300.0;

/// The inside of a topic picker's drop-down or menu: a "Filter topics" box,
/// focused when it opens, and the server's `topics` (name, NT type) of the
/// types `fits` says whose names match it (`tree::matches_filter`, as the
/// tree's filter does), sorted, the `current` one selected. Returns the one
/// clicked, or the first match on Enter; the caller closes the popup then.
/// `id` keeps the filter's text between frames. A popup holding it closes
/// on clicks outside only (`PopupCloseBehavior::CloseOnClickOutside`), so a
/// click in the box doesn't close it.
pub fn topic_list<'t>(
    ui: &mut egui::Ui,
    id: egui::Id,
    topics: &'t [(String, String)],
    fits: impl Fn(&str) -> bool,
    current: &str,
) -> Option<&'t (String, String)> {
    let filter_id = id.with("topic_filter");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let typed = ui.add(
        egui::TextEdit::singleline(&mut filter)
            .hint_text("Filter topics")
            .desired_width(f32::INFINITY),
    );
    name_control(&typed, egui::accesskit::Role::SearchInput, "Filter topics");
    // Enter in the box picks the first match. (The box gives up its focus
    // on Enter, but still had it when this frame began.)
    let enter =
        (typed.has_focus() || typed.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if !enter && ui.memory(|m| m.focused().is_none()) {
        typed.request_focus();
    }
    let fitting: Vec<&(String, String)> = topics.iter().filter(|(_, ty)| fits(ty)).collect();
    let row_text = |(name, ty): &(String, String)| format!("{name}  ({ty})");
    // The list keeps the size the whole list needs (at most
    // TOPIC_LIST_HEIGHT high, then scrolling) while filtered: a popup keeps
    // the size it had, so a list that shrank with the filter stayed small
    // when the filter was cleared.
    let spacing = ui.spacing().clone();
    let row_height = spacing.interact_size.y + spacing.item_spacing.y;
    let height = (fitting.len().max(1) as f32 * row_height).min(TOPIC_LIST_HEIGHT);
    let widest = fitting
        .iter()
        .map(|t| {
            egui::WidgetText::from(row_text(t))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Button,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max);
    ui.set_min_width(widest + 2.0 * spacing.button_padding.x + spacing.scroll.bar_width + 8.0);
    let mut shown: Vec<&(String, String)> = fitting
        .into_iter()
        .filter(|(name, _)| crate::tree::matches_filter(name, &filter))
        .collect();
    shown.sort();
    let mut picked = enter.then(|| shown.first().copied()).flatten();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(height)
        .show(ui, |ui| {
            if shown.is_empty() {
                ui.weak("No topics match");
            }
            for entry in &shown {
                if ui
                    .selectable_label(current == entry.0, row_text(entry))
                    .clicked()
                {
                    picked = Some(entry);
                }
            }
        });
    if picked.is_some() {
        filter.clear();
    }
    ui.data_mut(|d| d.insert_temp(filter_id, filter));
    picked
}

/// A button `text` opening a menu of the server's `topics` with a filter
/// box ([`topic_list`]), for a topic typed in a box beside it. Returns the
/// topic picked. `hover` is the button's tooltip.
pub fn topic_menu(
    ui: &mut egui::Ui,
    text: &str,
    hover: &str,
    topics: &[(String, String)],
    current: &str,
) -> Option<String> {
    let config = egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (button, inner) = egui::containers::menu::MenuButton::new(text)
        .config(config)
        .ui(ui, |ui| {
            ui.set_max_width(400.0);
            let picked =
                topic_list(ui, ui.scope_id(), topics, |_| true, current).map(|(n, _)| n.clone());
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    button.on_hover_text(hover);
    inner.and_then(|i| i.inner)
}

/// Read a color saved by Elastic: a 32-bit ARGB number, such as
/// `4283215696` (`0xFF4CAF50`, green).
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::widgets::shared::props::color_property;
/// let props = serde_json::json!({"true_color": 4283215696u32});
/// let props = props.as_object().unwrap();
/// assert_eq!(color_property(props, "true_color"), Some(Color32::from_rgb(0x4C, 0xAF, 0x50)));
/// assert_eq!(color_property(props, "false_color"), None);
/// ```
pub fn color_property(props: &Map<String, Json>, key: &str) -> Option<Color32> {
    #[cfg(test)]
    setting_kinds::read_as(key, setting_kinds::SettingKind::Color);
    let argb = u32::try_from(props.get(key)?.as_u64()?).ok()?;
    let [a, r, g, b] = argb.to_be_bytes();
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

/// A color as Elastic saves it: a 32-bit ARGB number. The opposite of
/// [`color_property`].
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::widgets::shared::props::color_json;
/// assert_eq!(color_json(Color32::from_rgb(0x4C, 0xAF, 0x50)), serde_json::json!(4283215696u32));
/// ```
pub fn color_json(color: Color32) -> Json {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    u32::from_be_bytes([a, r, g, b]).into()
}

/// A settings dialog row with a color button for `key` and a Reset button
/// that removes it, so `default` is used again.
pub fn color_row(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    label: &str,
    key: &str,
    default: Color32,
) {
    ui.label(label);
    ui.horizontal(|ui| {
        let mut color = color_property(props, key).unwrap_or(default);
        let picked = egui::color_picker::color_edit_button_srgba(
            ui,
            &mut color,
            egui::color_picker::Alpha::Opaque,
        )
        .changed();
        if picked {
            set_property(props, key, Some(color_json(color)));
        }
        let custom = color_property(props, key).is_some_and(|c| c != default);
        if ui.add_enabled(custom, egui::Button::new("Reset")).clicked() {
            set_property(props, key, None);
        }
    });
    ui.end_row();
}

/// Like [`color_row`], with a Clear button too: the color made fully
/// see-through (alpha 0, an ARGB of 0 as Elastic saves it), so the card's
/// own background shows, dark or light.
pub fn color_row_clearable(
    ui: &mut egui::Ui,
    props: &mut Map<String, Json>,
    label: &str,
    key: &str,
    default: Color32,
) {
    ui.label(label);
    ui.horizontal(|ui| {
        let mut color = color_property(props, key).unwrap_or(default);
        let picked = egui::color_picker::color_edit_button_srgba(
            ui,
            &mut color,
            egui::color_picker::Alpha::Opaque,
        )
        .changed();
        if picked {
            set_property(props, key, Some(color_json(color)));
        }
        let custom = color_property(props, key).is_some_and(|c| c != default);
        if ui.add_enabled(custom, egui::Button::new("Reset")).clicked() {
            set_property(props, key, None);
        }
        let clear = color_property(props, key).is_some_and(|c| c.a() == 0);
        if ui
            .add_enabled(!clear, egui::Button::new("Clear"))
            .on_hover_text("No color: the card's own background shows")
            .clicked()
        {
            set_property(props, key, Some(color_json(Color32::TRANSPARENT)));
        }
    });
    ui.end_row();
}

/// Black or white, whichever is easier to read on `background`.
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::widgets::shared::props::text_color_on;
/// assert_eq!(text_color_on(Color32::YELLOW), Color32::BLACK);
/// assert_eq!(text_color_on(Color32::from_rgb(0x8B, 0x00, 0x00)), Color32::WHITE);
/// ```
pub fn text_color_on(background: Color32) -> Color32 {
    // Relative luminance from sRGB, roughly: green looks brightest.
    let [r, g, b, _] = background.to_srgba_unmultiplied();
    let luminance = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
    if luminance > 150.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// The "Editable" settings row, for [`EDITABLE`], with `hover` saying what
/// it means for this widget. Back at `default`, the setting is removed.
pub fn editable_row(ui: &mut egui::Ui, props: &mut Map<String, Json>, default: bool, hover: &str) {
    ui.label("Editable").on_hover_text(hover);
    let mut on = flag(props, EDITABLE, default);
    if ui.checkbox(&mut on, "").on_hover_text(hover).changed() {
        set_property(props, EDITABLE, (on != default).then(|| on.into()));
    }
    ui.end_row();
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn props(json: Json) -> Map<String, Json> {
        json.as_object().unwrap().clone()
    }

    #[test]
    fn font_size_is_kept_in_range() {
        assert_eq!(
            font_size(&props(serde_json::json!({"font_size": 500}))),
            MAX_FONT_SIZE
        );
        assert_eq!(
            font_size(&props(serde_json::json!({"font_size": 1}))),
            MIN_FONT_SIZE
        );
        assert_eq!(
            font_size(&props(serde_json::json!({"font_size": "big"}))),
            DEFAULT_FONT_SIZE
        );
    }

    #[test]
    fn colors_round_trip_through_json() {
        for color in [
            crate::widgets::shared::colors::GREEN,
            crate::widgets::shared::colors::RED,
            Color32::from_rgb(1, 2, 3),
        ] {
            let mut p = Map::new();
            p.insert("c".into(), color_json(color));
            assert_eq!(color_property(&p, "c"), Some(color));
        }
        let bad = props(serde_json::json!({"a": "green", "b": -1}));
        assert_eq!(color_property(&bad, "a"), None);
        assert_eq!(color_property(&bad, "b"), None);
    }

    #[test]
    fn properties_are_set_and_removed() {
        let mut p = Map::new();
        set_property(&mut p, FONT_SIZE, Some(20.into()));
        assert_eq!(font_size(&p), 20.0);
        set_property(&mut p, FONT_SIZE, None);
        // Removing a key that isn't there is fine.
        set_property(&mut p, "nothing", None);
        assert!(p.is_empty());
    }

    #[test]
    fn a_topic_pickers_list_is_filtered_by_typing_and_keeps_to_its_types() {
        use egui_kittest::kittest::Queryable;
        let topics: Vec<(String, String)> = [
            ("/Drive/Pose", "struct:Pose2d"),
            ("/Arm/Angle", "double"),
            ("/Arm/Speed", "double"),
            ("/Intake/Angle", "double"),
            ("/Intake/Mode", "string"),
        ]
        .iter()
        .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
        .collect();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui_state(
                move |ui, topic: &mut String| {
                    let label = ui.label("Topic").id;
                    topic_picker(ui, label, "picker", topic, &topics, |ty| ty == "double");
                },
                String::new(),
            );
        let row = |name: &str| format!("{name}  (double)");
        harness.get_by_label("Topic").click();
        harness.run();
        // Only the types it takes, sorted.
        assert!(harness.query_by_label_contains("/Drive/Pose").is_none());
        assert!(harness.query_by_label_contains("/Intake/Mode").is_none());
        // Typed in any case, part of the full name: a click in the box keeps
        // the list open.
        harness.get_by_label("Filter topics").click();
        harness.run();
        harness.get_by_label("Filter topics").type_text("ANGLE");
        harness.run();
        assert!(harness.query_by_label(&row("/Arm/Angle")).is_some());
        assert!(harness.query_by_label(&row("/Intake/Angle")).is_some());
        assert!(harness.query_by_label(&row("/Arm/Speed")).is_none());
        harness.get_by_label(&row("/Intake/Angle")).click();
        harness.run();
        assert_eq!(harness.state(), "/Intake/Angle");
        assert!(harness.query_by_label("Filter topics").is_none(), "closed");
        // Opened again the filter is empty; nothing matching says so.
        harness.get_by_label("Topic").click();
        harness.run();
        assert!(harness.query_by_label(&row("/Arm/Speed")).is_some());
        harness.get_by_label("Filter topics").type_text("elevator");
        harness.run();
        assert!(harness.query_by_label("No topics match").is_some());
    }

    #[test]
    fn a_topic_list_grows_back_when_its_filter_is_cleared() {
        use egui_kittest::kittest::Queryable;
        let topics: Vec<(String, String)> = (0..40)
            .map(|i| (format!("/Arm/Motor{i:02}"), "double".to_owned()))
            .collect();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(600.0, 800.0))
            .build_ui_state(
                move |ui, topic: &mut String| {
                    let label = ui.label("Topic").id;
                    topic_picker(ui, label, "picker", topic, &topics, |_| true);
                },
                String::new(),
            );
        // The open popup's height, in points.
        let popup_height = |harness: &egui_kittest::Harness<'_, String>| {
            harness.ctx.memory(|m| {
                let mut heights: Vec<f32> = m
                    .layer_ids()
                    .filter(|l| l.order == egui::Order::Foreground && m.areas().is_visible(l))
                    .filter_map(|l| m.area_rect(l.id))
                    .map(|r| r.height())
                    .collect();
                heights.sort_by(f32::total_cmp);
                heights.last().copied().unwrap_or(0.0)
            })
        };
        harness.get_by_label("Topic").click();
        harness.run();
        let full = popup_height(&harness);
        assert!(full > 150.0, "{full}");
        harness.get_by_label("Filter topics").type_text("07");
        harness.run();
        // Filtered, it keeps its size, the matches at the top.
        assert!(popup_height(&harness) >= full - 1.0);
        for _ in 0..2 {
            harness.key_press(egui::Key::Backspace);
            harness.run();
        }
        harness.run();
        let again = popup_height(&harness);
        assert!(again >= full - 1.0, "{again} back to {full}");
    }
}
