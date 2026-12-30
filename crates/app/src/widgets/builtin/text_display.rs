//! Text Display: shows any number, string or array as text, and with
//! `editable` on, takes a typed value too.
//!
//! Settings: the number and enum settings in [`format`](mod@crate::widgets::shared::format),
//! a number's `unit` written after it (raptaboard's; not set, the topic's
//! own, WPILib 2027's `unit` property),
//! `font_size` or `fit_text` (as large as fits the card; Elastic's Large
//! Text Display opens as a Text Display with this on), color by value, a
//! number's min, max and average under it ([`stats`]), `copy_button`
//! (raptaboard's, off unless set: a Copy button in the corner puts the whole
//! text on the clipboard), and `editable`
//! (raptaboard's, off unless set). Text with line breaks shows as lines,
//! smaller than `font_size` if they don't fit. An editable
//! Text Display has a blue dot in its corner; a click on it (locked, the
//! whole card; unlocked, the body, since the title bar moves it) opens a
//! box with the value selected, and its ✓ or Enter sends what's typed, in the
//! topic's type ([`entry`] has the rest). Text that isn't a number for a
//! number topic, or `true` or `false` for a boolean, turns red and isn't
//! sent. Arrays and struct fields can't be typed in.

use eframe::egui::{self, CursorIcon, Rect, Sense};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::traces::SeriesKey;
use crate::widgets::shared::text_style::{self, Family, TextStyle};
use crate::widgets::shared::{card, entry, format, props, scale, stats, value_colors};
use crate::widgets::{Live, Reset, ValueInfo, WidgetType};

/// Values can be typed in (raptaboard's; off unless set).
pub const EDITABLE: &str = props::EDITABLE;
/// The text as large as fits the card, instead of `font_size`
/// (raptaboard's; off unless set, on for an opened Large Text Display).
pub const FIT_TEXT: &str = "fit_text";

/// A button that copies the text (raptaboard's; off unless set).
pub const COPY_BUTTON: &str = "copy_button";
/// How long the Copy button says "Copied", seconds.
const COPIED_S: f64 = 1.5;
/// The Copy button's size, points: room for either of its words, so it
/// stays the same.
const COPY_SIZE: egui::Vec2 = egui::vec2(52.0, 18.0);

/// Elastic's widget for text as large as fits. raptaboard opens one as a
/// Text Display with [`FIT_TEXT`] on ([`crate::widgets::upgrade`]).
pub const LARGE_TEXT_DISPLAY: &str = "Large Text Display";

/// Whether `p`'s text is fitted to the card (`fit_text`, off if not set).
pub fn fits(p: &Map<String, Json>) -> bool {
    props::flag(p, FIT_TEXT, false)
}

/// Draw `value`'s text in `rect`: on its color-by-value background if
/// that's on, as large as fits if [`fits`], else at `font_size`; or why
/// there's no text.
fn draw_text(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    p: &Map<String, Json>,
    value: Option<&Value>,
) {
    match text(p, value) {
        Ok(text) => {
            // On a color-by-value background, black or white to read on
            // it, unless the style picks a color.
            let style = TextStyle::read(p, text_style::VALUE);
            let ink = style.color_or(
                value_colors::paint_background(painter, rect, p, value)
                    .unwrap_or(visuals.text_color()),
            );
            let lines = text.trim_end();
            if lines.contains('\n') {
                let (family, size) = match fits(p) {
                    true => (Family::Sans, None),
                    false => (Family::Mono, Some(props::font_size(p))),
                };
                style.block(painter, rect, lines, family, size, ink);
            } else if fits(p) {
                card::draw_fitted_styled(painter, rect, &text, ink, &style, Family::Sans);
            } else {
                let font = style.font(painter.ctx(), Family::Mono, props::font_size(p));
                style.text(
                    painter,
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &text,
                    font,
                    ink,
                );
            }
        }
        Err(why) => card::draw_message(painter, visuals, rect, why),
    }
}

