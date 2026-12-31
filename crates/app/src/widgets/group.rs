//! Group (raptaboard): a card holding a small grid of its own, so widgets
//! inside can sit side by side at any size (a List Layout only stacks
//! them).
//!
//! The group's inner grid is `rows` cells tall (2 unless set), its cells
//! square, and as many columns as fit across the group ([`cells`]): a wider
//! group has more columns, a taller one bigger cells. Widgets inside are
//! saved as if each inner cell were [`INNER_CELL`] pixels, whatever the
//! tab's grid size, and the whole inner grid is scaled to fit the group's
//! card: resizing the group grows or shrinks everything inside, text too (the widgets are drawn at full size
//! on a layer of their own and scaled, [`show`]). The grid rules
//! ([`crate::grid`]) work inside a group unchanged: its children are a
//! grid of their own ([`inner_grid`]), [`INNER_CELL`] to a cell.
//!
//! Saved like a List Layout, in the tab's `layouts`, with the type
//! `"Group"` (raptaboard's own; Elastic shows a placeholder).

use eframe::egui::{self, Pos2, Rect, Vec2};
use nt4::Value;
use raptaboard_layout::{GridLayout, LayoutContainer, Rect as LayoutRect, WidgetContainer};
use serde_json::{Map, Value as Json};
use std::borrow::Cow;

use crate::widgets::shared::{card, props, sharp_text, text_style};

/// A group's `type` in a layout file.
pub const TYPE_NAME: &str = raptaboard_layout::GROUP_TYPE;
/// The inner grid's rows (raptaboard's).
pub const ROWS: &str = "rows";
/// Rows unless set.
pub const DEFAULT_ROWS: u32 = 2;
/// Whether the group is on a Deck tab's keys (raptaboard's; set for every
/// group on a Deck tab, [`crate::deck::model::fit_key_groups`]): its inner
/// cells are then the keys under it, one each, with no title or border, so
/// each widget inside sits on its own keys and is drawn and pressed there
/// as a widget on the tab is ([`ROWS`] kept at its height in keys).
pub const KEYS: &str = "keys";
/// Whether its inner grid's lines show (raptaboard's; on unless set).
pub const GRID_LINES: &str = "grid_lines";
/// Settings for the widgets inside (raptaboard's): an object of widget
/// settings, used by every widget inside in place of its own while
/// [`SHARED_ON`] is set ([`with_shared`]).
pub const SHARED: &str = "shared";
/// Whether a group or list sets [`SHARED_KEYS`] for the widgets inside
/// (raptaboard's; off unless set): on, it sets them all, each from
/// [`SHARED`] or at its usual; off, each widget has its own, and
/// [`SHARED`] is kept for later.
pub const SHARED_ON: &str = "shared_on";
/// A widget's choice to use its group's or list's [`SHARED`] settings
/// (raptaboard's; on unless set): off, it has only its own.
pub const USE_SHARED: &str = "use_shared";
/// The settings a group can share with its widgets: the update period,
/// the value text's size and style, and the title's.
pub const SHARED_KEYS: [&str; 11] = [
    props::PERIOD,
    props::FONT_SIZE,
    text_style::VALUE_STYLE_KEYS[0],
    text_style::VALUE_STYLE_KEYS[1],
    text_style::VALUE_STYLE_KEYS[2],
    text_style::VALUE_STYLE_KEYS[3],
    text_style::TITLE_KEYS[0],
    text_style::TITLE_KEYS[1],
    text_style::TITLE_KEYS[2],
    text_style::TITLE_KEYS[3],
    text_style::TITLE_KEYS[4],
];
/// The gap between a card and the edge of its cells on the tab, in points
/// (the tab's own).
const CARD_GAP: f32 = 4.0;
/// The most columns or rows a group can have.
pub const MAX_CELLS: u32 = raptaboard_layout::GROUP_MAX_CELLS;
/// The size of one inner cell as saved, in pixels: widgets inside are
/// drawn at this scale, then scaled to fit the group.
pub const INNER_CELL: f64 = raptaboard_layout::GROUP_CELL;
/// The gap around each widget inside a group, in saved pixels (scaled with
/// it): the tab's gap between cells.
const CHILD_GAP: f32 = 4.0;
/// A new group's size on the tab, in cells: across and down. Two rows tall
/// for its title plus a 4 by 2 inner grid of fair-sized cells.
pub const NEW_GROUP_CELLS: (f64, f64) = (4.0, 2.0);
/// A widget's resize corner marks inside a group (saved pixels, scaled with
/// it): how far in from the corner, and each line's length.
const RESIZE_MARK_INSET: f32 = 4.0;
const RESIZE_MARKS: [f32; 2] = [6.0, 11.0];
/// The title a new group gets.
pub const NEW_GROUP_TITLE: &str = "Group";

/// Whether `layout` is a group (not a List Layout).
pub fn is_group(layout: &LayoutContainer) -> bool {
    layout.layout_type == TYPE_NAME
}

/// Whether `layout` is a group on a Deck tab's keys ([`KEYS`]).
///
/// ```
/// use raptaboard::widgets::group::{new_group, on_keys};
/// use raptaboard_layout::Rect;
/// let mut g = new_group(Rect { x: 0.0, y: 0.0, width: 256.0, height: 128.0 });
/// assert!(!on_keys(&g));
/// g.properties.insert("keys".into(), true.into());
/// assert!(on_keys(&g));
/// ```
pub fn on_keys(layout: &LayoutContainer) -> bool {
    is_group(layout) && props::flag(&layout.properties, KEYS, false)
}

