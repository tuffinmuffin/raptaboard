//! Which Deck tab the Stream Deck shows (`docs/streamdeck.md` A3, A4): the
//! one picked in the top bar's `Deck:` dropdown, by a "Switch deck tab"
//! key, or by the robot through a string topic. Kept in the layout file's
//! raptaboard-only `"stream_deck"` object (Elastic ignores it):
//!
//! ```json
//! "stream_deck": {"active_tab": "Deck: driver", "topic": "/raptaboard/Deck/SelectedTab", "follow_robot": false}
//! ```
//!
//! Each part is left out at its default (the first Deck tab, the default
//! topic, following the robot). Plain rules here, no egui or NetworkTables
//! connection; `ui/deck_out.rs` publishes and reads the topic.
//!
//! Written by Claude.

use nt4::Value;
use raptaboard_layout::{ElasticLayout, Tab};
use serde::{Deserialize, Serialize};

use super::model::DeckModel;

/// The layout file's key for [`DeckChoice`].
pub const LAYOUT_KEY: &str = "stream_deck";

/// The topic the active Deck tab's name is published on, and the robot
/// writes to choose one, unless the layout names another.
pub const DEFAULT_TOPIC: &str = "/raptaboard/Deck/SelectedTab";

/// Which Deck tab the deck shows, and how the robot can change it, as the
/// layout file keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckChoice {
    /// The Deck tab shown, by name; the first Deck tab if not set or no
    /// Deck tab has this name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<String>,
    /// The topic the choice is published on and read from; [`DEFAULT_TOPIC`]
    /// if not set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    /// Whether the robot's writes to the topic choose the tab; on if not set.
    /// Off, the topic only reports the choice made here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_robot: Option<bool>,
}

impl DeckChoice {
    /// What `layout` says (the defaults where it says nothing).
    ///
    /// ```
    /// use raptaboard::deck::choice::DeckChoice;
    /// let mut layout = raptaboard_layout::ElasticLayout::default();
    /// assert_eq!(DeckChoice::of(&layout), DeckChoice::default());
    /// let choice = DeckChoice { follow_robot: Some(false), ..DeckChoice::default() };
    /// choice.write_to(&mut layout);
    /// assert_eq!(DeckChoice::of(&layout), choice);
    /// // Back to the defaults: nothing left in the file.
    /// DeckChoice::default().write_to(&mut layout);
    /// assert!(layout.extra.is_empty());
    /// ```
    pub fn of(layout: &ElasticLayout) -> DeckChoice {
        layout
            .extra
            .get(LAYOUT_KEY)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    /// Put this into `layout`, or take it out if it's all defaults.
    pub fn write_to(&self, layout: &mut ElasticLayout) {
        match serde_json::to_value(self) {
            Ok(v) if *self != DeckChoice::default() => {
                layout.extra.insert(LAYOUT_KEY.into(), v);
            }
            _ => {
                layout.extra.remove(LAYOUT_KEY);
            }
        }
    }

    /// The topic the choice is published on.
    pub fn topic(&self) -> &str {
        self.topic
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(DEFAULT_TOPIC)
    }

    /// Whether the robot's writes choose the tab.
    pub fn follows_robot(&self) -> bool {
        self.follow_robot.unwrap_or(true)
    }

    /// The index in `layout.tabs` of the Deck tab shown: the one named
    /// [`active_tab`](Self::active_tab), else the first Deck tab; `None`
    /// with no Deck tab.
    ///
    /// ```
    /// use raptaboard::deck::choice::DeckChoice;
    /// use raptaboard_layout::{ElasticLayout, Tab};
    /// let mut layout = ElasticLayout::default(); // two normal tabs
    /// assert_eq!(DeckChoice::default().active(&layout), None);
    /// layout.tabs.push(Tab::new_deck("Driver", "mk2"));
    /// layout.tabs.push(Tab::new_deck("Pit", "mini"));
    /// assert_eq!(DeckChoice::default().active(&layout), Some(2));
    /// let pit = DeckChoice { active_tab: Some("Pit".into()), ..DeckChoice::default() };
    /// assert_eq!(pit.active(&layout), Some(3));
    /// ```
    pub fn active(&self, layout: &ElasticLayout) -> Option<usize> {
        let decks = deck_tabs(layout);
        self.active_tab
            .as_deref()
            .and_then(|name| decks.iter().copied().find(|&i| layout.tabs[i].name == name))
            .or_else(|| decks.first().copied())
    }
}

/// The indexes in `layout.tabs` of its Deck tabs, in order.
pub fn deck_tabs(layout: &ElasticLayout) -> Vec<usize> {
    layout
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| is_deck(t))
        .map(|(i, _)| i)
        .collect()
}

fn is_deck(tab: &Tab) -> bool {
    DeckModel::of_tab(tab).is_some()
}