/// The settings rows of a Text Display.
fn settings_rows(ui: &mut egui::Ui, p: &mut Map<String, Json>, value: ValueInfo<'_>) {
    format::rows(ui, p, value);
    props::flag_row(
        ui,
        p,
        "Fit text",
        "The text as large as fits the card",
        FIT_TEXT,
        false,
    );
    if fits(p) {
        text_style::text_row(ui, p, None, Family::Sans, true);
    } else {
        text_style::text_row(ui, p, Some(props::DEFAULT_FONT_SIZE), Family::Mono, true);
    }
    if value
        .nt_type
        .is_none_or(|t| matches!(t, "double" | "float" | "int"))
    {
        scale::unit_row(ui, p, value.unit, "");
        value_colors::rows(ui, p);
        stats::rows(ui, p);
    }
    props::flag_row(
        ui,
        p,
        "Copy button",
        "A button in the corner that copies the text",
        COPY_BUTTON,
        false,
    );
    props::editable_row(
        ui,
        p,
        false,
        "Click the value to type a new one, then the ✔ or Enter to send it \
         (Escape cancels). A blue dot in the corner shows it's editable. \
         Not for arrays or struct fields.",
    );
}

/// A Text Display's setting keys.
pub const KEYS: [&str; 23] = [
    EDITABLE,
    COPY_BUTTON,
    scale::UNIT,
    scale::SHOW_UNIT,
    crate::widgets::shared::convert::CONVERT,
    stats::SHOW_STATS,
    stats::STATS_WINDOW,
    FIT_TEXT,
    format::DECIMAL_PLACES,
    format::INT_FORMAT,
    format::INT_DIGITS,
    format::ENUM_DISPLAY,
    props::FONT_SIZE,
    value_colors::COLOR_BY,
    value_colors::COLOR_BELOW,
    value_colors::COLOR_ABOVE,
    crate::widgets::shared::scale::LOW_COLOR,
    crate::widgets::shared::scale::MID_COLOR,
    crate::widgets::shared::scale::HIGH_COLOR,
    text_style::VALUE_STYLE_KEYS[0],
    text_style::VALUE_STYLE_KEYS[1],
    text_style::VALUE_STYLE_KEYS[2],
    text_style::VALUE_STYLE_KEYS[3],
];

/// The Text Display widget (Elastic's `"Text Display"`, also saved as
/// `"Text View"`).
pub struct TextDisplay;

/// What a Text Display shows for `value`: its text, a number with its
/// `unit` after it, or why there's none (no value yet, or raw bytes that
/// have no text form).
///
/// ```
/// use nt4::Value;
/// use raptaboard::widgets::builtin::text_display::text;
/// let props = serde_json::Map::new();
/// assert_eq!(text(&props, Some(&Value::Double(2.5))), Ok("2.5".into()));
/// assert_eq!(text(&props, None), Err("no value"));
/// let rpm = serde_json::json!({"unit": "rpm"});
/// assert_eq!(text(rpm.as_object().unwrap(), Some(&Value::Int(3000))), Ok("3000 rpm".into()));
/// ```
pub fn text(props: &Map<String, Json>, value: Option<&Value>) -> Result<String, &'static str> {
    let value = value.ok_or("no value")?;
    let text = format::value_text(value, props).ok_or("not text")?;
    let number = matches!(value, Value::Double(_) | Value::Float(_) | Value::Int(_));
    Ok(match scale::unit(props, "") {
        unit if number && !unit.is_empty() => format!("{text} {unit}"),
        _ => text,
    })
}

/// Whether `widget` takes typed values while showing `value`: `editable`
/// is on, it isn't bound to a struct field (those can't be sent), and the
/// value is a single number, string or boolean (or there's none yet).
pub fn can_edit(widget: &WidgetContainer, value: Option<&Value>) -> bool {
    props::flag(&widget.properties, EDITABLE, false)
        && widget.struct_meta().is_none()
        && matches!(
            value,
            None | Some(
                Value::Double(_)
                    | Value::Float(_)
                    | Value::Int(_)
                    | Value::String(_)
                    | Value::Boolean(_)
            )
        )
}