/// The inner grid's columns and rows. Rows are as set (2 unless set);
/// columns are as many square cells as fit across the group's body. Both
/// are at least enough to hold every widget inside (so a group made too
/// narrow shrinks its widgets rather than cutting them off), and at most
/// [`MAX_CELLS`].
///
/// ```
/// use raptaboard::widgets::group::{cells, new_group};
/// use raptaboard_layout::Rect;
/// // Four tab cells by two: two rows, and four columns fit across.
/// let g = new_group(Rect { x: 0.0, y: 0.0, width: 512.0, height: 256.0 });
/// assert_eq!(cells(&g), (4, 2));
/// // Twice as wide: twice the columns.
/// let wide = new_group(Rect { x: 0.0, y: 0.0, width: 1024.0, height: 256.0 });
/// assert_eq!(cells(&wide), (9, 2));
/// ```
pub fn cells(group: &LayoutContainer) -> (u32, u32) {
    let most = f64::from(MAX_CELLS);
    let rows = props::number(&group.properties, ROWS, f64::from(DEFAULT_ROWS))
        .round()
        .clamp(1.0, most);
    // The body of the card at its size on the tab.
    let r = group.rect;
    let card = Rect::from_min_size(Pos2::ZERO, egui::vec2(r.width as f32, r.height as f32))
        .shrink(CARD_GAP);
    let body = grid_rect(card, group);
    let cell = f64::from(body.height()) / rows;
    let fit = (f64::from(body.width()) / cell.max(1.0)).floor().max(1.0);
    // At least enough for the widgets already inside.
    let reach = |end: fn(&WidgetContainer) -> f64| {
        group
            .children
            .iter()
            .map(|c| (end(c) / INNER_CELL).ceil())
            .fold(0.0, f64::max)
    };
    let cols = fit.max(reach(|c| c.rect.x + c.rect.width)).min(most);
    let rows = rows.max(reach(|c| c.rect.y + c.rect.height)).min(most);
    (cols as u32, rows as u32)
}

/// The inner grid's size, in saved pixels ([`INNER_CELL`] a cell).
pub fn inner_area(group: &LayoutContainer) -> (f64, f64) {
    let (cols, rows) = cells(group);
    (f64::from(cols) * INNER_CELL, f64::from(rows) * INNER_CELL)
}

/// A new, empty group at `rect`.
pub fn new_group(rect: LayoutRect) -> LayoutContainer {
    LayoutContainer {
        title: NEW_GROUP_TITLE.into(),
        rect,
        layout_type: TYPE_NAME.into(),
        properties: Map::new(),
        children: Vec::new(),
        extra: Map::new(),
    }
}

/// `child` of `layout` (a group or a List Layout) as it's shown. While the
/// layout sets the widgets' settings ([`SHARED_ON`]) and the child uses
/// them ([`USE_SHARED`]), each of [`SHARED_KEYS`] is the layout's
/// ([`SHARED`]), or its usual if the layout leaves it unset: the child's
/// own are kept in it, unused, for when it doesn't. Otherwise the child
/// itself.
///
/// ```
/// use raptaboard::widgets::{for_topic, group::{new_group, with_shared}};
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 0.0, y: 0.0, width: 128.0, height: 128.0 };
/// let mut g = new_group(Rect { width: 512.0, height: 256.0, ..at });
/// g.properties.insert("shared".into(), serde_json::json!({"font_size": 24.0}));
/// let mut child = for_topic("/Sine", "double", None, at).unwrap();
/// child.properties.insert("font_size".into(), 30.0.into());
/// child.properties.insert("font_bold".into(), true.into());
/// // Off unless turned on: its own.
/// assert_eq!(with_shared(&g, &child).properties["font_size"], 30.0);
/// g.properties.insert("shared_on".into(), true.into());
/// let shown = with_shared(&g, &child);
/// // On: the group's size, and its usual (not bold) where the group sets
/// // nothing.
/// assert_eq!(shown.properties["font_size"], 24.0);
/// assert!(!shown.properties.contains_key("font_bold"));
/// // Unless it doesn't use them.
/// child.properties.insert("use_shared".into(), false.into());
/// assert_eq!(with_shared(&g, &child).properties["font_size"], 30.0);
/// ```
pub fn with_shared<'a>(
    layout: &LayoutContainer,
    child: &'a WidgetContainer,
) -> Cow<'a, WidgetContainer> {
    if !props::flag(&child.properties, USE_SHARED, true) {
        return Cow::Borrowed(child);
    }
    let Some(shared) = shared(layout) else {
        return Cow::Borrowed(child);
    };
    let differs = |k: &str| child.properties.get(k) != shared.get(k);
    if !SHARED_KEYS.iter().any(|k| differs(k)) {
        return Cow::Borrowed(child);
    }
    let mut shown = child.clone();
    for k in SHARED_KEYS {
        match shared.get(k) {
            Some(v) => {
                shown.properties.insert(k.to_owned(), v.clone());
            }
            None => {
                shown.properties.remove(k);
            }
        }
    }
    Cow::Owned(shown)
}

/// The settings `layout` sets for the widgets inside: all of
/// [`SHARED_KEYS`] while it sets them ([`SHARED_ON`]), none otherwise. A
/// widget's settings dialog greys these out while the widget uses them.
pub fn controlled_keys(layout: &LayoutContainer) -> Vec<&'static str> {
    if shared(layout).is_some() {
        SHARED_KEYS.to_vec()
    } else {
        Vec::new()
    }
}

/// A group's or list's shared settings ([`SHARED`]; maybe none set) while
/// it sets the widgets' settings ([`SHARED_ON`]), or `None`.
pub fn shared(layout: &LayoutContainer) -> Option<&Map<String, Json>> {
    shared_in(&layout.properties)
}

/// [`shared`] from a group's or list's `properties`.
pub fn shared_in(properties: &Map<String, Json>) -> Option<&Map<String, Json>> {
    static NONE: std::sync::LazyLock<Map<String, Json>> = std::sync::LazyLock::new(Map::new);
    if !props::flag(properties, SHARED_ON, false) {
        return None;
    }
    Some(
        properties
            .get(SHARED)
            .and_then(Json::as_object)
            .unwrap_or(&NONE),
    )
}

