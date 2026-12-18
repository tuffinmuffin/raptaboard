//! The Radio wizard's rules (`docs/streamdeck.md` C8): a Radio group made in
//! one go, one [`Label`](crate::widgets::builtin::label) key per choice, each
//! writing its value to the group's topic and lit while the topic holds it
//! (C2). Plain rules here, no egui: which keys the group goes on, and the
//! widgets it makes. The dialog is `ui/radio_wizard.rs`.
//!
//! Written by Claude.

use nt4::Value;
use raptaboard_layout::{GridLayout, Rect, WidgetContainer};

use super::action::{self, DECK_ACTION, KeyAction, Kind};
use super::model::DeckModel;
use crate::types::chooser;
use crate::types::enums::{self, Source};
use crate::widgets::builtin::enums::listed_states_on as enum_states;
use crate::widgets::builtin::label;

/// A Radio group to make: the topic its keys write, the type to publish it
/// as if nobody has, and each key's label and value.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioGroup {
    /// The topic every key writes, like `/Scoring/Level`.
    pub topic: String,
    /// The NT type to publish the topic as if nobody has yet (`"int"`), or
    /// `None` to write only a topic the server has.
    pub nt_type: Option<String>,
    /// Each key's label and the value it writes, in order.
    pub choices: Vec<(String, Value)>,
}

/// Which way the keys go from the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right, then on to the next row.
    Across,
    /// Top to bottom, then on to the next column.
    Down,
    /// A block this many keys wide (cut at the deck's edge), filled row by
    /// row downwards.
    Block(u8),
}

/// Names found for a Radio group's choices, to fill the wizard's table.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    /// Where they came from, for the button: `the Enum Toggle "Arm"`.
    pub from: String,
    /// The topic the keys write: the one asked about, or a chooser's
    /// `selected`.
    pub topic: String,
    /// The type to publish it as if nobody has (a chooser's `selected`,
    /// which the dashboard publishes).
    pub nt_type: Option<String>,
    /// Each choice's name and value.
    pub choices: Vec<(String, Value)>,
}

/// The topics [`named`] reads for `topic`, given every topic on the server
/// as (name, NT type), to subscribe while the wizard is open: a string[] of
/// names beside it, or a chooser table's options.
pub fn names_topics(topic: &str, topics: &[(String, String)]) -> Vec<String> {
    let topic = topic.trim();
    match enums::guess(topic, topics) {
        (Source::Chooser, _) => vec![format!(
            "{}/{}",
            topic.trim_end_matches('/'),
            chooser::OPTIONS
        )],
        (Source::Topic, Some(options)) => vec![options],
        _ => Vec::new(),
    }
}

/// Names for a Radio group on `topic`, if any are known: an Enum widget in
/// `layout` listing its states, else a string[] topic of names beside it
/// (`modeOptions` for `mode`, as the Enum widgets guess), else, for a
/// chooser table, its options (written to its `selected`). `value` reads a
/// topic's value now; `topics` is every topic on the server as (name, NT
/// type).
///
/// ```
/// use nt4::Value;
/// use raptaboard::deck::radio::named;
/// let topics = vec![
///     ("/Arm/level".to_string(), "int".to_string()),
///     ("/Arm/levelOptions".to_string(), "string[]".to_string()),
/// ];
/// let names = Value::StringArray(vec!["Low".into(), "High".into()]);
/// let read = |t: &str| (t == "/Arm/levelOptions").then(|| names.clone());
/// let n = named("/Arm/level", &Default::default(), &topics, read).unwrap();
/// assert_eq!(n.choices[1], ("High".to_owned(), Value::Int(1)));
/// assert_eq!(n.from, "/Arm/levelOptions");
/// ```
pub fn named(
    topic: &str,
    layout: &raptaboard_layout::ElasticLayout,
    topics: &[(String, String)],
    value: impl Fn(&str) -> Option<Value>,
) -> Option<Named> {
    let topic = topic.trim();
    if topic.is_empty() {
        return None;
    }
    let pairs = |states: Vec<enums::State>| -> Vec<(String, Value)> {
        states.into_iter().map(|s| (s.name, s.value)).collect()
    };
    if let Some((title, states)) = enum_states(topic, layout) {
        return Some(Named {
            from: format!("the enum widget \"{title}\""),
            topic: topic.to_owned(),
            nt_type: None,
            choices: pairs(states),
        });
    }
    let names = |t: &str| match value(t) {
        Some(Value::StringArray(names)) if !names.is_empty() => Some(names),
        _ => None,
    };
    match enums::guess(topic, topics) {
        (Source::Chooser, _) => {
            let table = topic.trim_end_matches('/');
            let options = names(&format!("{table}/{}", chooser::OPTIONS))?;
            Some(Named {
                from: "the chooser's options".to_owned(),
                topic: format!("{table}/{}", chooser::SELECTED),
                nt_type: Some("string".to_owned()),
                choices: options
                    .into_iter()
                    .map(|o| (o.clone(), Value::String(o)))
                    .collect(),
            })
        }
        (Source::Topic, Some(options)) => {
            let whole = topics.iter().any(|(n, t)| n == topic && t == "int");
            let list = names(&options)?;
            Some(Named {
                from: options.clone(),
                topic: topic.to_owned(),
                nt_type: None,
                choices: pairs(enums::named_states(&list, whole)),
            })
        }
        _ => None,
    }
}

