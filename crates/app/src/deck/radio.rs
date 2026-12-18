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
/// starting at key (`column`, `row`) and going `direction`, past keys that
/// are taken (by any part of a widget or list). Keys that don't fit on the
/// deck go in the parking area past it, free spots in reading order, to be
/// dragged on later: [`off_deck`] counts them. `None` only if even the
/// parking area is full. Keys are `cell` grid pixels square.
///
/// ```
/// use raptaboard::deck::model::DeckModel;
/// use raptaboard::deck::radio::{Direction, free_keys, off_deck};
/// let mk2 = DeckModel::of("mk2"); // 5 x 3 keys
/// let empty = raptaboard_layout::GridLayout::default();
/// let keys = free_keys(&empty, mk2, (3, 0), Direction::Across, 3, 128.0).unwrap();
/// assert_eq!(keys, [(3, 0), (4, 0), (0, 1)]);
/// // A block two keys wide, row by row.
/// let block = free_keys(&empty, mk2, (3, 1), Direction::Block(2), 4, 128.0).unwrap();
/// assert_eq!(block, [(3, 1), (4, 1), (3, 2), (4, 2)]);
/// // Six from the last key: five go past the deck, to drag on later.
/// let past = free_keys(&empty, mk2, (4, 2), Direction::Across, 6, 128.0).unwrap();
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
    let (columns, rows) = (model.columns, model.rows);
    let on_deck: Vec<(u8, u8)> = match direction {
        Direction::Across => (0..rows)
            .flat_map(|r| (0..columns).map(move |c| (c, r)))
            .skip_while(|&k| k != (column, row))
            .collect(),
        Direction::Down => (0..columns)
            .flat_map(|c| (0..rows).map(move |r| (c, r)))
            .skip_while(|&k| k != (column, row))
            .collect(),
        Direction::Block(wide) => {
            let end = column.saturating_add(wide.max(1)).min(columns);
            (row..rows)
                .flat_map(|r| (column..end).map(move |c| (c, r)))
                .collect()
        }
    };
    let park = model.parking();
    let parking = (0..park.rows)
        .flat_map(|r| (0..park.columns).map(move |c| (c, r)))
        .filter(|&(c, r)| c >= columns || r >= rows);
    let keys: Vec<(u8, u8)> = on_deck
        .into_iter()
        .chain(parking)
        .filter(free)
        .take(count)
        .collect();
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
        // Past the deck's last key, into the parking area (7 x 5) in reading
        // order: the two columns right of row 0 first.
        let past = free_keys(&grid, mk2, (4, 2), Direction::Across, 3, 128.0).unwrap();
        assert_eq!(past, [(4, 2), (5, 0), (6, 0)]);
        assert_eq!(off_deck(&past, mk2), 2);
        // The parking area holds 35 - 15 = 20 keys; with (4,2) 21 fit.
        assert!(free_keys(&grid, mk2, (4, 2), Direction::Across, 21, 128.0).is_some());
        assert_eq!(
            free_keys(&grid, mk2, (4, 2), Direction::Across, 22, 128.0),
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
