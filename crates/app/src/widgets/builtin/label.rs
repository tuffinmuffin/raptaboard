//! Label: fixed text, bound to no topic (`docs/streamdeck.md` B2). Its text
//! is its title, typed in the settings dialog, drawn as large as fits unless
//! a size is set, on its card or a background color. For headings and notes
//! on any tab, and for naming a Stream Deck key ("Low", "Mid", "High" on a
//! Radio group's keys), where showing a value would only repeat the topic.
//!
//! Settings: `fit_text` (on unless set off), the text's style and size, and
//! `background_color`. With no title place set, the card has no title bar
//! (the text is the title), but while editing unlocked it has one, to drag.
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Rect};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::widgets::builtin::text_display::FIT_TEXT;
use crate::widgets::shared::card::{self, TITLE_PLACE};
use crate::widgets::shared::props;
use crate::widgets::shared::text_style::{self, Family, TextStyle};
use crate::widgets::{ValueInfo, WidgetType};

/// The type name a Label is saved as.
pub const TYPE_NAME: &str = "Label";

/// The card's color behind the text (raptaboard's; the card's own if not
/// set, or if cleared).
pub const BACKGROUND_COLOR: &str = "background_color";

/// A Label's setting keys.
pub const KEYS: [&str; 7] = [
    FIT_TEXT,
    BACKGROUND_COLOR,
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
        let background =
            props::color_property(&widget.properties, BACKGROUND_COLOR).filter(|c| c.a() > 0);
        if let Some(fill) = background {
            painter.rect_filled(body.shrink(card::BORDER_WIDTH), card::CORNER_RADIUS, fill);
        }
        let style = TextStyle::read(&widget.properties, text_style::VALUE);
        let ink = style.color_or(background.map_or(visuals.text_color(), props::text_color_on));
        card::draw_clipped(painter, body, |painter, body| {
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
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &KEYS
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
}
