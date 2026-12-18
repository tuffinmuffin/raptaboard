//! Radio groups' tints (`docs/streamdeck.md` C8, step 3): a color over every
//! key writing one topic, so the keys of a group are seen as one, on the
//! deck and the screen. Saved once per topic in the Deck tab's `"deck"`
//! object, `"radio_tints": {"/Arm/Level": 4283215696}` (ARGB, as widgets'
//! colors are), so a group can't have two; a key opts out with its widget
//! setting [`KEY_TINT`] `false`. The lit key's green frame goes over it.
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Rect};
use raptaboard_layout::{DECK_KEY, Tab, WidgetContainer};
use serde_json::{Map, Value as Json};

use super::action::{KeyAction, Kind};
use crate::widgets::shared::{card, props};

/// The key in a Deck tab's `"deck"` object holding its groups' tints, by
/// topic.
pub const TINTS: &str = "radio_tints";

/// A widget setting: `false` leaves its key out of its group's tint.
pub const KEY_TINT: &str = "deck_tint";

/// How strong a tint is over a key, 0 to 255: enough to see the group,
/// light enough to read the key through.
pub const TINT_ALPHA: u8 = 80;

/// Tints offered for a new group, the first one no group on the tab has.
pub const PALETTE: [Color32; 6] = [
    Color32::from_rgb(70, 130, 230),
    Color32::from_rgb(230, 140, 40),
    Color32::from_rgb(170, 90, 220),
    Color32::from_rgb(40, 190, 190),
    Color32::from_rgb(220, 80, 120),
    Color32::from_rgb(200, 200, 60),
];