/// What `group` sets for `child`, for its settings dialog: "update
/// period 0.50 s, text size 24 pt; the rest of the text and title at their
/// usual", or `None` while it sets nothing ([`SHARED_ON`] off). Said
/// whether or not the child uses them ([`USE_SHARED`]), so its dialog can
/// offer them.
pub fn shared_note(group: &LayoutContainer, child: &WidgetContainer) -> Option<String> {
    let shared = shared(group)?;
    let mut using = child.clone();
    using.properties.remove(USE_SHARED);
    let shown = with_shared(group, &using);
    let mut got = Vec::new();
    for k in SHARED_KEYS.into_iter().filter(|k| shared.contains_key(*k)) {
        let what = match k {
            props::PERIOD => format!("update period {:.2} s", props::period_s(&shown)),
            props::FONT_SIZE => format!("text size {} pt", props::font_size(&shown.properties)),
            "title_font_size" => format!(
                "title size {} pt",
                text_style::title_size(&shown.properties)
            ),
            k if k.starts_with("title_") => "title style".to_owned(),
            _ => "text style".to_owned(),
        };
        if !got.contains(&what) {
            got.push(what);
        }
    }
    Some(if got.is_empty() {
        "the update period, text and title, all at their usual".to_owned()
    } else if !SHARED_KEYS.iter().all(|k| shared.contains_key(*k)) {
        format!(
            "{}; the rest of the update period, text and title at their usual",
            got.join(", ")
        )
    } else {
        got.join(", ")
    })
}

/// The group's children as a grid of their own, for the grid rules: each
/// child is `containers[i]`, [`INNER_CELL`] to a cell.
pub fn inner_grid(group: &LayoutContainer) -> GridLayout {
    GridLayout {
        layouts: Vec::new(),
        containers: group.children.clone(),
        extra: Map::new(),
    }
}

/// How a group's inner grid sits on screen: its top-left corner and how
/// many screen points one saved pixel is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mapping {
    /// Where inner (0, 0) is on screen.
    pub origin: Pos2,
    /// Screen points per saved pixel.
    pub scale: f32,
}

impl Mapping {
    /// Where the inner grid of `group` goes for its card on screen at
    /// `card`: in the body below the title, as large as fits with square
    /// cells ([`cells`] makes it fill the body), at the body's top left.
    pub fn of(card: Rect, group: &LayoutContainer) -> Mapping {
        let body = grid_rect(card, group);
        let (w, h) = inner_area(group);
        let scale = (body.width() / w as f32)
            .min(body.height() / h as f32)
            .max(0.01);
        Mapping {
            origin: body.min,
            scale,
        }
    }

    /// An inner rectangle (saved pixels) on screen.
    ///
    /// ```
    /// use eframe::egui::pos2;
    /// use raptaboard::widgets::group::Mapping;
    /// use raptaboard_layout::Rect;
    /// let m = Mapping { origin: pos2(10.0, 20.0), scale: 0.5 };
    /// let r = m.to_screen(&Rect { x: 128.0, y: 0.0, width: 128.0, height: 256.0 });
    /// assert_eq!((r.min.x, r.min.y, r.width(), r.height()), (74.0, 20.0, 64.0, 128.0));
    /// ```
    pub fn to_screen(&self, r: &LayoutRect) -> Rect {
        Rect::from_min_size(
            self.origin + Vec2::new(r.x as f32, r.y as f32) * self.scale,
            Vec2::new(r.width as f32, r.height as f32) * self.scale,
        )
    }

    /// A point on screen in the inner grid's saved pixels.
    pub fn to_inner(&self, p: Pos2) -> (f64, f64) {
        let v = (p - self.origin) / self.scale;
        (f64::from(v.x), f64::from(v.y))
    }

    /// The layer transform drawing the inner grid at full size scaled onto
    /// the card: saved pixels to screen.
    pub fn transform(&self) -> egui::emath::TSTransform {
        egui::emath::TSTransform::new(self.origin.to_vec2(), self.scale)
    }
}

/// The part of a group's card below its title, where its grid goes.
pub fn body_rect(card: Rect) -> Rect {
    card.with_min_y(card.min.y + card::TITLE_HEIGHT)
        .shrink(card::BODY_MARGIN)
}

/// Where `group`'s inner grid goes for its card at `card`: the body below
/// its title, or, on a Deck tab's keys ([`on_keys`]), the whole of its
/// cells on the tab (the card and the gap around it), so each inner cell
/// is a key.
pub fn grid_rect(card: Rect, group: &LayoutContainer) -> Rect {
    if on_keys(group) {
        card.expand(CARD_GAP)
    } else {
        body_rect(card)
    }
}

/// Where `child` (a rectangle inside `group`, in saved inner pixels) is on
/// the tab, in the tab's pixels: for a group on a Deck tab's keys, the
/// keys it's on.
///
/// ```
/// use raptaboard::widgets::group::{child_on_tab, new_group, INNER_CELL};
/// use raptaboard_layout::Rect;
/// // Three keys by one, at the tab's second column (128-pixel cells).
/// let mut g = new_group(Rect { x: 128.0, y: 0.0, width: 384.0, height: 128.0 });
/// g.properties.insert("keys".into(), true.into());
/// g.properties.insert("rows".into(), 1.into());
/// let third = Rect { x: 2.0 * INNER_CELL, y: 0.0, width: INNER_CELL, height: INNER_CELL };
/// let r = child_on_tab(&g, third);
/// assert_eq!((r.x, r.y, r.width, r.height), (384.0, 0.0, 128.0, 128.0));
/// ```
pub fn child_on_tab(group: &LayoutContainer, child: LayoutRect) -> LayoutRect {
    let r = group.rect;
    let card = Rect::from_min_size(Pos2::ZERO, egui::vec2(r.width as f32, r.height as f32))
        .shrink(CARD_GAP);
    let m = Mapping::of(card, group);
    let on = m.to_screen(&child);
    LayoutRect {
        x: r.x + f64::from(on.min.x),
        y: r.y + f64::from(on.min.y),
        width: f64::from(on.width()),
        height: f64::from(on.height()),
    }
}

/// A group on a Deck tab's keys as it's drawn on the screen (on the deck it
/// isn't drawn at all, only its widgets): its keys joined by a tint in the
/// gaps between them and an outline around them, so it's clear which keys
/// belong together. No title: the keys are the deck's, and a title would
/// take a key.
fn draw_key_group(painter: &egui::Painter, visuals: &egui::Visuals, card: Rect) {
    painter.rect(
        card.expand(CARD_GAP / 2.0),
        card::CORNER_RADIUS,
        visuals.selection.bg_fill.gamma_multiply(0.45),
        egui::Stroke::new(2.0, visuals.selection.stroke.color.gamma_multiply(0.8)),
        egui::StrokeKind::Middle,
    );
}

