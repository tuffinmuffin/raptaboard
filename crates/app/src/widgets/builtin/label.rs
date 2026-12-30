//! Label: fixed text, bound to no topic (`docs/streamdeck.md` B2). Its text
//! is its title, typed in the settings dialog, drawn as large as fits unless
//! a size is set, on its card or a background color. For headings and notes
//! on any tab, and for naming a Stream Deck key ("Low", "Mid", "High" on a
//! Radio group's keys), where showing a value would only repeat the topic.
//!
//! Settings: `fit_text` (on unless set off), the text's style and size,
//! `background_color`, and `icon`: a picture (built in, like `intake.svg`
//! or Tabler's `tabler/arrow-up.svg`, or from the images folders) filling
//! the key, or above the text if it has any, in `icon_tint`'s color. With no title place set, the card has no title bar
//! (the text is the title), but while editing unlocked it has one, to drag.
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Rect};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::widgets::builtin::text_display::FIT_TEXT;
use crate::widgets::shared::card::{self, TITLE_PLACE};
use crate::widgets::shared::image_pick;
use crate::widgets::shared::props;
use crate::widgets::shared::text_style::{self, Family, TextStyle};
use crate::widgets::{Live, ValueInfo, WidgetType};

/// The type name a Label is saved as.
pub const TYPE_NAME: &str = "Label";

/// The card's color behind the text (raptaboard's; the card's own if not
/// set, or if cleared).
pub const BACKGROUND_COLOR: &str = "background_color";

/// A picture on the Label (raptaboard's): an image's file name, built in
/// (`intake.svg`) or in the images folders ([`crate::images`]).
pub const ICON: &str = "icon";

/// The color the Label's icon is drawn in (raptaboard's, E3): its colors
/// multiplied by it, so a white icon (Tabler's, most built-in ones) takes
/// it. White, leaving the icon as it is, unless set.
pub const ICON_TINT: &str = "icon_tint";

/// The share of the card's height an icon takes when there's text too,
/// the text under it.
const ICON_SHARE: f32 = 0.68;

/// A Label's setting keys.
pub const KEYS: [&str; 9] = [
    FIT_TEXT,
    BACKGROUND_COLOR,
    ICON,
    ICON_TINT,
    props::FONT_SIZE,
    text_style::VALUE_STYLE_KEYS[0],
    text_style::VALUE_STYLE_KEYS[1],
    text_style::VALUE_STYLE_KEYS[2],
    text_style::VALUE_STYLE_KEYS[3],
];

/// Whether a Label's text is as large as fits (on unless `fit_text` is set
/// off).
///
/// ```
/// use raptaboard::widgets::builtin::label::fits;
/// assert!(fits(&serde_json::Map::new()));
/// let off = serde_json::json!({"fit_text": false});
/// assert!(!fits(off.as_object().unwrap()));
/// ```
pub fn fits(p: &Map<String, Json>) -> bool {
    props::flag(p, FIT_TEXT, true)
}

/// A new Label saying `text`, one grid `cell` square at (`x`, `y`) grid
/// pixels.
///
/// ```
/// use raptaboard::widgets::builtin::label::new_label;
/// let w = new_label("Low", 128.0, 0.0, 128.0);
/// assert_eq!((w.title.as_str(), w.widget_type.as_str()), ("Low", "Label"));
/// assert_eq!(w.topic(), None);
/// ```
pub fn new_label(text: &str, x: f64, y: f64, cell: f64) -> WidgetContainer {
    WidgetContainer {
        title: text.to_owned(),
        rect: raptaboard_layout::Rect {
            x,
            y,
            width: cell,
            height: cell,
        },
        widget_type: TYPE_NAME.to_owned(),
        properties: Map::new(),
        extra: Default::default(),
    }
}

/// The icon a Label with settings `p` shows, if any.
///
/// ```
/// use raptaboard::widgets::builtin::label::icon;
/// let p = serde_json::json!({"icon": "intake.svg"});
/// assert_eq!(icon(p.as_object().unwrap()), Some("intake.svg"));
/// assert_eq!(icon(&serde_json::Map::new()), None);
/// ```
pub fn icon(p: &Map<String, Json>) -> Option<&str> {
    Some(props::text(p, ICON, "").trim()).filter(|n| !n.is_empty())
}

/// The Label widget.
pub struct Label;

impl Label {
    /// The card's settings, with the title hidden unless a place is set:
    /// the text is the title.
    fn card_props(widget: &WidgetContainer) -> std::borrow::Cow<'_, Map<String, Json>> {
        if widget.properties.contains_key(TITLE_PLACE) {
            return std::borrow::Cow::Borrowed(&widget.properties);
        }
        let mut p = widget.properties.clone();
        p.insert(TITLE_PLACE.into(), "hidden".into());
        std::borrow::Cow::Owned(p)
    }
}