/// Every group's tint on `tab`, by topic (empty if none).
pub fn tints(tab: &Tab) -> Map<String, Json> {
    tab.extra
        .get(DECK_KEY)
        .and_then(|d| d.get(TINTS))
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Sets `tab`'s tints to `tints`, leaving the key out when there are none.
pub fn set_tints(tab: &mut Tab, tints: Map<String, Json>) {
    let Some(deck) = tab.extra.get_mut(DECK_KEY).and_then(Json::as_object_mut) else {
        return;
    };
    if tints.is_empty() {
        deck.remove(TINTS);
    } else {
        deck.insert(TINTS.into(), Json::Object(tints));
    }
}

/// The tint of the group writing `topic`, in `tints` ([`tints`]).
pub fn tint_in(tints: &Map<String, Json>, topic: &str) -> Option<Color32> {
    props::color_property(tints, topic)
}

/// Sets (or, with `None`, clears) the tint of the group writing `topic` in
/// `tints`.
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::deck::tint::{set_tint_in, tint_in};
/// let mut tints = serde_json::Map::new();
/// set_tint_in(&mut tints, "/Arm/Level", Some(Color32::from_rgb(70, 130, 230)));
/// assert_eq!(tint_in(&tints, "/Arm/Level"), Some(Color32::from_rgb(70, 130, 230)));
/// set_tint_in(&mut tints, "/Arm/Level", None);
/// assert!(tints.is_empty());
/// ```
pub fn set_tint_in(tints: &mut Map<String, Json>, topic: &str, tint: Option<Color32>) {
    match tint {
        Some(c) => {
            tints.insert(topic.to_owned(), props::color_json(c));
        }
        None => {
            tints.remove(topic);
        }
    }
}

/// The topic `widget`'s key writes as one of a Radio group, if it is one.
pub fn radio_topic(widget: &WidgetContainer) -> Option<String> {
    let action = KeyAction::of(widget)?;
    matches!(action.kind, Kind::Radio(_))
        .then(|| action.target(widget).map(str::to_owned))
        .flatten()
}

/// Whether `widget`'s key takes its group's tint (unless it opted out).
pub fn key_takes_tint(widget: &WidgetContainer) -> bool {
    key_takes_tint_props(&widget.properties)
}

/// [`key_takes_tint`] from a widget's settings.
pub fn key_takes_tint_props(properties: &Map<String, Json>) -> bool {
    props::flag(properties, KEY_TINT, true)
}

/// The tint over `widget`'s key on `tab`: its Radio group's, unless it
/// opted out.
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::deck::tint::{key_tint, set_tint_in, set_tints, KEY_TINT};
/// use raptaboard::widgets::builtin::label::new_label;
/// let mut tab = raptaboard_layout::Tab::new_deck("Deck", "mk2");
/// let mut key = new_label("Low", 0.0, 0.0, 128.0);
/// key.properties.insert(
///     "deck_action".into(),
///     serde_json::json!({"kind": "radio", "value": 1, "topic": "/Arm/Level"}),
/// );
/// assert_eq!(key_tint(&tab, &key), None);
/// let blue = Color32::from_rgb(70, 130, 230);
/// let mut tints = serde_json::Map::new();
/// set_tint_in(&mut tints, "/Arm/Level", Some(blue));
/// set_tints(&mut tab, tints);
/// assert_eq!(key_tint(&tab, &key), Some(blue));
/// key.properties.insert(KEY_TINT.into(), false.into());
/// assert_eq!(key_tint(&tab, &key), None);
/// ```
pub fn key_tint(tab: &Tab, widget: &WidgetContainer) -> Option<Color32> {
    if !key_takes_tint(widget) {
        return None;
    }
    tint_in(&tints(tab), &radio_topic(widget)?)
}

/// A tint for a new group on `tab`: the first of [`PALETTE`] no group there
/// has (the first if all are used).
///
/// ```
/// use raptaboard::deck::tint::{set_tint_in, set_tints, unused_tint, PALETTE};
/// let mut tab = raptaboard_layout::Tab::new_deck("Deck", "mk2");
/// assert_eq!(unused_tint(&tab), PALETTE[0]);
/// let mut tints = serde_json::Map::new();
/// set_tint_in(&mut tints, "/A", Some(PALETTE[0]));
/// set_tints(&mut tab, tints);
/// assert_eq!(unused_tint(&tab), PALETTE[1]);
/// ```
pub fn unused_tint(tab: &Tab) -> Color32 {
    let used = tints(tab);
    PALETTE
        .into_iter()
        .find(|c| !used.keys().any(|t| tint_in(&used, t) == Some(*c)))
        .unwrap_or(PALETTE[0])
}

/// Draws `tint` over a key's widget at `rect` (its card).
pub fn draw_tint(painter: &egui::Painter, rect: Rect, tint: Color32) {
    let [r, g, b, _] = tint.to_srgba_unmultiplied();
    painter.rect_filled(
        rect,
        card::CORNER_RADIUS,
        Color32::from_rgba_unmultiplied(r, g, b, TINT_ALPHA),
    );
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn tints_live_in_the_deck_object_and_go_when_empty() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        assert!(tints(&tab).is_empty());
        let mut t = Map::new();
        set_tint_in(&mut t, "/A", Some(PALETTE[2]));
        set_tints(&mut tab, t);
        assert_eq!(
            tab.extra[DECK_KEY][TINTS]["/A"],
            props::color_json(PALETTE[2])
        );
        assert_eq!(tab.deck_model(), Some("mk2"), "the model kept");
        set_tints(&mut tab, Map::new());
        assert!(tab.extra[DECK_KEY].get(TINTS).is_none());
        // A plain tab has nowhere to keep them.
        let mut plain = Tab::new("Pit");
        let mut t = Map::new();
        set_tint_in(&mut t, "/A", Some(PALETTE[0]));
        set_tints(&mut plain, t);
        assert!(plain.extra.is_empty());
        // Every palette color used: the first again.
        let mut t = Map::new();
        for (i, c) in PALETTE.iter().enumerate() {
            set_tint_in(&mut t, &format!("/{i}"), Some(*c));
        }
        set_tints(&mut tab, t);
        assert_eq!(unused_tint(&tab), PALETTE[0]);
        // Only Radio keys have a group.
        let toggle = WidgetContainer {
            title: "t".into(),
            rect: raptaboard_layout::Rect {
                x: 0.0,
                y: 0.0,
                width: 128.0,
                height: 128.0,
            },
            widget_type: "Toggle Button".into(),
            properties: serde_json::json!({"topic": "/0"})
                .as_object()
                .unwrap()
                .clone(),
            extra: Map::new(),
        };
        assert_eq!(radio_topic(&toggle), None);
        assert_eq!(key_tint(&tab, &toggle), None);
    }
}