/// The cells a widget `size` (saved pixels) dropped with the pointer at
/// inner point `at` takes in `group`: the inner cell under the pointer as
/// its top left, its size in whole cells (at most the group's), kept
/// inside the inner grid.
///
/// ```
/// use raptaboard::widgets::group::{cell_rect, new_group, INNER_CELL};
/// use raptaboard_layout::Rect;
/// let g = new_group(Rect { x: 0.0, y: 0.0, width: 512.0, height: 256.0 });
/// let one = Rect { x: 0.0, y: 0.0, width: 128.0, height: 128.0 };
/// let r = cell_rect(&g, one, (300.0, 140.0));
/// assert_eq!((r.x, r.y), (2.0 * INNER_CELL, INNER_CELL));
/// ```
pub fn cell_rect(group: &LayoutContainer, size: LayoutRect, at: (f64, f64)) -> LayoutRect {
    let (cols, rows) = cells(group);
    let whole = |len: f64, most: u32| ((len / INNER_CELL).round().max(1.0) as u32).min(most);
    let (w, h) = (whole(size.width, cols), whole(size.height, rows));
    let cell_at = |pos: f64, span: u32, most: u32| {
        ((pos / INNER_CELL).floor().max(0.0) as u32).min(most - span)
    };
    LayoutRect {
        x: f64::from(cell_at(at.0, w, cols)) * INNER_CELL,
        y: f64::from(cell_at(at.1, h, rows)) * INNER_CELL,
        width: f64::from(w) * INNER_CELL,
        height: f64::from(h) * INNER_CELL,
    }
}

/// Where a widget `size` dropped at inner point `at` goes in `group`
/// ([`cell_rect`]), and what that pushes aside inside the group
/// ([`crate::grid::make_room`]): `None` if there's no room. `except` is a
/// child already in the group (moving within it), left out.
///
/// ```
/// use raptaboard::widgets::group::{new_group, place, INNER_CELL};
/// use raptaboard_layout::Rect;
/// let g = new_group(Rect { x: 0.0, y: 0.0, width: 512.0, height: 256.0 });
/// let one = Rect { x: 0.0, y: 0.0, width: 128.0, height: 128.0 };
/// let (rect, pushed) = place(&g, one, (300.0, 140.0), None).unwrap();
/// assert_eq!((rect.x, rect.y), (2.0 * INNER_CELL, INNER_CELL));
/// assert!(pushed.is_empty());
/// ```
pub fn place(
    group: &LayoutContainer,
    size: LayoutRect,
    at: (f64, f64),
    except: Option<usize>,
) -> Option<(LayoutRect, Vec<(usize, LayoutRect)>)> {
    let rect = cell_rect(group, size, at);
    let mut inner = inner_grid(group);
    if let Some(i) = except {
        // Moving within the group: it isn't in its own way.
        if i < inner.containers.len() {
            inner.containers[i].rect = LayoutRect {
                x: -1.0e12,
                ..inner.containers[i].rect
            };
        }
    }
    let pushed = crate::grid::make_room(&inner, rect, INNER_CELL, inner_area(group))?;
    let pushed = pushed
        .into_iter()
        .filter_map(|(item, r)| match item {
            crate::grid::Item::Widget(i) => Some((i, r)),
            crate::grid::Item::List(_) => None,
        })
        .collect();
    Some((rect, pushed))
}

/// The cells child `child` of `group` takes if its bottom-right corner is
/// dragged to inner point `to`: whole cells, at least one each way, inside
/// the inner grid; its top left stays.
pub fn resized(group: &LayoutContainer, child: LayoutRect, to: (f64, f64)) -> LayoutRect {
    let (cols, rows) = cells(group);
    let span = |start: f64, end: f64, most: u32| {
        let first = (start / INNER_CELL).round().max(0.0);
        let cells = ((end - start) / INNER_CELL).round().max(1.0);
        cells.min(f64::from(most) - first).max(1.0) * INNER_CELL
    };
    LayoutRect {
        width: span(child.x, to.0, cols),
        height: span(child.y, to.1, rows),
        ..child
    }
}

/// Draw `group`'s inner grid lines on `painter` (unless turned off): a
/// line along each cell's edge, faint, as the tab's own grid is drawn.
fn draw_grid_lines(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    m: &Mapping,
    group: &LayoutContainer,
) {
    if !props::flag(&group.properties, GRID_LINES, true) {
        return;
    }
    let (cols, rows) = cells(group);
    let cell = INNER_CELL as f32 * m.scale;
    let (w, h) = (cols as f32 * cell, rows as f32 * cell);
    let stroke = egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.3));
    for c in 0..=cols {
        let x = m.origin.x + c as f32 * cell;
        painter.vline(x, m.origin.y..=m.origin.y + h, stroke);
    }
    for r in 0..=rows {
        let y = m.origin.y + r as f32 * cell;
        painter.hline(m.origin.x..=m.origin.x + w, y, stroke);
    }
}

/// Draw `group` at `card` with only a painter (while it's dragged): its card
/// and its widgets in their cells, at their small size.
pub fn draw(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    group: &LayoutContainer,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    others: &std::collections::HashMap<&str, &Value>,
) {
    let m = Mapping::of(rect, group);
    if on_keys(group) {
        draw_key_group(painter, visuals, rect);
    } else {
        card::draw_card(painter, visuals, rect, &group.title, &group.properties);
        draw_grid_lines(painter, visuals, &m, group);
    }
    let clip = grid_rect(rect, group).intersect(painter.clip_rect());
    let inner = painter.with_clip_rect(clip);
    for child in &group.children {
        let child = &*with_shared(group, child);
        let at = m.to_screen(&child.rect).shrink(1.0);
        card::draw(&inner, visuals, at, child, value_of(child).as_ref(), others);
    }
}

