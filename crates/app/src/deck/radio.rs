//! The Radio wizard's rules (`docs/streamdeck.md` C8): a Radio group made in
//! one go, one [`Label`](crate::widgets::builtin::label) key per choice, each
//! writing its value to the group's topic and lit while the topic holds it
//! (C2). Plain rules here, no egui: which keys the group goes on, and the
//! widgets it makes. The dialog is `ui/radio_wizard.rs`.
//!
//! Written by Claude.

use nt4::Value;
use raptaboard_layout::{GridLayout, LayoutContainer, Rect, WidgetContainer};

use super::action::{self, DECK_ACTION, KeyAction, Kind};
use super::model::DeckModel;
use crate::types::chooser;
use crate::types::enums::{self, Source};
use crate::widgets::builtin::enums as enum_widget;
use crate::widgets::builtin::label;
use crate::widgets::group;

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
/// as (name, NT type), to subscribe while the wizard is open: where an enum
/// widget on it in `layout` gets its names, a string[] of names beside it,
/// or a chooser table's options.
pub fn names_topics(
    topic: &str,
    layout: &raptaboard_layout::ElasticLayout,
    topics: &[(String, String)],
) -> Vec<String> {
    let topic = topic.trim();
    let mut found: Vec<String> = enum_widget::widgets_on(topic, layout)
        .into_iter()
        .flat_map(enum_widget::states_topics)
        .collect();
    found.extend(match enums::guess(topic, topics) {
        (Source::Chooser, _) => vec![format!(
            "{}/{}",
            topic.trim_end_matches('/'),
            chooser::OPTIONS
        )],
        (Source::Topic, Some(options)) => vec![options],
        _ => Vec::new(),
    });
    found.sort();
    found.dedup();
    found
}

/// Names for a Radio group on `topic`, if any are known: an Enum widget on
/// it in `layout` with its states now, from wherever it gets them (written
/// where it writes them: a chooser's `selected`), else a string[] topic of names beside it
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
    for w in enum_widget::widgets_on(topic, layout) {
        let now = value(topic);
        let read: Vec<(String, Value)> = enum_widget::states_topics(w)
            .into_iter()
            .filter_map(|t| Some((t.clone(), value(&t)?)))
            .collect();
        let others = read.iter().map(|(t, v)| (t.as_str(), v)).collect();
        let Ok(choices) = enum_widget::states_now(w, now.as_ref(), &others) else {
            continue;
        };
        let has = |t: &str| topics.iter().any(|(n, _)| n == t);
        let Some((to, ty)) = enum_widget::sends_to(w, &has) else {
            continue;
        };
        if !choices.is_empty() {
            return Some(Named {
                from: format!("the enum widget \"{}\"", w.title),
                topic: to,
                nt_type: ty.map(|t| t.to_string()),
                choices,
            });
        }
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
                topic: chooser::under(
                    table,
                    chooser::pick_key(table, |t| topics.iter().any(|(n, _)| n == t)),
                ),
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

/// Why [`group_keys`] found no room for a group's keys.
pub const NO_ROOM_IN_ONE_PIECE: &str =
    "Not enough room for them in one piece: try a block, or start nearer the top left";
/// Why [`group_keys`] found other widgets in the way.
pub const KEYS_IN_THE_WAY: &str = "Other widgets are in the way: click the picture to start elsewhere, or untick \"Put the keys in a Group\"";

/// The keys for `count` choices in one piece, to put in a Group: a
/// rectangle from key (`column`, `row`) on a Deck tab of `model` holding
/// `grid` (`cell` grid pixels a key), as many keys long as there are
/// choices along the row ([`Direction::Across`]) or down the column
/// ([`Direction::Down`]), or a block that many keys wide and as tall as it
/// takes. Filled row by row; the last row of a block may be short. It can
/// reach into the parking area past the deck, but not past that, and every
/// key in it must be free: else why not ([`NO_ROOM_IN_ONE_PIECE`],
/// [`KEYS_IN_THE_WAY`]).
///
/// ```
/// use raptaboard::deck::model::DeckModel;
/// use raptaboard::deck::radio::{Direction, group_keys, NO_ROOM_IN_ONE_PIECE};
/// let mk2 = DeckModel::of("mk2"); // 5 x 3 keys, 7 x 5 with its parking area
/// let empty = raptaboard_layout::GridLayout::default();
/// let row = group_keys(&empty, mk2, (3, 0), Direction::Across, 3, 128.0).unwrap();
/// assert_eq!(row, [(3, 0), (4, 0), (5, 0)]);
/// let block = group_keys(&empty, mk2, (3, 1), Direction::Block(2), 3, 128.0).unwrap();
/// assert_eq!(block, [(3, 1), (4, 1), (3, 2)]);
/// assert_eq!(
///     group_keys(&empty, mk2, (3, 0), Direction::Across, 5, 128.0),
///     Err(NO_ROOM_IN_ONE_PIECE)
/// );
/// ```
pub fn group_keys(
    grid: &GridLayout,
    model: DeckModel,
    (column, row): (u8, u8),
    direction: Direction,
    count: usize,
    cell: f64,
) -> Result<Vec<(u8, u8)>, &'static str> {
    let park = model.parking();
    let count_u = u32::try_from(count).unwrap_or(u32::MAX);
    let (wide, high) = match direction {
        Direction::Across => (count_u, 1),
        Direction::Down => (1, count_u),
        Direction::Block(w) => {
            let w = u32::from(w.max(1));
            (w.min(count_u.max(1)), count_u.div_ceil(w))
        }
    };
    if u32::from(column) + wide > u32::from(park.columns)
        || u32::from(row) + high > u32::from(park.rows)
    {
        return Err(NO_ROOM_IN_ONE_PIECE);
    }
    let (wide, high) = (wide as u8, high as u8);
    let all: Vec<(u8, u8)> = (row..row + high)
        .flat_map(|r| (column..column + wide).map(move |c| (c, r)))
        .collect();
    if all.iter().any(|&k| taken(grid, k, cell)) {
        return Err(KEYS_IN_THE_WAY);
    }
    Ok(all.into_iter().take(count).collect())
}