/// The Deck tab a value written to the topic asks for (A4): a Deck tab's
/// name, or its index counting only Deck tabs from 0 (a number, or text
/// that's a whole number and no Deck tab's name). `Err` holds the value as
/// text when no Deck tab matches, for the warning.
///
/// ```
/// use nt4::Value;
/// use raptaboard::deck::choice::requested;
/// use raptaboard_layout::{ElasticLayout, Tab};
/// let mut layout = ElasticLayout::default(); // two normal tabs
/// layout.tabs.push(Tab::new_deck("Driver", "mk2"));
/// layout.tabs.push(Tab::new_deck("Pit", "mini"));
/// assert_eq!(requested(&Value::String("Pit".into()), &layout), Ok(3));
/// assert_eq!(requested(&Value::Int(0), &layout), Ok(2));
/// assert_eq!(requested(&Value::String("1".into()), &layout), Ok(3));
/// assert_eq!(requested(&Value::String("Auto".into()), &layout), Err("Auto".into()));
/// ```
pub fn requested(value: &Value, layout: &ElasticLayout) -> Result<usize, String> {
    let decks = deck_tabs(layout);
    let by_index = |n: f64| {
        (n >= 0.0 && n.fract() == 0.0)
            .then(|| decks.get(n as usize).copied())
            .flatten()
    };
    let (found, shown) = match value {
        Value::String(name) => {
            let named = decks
                .iter()
                .copied()
                .find(|&i| layout.tabs[i].name == *name);
            let index = || name.trim().parse::<f64>().ok().and_then(by_index);
            (named.or_else(index), name.clone())
        }
        Value::Int(n) => (by_index(*n as f64), n.to_string()),
        Value::Double(n) => (by_index(*n), n.to_string()),
        Value::Float(n) => (by_index(f64::from(*n)), n.to_string()),
        other => (None, format!("{other:?}")),
    };
    found.ok_or(shown)
}

/// After tab `renamed` was renamed from `old`: keeps `layout`'s choice on
/// it, so renaming the Deck tab shown doesn't switch the deck.
///
/// ```
/// use raptaboard::deck::choice::{DeckChoice, follow_rename};
/// let mut layout = raptaboard_layout::ElasticLayout::default();
/// DeckChoice { active_tab: Some("Driver".into()), ..DeckChoice::default() }.write_to(&mut layout);
/// follow_rename(&mut layout, "Driver", "Driver 2");
/// assert_eq!(DeckChoice::of(&layout).active_tab.as_deref(), Some("Driver 2"));
/// ```
pub fn follow_rename(layout: &mut ElasticLayout, old: &str, new: &str) {
    let mut choice = DeckChoice::of(layout);
    if choice.active_tab.as_deref() == Some(old) {
        choice.active_tab = Some(new.to_owned());
        choice.write_to(layout);
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn layout() -> ElasticLayout {
        let mut layout = ElasticLayout::default();
        layout.tabs.push(Tab::new_deck("Driver", "mk2"));
        layout.tabs.push(Tab::new_deck("Pit", "mini"));
        layout
    }

    #[test]
    fn an_unknown_active_tab_falls_back_to_the_first_deck_tab() {
        let layout = layout();
        let gone = DeckChoice {
            active_tab: Some("Gone".into()),
            ..DeckChoice::default()
        };
        assert_eq!(gone.active(&layout), Some(2));
        // A normal tab's name doesn't count.
        let normal = DeckChoice {
            active_tab: Some(layout.tabs[0].name.clone()),
            ..DeckChoice::default()
        };
        assert_eq!(normal.active(&layout), Some(2));
    }

    #[test]
    fn requests_that_match_no_deck_tab_say_what_was_asked() {
        let layout = layout();
        assert_eq!(requested(&Value::Int(2), &layout), Err("2".into()));
        assert_eq!(requested(&Value::Int(-1), &layout), Err("-1".into()));
        assert_eq!(requested(&Value::Double(0.5), &layout), Err("0.5".into()));
        assert_eq!(requested(&Value::Double(1.0), &layout), Ok(3));
        assert_eq!(requested(&Value::Float(0.0), &layout), Ok(2));
        assert!(requested(&Value::Boolean(true), &layout).is_err());
        // A normal tab's name isn't a Deck tab.
        let normal = Value::String(layout.tabs[0].name.clone());
        assert!(requested(&normal, &layout).is_err());
    }

    #[test]
    fn a_tab_named_like_a_number_wins_over_the_index() {
        let mut layout = layout();
        layout.tabs.push(Tab::new_deck("0", "xl"));
        assert_eq!(requested(&Value::String("0".into()), &layout), Ok(4));
        assert_eq!(requested(&Value::Int(0), &layout), Ok(2));
    }

    #[test]
    fn the_topic_and_follow_have_defaults() {
        let mut choice = DeckChoice::default();
        assert_eq!(choice.topic(), DEFAULT_TOPIC);
        assert!(choice.follows_robot());
        choice.topic = Some("  ".into());
        assert_eq!(choice.topic(), DEFAULT_TOPIC);
        choice.topic = Some("/Deck/Tab".into());
        assert_eq!(choice.topic(), "/Deck/Tab");
    }

    #[test]
    fn renaming_another_tab_leaves_the_choice() {
        let mut layout = layout();
        DeckChoice {
            active_tab: Some("Pit".into()),
            ..DeckChoice::default()
        }
        .write_to(&mut layout);
        follow_rename(&mut layout, "Driver", "Driver 2");
        assert_eq!(DeckChoice::of(&layout).active_tab.as_deref(), Some("Pit"));
    }

    #[test]
    fn a_broken_object_reads_as_the_defaults() {
        let mut layout = layout();
        layout.extra.insert(LAYOUT_KEY.into(), serde_json::json!(5));
        assert_eq!(DeckChoice::of(&layout), DeckChoice::default());
    }
}