/// Whether key (`column`, `row`) is taken, by any part of a widget or list
/// on `grid`. Keys are `cell` grid pixels square.
///
/// ```
/// use raptaboard::deck::radio::taken;
/// let mut grid = raptaboard_layout::GridLayout::default();
/// grid.containers.push(raptaboard::widgets::builtin::label::new_label("A", 128.0, 0.0, 128.0));
/// assert!(taken(&grid, (1, 0), 128.0));
/// assert!(!taken(&grid, (0, 0), 128.0));
/// ```
pub fn taken(grid: &GridLayout, (column, row): (u8, u8), cell: f64) -> bool {
    let key = key_rect(column, row, cell);
    crate::grid::items(grid)
        .iter()
        .any(|(_, rect)| overlaps(rect, &key))
}

/// The keys for `count` choices on a Deck tab of `model` holding `grid`,
/// from key (`column`, `row`) going `direction`, past keys that are taken
/// (by any part of a widget or list). What doesn't fit on the deck carries
/// on the same way into the parking area past its edge, to be dragged on
/// later ([`off_deck`] counts them): rows below the deck for
/// [`Direction::Across`] and a block, columns to its right for
/// [`Direction::Down`]. `None` if even that runs out. The start can be in
/// the parking area too. Keys are `cell` grid pixels square.
///
/// ```
/// use raptaboard::deck::model::DeckModel;
/// use raptaboard::deck::radio::{Direction, free_keys, off_deck};
/// let mk2 = DeckModel::of("mk2"); // 5 x 3 keys, 7 x 5 with its parking area
/// let empty = raptaboard_layout::GridLayout::default();
/// let keys = free_keys(&empty, mk2, (3, 0), Direction::Across, 3, 128.0).unwrap();
/// assert_eq!(keys, [(3, 0), (4, 0), (0, 1)]);
/// // A block two keys wide, row by row.
/// let block = free_keys(&empty, mk2, (3, 1), Direction::Block(2), 4, 128.0).unwrap();
/// assert_eq!(block, [(3, 1), (4, 1), (3, 2), (4, 2)]);
/// // Six from the last key: five go on the row below the deck.
/// let past = free_keys(&empty, mk2, (4, 2), Direction::Across, 6, 128.0).unwrap();
/// assert_eq!(past[1..], [(0, 3), (1, 3), (2, 3), (3, 3), (4, 3)]);
/// assert_eq!(off_deck(&past, mk2), 5);
/// ```
pub fn free_keys(
    grid: &GridLayout,
    model: DeckModel,
    (column, row): (u8, u8),
    direction: Direction,
    count: usize,
    cell: f64,
) -> Option<Vec<(u8, u8)>> {
    let free = |&k: &(u8, u8)| !taken(grid, k, cell);
    let park = model.parking();
    // The deck's columns (or rows), or the parking area's past them if the
    // start is there.
    let span = |at: u8, deck: u8, all: u8| if at < deck { 0..deck } else { deck..all };
    let order: Vec<(u8, u8)> = match direction {
        Direction::Across => {
            let cols = span(column, model.columns, park.columns);
            (row..park.rows)
                .flat_map(|r| cols.clone().map(move |c| (c, r)))
                .skip_while(|&k| k != (column, row))
                .collect()
        }
        Direction::Down => {
            let rows = span(row, model.rows, park.rows);
            (column..park.columns)
                .flat_map(|c| rows.clone().map(move |r| (c, r)))
                .skip_while(|&k| k != (column, row))
                .collect()
        }
        Direction::Block(wide) => {
            let end = column.saturating_add(wide.max(1)).min(park.columns);
            (row..park.rows)
                .flat_map(|r| (column..end).map(move |c| (c, r)))
                .collect()
        }
    };
    let keys: Vec<(u8, u8)> = order.into_iter().filter(free).take(count).collect();
    (keys.len() == count).then_some(keys)
}