impl WidgetType for Label {
    fn names(&self) -> &'static [&'static str] {
        &[TYPE_NAME]
    }

    fn accepts(&self, _nt_type: &str) -> bool {
        false
    }

    fn bound(&self) -> bool {
        false
    }

    fn draw(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        widget: &WidgetContainer,
        _value: Option<&Value>,
    ) {
        let p = Label::card_props(widget);
        let body = card::draw_card(painter, visuals, rect, &widget.title, &p);
        // A background rule's color (D4) in place of its own.
        let background = card::rule_colors(painter.ctx())
            .background
            .or_else(|| props::color_property(&widget.properties, BACKGROUND_COLOR))
            .filter(|c| c.a() > 0);
        if let Some(fill) = background {
            painter.rect_filled(body.shrink(card::BORDER_WIDTH), card::CORNER_RADIUS, fill);
        }
        let style = TextStyle::read(&widget.properties, text_style::VALUE);
        let ink = style.color_or(background.map_or(visuals.text_color(), props::text_color_on));
        let icon = icon(&widget.properties);
        let tint = props::color_property(&widget.properties, ICON_TINT).unwrap_or(Color32::WHITE);
        card::draw_clipped(painter, body, |painter, body| {
            // An icon fills the card, or its top part above the text.
            let body = match icon {
                Some(name) if widget.title.trim().is_empty() => {
                    // The icons leave their own margin.
                    image_pick::draw_tinted(painter, visuals, body.shrink(1.0), name, tint);
                    return;
                }
                Some(name) => {
                    let (top, bottom) = body.split_top_bottom_at_fraction(ICON_SHARE);
                    image_pick::draw_tinted(painter, visuals, top.shrink(1.0), name, tint);
                    bottom
                }
                None => body,
            };
            if fits(&widget.properties) {
                card::draw_fitted_styled(painter, body, &widget.title, ink, &style, Family::Sans);
            } else {
                let font = style.font(
                    painter.ctx(),
                    Family::Sans,
                    props::font_size(&widget.properties),
                );
                style.text(
                    painter,
                    body.center(),
                    egui::Align2::CENTER_CENTER,
                    &widget.title,
                    font,
                    ink,
                );
            }
        });
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        self.draw(ui.painter(), ui.visuals(), rect, widget, live.value);
        None
    }

    fn draw_body(
        &self,
        _painter: &egui::Painter,
        _visuals: &egui::Visuals,
        _rect: Rect,
        _p: &Map<String, Json>,
        _value: Option<&Value>,
    ) {
        // In a list the row's name is the text, shown by the list: no body.
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, _value: ValueInfo<'_>) {
        ui.label("Text");
        ui.weak("Its title, above");
        ui.end_row();
        props::flag_row(
            ui,
            p,
            "Fit text",
            "The text as large as fits the card",
            FIT_TEXT,
            true,
        );
        if fits(p) {
            text_style::text_row(ui, p, None, Family::Sans, true);
        } else {
            text_style::text_row(ui, p, Some(props::DEFAULT_FONT_SIZE), Family::Sans, true);
        }
        props::color_row_clearable(ui, p, "Background", BACKGROUND_COLOR, Color32::TRANSPARENT);
        image_pick::image_row(ui, p, "Icon", ICON);
        if icon(p).is_some() {
            props::color_row(ui, p, "Icon tint", ICON_TINT, Color32::WHITE);
        }
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &KEYS
    }

    fn tints_pictures(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn a_label_has_no_topic_and_takes_none() {
        assert!(!Label.accepts("string"));
        assert!(!Label.shows("double"));
        assert!(!Label.bound());
        assert_eq!(crate::widgets::find("Label").unwrap().names(), ["Label"]);
    }

    #[test]
    fn its_title_is_hidden_unless_a_place_is_set() {
        let mut w = new_label("Low", 0.0, 0.0, 128.0);
        assert_eq!(Label::card_props(&w)[TITLE_PLACE], "hidden");
        w.properties.insert(TITLE_PLACE.into(), "inside_top".into());
        assert_eq!(Label::card_props(&w)[TITLE_PLACE], "inside_top");
    }

    /// What `w` draws on a 128-pixel card: its texts (text, size, color)
    /// and the colors of the filled rects.
    fn drawn(w: &WidgetContainer) -> (Vec<(String, f32, Color32)>, Vec<Color32>) {
        use egui::epaint::Shape;
        fn walk(shape: Shape, texts: &mut Vec<(String, f32, Color32)>, fills: &mut Vec<Color32>) {
            match shape {
                Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, texts, fills)),
                Shape::Text(t) => {
                    let format = &t.galley.job.sections[0].format;
                    texts.push((
                        t.galley.text().to_owned(),
                        format.font_id.size,
                        format.color,
                    ));
                }
                Shape::Rect(r) => fills.push(r.fill),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let (mut texts, mut fills) = (Vec::new(), Vec::new());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(128.0, 128.0));
            Label.draw(ui.painter(), ui.visuals(), rect, w, None);
        });
        out.textures_delta.clear();
        for clipped in out.shapes {
            walk(clipped.shape, &mut texts, &mut fills);
        }
        (texts, fills)
    }

    #[test]
    fn its_text_fits_the_card_unless_a_size_is_set() {
        let mut w = new_label("Low", 0.0, 0.0, 128.0);
        let (texts, _) = drawn(&w);
        assert_eq!(texts.len(), 1, "the text only, no title bar: {texts:?}");
        let fitted = texts[0].1;
        assert!(fitted > 30.0, "large to fit the card: {fitted}");
        w.properties.insert(FIT_TEXT.into(), false.into());
        w.properties.insert(props::FONT_SIZE.into(), 20.0.into());
        let (texts, _) = drawn(&w);
        assert_eq!((texts[0].0.as_str(), texts[0].1), ("Low", 20.0));
    }

    #[test]
    fn a_background_color_fills_the_card_with_ink_to_suit() {
        let mut w = new_label("Low", 0.0, 0.0, 128.0);
        let yellow = Color32::from_rgb(250, 220, 0);
        w.properties
            .insert(BACKGROUND_COLOR.into(), props::color_json(yellow));
        let (texts, fills) = drawn(&w);
        assert!(fills.contains(&yellow), "{fills:?}");
        assert_eq!(texts[0].2, props::text_color_on(yellow), "dark on yellow");
        // Cleared (see-through): no fill of its own.
        w.properties.insert(
            BACKGROUND_COLOR.into(),
            props::color_json(Color32::TRANSPARENT),
        );
        let (_, fills) = drawn(&w);
        assert!(!fills.contains(&yellow) && !fills.contains(&Color32::TRANSPARENT));
    }

    #[test]
    fn its_settings_turn_fitting_off_and_a_list_draws_no_body() {
        use egui_kittest::kittest::Queryable;
        let mut p = Map::new();
        // Opening the picker reads its pictures in the background: frames
        // until they're all in.
        let mut harness = egui_kittest::Harness::builder()
            .with_max_steps(40)
            .build_ui_state(
                |ui, p: &mut Map<String, Json>| {
                    egui::Grid::new("label settings").show(ui, |ui| {
                        let value = ValueInfo {
                            nt_type: None,
                            field: None,
                            topics: &[],
                            unit: None,
                            units: None,
                        };
                        Label.settings(ui, p, value);
                    });
                },
                p.clone(),
            );
        harness.run();
        assert!(harness.query_by_label("Fit text").is_some());
        assert!(harness.query_by_label("Background").is_some());
        harness
            .get_by_label("The text as large as fits the card")
            .click();
        harness.run();
        assert_eq!(harness.state()[FIT_TEXT], false);
        // An icon: one of the built-in ones, then none again.
        harness.get_by_label("Icon").click();
        harness.run();
        harness
            .get_by_label("Filter pictures")
            .type_text("intake-r");
        harness.run();
        // Enter picks the first match.
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(icon(harness.state()), Some("intake-retract.svg"));
        // A Tabler icon, found by one of its tags and its name together.
        harness.get_by_label("Icon").click();
        harness.run();
        harness
            .get_by_label("Filter pictures")
            .type_text("north arrow-up");
        harness.run();
        assert!(harness.query_by_label("tabler/arrow-up.svg").is_some());
        assert!(
            harness.query_by_label("intake.svg").is_none(),
            "filtered out"
        );
        harness.get_by_label("tabler/arrow-up.svg").click();
        harness.run();
        assert_eq!(icon(harness.state()), Some("tabler/arrow-up.svg"));
        // With an icon, its tint.
        assert!(harness.query_by_label("Icon tint").is_some());
        harness.get_by_label("Icon").click();
        harness.run();
        harness.get_by_label("(none)").click();
        harness.run();
        assert_eq!(icon(harness.state()), None);
        assert!(harness.query_by_label("Icon tint").is_none());
        p = harness.state().clone();
        // Drawing it in a list: no body (the list shows the name).
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 20.0));
            Label.draw_body(ui.painter(), ui.visuals(), rect, &p, None);
        });
        out.textures_delta.clear();
        assert!(out.shapes.is_empty());
    }

    /// Draws `w` alone on an MK.2 deck key on the CPU, other topics' values
    /// being `others`, until `ok` holds for the key's 72×72 picture (10 s).
    fn key_until(
        w: WidgetContainer,
        others: &std::collections::HashMap<&str, &nt4::Value>,
        what: &str,
        ok: impl Fn(&image::RgbImage) -> bool,
    ) {
        let mut tab = raptaboard_layout::Tab::new_deck("Deck", "mk2");
        tab.grid_layout.containers = vec![w];
        let traces = crate::traces::Traces::default();
        let effects = std::cell::RefCell::new(Vec::new());
        let frame = crate::widgets::Frame {
            traces: &traces,
            now_us: 0,
            others,
            connected: true,
            effects: &effects,
            structs: None,
            units: None,
        };
        let mut renderer = crate::deck::keys::KeyRenderer::new();
        let grid = raptaboard_deck::Grid::of(raptaboard_deck::Kind::Mk2);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let picture = renderer.draw(&tab, grid, 128.0, &frame, &|_| None, 0.0);
            let key = image::imageops::crop_imm(&picture, 0, 0, 72, 72).to_image();
            if ok(&key) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// How many of `key`'s pixels pass `test` on their red, green and blue.
    fn count(key: &image::RgbImage, test: impl Fn(u8, u8, u8) -> bool) -> usize {
        key.pixels()
            .filter(|p| test(p.0[0], p.0[1], p.0[2]))
            .count()
    }

    #[test]
    fn its_icon_is_drawn_in_its_tint() {
        let mut w = new_label("", 0.0, 0.0, 128.0);
        w.properties
            .insert(ICON.into(), Json::from("tabler/arrow-up.svg"));
        let green = Color32::from_rgb(0, 200, 0);
        w.properties
            .insert(ICON_TINT.into(), props::color_json(green));
        let none = std::collections::HashMap::new();
        key_until(w, &none, "no green arrow", |key| {
            count(key, |r, g, b| g > 150 && r < 60 && b < 60) > 50
        });
    }

    #[test]
    fn background_and_tint_rules_color_the_card_and_icon_over_its_own() {
        use crate::widgets::shared::border::{self, Rule, TINT, Test};
        let mut w = new_label("", 0.0, 0.0, 128.0);
        w.properties
            .insert(ICON.into(), Json::from("tabler/arrow-up.svg"));
        // Its own tint and background, green and black, both replaced.
        w.properties.insert(
            ICON_TINT.into(),
            props::color_json(Color32::from_rgb(0, 200, 0)),
        );
        w.properties
            .insert(BACKGROUND_COLOR.into(), props::color_json(Color32::BLACK));
        let red = Color32::from_rgb(220, 0, 0);
        let rule = Rule {
            topic: Some("/Shooter/ready".into()),
            test: Test::True,
            color: red,
            blink: false,
        };
        border::set_rules_in(&mut w.properties, &TINT, &[rule]);
        w.properties.insert(
            border::BACKGROUND_DEFAULT.into(),
            props::color_json(Color32::from_rgb(0, 0, 220)),
        );
        let ready = nt4::Value::Boolean(true);
        let others = std::collections::HashMap::from([("/Shooter/ready", &ready)]);
        key_until(w.clone(), &others, "no red arrow on blue", |key| {
            count(key, |r, g, b| r > 180 && g < 60 && b < 60) > 50
                && count(key, |r, g, b| b > 180 && r < 60 && g < 60) > 1000
                && count(key, |r, g, b| g > 150 && r < 60 && b < 60) == 0
        });
        // Not ready: no tint rule passes, so its own green comes back.
        let not = nt4::Value::Boolean(false);
        let others = std::collections::HashMap::from([("/Shooter/ready", &not)]);
        key_until(w, &others, "no green arrow on blue", |key| {
            count(key, |r, g, b| g > 150 && r < 60 && b < 60) > 50
                && count(key, |r, g, b| r > 180 && g < 60 && b < 60) == 0
        });
    }

    #[test]
    fn its_text_is_black_on_a_light_rule_background() {
        use crate::widgets::shared::border;
        let mut w = new_label("GO", 0.0, 0.0, 128.0);
        w.properties.insert(
            border::BACKGROUND_DEFAULT.into(),
            props::color_json(Color32::from_rgb(255, 235, 59)),
        );
        let none = std::collections::HashMap::new();
        key_until(w, &none, "no dark text on yellow", |key| {
            count(key, |r, g, b| r > 200 && g > 200 && b < 120) > 1000
                && count(key, |r, g, b| r < 80 && g < 80 && b < 80) > 20
        });
    }
}