/// The text a value starts as in the typing box: in full, not rounded to
/// the widget's decimal places.
///
/// ```
/// use nt4::Value;
/// use raptaboard::widgets::builtin::text_display::edit_text;
/// assert_eq!(edit_text(Some(&Value::Double(0.123456))), "0.123456");
/// assert_eq!(edit_text(Some(&Value::Boolean(true))), "true");
/// assert_eq!(edit_text(None), "");
/// ```
pub fn edit_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Double(n)) => n.to_string(),
        Some(Value::Float(n)) => n.to_string(),
        Some(Value::Int(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Boolean(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// Whether `text` can be sent to a topic now showing `value`: a number for
/// a number, `true` or `false` (any case) for a boolean, anything for text
/// or when there's no value yet (the send says if the topic won't take it).
///
/// ```
/// use nt4::Value;
/// use raptaboard::widgets::builtin::text_display::accepts_text;
/// assert!(accepts_text(" 2.5 ", Some(&Value::Double(1.0))));
/// assert!(!accepts_text("fast", Some(&Value::Int(1))));
/// assert!(accepts_text("False", Some(&Value::Boolean(true))));
/// assert!(accepts_text("anything", Some(&Value::String("x".into()))));
/// ```
pub fn accepts_text(text: &str, value: Option<&Value>) -> bool {
    match value {
        Some(Value::Double(_) | Value::Float(_) | Value::Int(_)) => {
            text.trim().parse::<f64>().is_ok_and(|n| n.is_finite())
        }
        Some(Value::Boolean(_)) => {
            matches!(text.trim().to_lowercase().as_str(), "true" | "false")
        }
        _ => true,
    }
}

/// The Copy button at the right end of `corner`, if `widget` has one and
/// `value` has text: copies all of it, whatever fits the card, and
/// says "Copied" for a moment.
fn copy_button(
    ui: &mut egui::Ui,
    corner: Rect,
    widget: &WidgetContainer,
    editable: bool,
    value: Option<&Value>,
) {
    let p = &widget.properties;
    if !props::flag(p, COPY_BUTTON, false) {
        return;
    }
    let Ok(text) = text(p, value) else { return };
    let dot = if editable { entry::DOT_ROOM } else { 4.0 };
    let min = corner.right_top() + egui::vec2(-dot - COPY_SIZE.x, 3.0);
    let rect = Rect::from_min_size(min, COPY_SIZE);
    let id = ui.scope_id().with("copy_button");
    let now = ui.input(|i| i.time);
    let copied: Option<f64> = ui.data(|d| d.get_temp(id));
    let left = copied.map_or(0.0, |at| COPIED_S - (now - at));
    let word = if left > 0.0 { "Copied" } else { "Copy" };
    if left > 0.0 {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    let button = ui.interact(rect, id, Sense::click());
    let name = format!("{word} {}", widget.title);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, &name));
    let look = *ui.style().interact(&button);
    let painter = ui.painter();
    painter.rect_filled(rect, look.corner_radius, look.weak_bg_fill);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        word,
        egui::FontId::proportional(card::MESSAGE_FONT_SIZE),
        look.text_color(),
    );
    if button.clicked() {
        ui.ctx().copy_text(text);
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
}

/// A Text Display with a [`Ui`](egui::Ui): `area` takes the click that
/// opens the typing box, `body` is where the value is, `dot_in` the corner
/// the editable dot goes in. The value to send, if one was typed.
fn show_text(
    ui: &mut egui::Ui,
    area: Rect,
    body: Rect,
    dot_in: Rect,
    widget: &WidgetContainer,
    live: &Live<'_>,
) -> Option<Value> {
    let united = scale::with_topic_unit(widget, live);
    let widget = united.as_ref().unwrap_or(widget);
    let p = &widget.properties;
    let editable = can_edit(widget, live.value);
    let id = ui.scope_id().with("text_entry");
    let editing = editable && entry::is_open(ui, id);
    // The min, max and average along the bottom, if shown.
    let (body, line) = stats::split(body, widget);
    if let Some(line) = line {
        stats::draw(ui, line, widget, live);
    }
    {
        let painter = ui.painter().with_clip_rect(body.intersect(ui.clip_rect()));
        if !editing {
            draw_text(&painter, ui.visuals(), body, p, live.value);
        }
    }
    if !editable {
        copy_button(ui, dot_in, widget, false, live.value);
        return None;
    }
    entry::draw_editable_dot(ui.painter(), dot_in);
    let response = ui.interact(area, id, Sense::click());
    // After the card's own click, so a click on the button is only its.
    copy_button(ui, dot_in, widget, true, live.value);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    if response.clicked() && !editing {
        entry::open(ui, id, edit_text(live.value));
    }
    if !entry::is_open(ui, id) {
        return None;
    }
    // Typing in fitted text: big, but no bigger than the largest size.
    let size = if fits(p) {
        (body.height() * 0.5).clamp(props::MIN_FONT_SIZE, props::MAX_FONT_SIZE)
    } else {
        props::font_size(p)
    };
    let rect = Rect::from_center_size(
        body.center(),
        egui::vec2(
            (body.width() - 2.0 * card::BODY_MARGIN).max(0.0),
            size + 8.0,
        ),
    );
    let value = live.value;
    let font = TextStyle::read(p, text_style::VALUE).font(ui.ctx(), Family::Mono, size);
    entry::show(ui, id, rect, font, |text| accepts_text(text, value)).map(Value::String)
}

impl WidgetType for TextDisplay {
    fn names(&self) -> &'static [&'static str] {
        &["Text Display", "Text View", LARGE_TEXT_DISPLAY]
    }

    fn accepts(&self, nt_type: &str) -> bool {
        matches!(
            nt_type,
            "double"
                | "float"
                | "int"
                | "string"
                | "boolean[]"
                | "double[]"
                | "float[]"
                | "int[]"
                | "string[]"
        )
    }

    fn shows(&self, nt_type: &str) -> bool {
        self.accepts(nt_type) || nt_type == "boolean"
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let body = card::draw_card(
            ui.painter(),
            ui.visuals(),
            rect,
            &widget.title,
            &widget.properties,
        );
        let area = if live.place.locked { rect } else { body };
        // The dot goes in the title bar's corner, clear of the value.
        let title = rect.with_max_y(body.min.y);
        show_text(
            ui,
            area,
            body.shrink(card::BODY_MARGIN),
            title,
            widget,
            live,
        )
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let area = live.place.input.unwrap_or(rect);
        show_text(ui, area, rect, rect, widget, live)
    }

    fn traced(&self, widget: &WidgetContainer) -> Vec<(SeriesKey, f64)> {
        stats::traced(widget)
    }

    fn resettable(&self, widget: &WidgetContainer) -> Option<Reset> {
        stats::reset(widget)
    }

    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        props: &Map<String, Json>,
        value: Option<&Value>,
    ) {
        draw_text(painter, visuals, rect, props, value);
    }

    fn settings(&self, ui: &mut egui::Ui, props: &mut Map<String, Json>, value: ValueInfo<'_>) {
        settings_rows(ui, props, value);
    }

    fn converts(&self) -> bool {
        true
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &KEYS
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use serde_json::json;

    #[test]
    fn shows_text_or_says_why_not() {
        let none = Map::new();
        assert_eq!(text(&none, Some(&Value::Int(-4))), Ok("-4".into()));
        assert_eq!(
            text(&none, Some(&Value::String("Blue 1".into()))),
            Ok("Blue 1".into())
        );
        assert_eq!(text(&none, Some(&Value::Raw(vec![0; 8]))), Err("not text"));
        assert_eq!(text(&none, None), Err("no value"));
    }

    #[test]
    fn a_number_shows_its_unit_or_its_topics() {
        let drawn = |props: serde_json::Value, value: Value, units: &[(&str, &str)]| {
            crate::widgets::drawn_texts(&TextDisplay, props, value, units)
        };
        let has = |texts: Vec<String>, want: &str| {
            assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
        };
        let rpm = [("/Battery", "rpm")];
        has(drawn(json!({}), Value::Double(3120.5), &rpm), "3120.5 rpm");
        has(
            drawn(json!({"unit": "RPM"}), Value::Int(3000), &rpm),
            "3000 RPM",
        );
        has(
            drawn(json!({"unit": ""}), Value::Double(3120.5), &rpm),
            "3120.5",
        );
        has(drawn(json!({}), Value::Double(3120.5), &[]), "3120.5");
        // Turned off, no unit at all: neither its own nor the topic's.
        let off = json!({"show_unit": false});
        has(drawn(off, Value::Double(3120.5), &rpm), "3120.5");
        let off = json!({"show_unit": false, "unit": "RPM"});
        has(drawn(off, Value::Double(3120.5), &rpm), "3120.5");
        // Only numbers: text is shown as it is.
        has(
            drawn(json!({}), Value::String("Blue 1".into()), &rpm),
            "Blue 1",
        );
    }

    #[test]
    fn text_of_several_lines_shows_as_lines_that_fit() {
        // What's drawn of `text` in a 200 by 100 body: lines and size.
        let drawn = |text: &str, props: serde_json::Value| {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 100.0));
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let value = Value::String(text.into());
                let p = props.as_object().unwrap();
                draw_text(ui.painter(), ui.visuals(), rect, p, Some(&value));
            });
            out.textures_delta.clear();
            let found = out.shapes.into_iter().find_map(|s| match s.shape {
                egui::epaint::Shape::Text(t) => {
                    Some((t.galley.rows.len(), t.visual_bounding_rect()))
                }
                _ => None,
            });
            let (lines, at) = found.expect("text");
            (lines, at, rect)
        };
        let (lines, at, rect) = drawn("one\ntwo\nthree\n", json!({}));
        assert_eq!(lines, 3, "the last line break makes no empty line");
        assert!(rect.contains_rect(at));
        assert!((at.center().x - rect.center().x).abs() < 2.0);
        // Smaller when it doesn't fit, and as large as fits.
        let (_, big, _) = drawn("one\ntwo\nthree", json!({"font_size": 60.0}));
        assert!(rect.contains_rect(big), "{big:?}");
        let (_, fitted, _) = drawn("one\ntwo\nthree", json!({"fit_text": true}));
        assert!(rect.contains_rect(fitted) && fitted.height() > at.height());
        // Too long for any size that can be read: it starts at the top.
        let (_, long, _) = drawn(&"line\n".repeat(50), json!({}));
        assert!(long.top() >= rect.top() && long.bottom() > rect.bottom());
        // One line, with a line break after it, is drawn as one.
        assert_eq!(drawn("one\n", json!({})).0, 1);
    }

    #[test]
    fn only_single_values_off_struct_fields_are_editable() {
        let at = raptaboard_layout::Rect {
            x: 0.0,
            y: 0.0,
            width: 128.0,
            height: 128.0,
        };
        let mut w = crate::widgets::for_topic("/a", "double", None, at).unwrap();
        let one = Value::Double(1.0);
        assert!(!can_edit(&w, Some(&one)), "off unless set");
        w.properties.insert(EDITABLE.into(), true.into());
        assert!(can_edit(&w, Some(&one)));
        assert!(can_edit(&w, None));
        assert!(!can_edit(&w, Some(&Value::DoubleArray(vec![1.0]))));
        w.properties.insert(
            "struct_meta".into(),
            serde_json::json!({"path": ["x"], "schema_name": "Translation2d", "type": "double"}),
        );
        assert!(!can_edit(&w, Some(&one)));
        assert!(accepts_text("12", Some(&Value::Int(3))));
        assert!(!accepts_text("inf", Some(&Value::Double(3.0))));
        assert!(!accepts_text("yes", Some(&Value::Boolean(false))));
        assert!(accepts_text("", None));
    }

    #[test]
    fn its_settings_keys_include_the_format_keys() {
        for key in format::KEYS {
            assert!(TextDisplay.setting_keys().contains(&key), "{key}");
        }
    }
}