/// The first key, along each row from the top left, where [`group_keys`]
/// fits the group: on the deck if it can, else reaching into the parking
/// area. `None` if nowhere.
///
/// ```
/// use raptaboard::deck::model::DeckModel;
/// use raptaboard::deck::radio::{Direction, first_fit};
/// let mk2 = DeckModel::of("mk2");
/// let mut grid = raptaboard_layout::GridLayout::default();
/// grid.containers.push(raptaboard::widgets::builtin::label::new_label("A", 128.0, 0.0, 128.0));
/// // Three along a row: not across the label, so the second row.
/// assert_eq!(first_fit(&grid, mk2, Direction::Across, 3, 128.0), Some((2, 0)));
/// ```
pub fn first_fit(
    grid: &GridLayout,
    model: DeckModel,
    direction: Direction,
    count: usize,
    cell: f64,
) -> Option<(u8, u8)> {
    let park = model.parking();
    let starts = |rows: u8, cols: u8| (0..rows).flat_map(move |r| (0..cols).map(move |c| (c, r)));
    let fits = |&k: &(u8, u8)| group_keys(grid, model, k, direction, count, cell).ok();
    starts(model.rows, model.columns)
        .find(|k| fits(k).is_some_and(|keys| off_deck(&keys, model) == 0))
        .or_else(|| starts(park.rows, park.columns).find(|k| fits(k).is_some()))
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

/// A Radio group already on a Deck tab: every key writing one topic, to
/// open in the wizard again ([`existing`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Existing {
    /// What the wizard starts from: the topic, the type and the choices
    /// (each key's title and value), in key order (along each row, top to
    /// bottom).
    pub group: RadioGroup,
    /// The keys' widgets, in the same order, to reuse their settings.
    pub widgets: Vec<WidgetContainer>,
    /// Each key, (column, row), in the same order.
    pub keys: Vec<(u8, u8)>,
    /// The Group holding exactly these keys, by its index in `layouts`.
    pub holder: Option<usize>,
    /// Keys on the tab itself, by index in `containers`.
    pub loose: Vec<usize>,
    /// Keys inside groups that hold other widgets too: (group, child).
    pub children: Vec<(usize, usize)>,
}

impl Existing {
    /// The key the group starts from: its first.
    pub fn start(&self) -> (u8, u8) {
        self.keys.first().copied().unwrap_or((0, 0))
    }