/// How many of `keys` are past `model`'s keys, in the parking area: not on
/// the deck until dragged onto it.
pub fn off_deck(keys: &[(u8, u8)], model: DeckModel) -> usize {
    keys.iter()
        .filter(|&&(c, r)| c >= model.columns || r >= model.rows)
        .count()
}

/// Key (`column`, `row`)'s rect, `cell` grid pixels a key.
fn key_rect(column: u8, row: u8, cell: f64) -> Rect {
    Rect {
        x: f64::from(column) * cell,
        y: f64::from(row) * cell,
        width: cell,
        height: cell,
    }
}

/// Whether two rects share any area (touching edges don't count).
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

impl RadioGroup {
    /// The group's keys as Labels at `keys` (one per choice, in order),
    /// `cell` grid pixels a key, each with its Radio action.
    ///
    /// ```
    /// use nt4::Value;
    /// use raptaboard::deck::radio::RadioGroup;
    /// let group = RadioGroup {
    ///     topic: "/Scoring/Level".into(),
    ///     nt_type: Some("int".into()),
    ///     choices: vec![("Low".into(), Value::Double(0.0)), ("High".into(), Value::Double(1.0))],
    /// };
    /// let made = group.widgets(&[(0, 0), (1, 0)], 128.0);
    /// assert_eq!(made[1].title, "High");
    /// assert_eq!(made[1].rect.x, 128.0);
    /// ```
    pub fn widgets(&self, keys: &[(u8, u8)], cell: f64) -> Vec<WidgetContainer> {
        self.choices
            .iter()
            .zip(keys)
            .map(|((name, value), &(c, r))| {
                let mut w = label::new_label(name, f64::from(c) * cell, f64::from(r) * cell, cell);
                let action = KeyAction {
                    kind: Kind::Radio(value.clone()),
                    topic: Some(self.topic.clone()),
                    nt_type: self.nt_type.clone(),
                };
                w.properties.insert(DECK_ACTION.into(), action.to_json());
                w
            })
            .collect()
    }