/// Show `group` at `card`: its card on `ui`, and its widgets on a layer of
/// their own, drawn at full size and scaled onto the card, so their text
/// scales too. Those are `layers` (ids for their places in the stack of
/// layers above the grid's), sublayers of `base` (the grid's), so the
/// caller can put things in front of it on layers above. `key` tells
/// groups apart, keeping each widget's state wherever its layer is.
/// Unlocked, the grid moves and resizes the widgets instead of them taking
/// input, but for those it only changes the view of (a graph's pause):
/// these go on the second of the `layers` and take it, as they do straight
/// on the grid, with `handles` under them to move them by. Without
/// `handles`, all are moved by the grid's. Returns the values its widgets
/// want sent, by child.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    card_rect: Rect,
    group: &LayoutContainer,
    layers: [egui::Id; 2],
    base: egui::LayerId,
    key: egui::Id,
    handles: Option<Handles>,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    frame: &crate::widgets::Frame<'_>,
    place: crate::widgets::Place,
) -> Vec<(usize, Value)> {
    let m = Mapping::of(card_rect, group);
    if on_keys(group) {
        draw_key_group(ui.painter(), ui.visuals(), card_rect);
    } else {
        card::draw_card(
            ui.painter(),
            ui.visuals(),
            card_rect,
            &group.title,
            &group.properties,
        );
        draw_grid_lines(ui.painter(), ui.visuals(), &m, group);
    }
    let clip = grid_rect(card_rect, group).intersect(ui.clip_rect());
    let mut writes = Vec::new();
    for (layer, only_view) in layers.into_iter().zip([false, true]) {
        let children = group.children.iter().enumerate();
        let these = children
            .filter(|(_, c)| crate::widgets::only_changes_view(c) == only_view)
            .map(|(i, c)| (i, with_shared(group, c)));
        let arrange = match handles.filter(|_| only_view) {
            _ if place.locked => Arrange::No,
            Some(handles) => Arrange::Handles(handles),
            None => Arrange::Marks,
        };
        writes.extend(show_scaled(
            ui,
            clip,
            &m,
            these,
            layer,
            base,
            key,
            !matches!(arrange, Arrange::Marks),
            arrange,
            value_of,
            frame,
            place,
        ));
    }
    writes
}

/// What a group's widgets are moved and resized by (unlocked).
#[derive(Debug, Clone, Copy)]
pub struct Handles {
    /// What each widget's handles' ids are made from ([`Handles::id`]).
    pub item: egui::Id,
    /// How large a resize corner is on the grid.
    pub corner: f32,
}

impl Handles {
    /// The id of the handle that moves child `index` of the group `item`.
    pub fn id(item: egui::Id, index: usize) -> egui::Id {
        item.with(("group_child", index))
    }

    /// The id of the resize corner of the child moved by `handle`.
    pub fn corner_id(handle: egui::Id) -> egui::Id {
        handle.with("resize")
    }
}

/// How widgets shown by [`show_scaled`] can be arranged.
#[derive(Debug, Clone, Copy)]
pub enum Arrange {
    /// They can't.
    No,
    /// By handles the grid has: only the resize corners are drawn.
    Marks,
    /// By handles on the widgets' own layer, for widgets taking input: the
    /// grid's, on the layer below, would get none.
    Handles(Handles),
}

/// Show `widgets` on a layer of their own, drawn at full size and scaled by
/// `m` onto the part `clip` of the screen: a group's, or a checklist
/// step's. Each comes with its index, which its state is kept by.
/// `interactive`: whether they take input. The rest is as for [`show`].
#[allow(clippy::too_many_arguments)]
pub fn show_scaled<'a>(
    ui: &egui::Ui,
    clip: Rect,
    m: &Mapping,
    widgets: impl Iterator<Item = (usize, Cow<'a, WidgetContainer>)>,
    layer: egui::Id,
    base: egui::LayerId,
    key: egui::Id,
    interactive: bool,
    arrange: Arrange,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    frame: &crate::widgets::Frame<'_>,
    place: crate::widgets::Place,
) -> Vec<(usize, Value)> {
    let mut writes = Vec::new();
    let area = egui::Area::new(layer)
        // The grid's own order, so it can sit just above the grid.
        .order(base.order)
        .fixed_pos(Pos2::ZERO)
        .constrain(false)
        .interactable(interactive)
        .show(ui.ctx(), |ui| {
            // The clip, in the layer's own (saved pixel) space.
            let (x0, y0) = m.to_inner(clip.min);
            let (x1, y1) = m.to_inner(clip.max);
            ui.set_clip_rect(Rect::from_min_max(
                egui::pos2(x0 as f32, y0 as f32),
                egui::pos2(x1 as f32, y1 as f32),
            ));
            for (i, child) in widgets {
                let child = &*child;
                let r = child.rect;
                let cells = Rect::from_min_size(
                    egui::pos2(r.x as f32, r.y as f32),
                    egui::vec2(r.width as f32, r.height as f32),
                );
                let at = cells.shrink(CHILD_GAP);
                // Under the widget, so its own controls win.
                if let Arrange::Handles(handles) = arrange {
                    let id = Handles::id(handles.item, i);
                    ui.interact(cells, id, egui::Sense::click_and_drag());
                }
                let value = value_of(child);
                let live = frame.live(value.as_ref(), place);
                let mut child_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(at)
                        .scope_id(key.with(("child", i))),
                );
                child_ui.set_clip_rect(at.intersect(ui.clip_rect()));
                if let Some(v) = card::show(&mut child_ui, at, child, &live) {
                    writes.push((i, v));
                }
                // Over it, or a paused graph would cover it.
                if let Arrange::Handles(handles) = arrange {
                    let size = Vec2::splat(handles.corner / m.scale);
                    let corner = Rect::from_min_max(cells.max - size, cells.max);
                    let id = Handles::corner_id(Handles::id(handles.item, i));
                    ui.interact(corner, id, egui::Sense::drag());
                }
                if !matches!(arrange, Arrange::No) {
                    let corner = at.max - Vec2::splat(RESIZE_MARK_INSET);
                    let stroke = egui::Stroke::new(1.5, ui.visuals().weak_text_color());
                    for size in RESIZE_MARKS {
                        ui.painter().line_segment(
                            [corner - Vec2::new(size, 0.0), corner - Vec2::new(0.0, size)],
                            stroke,
                        );
                    }
                }
            }
        });
    let layer = area.response.layer_id;
    // On a tab drawn at another scale, that too.
    let under = ui.ctx().layer_transform_to_global(ui.layer_id());
    let transform = under.unwrap_or_default() * m.transform();
    ui.ctx().set_transform_layer(layer, transform);
    sharp_text::sharpen(ui.ctx(), layer, transform.scaling);
    ui.ctx().set_sublayer(base, layer);
    writes
}