    /// How its keys go: along a row, down a column, or a block as wide as
    /// its widest row.
    pub fn direction(&self) -> Direction {
        let rows: std::collections::BTreeSet<u8> = self.keys.iter().map(|k| k.1).collect();
        let cols: std::collections::BTreeSet<u8> = self.keys.iter().map(|k| k.0).collect();
        if rows.len() <= 1 {
            Direction::Across
        } else if cols.len() <= 1 {
            Direction::Down
        } else {
            let widest = rows
                .iter()
                .map(|r| self.keys.iter().filter(|k| k.1 == *r).count())
                .max()
                .unwrap_or(1);
            Direction::Block(u8::try_from(widest).unwrap_or(u8::MAX))
        }
    }
}

/// The Radio group writing `topic` on a Deck tab's `grid` (`cell` grid pixels
/// a key), if any key writes it: its keys on the tab and in groups on keys.
///
/// ```
/// use raptaboard::deck::radio::{existing, Direction};
/// use raptaboard::widgets::builtin::label::new_label;
/// let mut grid = raptaboard_layout::GridLayout::default();
/// for (i, name) in ["High", "Low"].iter().enumerate() {
///     let mut w = new_label(name, (1 - i) as f64 * 128.0, 0.0, 128.0);
///     w.properties.insert(
///         "deck_action".into(),
///         serde_json::json!({"kind": "radio", "value": i, "topic": "/Arm/Level"}),
///     );
///     grid.containers.push(w);
/// }
/// let found = existing(&grid, "/Arm/Level", 128.0).unwrap();
/// // In key order: Low on the first key.
/// let names: Vec<&str> = found.group.choices.iter().map(|(n, _)| n.as_str()).collect();
/// assert_eq!(names, ["Low", "High"]);
/// assert_eq!((found.start(), found.direction()), ((0, 0), Direction::Across));
/// assert!(existing(&grid, "/Other", 128.0).is_none());
/// ```
pub fn existing(grid: &GridLayout, topic: &str, cell: f64) -> Option<Existing> {
    let is_key = |w: &WidgetContainer| super::tint::radio_topic(w).as_deref() == Some(topic);
    let key_of = |r: &Rect| {
        let at = |v: f64| (v / cell).round().clamp(0.0, 255.0) as u8;
        (at(r.x), at(r.y))
    };
    // (key, widget, where it is)
    let mut found: Vec<((u8, u8), WidgetContainer, Place)> = Vec::new();
    for (i, w) in grid.containers.iter().enumerate() {
        if is_key(w) {
            found.push((key_of(&w.rect), w.clone(), Place::Loose(i)));
        }
    }
    let mut holder = None;
    for (g, l) in grid.layouts.iter().enumerate() {
        if !group::on_keys(l) {
            continue;
        }
        let mine: Vec<usize> = (0..l.children.len())
            .filter(|&c| is_key(&l.children[c]))
            .collect();
        if mine.is_empty() {
            continue;
        }
        // The first group holding only its keys is its Group; any other
        // group's keys are taken out of that group.
        let held = mine.len() == l.children.len() && holder.is_none();
        if held {
            holder = Some(g);
        }
        for c in mine {
            let child = &l.children[c];
            let place = if held {
                Place::Held
            } else {
                Place::Child(g, c)
            };
            found.push((
                key_of(&group::child_on_tab(l, child.rect)),
                child.clone(),
                place,
            ));
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by_key(|(k, _, _)| (k.1, k.0));
    let first = KeyAction::of(&found[0].1)?;
    let mut ex = Existing {
        group: RadioGroup {
            topic: topic.to_owned(),
            nt_type: first.nt_type.clone(),
            choices: Vec::new(),
        },
        widgets: Vec::new(),
        keys: Vec::new(),
        holder,
        loose: Vec::new(),
        children: Vec::new(),
    };
    for (key, w, place) in found {
        let Some(KeyAction {
            kind: Kind::Radio(value),
            ..
        }) = KeyAction::of(&w)
        else {
            continue;
        };
        match place {
            Place::Loose(i) => ex.loose.push(i),
            Place::Child(g, c) => ex.children.push((g, c)),
            Place::Held => {}
        }
        ex.group.choices.push((w.title.clone(), value));
        ex.keys.push(key);
        ex.widgets.push(w);
    }
    Some(ex)
}

/// Where a key of an [`Existing`] group was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Loose(usize),
    Child(usize, usize),
    /// In the group holding only its keys.
    Held,
}

/// `grid` with `old`'s keys taken out (its Group too, if it has one), so
/// the keys made in their place can go where they were.
pub fn without(grid: &GridLayout, old: &Existing) -> GridLayout {
    let mut grid = grid.clone();
    let mut loose = old.loose.clone();
    loose.sort_unstable();
    for i in loose.into_iter().rev() {
        if i < grid.containers.len() {
            grid.containers.remove(i);
        }
    }
    let mut children = old.children.clone();
    children.sort_unstable();
    for (g, c) in children.into_iter().rev() {
        if let Some(l) = grid.layouts.get_mut(g)
            && c < l.children.len()
        {
            l.children.remove(c);
        }
    }
    if let Some(g) = old.holder
        && g < grid.layouts.len()
    {
        grid.layouts.remove(g);
    }
    grid
}

/// Gives each of `made` (keys just made) the settings of the key in `old`
/// that wrote the same value, if there was one: its widget type and its
/// settings (a background, a font), with the new title, place and action.
pub fn reuse_old(made: &mut [WidgetContainer], old: &[WidgetContainer]) {
    for w in made {
        let (Some(new), Some(action)) = (KeyAction::of(w), w.properties.get(DECK_ACTION).cloned())
        else {
            continue;
        };
        let Kind::Radio(value) = &new.kind else {
            continue;
        };
        let Some(was) = old.iter().find(|o| {
            matches!(KeyAction::of(o), Some(KeyAction { kind: Kind::Radio(v), .. }) if action::same(&v, value))
        }) else {
            continue;
        };
        let mut properties = was.properties.clone();
        properties.insert(DECK_ACTION.into(), action);
        w.widget_type = was.widget_type.clone();
        w.properties = properties;
    }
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

    /// The group's keys at `keys` ([`RadioGroup::widgets`]) inside a Group
    /// on the keys ([`group::KEYS`]) just big enough to hold them, named
    /// after the topic's last part, so they move together.
    ///
    /// ```
    /// use nt4::Value;
    /// use raptaboard::deck::radio::RadioGroup;
    /// use raptaboard::widgets::group::{cells, on_keys, INNER_CELL};
    /// let group = RadioGroup {
    ///     topic: "/Scoring/Level".into(),
    ///     nt_type: None,
    ///     choices: vec![("Low".into(), Value::Int(0)), ("High".into(), Value::Int(1))],
    /// };
    /// let g = group.in_group(&[(2, 1), (3, 1)], 128.0);
    /// assert_eq!((g.title.as_str(), g.rect.x, g.rect.y), ("Level", 256.0, 128.0));
    /// assert!(on_keys(&g));
    /// assert_eq!(cells(&g), (2, 1));
    /// assert_eq!(g.children[1].rect.x, INNER_CELL);
    /// ```
    pub fn in_group(&self, keys: &[(u8, u8)], cell: f64) -> LayoutContainer {
        let first = |f: fn(&(u8, u8)) -> u8| keys.iter().map(f).min().unwrap_or(0);
        let last = |f: fn(&(u8, u8)) -> u8| keys.iter().map(f).max().unwrap_or(0);
        let (c0, r0) = (first(|k| k.0), first(|k| k.1));
        let (wide, high) = (last(|k| k.0) - c0 + 1, last(|k| k.1) - r0 + 1);
        let mut g = group::new_group(Rect {
            x: f64::from(c0) * cell,
            y: f64::from(r0) * cell,
            width: f64::from(wide) * cell,
            height: f64::from(high) * cell,
        });
        g.title = self
            .topic
            .rsplit('/')
            .find(|part| !part.is_empty())
            .unwrap_or("Radio group")
            .to_owned();
        g.properties.insert(group::KEYS.into(), true.into());
        g.properties.insert(group::ROWS.into(), high.into());
        g.children = self
            .widgets(keys, cell)
            .into_iter()
            .zip(keys)
            .map(|(mut w, &(c, r))| {
                w.rect = Rect {
                    x: f64::from(c - c0) * group::INNER_CELL,
                    y: f64::from(r - r0) * group::INNER_CELL,
                    width: group::INNER_CELL,
                    height: group::INNER_CELL,
                };
                w
            })
            .collect();
        g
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

    #[test]
    fn a_groups_keys_are_one_free_rectangle_found_on_the_deck_first() {
        let mk2 = DeckModel::of("mk2");
        let mut grid = GridLayout::default();
        grid.containers.push(widget_at(0.0, 1.0, 1.0));
        // Down the first column: (0, 1) is taken.
        assert_eq!(
            group_keys(&grid, mk2, (0, 0), Direction::Down, 3, 128.0),
            Err(KEYS_IN_THE_WAY)
        );
        let down = group_keys(&grid, mk2, (1, 0), Direction::Down, 3, 128.0).unwrap();
        assert_eq!(down, [(1, 0), (1, 1), (1, 2)]);
        // Past the parking area's bottom.
        assert_eq!(
            group_keys(&grid, mk2, (1, 2), Direction::Down, 4, 128.0),
            Err(NO_ROOM_IN_ONE_PIECE)
        );
        // A block wider than the choices is only as wide as them.
        let narrow = group_keys(&grid, mk2, (2, 0), Direction::Block(3), 2, 128.0).unwrap();
        assert_eq!(narrow, [(2, 0), (3, 0)]);
        assert_eq!(
            group_keys(&grid, mk2, (0, 0), Direction::Across, 0, 128.0),
            Ok(vec![])
        );
        // Six along a row don't fit on the deck: the first row, reaching
        // into the parking area past it.
        assert_eq!(
            first_fit(&grid, mk2, Direction::Across, 6, 128.0),
            Some((0, 0))
        );
        assert_eq!(first_fit(&grid, mk2, Direction::Across, 8, 128.0), None);
        // A block's Group is as tall as its rows, its last row short.
        let group = RadioGroup {
            topic: "/".into(),
            nt_type: None,
            choices: ["A", "B", "C"]
                .iter()
                .enumerate()
                .map(|(i, n)| ((*n).to_owned(), Value::Int(i as i64)))
                .collect(),
        };
        let keys = group_keys(&grid, mk2, (2, 1), Direction::Block(2), 3, 128.0).unwrap();
        let g = group.in_group(&keys, 128.0);
        assert_eq!(g.title, "Radio group");
        assert_eq!(group::cells(&g), (2, 2));
        let at: Vec<(f64, f64)> = g.children.iter().map(|w| (w.rect.x, w.rect.y)).collect();
        assert_eq!(
            at,
            [
                (0.0, 0.0),
                (group::INNER_CELL, 0.0),
                (0.0, group::INNER_CELL)
            ]
        );
    }

    /// A Radio key writing `value` to `/Level`, titled `name`, at `x`, `y`
    /// (pixels, inside a group or on the tab).
    fn level_key(name: &str, value: i64, x: f64, y: f64) -> WidgetContainer {
        let mut w = label::new_label(name, x, y, 128.0);
        w.properties.insert(
            DECK_ACTION.into(),
            serde_json::json!({"kind": "radio", "value": value, "topic": "/Level", "type": "int"}),
        );
        w
    }

    #[test]
    fn an_existing_group_is_found_in_key_order_wherever_its_keys_are() {
        let mut grid = GridLayout::default();
        // A Group of two keys at (1, 1), a loose key at (0, 2), and a key in a
        // group holding another widget too, at (3, 0).
        let held = RadioGroup {
            topic: "/Level".into(),
            nt_type: Some("int".into()),
            choices: vec![("A".into(), Value::Int(1)), ("B".into(), Value::Int(2))],
        }
        .in_group(&[(1, 1), (1, 2)], 128.0);
        let mut mixed = held.clone();
        mixed.rect.x = 3.0 * 128.0;
        mixed.rect.y = 0.0;
        mixed.children = vec![
            level_key("D", 4, 0.0, 0.0),
            label::new_label("Other", 0.0, 128.0, 128.0),
        ];
        grid.layouts = vec![held, mixed];
        grid.containers = vec![widget_at(4.0, 2.0, 1.0), level_key("C", 3, 0.0, 256.0)];
        let found = existing(&grid, "/Level", 128.0).unwrap();
        let names: Vec<&str> = found
            .group
            .choices
            .iter()
            .map(|(n, _)| n.as_str())
            .collect();
        assert_eq!(names, ["D", "A", "C", "B"], "along each row, top to bottom");
        assert_eq!(found.keys, [(3, 0), (1, 1), (0, 2), (1, 2)]);
        assert_eq!(found.group.nt_type.as_deref(), Some("int"));
        assert_eq!(
            (found.holder, found.loose.clone(), found.children.clone()),
            (Some(0), vec![1], vec![(1, 0)])
        );
        assert_eq!(found.direction(), Direction::Block(2), "its widest row");
        // Taken out: the Group, the loose key and the mixed group's key;
        // the rest stays.
        let left = without(&grid, &found);
        assert_eq!(left.layouts.len(), 1);
        assert_eq!(left.layouts[0].children.len(), 1);
        assert_eq!(left.layouts[0].children[0].title, "Other");
        assert_eq!(left.containers.len(), 1);
        assert!(existing(&left, "/Level", 128.0).is_none());
    }

    #[test]
    fn a_groups_layout_is_read_back_and_kept_keys_keep_their_settings() {
        let down = Existing {
            group: RadioGroup {
                topic: "/Level".into(),
                nt_type: None,
                choices: vec![],
            },
            widgets: vec![],
            keys: vec![(2, 0), (2, 1)],
            holder: None,
            loose: vec![],
            children: vec![],
        };
        assert_eq!(down.direction(), Direction::Down);
        let block = Existing {
            keys: vec![(0, 0), (1, 0), (2, 0), (0, 1)],
            ..down.clone()
        };
        assert_eq!(block.direction(), Direction::Block(3));
        assert_eq!(
            Existing {
                keys: vec![],
                ..down
            }
            .start(),
            (0, 0)
        );
        // The key that wrote 2 was a blue Text Display: the new key writing
        // 2 is too, with its new title and action.
        let mut old = level_key("Two", 2, 0.0, 0.0);
        old.widget_type = "Text Display".into();
        old.properties
            .insert("background_color".into(), 4282811110u32.into());
        let group = RadioGroup {
            topic: "/Level".into(),
            nt_type: None,
            choices: vec![
                ("One".into(), Value::Int(1)),
                ("Deux".into(), Value::Int(2)),
            ],
        };
        let mut made = group.widgets(&[(0, 0), (1, 0)], 128.0);
        reuse_old(&mut made, &[old]);
        assert_eq!(made[0].widget_type, "Label");
        assert_eq!(made[1].widget_type, "Text Display");
        assert_eq!(made[1].title, "Deux");
        assert_eq!(made[1].properties["background_color"], 4282811110u32);
        // Saved as a JSON number, read back as a double.
        assert_eq!(
            KeyAction::of(&made[1]).unwrap().kind,
            Kind::Radio(Value::Double(2.0))
        );
    }

    #[test]
    fn an_enum_widget_names_its_group_from_wherever_it_gets_its_names() {
        // An Enum Dropdown whose names are in a topic with no guessable name.
        let layout: raptaboard_layout::ElasticLayout = serde_json::from_value(serde_json::json!({
            "version": 1.0, "grid_size": 128,
            "tabs": [{"name": "A", "grid_layout": {"layouts": [], "containers": [{
                "title": "Intake", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
                "type": "Enum Dropdown",
                "properties": {"topic": "/Intake/mode", "enum_source": "topic",
                               "options_topic": "/Lists/intake"}
            }]}}]
        }))
        .unwrap();
        let topics = vec![("/Intake/mode".to_owned(), "string".to_owned())];
        // Subscribed while the wizard is open.
        assert_eq!(
            names_topics("/Intake/mode", &layout, &topics),
            ["/Lists/intake"]
        );
        let names = Value::StringArray(vec!["In".into(), "Out".into()]);
        let read = |t: &str| (t == "/Lists/intake").then(|| names.clone());
        let n = named("/Intake/mode", &layout, &topics, read).unwrap();
        assert_eq!(n.from, "the enum widget \"Intake\"");
        assert_eq!((n.topic.as_str(), n.nt_type), ("/Intake/mode", None));
        assert_eq!(
            n.choices[1],
            ("Out".to_owned(), Value::String("Out".into()))
        );
        // Before the names arrive, none.
        assert_eq!(named("/Intake/mode", &layout, &topics, |_| None), None);
    }
}