    /// What's wrong with the group, if anything, to say before making it:
    /// no topic, no choices, an unnamed choice, or two choices with the same
    /// value (they'd light together).
    ///
    /// ```
    /// use nt4::Value;
    /// use raptaboard::deck::radio::RadioGroup;
    /// let mut group = RadioGroup { topic: "".into(), nt_type: None, choices: vec![] };
    /// assert_eq!(group.problem(), Some("Pick the topic the keys write"));
    /// group.topic = "/Level".into();
    /// group.choices = vec![("A".into(), Value::Double(1.0)), ("B".into(), Value::Int(1))];
    /// assert_eq!(group.problem(), Some("Two choices write the same value"));
    /// ```
    pub fn problem(&self) -> Option<&'static str> {
        if self.topic.trim().is_empty() {
            return Some("Pick the topic the keys write");
        }
        if self.choices.is_empty() {
            return Some("Add the choices, one a line");
        }
        if self.choices.iter().any(|(name, _)| name.is_empty()) {
            return Some("Every choice needs a name");
        }
        let values: Vec<&Value> = self.choices.iter().map(|(_, v)| v).collect();
        for (i, a) in values.iter().enumerate() {
            if values[i + 1..].iter().any(|b| action::same(a, b)) {
                return Some("Two choices write the same value");
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn widget_at(column: f64, row: f64, wide: f64) -> WidgetContainer {
        let mut w = label::new_label("x", column * 128.0, row * 128.0, 128.0);
        w.rect.width = wide * 128.0;
        w
    }

    #[test]
    fn keys_skip_taken_ones_and_wrap() {
        let mk2 = DeckModel::of("mk2");
        // Keys (1,0) and (2,0) under one wide widget, and (0,1).
        let grid = GridLayout {
            containers: vec![widget_at(1.0, 0.0, 2.0), widget_at(0.0, 1.0, 1.0)],
            ..GridLayout::default()
        };
        let across = free_keys(&grid, mk2, (0, 0), Direction::Across, 4, 128.0).unwrap();
        assert_eq!(across, [(0, 0), (3, 0), (4, 0), (1, 1)]);
        let down = free_keys(&grid, mk2, (0, 0), Direction::Down, 3, 128.0).unwrap();
        assert_eq!(down, [(0, 0), (0, 2), (1, 1)]);
        // A block 2 wide from (0,0): (1,0) and (0,1) taken.
        let block = free_keys(&grid, mk2, (0, 0), Direction::Block(2), 3, 128.0).unwrap();
        assert_eq!(block, [(0, 0), (1, 1), (0, 2)]);
        // Past the deck's last key: on along the row below it.
        let past = free_keys(&grid, mk2, (4, 2), Direction::Across, 3, 128.0).unwrap();
        assert_eq!(past, [(4, 2), (0, 3), (1, 3)]);
        assert_eq!(off_deck(&past, mk2), 2);
        // Down past the deck: the column to its right.
        let right = free_keys(&grid, mk2, (4, 1), Direction::Down, 3, 128.0).unwrap();
        assert_eq!(right, [(4, 1), (4, 2), (5, 0)]);
        // A start in the parking area keeps to it.
        let parked = free_keys(&grid, mk2, (5, 0), Direction::Across, 3, 128.0).unwrap();
        assert_eq!(parked, [(5, 0), (6, 0), (5, 1)]);
        // From (4,2) along the rows: 1 + two rows of 5 below = 11.
        assert!(free_keys(&grid, mk2, (4, 2), Direction::Across, 11, 128.0).is_some());
        assert_eq!(
            free_keys(&grid, mk2, (4, 2), Direction::Across, 12, 128.0),
            None
        );
    }

    #[test]
    fn the_keys_made_are_labels_writing_their_values() {
        let group = RadioGroup {
            topic: "/Level".into(),
            nt_type: Some("int".into()),
            choices: vec![
                ("Low".into(), Value::Double(0.0)),
                ("Mid".into(), Value::Double(1.0)),
                ("High".into(), Value::Double(2.0)),
            ],
        };
        assert_eq!(group.problem(), None);
        let made = group.widgets(&[(0, 0), (1, 0), (2, 0)], 128.0);
        assert_eq!(made.len(), 3);
        let a = KeyAction::of(&made[2]).unwrap();
        assert_eq!(a.kind, Kind::Radio(Value::Double(2.0)));
        assert_eq!(a.target(&made[2]), Some("/Level"));
        assert_eq!(a.nt_type.as_deref(), Some("int"));
        assert_eq!(
            made[2].properties[DECK_ACTION],
            serde_json::json!({"kind": "radio", "value": 2.0, "topic": "/Level", "type": "int"})
        );
    }

    #[test]
    fn problems_are_named_before_making_it() {
        let ok = RadioGroup {
            topic: "/Level".into(),
            nt_type: None,
            choices: vec![("Low".into(), Value::Double(0.0))],
        };
        assert_eq!(ok.problem(), None);
        let empty = RadioGroup {
            choices: vec![],
            ..ok.clone()
        };
        assert_eq!(empty.problem(), Some("Add the choices, one a line"));
        let unnamed = RadioGroup {
            choices: vec![(String::new(), Value::Double(3.0))],
            ..ok
        };
        assert_eq!(unnamed.problem(), Some("Every choice needs a name"));
    }
}