/// A group's settings dialog rows: its title (and its style), its inner
/// grid's rows, and whether its grid lines show. Widgets inside are edited by double-clicking
/// them.
pub fn settings(ui: &mut egui::Ui, group: &mut LayoutContainer) {
    egui::Grid::new("group_settings")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            let name = ui.label("Title").id;
            ui.add(egui::TextEdit::singleline(&mut group.title).desired_width(180.0))
                .labelled_by(name);
            ui.end_row();
            let text_color = ui.visuals().text_color();
            crate::widgets::shared::text_style::title_style_row(
                ui,
                &mut group.properties,
                text_color,
            );
            if on_keys(group) {
                return;
            }
            let most = i64::from(MAX_CELLS);
            let p = &mut group.properties;
            props::whole_row(ui, p, "Rows", ROWS, i64::from(DEFAULT_ROWS), 1..=most);
            props::flag_row(
                ui,
                p,
                "Grid lines",
                "Show the group's cells",
                GRID_LINES,
                true,
            );
        });
    let (cols, rows) = cells(group);
    if on_keys(group) {
        ui.weak(format!(
            "{cols} keys by {rows}: one widget a key, drawn and pressed as if on the tab. \
             The title isn't shown on the deck. Double-click a widget in the group for its settings."
        ));
    } else {
        ui.weak(format!(
            "{cols} columns by {rows} rows: rows set the cells' size; as many columns as fit \
             across the group. Double-click a widget in the group for its settings."
        ));
    }
    ui.add_space(4.0);
    ui.separator();
    ui.strong("Widgets inside");
    ui.weak("Turned on, these replace each widget's own (unless it opts out).");
    shared_rows(ui, &mut group.properties, false);
}

/// The settings dialog's rows for a group's or list's [`SHARED`] settings
/// (in `properties`): update period, text, and the title (a list's labels,
/// with `labels`), each with a way back to unset (each widget's own).
pub fn shared_rows(ui: &mut egui::Ui, properties: &mut Map<String, Json>, labels: bool) {
    // Ids of their own: the title rows use the same keys as the group's or
    // list's own title (its Style… and Font list would clash).
    ui.push_id("shared settings", |ui| {
        shared_rows_in(ui, properties, labels)
    });
}

fn shared_rows_in(ui: &mut egui::Ui, properties: &mut Map<String, Json>, labels: bool) {
    let mut shared = properties
        .get(SHARED)
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default();
    let before = shared.clone();
    let mut on = props::flag(properties, SHARED_ON, false);
    if ui
        .checkbox(&mut on, "Apply to the widgets inside")
        .on_hover_text(
            "On, every widget inside uses these, or the usual where one isn't set, in place of \
             its own (unless it opts out). Off, each uses its own; these are kept for later.",
        )
        .changed()
    {
        props::set_property(properties, SHARED_ON, on.then_some(true.into()));
    }
    egui::Grid::new("group_shared")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            if !on {
                ui.disable();
            }
            let shared = &mut shared;
            let name = ui.label("Update period").id;
            ui.horizontal(|ui| {
                let set = shared.get(props::PERIOD).and_then(Json::as_f64);
                let mut period = set.unwrap_or(props::DEFAULT_PERIOD_S);
                if ui
                    .add(
                        egui::DragValue::new(&mut period)
                            .range(props::MIN_PERIOD_S..=props::MAX_PERIOD_S)
                            .speed(0.005)
                            .fixed_decimals(2)
                            .suffix(" s"),
                    )
                    .labelled_by(name)
                    .on_hover_text(
                        "How often new values are sent to the widgets inside, at most \
                         (those whose own is at their usual).",
                    )
                    .changed()
                {
                    props::set_property(shared, props::PERIOD, Some(period.into()));
                }
                if ui
                    .add_enabled(set.is_some(), egui::Button::new("Reset"))
                    .on_hover_text("Each widget's own")
                    .clicked()
                {
                    props::set_property(shared, props::PERIOD, None);
                }
            });
            ui.end_row();
            text_style::text_row(
                ui,
                shared,
                Some(props::DEFAULT_FONT_SIZE),
                text_style::Family::Sans,
                true,
            );
            let text_color = ui.visuals().text_color();
            if labels {
                text_style::title_style_row_as(
                    ui,
                    shared,
                    text_color,
                    "Labels",
                    crate::widgets::list_layout::LABEL_FONT_SIZE,
                );
            } else {
                text_style::title_style_row(ui, shared, text_color);
            }
        });
    if shared != before {
        let value = (!shared.is_empty()).then_some(Json::Object(shared));
        props::set_property(properties, SHARED, value);
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn group_with(children: &[(f64, f64, f64, f64)]) -> LayoutContainer {
        let mut g = new_group(LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 512.0,
            height: 256.0,
        });
        for (i, &(x, y, w, h)) in children.iter().enumerate() {
            g.children.push(WidgetContainer {
                title: format!("c{i}"),
                rect: LayoutRect {
                    x: x * INNER_CELL,
                    y: y * INNER_CELL,
                    width: w * INNER_CELL,
                    height: h * INNER_CELL,
                },
                widget_type: "Text Display".into(),
                properties: Map::new(),
                extra: Map::new(),
            });
        }
        g
    }

    fn cells_rect(x: f64, y: f64, w: f64, h: f64) -> LayoutRect {
        LayoutRect {
            x: x * INNER_CELL,
            y: y * INNER_CELL,
            width: w * INNER_CELL,
            height: h * INNER_CELL,
        }
    }

    #[test]
    fn the_inner_grid_scales_onto_the_card_with_square_cells() {
        let g = group_with(&[]);
        // A card 400 wide: body 388 by (300 - 24 - 12) = 264. The 4 by 2
        // grid is 512 by 256 saved pixels: the width limits it.
        let card = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
        let m = Mapping::of(card, &g);
        assert!((m.scale - 388.0 / 512.0).abs() < 1e-5, "{}", m.scale);
        assert_eq!(m.origin, egui::pos2(6.0, 30.0));
        // To screen and back.
        let r = m.to_screen(&cells_rect(1.0, 1.0, 1.0, 1.0));
        let (x, y) = m.to_inner(r.min);
        assert!((x - INNER_CELL).abs() < 1e-3 && (y - INNER_CELL).abs() < 1e-3);
        // Rows from the setting, kept in range; columns as many as fit.
        let mut g = g;
        g.properties.insert(ROWS.into(), 99.into());
        assert_eq!(cells(&g).1, MAX_CELLS);
        g.properties.insert(ROWS.into(), 1.into());
        // One row: cells as tall as the body (212), two fit across (492).
        assert_eq!(cells(&g), (2, 1));
    }

    #[test]
    fn columns_follow_the_groups_width_but_never_cut_off_a_widget() {
        // Six tab cells by four, four rows: six columns fill it.
        let mut g = new_group(LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 768.0,
            height: 512.0,
        });
        g.properties.insert(ROWS.into(), 4.into());
        assert_eq!(cells(&g), (6, 4));
        // The columns leave less than one cell spare across the body.
        let card = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(760.0, 504.0));
        let m = Mapping::of(card, &g);
        let spare = body_rect(card).width() - 6.0 * INNER_CELL as f32 * m.scale;
        assert!(
            (0.0..INNER_CELL as f32 * m.scale).contains(&spare),
            "{spare}"
        );
        // Made narrow with a wide widget inside: enough columns for it.
        g.rect.width = 256.0;
        g.children = group_with(&[(0.0, 0.0, 5.0, 1.0)]).children;
        assert_eq!(cells(&g).0, 5);
        // And rows for one reaching below the set rows.
        g.properties.insert(ROWS.into(), 1.into());
        g.children = group_with(&[(0.0, 2.0, 1.0, 1.0)]).children;
        assert_eq!(cells(&g).1, 3);
    }

    #[test]
    fn grid_lines_show_unless_turned_off() {
        let lines = |g: &LayoutContainer| {
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let card = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(504.0, 248.0));
                draw(
                    ui.painter(),
                    ui.visuals(),
                    card,
                    g,
                    &|_| None,
                    &Default::default(),
                );
            });
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
                .count()
        };
        let mut g = group_with(&[]);
        // 4 by 2: five lines down, three across.
        assert_eq!(lines(&g), 8);
        g.properties.insert(GRID_LINES.into(), false.into());
        assert_eq!(lines(&g), 0);
    }

    #[test]
    fn a_widget_dropped_in_takes_the_cell_under_the_pointer_and_makes_room() {
        // c0 at (0, 0); c1 two wide at (1, 1).
        let g = group_with(&[(0.0, 0.0, 1.0, 1.0), (1.0, 1.0, 2.0, 1.0)]);
        let one = cells_rect(0.0, 0.0, 1.0, 1.0);
        // On c0's cell: c0 moves to the nearest free cell.
        let (rect, pushed) = place(&g, one, (60.0, 60.0), None).unwrap();
        assert_eq!(rect, cells_rect(0.0, 0.0, 1.0, 1.0));
        assert_eq!(pushed, vec![(0, cells_rect(1.0, 0.0, 1.0, 1.0))]);
        // A wide widget near the right edge stays inside.
        let wide = cells_rect(0.0, 0.0, 3.0, 1.0);
        let (rect, _) = place(&g, wide, (500.0, 10.0), None).unwrap();
        assert_eq!(rect, cells_rect(1.0, 0.0, 3.0, 1.0));
        // Bigger than the group: cut to its size; then nothing else fits.
        let huge = cells_rect(0.0, 0.0, 9.0, 9.0);
        assert_eq!(place(&g, huge, (0.0, 0.0), None), None);
        // Moving c0 within the group: it isn't in its own way.
        let (rect, pushed) = place(&g, one, (140.0, 10.0), Some(0)).unwrap();
        assert_eq!(rect, cells_rect(1.0, 0.0, 1.0, 1.0));
        assert!(pushed.is_empty());
    }

    fn text_display(x: f64) -> WidgetContainer {
        let at = LayoutRect {
            x: x * INNER_CELL,
            y: 0.0,
            width: INNER_CELL,
            height: INNER_CELL,
        };
        crate::widgets::for_topic("/Sine", "double", None, at).unwrap()
    }

    #[test]
    fn a_group_set_to_apply_its_settings_sets_them_all_in_place_of_the_widgets_own() {
        let mut g = group_with(&[]);
        let plain = text_display(0.0);
        // Nothing shared: the child itself.
        assert!(matches!(with_shared(&g, &plain), Cow::Borrowed(_)));
        // Turned on with nothing set: a widget at its usual looks the same
        // (its saved period gives way to the usual, the same value).
        g.properties.insert(SHARED_ON.into(), true.into());
        let shown = with_shared(&g, &plain);
        assert_eq!(props::period_s(&shown), props::period_s(&plain));
        assert_eq!(
            props::font_size(&shown.properties),
            props::font_size(&plain.properties)
        );
        g.properties.insert(
            SHARED.into(),
            serde_json::json!({
                "period": 0.5, "font_size": 24.0, "font_bold": true,
                "title_color": 4294901760u32, "true_color": 1
            }),
        );
        let shown = with_shared(&g, &plain);
        let p = &shown.properties;
        assert_eq!(props::period_s(&shown), 0.5);
        assert_eq!(props::font_size(p), 24.0);
        assert_eq!(p["font_bold"], true);
        assert_eq!(p["title_color"], 4294901760u32);
        // Only the settings a group shares.
        assert!(!p.contains_key("true_color"));
        // The group's win over the widget's own, which it keeps; what the
        // group doesn't set is at its usual, not the widget's own.
        let mut own = plain.clone();
        own.properties.insert("font_size".into(), 30.0.into());
        own.properties.insert("period".into(), 0.2.into());
        own.properties.insert("font_italic".into(), true.into());
        own.properties
            .insert("title_font_family".into(), "serif".into());
        let shown = with_shared(&g, &own);
        assert_eq!(props::font_size(&shown.properties), 24.0);
        assert_eq!(props::period_s(&shown), 0.5);
        assert!(!shown.properties.contains_key("font_italic"));
        assert!(!shown.properties.contains_key("title_font_family"));
        assert_eq!(own.properties["font_size"], 30.0);
        // The rows its dialog greys out: all of them while on.
        assert_eq!(controlled_keys(&g), SHARED_KEYS);
        // A List Layout shares the same way.
        let mut list = g.clone();
        list.layout_type = "List Layout".into();
        assert_eq!(
            props::font_size(&with_shared(&list, &plain).properties),
            24.0
        );
        // The child's dialog says what it gets from the group.
        assert_eq!(
            shared_note(&g, &plain).as_deref(),
            Some(
                "update period 0.50 s, text size 24 pt, text style, title style; the rest of \
                 the update period, text and title at their usual"
            )
        );
        assert_eq!(shared_note(&g, &own), shared_note(&g, &plain));
        // Off: nothing set, nothing greyed, no note, though the values stay.
        g.properties.remove(SHARED_ON);
        assert!(matches!(with_shared(&g, &own), Cow::Borrowed(_)));
        assert!(controlled_keys(&g).is_empty());
        assert_eq!(shared_note(&g, &plain), None);
    }

    /// Draw a group's settings once in a window-less egui frame.
    fn draw_settings(g: &mut LayoutContainer) {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| settings(ui, g));
        output.textures_delta.clear();
    }

    #[test]
    fn the_shared_settings_rows_add_nothing_until_changed() {
        // Opening the dialog mustn't add an empty "shared".
        let mut g = group_with(&[(0.0, 0.0, 1.0, 1.0)]);
        let before = g.clone();
        draw_settings(&mut g);
        assert_eq!(g, before);
        // What's set stays set; an empty object shares nothing.
        let mut shared = Map::new();
        shared.insert(props::FONT_SIZE.into(), 20.0.into());
        g.properties.insert(SHARED.into(), Json::Object(shared));
        let set = g.clone();
        draw_settings(&mut g);
        assert_eq!(g, set);
        g.properties.insert(SHARED.into(), Json::Object(Map::new()));
        assert_eq!(super::shared(&g), None);
    }

    #[test]
    fn shared_settings_can_be_turned_off_for_one_widget_or_the_whole_group() {
        let mut g = group_with(&[]);
        g.properties.insert(SHARED_ON.into(), true.into());
        g.properties.insert(
            SHARED.into(),
            serde_json::json!({"font_size": 24.0, "period": 0.5}),
        );
        let plain = text_display(0.0);
        assert_eq!(props::font_size(&with_shared(&g, &plain).properties), 24.0);
        // One widget opts out: only its own settings, though its dialog
        // still says what it would get.
        let mut own = plain.clone();
        own.properties.insert(USE_SHARED.into(), false.into());
        assert!(matches!(with_shared(&g, &own), Cow::Borrowed(_)));
        assert_eq!(
            shared_note(&g, &own).as_deref(),
            Some(
                "update period 0.50 s, text size 24 pt; the rest of the update period, text \
                 and title at their usual"
            )
        );
        // Reset settings puts it back to using them.
        crate::widgets::shared::settings::reset_settings(&mut own);
        assert!(!own.properties.contains_key(USE_SHARED));
        // The whole group off: nothing shared, the settings kept.
        g.properties.remove(SHARED_ON);
        assert!(matches!(with_shared(&g, &plain), Cow::Borrowed(_)));
        assert_eq!(shared_note(&g, &plain), None);
        assert!(g.properties.contains_key(SHARED));
    }

    #[test]
    fn the_groups_title_style_and_the_shared_one_open_apart() {
        // Both use the title's keys: the shared rows need ids of their own,
        // or opening one opens both (and egui reports the clash).
        use egui_kittest::kittest::Queryable;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(600.0, 900.0))
            .build_ui_state(|ui, g: &mut LayoutContainer| settings(ui, g), {
                let mut g = group_with(&[]);
                g.properties.insert(SHARED_ON.into(), true.into());
                g
            });
        let fonts = |h: &egui_kittest::Harness<'_, LayoutContainer>| {
            h.query_all(egui_kittest::kittest::by().label("Font"))
                .count()
        };
        assert_eq!(fonts(&harness), 0);
        // The group's own title's Style… comes first.
        harness.get_all_by_label("Style…").next().unwrap().click();
        harness.run();
        assert_eq!(fonts(&harness), 1);
        // The shared title's, last: a second list of its own.
        harness.get_all_by_label("Style…").last().unwrap().click();
        harness.run();
        assert_eq!(fonts(&harness), 2);
    }

    #[test]
    fn on_a_decks_keys_each_inner_cell_is_a_key_with_no_title() {
        let mut g = group_with(&[(0.0, 0.0, 1.0, 1.0)]);
        g.rect = LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 3.0 * 128.0,
            height: 2.0 * 128.0,
        };
        g.properties.insert(KEYS.into(), true.into());
        g.properties.insert(ROWS.into(), 2.into());
        assert_eq!(cells(&g), (3, 2));
        // At twice the size on screen, an inner cell is two tab cells of 128.
        let card =
            Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(768.0, 512.0)).shrink(CARD_GAP);
        let m = Mapping::of(card, &g);
        assert_eq!(m.origin, Pos2::new(100.0, 50.0));
        assert_eq!(m.scale, 2.0);
        let second = cells_rect(1.0, 1.0, 1.0, 1.0);
        let on = child_on_tab(&g, second);
        assert_eq!(
            (on.x, on.y, on.width, on.height),
            (128.0, 128.0, 128.0, 128.0)
        );
    }
}
