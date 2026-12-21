//! List Layout: a card that stacks widgets top to bottom, as Elastic does.
//!
//! Children are drawn compactly, without a card each: a label with the
//! child's title, placed as the list's `label_position` says, and the
//! child's body ([`WidgetType::draw_body`](super::WidgetType::draw_body)). Each child's row is as tall
//! as Elastic makes it: the child's saved height less the card's title and
//! padding, and at least [`MIN_CHILD_CONTENT`].
//!
//! A List Layout isn't a [`WidgetType`](super::WidgetType): it holds widgets rather than
//! showing a topic, and is saved in a tab's `layouts`, not `containers`.

use std::collections::HashMap;

use eframe::egui::{self, Rect};
use nt4::Value;
use raptaboard_layout::{LayoutContainer, WidgetContainer};
use serde_json::{Map, Value as Json};

use super::find;
use super::shared::props::{self, set_property};
use super::shared::{card, text_style};

/// The `type` Elastic saves List Layouts as.
pub const TYPE_NAME: &str = "List Layout";
/// Where each child's title goes (Elastic): `"TOP"`, `"LEFT"`, `"RIGHT"`,
/// `"BOTTOM"` or `"HIDDEN"`.
pub const LABEL_POSITION: &str = "label_position";
/// On a child: `true` keeps it in the list without showing it (raptaboard;
/// Elastic ignores it and shows the child). Left out when shown.
pub const HIDDEN: &str = "hidden";
/// `true` writes each child's label over its value instead of beside it,
/// to save space (raptaboard; Elastic ignores it). Left out when off.
pub const LABEL_INSIDE: &str = "label_inside";
/// `true` draws a thin line between children, so they don't run together
/// (raptaboard; Elastic ignores it). Left out when off.
pub const DIVIDERS: &str = "dividers";

/// The `dividers` setting: whether lines are drawn between children.
pub fn dividers(props: &Map<String, Json>) -> bool {
    props.get(DIVIDERS).and_then(Json::as_bool).unwrap_or(false)
}

/// Heights to draw dividers at, between rows: halfway into the gap below
/// each row, the last one included, so a last child that doesn't fill the
/// list isn't left floating. (A line past the list's bottom is cut off by
/// drawing.) [`draw`] also draws one along the bottom of the title.
pub fn divider_ys(rows: &[ChildRow]) -> Vec<f32> {
    rows.iter().map(|r| r.row.max.y + CHILD_GAP / 2.0).collect()
}

// Sizes, in screen points.

/// Space between children, in points.
pub const CHILD_GAP: f32 = 6.0;
/// What Elastic takes off a child's saved height in a list: the title
/// strip and padding its card would have, in points.
const CHILD_CHROME: f32 = 48.0;
/// The least height a child's value gets, in points (Elastic's).
pub const MIN_CHILD_CONTENT: f32 = 32.0;
/// Height of a label above or below a child's value, in points, at the
/// usual label size ([`LABEL_FONT_SIZE`]); a bigger label gets more.
pub const LABEL_HEIGHT: f32 = 18.0;
/// Size of the label text unless the list's shared title size
/// ([`group::SHARED`](crate::widgets::group::SHARED)) sets it, in points.
pub const LABEL_FONT_SIZE: f32 = 13.0;
/// Space between a side label and the child's value, in points.
const SIDE_LABEL_GAP: f32 = 5.0;
/// The most of a row's width a side label may take, from 0 to 1.
const MAX_SIDE_LABEL: f32 = 0.5;
/// Space around a label drawn inside a child's value, in points.
const INSIDE_LABEL_PAD: f32 = 2.0;
/// How solid the backing behind an inside label is, from 0 (clear) to 1.
const INSIDE_LABEL_BACKING: f32 = 0.8;

/// Where a List Layout puts each child's title.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LabelPosition {
    /// Above the value (Elastic's default).
    #[default]
    Top,
    /// Left of the value.
    Left,
    /// Right of the value.
    Right,
    /// Below the value.
    Bottom,
    /// No label.
    Hidden,
}

impl LabelPosition {
    /// All choices, in the order a menu lists them.
    pub const ALL: [LabelPosition; 5] = [
        LabelPosition::Top,
        LabelPosition::Left,
        LabelPosition::Right,
        LabelPosition::Bottom,
        LabelPosition::Hidden,
    ];

    /// The word Elastic saves: `"TOP"`.
    pub fn key(self) -> &'static str {
        match self {
            LabelPosition::Top => "TOP",
            LabelPosition::Left => "LEFT",
            LabelPosition::Right => "RIGHT",
            LabelPosition::Bottom => "BOTTOM",
            LabelPosition::Hidden => "HIDDEN",
        }
    }

    /// The choice saved as `key`, in any case (`"Top"` or `"TOP"`).
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|p| p.key().eq_ignore_ascii_case(key))
    }

    /// Words for a menu.
    pub fn label(self) -> &'static str {
        match self {
            LabelPosition::Top => "Top",
            LabelPosition::Left => "Left",
            LabelPosition::Right => "Right",
            LabelPosition::Bottom => "Bottom",
            LabelPosition::Hidden => "Hidden",
        }
    }
}

/// The `label_position` setting; [`LabelPosition::Top`] if not set or not
/// one Elastic knows.
///
/// ```
/// use raptaboard::widgets::list_layout::{label_position, LabelPosition};
/// let props = serde_json::json!({"label_position": "LEFT"});
/// assert_eq!(label_position(props.as_object().unwrap()), LabelPosition::Left);
/// assert_eq!(label_position(&serde_json::Map::new()), LabelPosition::Top);
/// ```
pub fn label_position(props: &Map<String, Json>) -> LabelPosition {
    props
        .get(LABEL_POSITION)
        .and_then(Json::as_str)
        .and_then(LabelPosition::from_key)
        .unwrap_or_default()
}

/// How a list labels its children: `label_position`, `label_inside`, and
/// the size from its shared title text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Labels {
    /// Where each label goes.
    pub position: LabelPosition,
    /// Over the value, rather than beside it.
    pub inside: bool,
    /// The labels' text size, in points.
    pub size: f32,
}

impl Default for Labels {
    fn default() -> Self {
        Labels {
            position: LabelPosition::default(),
            inside: false,
            size: LABEL_FONT_SIZE,
        }
    }
}

impl Labels {
    /// The height of a label strip above or below a value, in points:
    /// [`LABEL_HEIGHT`], and more for bigger labels.
    pub fn height(&self) -> f32 {
        LABEL_HEIGHT + (self.size - LABEL_FONT_SIZE).max(0.0)
    }
}

/// The `label_position` and `label_inside` settings together, with the
/// labels' size: the shared title size ([`group::SHARED`]), or
/// [`LABEL_FONT_SIZE`].
///
/// [`group::SHARED`]: crate::widgets::group::SHARED
///
/// ```
/// use raptaboard::widgets::list_layout::{labels, LabelPosition};
/// let props = serde_json::json!({"label_position": "TOP", "label_inside": true});
/// let l = labels(props.as_object().unwrap());
/// assert_eq!((l.position, l.inside), (LabelPosition::Top, true));
/// ```
pub fn labels(props: &Map<String, Json>) -> Labels {
    Labels {
        position: label_position(props),
        inside: props
            .get(LABEL_INSIDE)
            .and_then(Json::as_bool)
            .unwrap_or(false),
        size: crate::widgets::group::shared_in(props)
            .and_then(|shared| shared.get(text_style::TITLE.size))
            .and_then(Json::as_f64)
            .filter(|s| s.is_finite())
            .map_or(LABEL_FONT_SIZE, |s| {
                (s as f32).clamp(props::MIN_FONT_SIZE, text_style::MAX_BAR_TITLE_SIZE)
            }),
    }
}

/// Whether `child` is kept in its list without being shown (`hidden`).
pub fn is_hidden(child: &WidgetContainer) -> bool {
    child
        .properties
        .get(HIDDEN)
        .and_then(Json::as_bool)
        .unwrap_or(false)
}

/// How big a new List Layout is, in grid cells each way (Elastic's 2 x 2).
pub const NEW_LIST_CELLS: f64 = 2.0;
/// The title a new List Layout gets (Elastic's).
pub const NEW_LIST_TITLE: &str = "List Layout";

/// A new List Layout at `rect` holding `children`: titled "List Layout"
/// like Elastic's, but with raptaboard's more compact look: labels inside
/// at the top, and dividers between children. Lists opened from a file
/// keep their own settings.
///
/// ```
/// use raptaboard::widgets::list_layout::{dividers, labels, new_list, LabelPosition, TYPE_NAME};
/// use raptaboard_layout::Rect;
/// let list = new_list(Rect { x: 0.0, y: 0.0, width: 256.0, height: 256.0 }, vec![]);
/// assert_eq!((list.title.as_str(), list.layout_type.as_str()), ("List Layout", TYPE_NAME));
/// let l = labels(&list.properties);
/// assert_eq!((l.position, l.inside), (LabelPosition::Top, true));
/// assert!(dividers(&list.properties));
/// ```
pub fn new_list(rect: raptaboard_layout::Rect, children: Vec<WidgetContainer>) -> LayoutContainer {
    let mut properties = Map::new();
    properties.insert(LABEL_POSITION.into(), LabelPosition::Top.key().into());
    properties.insert(LABEL_INSIDE.into(), true.into());
    properties.insert(DIVIDERS.into(), true.into());
    LayoutContainer {
        title: NEW_LIST_TITLE.into(),
        rect,
        layout_type: TYPE_NAME.into(),
        properties,
        children,
        extra: Map::new(),
    }
}

/// Where one child goes in a list's body, in screen points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChildRow {
    /// Which child this is, by its index in the list's `children`.
    pub index: usize,
    /// The whole row: label and value.
    pub row: Rect,
    /// Where the child's value is drawn.
    pub content: Rect,
    /// Where its title is written; `None` when labels are hidden. With
    /// labels inside, this is part of `content`, and the label is drawn
    /// over the value.
    pub label: Option<Rect>,
}

/// How tall a child's value is in a list, in points: its saved height less
/// the card title and padding it doesn't have here, and at least
/// [`MIN_CHILD_CONTENT`]. A one-cell (128) widget gets 80.
pub fn content_height(child: &WidgetContainer) -> f32 {
    (child.rect.height as f32 - CHILD_CHROME).max(MIN_CHILD_CONTENT)
}

/// Lay the shown children out top to bottom in `body`; hidden ones take no
/// space. `label_width` gives a child's title width (by its index), for
/// labels at the side (they take at most half the row). Labels inside take
/// no room of their own: the value gets the whole row. Rows past the
/// bottom of `body` are still returned; drawing cuts them off.
pub fn rows(
    body: Rect,
    children: &[WidgetContainer],
    labels: Labels,
    label_width: impl Fn(usize) -> f32,
) -> Vec<ChildRow> {
    let Labels {
        position, inside, ..
    } = labels;
    let label_height = labels.height();
    let mut top = body.min.y;
    children
        .iter()
        .enumerate()
        .filter(|(_, child)| !is_hidden(child))
        .map(|(i, child)| {
            let content_height = content_height(child);
            let height = match position {
                LabelPosition::Top | LabelPosition::Bottom if !inside => {
                    label_height + content_height
                }
                _ => content_height,
            };
            let row = Rect::from_min_size(
                egui::pos2(body.min.x, top),
                egui::vec2(body.width(), height),
            );
            top += height + CHILD_GAP;
            let side = (label_width(i)).min(row.width() * MAX_SIDE_LABEL);
            if inside {
                let label = match position {
                    LabelPosition::Top => {
                        Some(row.with_max_y(row.min.y + label_height.min(row.height())))
                    }
                    LabelPosition::Bottom => {
                        Some(row.with_min_y(row.max.y - label_height.min(row.height())))
                    }
                    LabelPosition::Left => Some(row.with_max_x(row.min.x + side)),
                    LabelPosition::Right => Some(row.with_min_x(row.max.x - side)),
                    LabelPosition::Hidden => None,
                };
                return ChildRow {
                    index: i,
                    row,
                    content: row,
                    label,
                };
            }
            let (content, label) = match position {
                LabelPosition::Top => {
                    let (label, content) = row.split_top_bottom_at_y(row.min.y + label_height);
                    (content, Some(label))
                }
                LabelPosition::Bottom => {
                    let (content, label) = row.split_top_bottom_at_y(row.max.y - label_height);
                    (content, Some(label))
                }
                LabelPosition::Left => {
                    let (label, rest) = row.split_left_right_at_x(row.min.x + side);
                    (rest.with_min_x(rest.min.x + SIDE_LABEL_GAP), Some(label))
                }
                LabelPosition::Right => {
                    let (rest, label) = row.split_left_right_at_x(row.max.x - side);
                    (rest.with_max_x(rest.max.x - SIDE_LABEL_GAP), Some(label))
                }
                LabelPosition::Hidden => (row, None),
            };
            ChildRow {
                index: i,
                row,
                content,
                label,
            }
        })
        .collect()
}

/// The area children are laid out in, for a list whose card is `card`:
/// below the title, less the card's margin. Matches [`draw`].
pub fn body_rect(card: Rect) -> Rect {
    card.with_min_y(card.min.y + card::TITLE_HEIGHT)
        .shrink(card::BODY_MARGIN)
}

/// Each shown child's row for a list whose card is `card`, for finding
/// what's under the pointer. (Side labels' widths don't matter for that.)
pub fn rows_on_screen(card: Rect, list: &LayoutContainer) -> Vec<ChildRow> {
    rows(
        body_rect(card),
        &list.children,
        labels(&list.properties),
        |_| 0.0,
    )
}

/// Where a child dropped at height `y` goes among a list's children: before
/// the first shown child whose row's middle is below `y`, or last.
/// `children` is how many children the list has, hidden ones included.
///
/// ```
/// use eframe::egui::{pos2, vec2, Rect};
/// use raptaboard::widgets::list_layout::{insert_index, ChildRow};
/// let row = |index, top: f32| {
///     let r = Rect::from_min_size(pos2(0.0, top), vec2(100.0, 50.0));
///     ChildRow { index, row: r, content: r, label: None }
/// };
/// let rows = [row(0, 0.0), row(2, 60.0)]; // child 1 is hidden
/// assert_eq!(insert_index(&rows, 3, 10.0), 0);
/// assert_eq!(insert_index(&rows, 3, 40.0), 2);
/// assert_eq!(insert_index(&rows, 3, 200.0), 3);
/// ```
pub fn insert_index(rows: &[ChildRow], children: usize, y: f32) -> usize {
    rows.iter()
        .find(|r| r.row.center().y > y)
        .map_or(children, |r| r.index)
}

/// The height to draw the "drops here" line at, for inserting at `at`:
/// halfway into the gap above the first shown row at or after `at`, below
/// the last row, or at the top of `body` for an empty list.
pub fn insert_line_y(rows: &[ChildRow], at: usize, body: Rect) -> f32 {
    match rows.iter().find(|r| r.index >= at) {
        Some(r) => r.row.min.y - CHILD_GAP / 2.0,
        None => rows
            .last()
            .map_or(body.min.y, |r| r.row.max.y + CHILD_GAP / 2.0),
    }
}

/// Draw a List Layout in `rect`: its card and title, then each child's
/// label and value. `value_of` gives a child's value, and `others` other
/// topics' newest values, for the children's rules. For a list that's being
/// dragged, or drawn whole on the deck's keys; on the grid, [`show`] lets
/// children take input.
pub fn draw(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    list: &LayoutContainer,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    others: &HashMap<&str, &Value>,
) {
    draw_with(
        painter,
        visuals,
        rect,
        list,
        value_of,
        others,
        &mut |at, child, value| match find(&child.widget_type) {
            Some(ty) => ty.draw_body(at.painter, at.visuals, at.content, &child.properties, value),
            None => card::draw_message(at.painter, at.visuals, at.content, &child.widget_type),
        },
    );
}

/// Show a List Layout in `rect` with a [`Ui`](egui::Ui) for each child's
/// body, so children that take input (a toggle) work in a list as they do
/// on the grid. Children draw from `frame` at `place`, each with its own
/// input and free area, and each child's value comes from `value_of`.
/// Returns the values children want sent, as (child index, value).
pub fn show(
    ui: &mut egui::Ui,
    rect: Rect,
    list: &LayoutContainer,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    frame: &crate::widgets::Frame<'_>,
    place: crate::widgets::Place,
) -> Vec<(usize, Value)> {
    let mut writes = Vec::new();
    let painter = ui.painter().clone();
    let visuals = ui.visuals().clone();
    let position = labels(&list.properties).position;
    draw_with(
        &painter,
        &visuals,
        rect,
        list,
        value_of,
        frame.others,
        &mut |at, child, value| {
            let content = at.content;
            // Unlocked, an inside label is the child's handle for dragging.
            let free = at
                .inside
                .map(|label| beside_label(content, label, position));
            let input = free.filter(|_| !place.locked);
            let child_live = frame.live(
                value,
                crate::widgets::Place {
                    input,
                    free,
                    ..place
                },
            );
            let mut child_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(content)
                    .id_salt(("list_child", at.index)),
            );
            child_ui.set_clip_rect(content.intersect(at.painter.clip_rect()));
            // Black or white text on a background rule's color.
            child_ui.visuals_mut().override_text_color = at.visuals.override_text_color;
            let sent = match find(&child.widget_type) {
                Some(ty) => ty.show_body(&mut child_ui, content, child, &child_live),
                None => {
                    card::draw_message(at.painter, at.visuals, content, &child.widget_type);
                    None
                }
            };
            if let Some(v) = sent {
                writes.push((at.index, v));
            }
        },
    );
    writes
}

/// The part of `content` beside an inside `label`: below a label on top,
/// right of one on the left, and so on.
///
/// ```
/// use eframe::egui::{pos2, Rect};
/// use raptaboard::widgets::list_layout::{beside_label, LabelPosition};
/// let content = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0));
/// let label = Rect::from_min_max(pos2(0.0, 0.0), pos2(40.0, 14.0));
/// assert_eq!(beside_label(content, label, LabelPosition::Top).min.y, 14.0);
/// assert_eq!(beside_label(content, label, LabelPosition::Left).min.x, 40.0);
/// ```
pub fn beside_label(content: Rect, label: Rect, position: LabelPosition) -> Rect {
    let mut r = content;
    match position {
        LabelPosition::Top => r.min.y = label.max.y.min(r.max.y),
        LabelPosition::Bottom => r.max.y = label.min.y.max(r.min.y),
        LabelPosition::Left => r.min.x = label.max.x.min(r.max.x),
        LabelPosition::Right => r.max.x = label.min.x.max(r.min.x),
        LabelPosition::Hidden => {}
    }
    r
}

/// Where and how [`draw_with`] has a child's body drawn.
struct ChildAt<'a> {
    /// The painter, clipped to the list's body.
    painter: &'a egui::Painter,
    /// The list's visuals, with the text black or white while a background
    /// rule colors the child's row.
    visuals: &'a egui::Visuals,
    /// Where the child's value goes.
    content: Rect,
    /// The inside label's rect, if labels are inside.
    inside: Option<Rect>,
    /// The child's index in the list's `children`.
    index: usize,
}

/// The function that draws one child's body for [`draw_with`]: given where,
/// the child (with the list's shared settings) and its value.
type ChildBody<'a> = dyn FnMut(&ChildAt<'_>, &WidgetContainer, Option<&Value>) + 'a;

/// The list's card, title, labels and dividers, with each shown child's
/// body drawn by `child_body`. Each child's rules, as a card's
/// ([`card::show`]), are drawn round its whole row, label and value: its
/// background rule's color under them (the text turned black or white to
/// suit), its tint rule's lent to its pictures, and its border rule's
/// border over them. `value_of` gives a child's value and `others` other
/// topics' newest values.
fn draw_with(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    list: &LayoutContainer,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    others: &HashMap<&str, &Value>,
    child_body: &mut ChildBody<'_>,
) {
    let body = card::draw_card(painter, visuals, rect, &list.title, &list.properties);
    let labels = labels(&list.properties);
    // Each label in its widget's title style (its own, or the list's
    // shared one), at the list's label size.
    let shown: Vec<_> = list
        .children
        .iter()
        .map(|c| crate::widgets::group::with_shared(list, c))
        .collect();
    let label_font = |i: usize| {
        let style = text_style::TextStyle::read(&shown[i].properties, text_style::TITLE);
        let font = style.font(painter.ctx(), text_style::Family::Sans, labels.size);
        (font, style.color_or(visuals.text_color()))
    };
    let title_edge = body.min.y;
    card::draw_clipped(painter, body, |painter, body| {
        let width = |i: usize| {
            let title = list.children[i].title.clone();
            let (font, color) = label_font(i);
            painter.layout_no_wrap(title, font, color).size().x
        };
        let placed = rows(body, &list.children, labels, width);
        if dividers(&list.properties) {
            let line = egui::Stroke::new(
                card::BORDER_WIDTH,
                visuals.widgets.noninteractive.bg_stroke.color,
            );
            // Along the bottom of the title strip, half a line inside the
            // body so it isn't clipped, then below each child.
            painter.hline(body.x_range(), title_edge + line.width / 2.0, line);
            for y in divider_ys(&placed) {
                painter.hline(body.x_range(), y, line);
            }
        }
        for place in placed {
            let child = &*shown[place.index];
            let value = value_of(child);
            let colors =
                card::rule_colors_for(painter.ctx(), &child.properties, value.as_ref(), others);
            let mut row_visuals = visuals.clone();
            let (font, color) = label_font(place.index);
            // A label beside the value is on the row's background; one
            // inside is on a backing of its own, so keeps its color.
            let mut beside_color = color;
            if let Some(fill) = colors.background {
                painter.rect_filled(place.row, card::BODY_CORNER_RADIUS, fill);
                row_visuals.override_text_color = Some(props::text_color_on(fill));
                beside_color = props::text_color_on(fill);
            }
            if let Some(label) = place.label
                && !labels.inside
            {
                painter
                    .with_clip_rect(label.intersect(painter.clip_rect()))
                    .text(
                        label.left_center(),
                        egui::Align2::LEFT_CENTER,
                        &child.title,
                        font.clone(),
                        beside_color,
                    );
            }
            let at = ChildAt {
                painter,
                visuals: &row_visuals,
                content: place.content,
                inside: place.label.filter(|_| labels.inside),
                index: place.index,
            };
            card::with_rule_colors(painter.ctx(), colors, || {
                child_body(&at, child, value.as_ref());
            });
            // Inside: over the value, on a backing so it reads over anything.
            if let Some(label) = place.label
                && labels.inside
            {
                draw_inside_label(
                    painter,
                    visuals,
                    label,
                    labels.position,
                    &child.title,
                    &font,
                    color,
                );
            }
            // Its border rules' border round the whole row, over it.
            super::shared::border::draw_on(
                painter,
                place.row,
                &child.properties,
                value.as_ref(),
                others,
            );
        }
    });
}

/// A label drawn over a child's value: the title on a slightly see-through
/// backing in the card's color, at the left of `area` (or the right, for
/// labels on the right).
fn draw_inside_label(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    area: Rect,
    position: LabelPosition,
    title: &str,
    font: &egui::FontId,
    color: egui::Color32,
) {
    let painter = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    let galley = painter.layout_no_wrap(title.to_owned(), font.clone(), color);
    let size = galley.size();
    let x = match position {
        LabelPosition::Right => area.max.x - size.x - INSIDE_LABEL_PAD,
        _ => area.min.x + INSIDE_LABEL_PAD,
    };
    let y = match position {
        LabelPosition::Top => area.min.y + INSIDE_LABEL_PAD,
        LabelPosition::Bottom => area.max.y - size.y - INSIDE_LABEL_PAD,
        _ => area.center().y - size.y / 2.0,
    };
    let text_rect = Rect::from_min_size(egui::pos2(x, y), size);
    painter.rect_filled(
        text_rect.expand(INSIDE_LABEL_PAD),
        egui::CornerRadius::same(card::BODY_CORNER_RADIUS / 2),
        visuals
            .extreme_bg_color
            .gamma_multiply(INSIDE_LABEL_BACKING),
    );
    painter.galley(text_rect.min, galley, color);
}

/// How many grid cells tall a list must be to show all its `children`
/// with `labels`, at grid size `cell` (pixels): its title, margins and every
/// shown row, rounded up to whole cells, and at least [`NEW_LIST_CELLS`].
/// A list with no children is [`NEW_LIST_CELLS`] tall, as Elastic makes it.
///
/// ```
/// use raptaboard::widgets::list_layout::{cells_tall_for, Labels, LabelPosition};
/// # let child = |t: &str| serde_json::from_value(serde_json::json!({"title": t,
/// #     "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0, "type": "Text Display"})).unwrap();
/// let inside = Labels { position: LabelPosition::Top, inside: true, size: 13.0 };
/// assert_eq!(cells_tall_for(&[child("a")], inside, 128.0), 2.0);
/// let five: Vec<_> = (0..5).map(|_| child("x")).collect();
/// assert_eq!(cells_tall_for(&five, inside, 128.0), 4.0);
/// ```
pub fn cells_tall_for(children: &[WidgetContainer], labels: Labels, cell: f64) -> f64 {
    if children.is_empty() {
        return NEW_LIST_CELLS;
    }
    let top = card::TITLE_HEIGHT + card::BODY_MARGIN;
    let body = Rect::from_min_size(egui::pos2(0.0, top), egui::vec2(100.0, f32::MAX / 2.0));
    let bottom = rows(body, children, labels, |_| 0.0)
        .last()
        .map_or(top, |r| r.row.max.y);
    let needed = f64::from(bottom + card::BODY_MARGIN);
    (needed / cell).ceil().max(NEW_LIST_CELLS)
}

/// Names for `lists` in a menu, in order: their titles, with a number
/// added where two share one.
///
/// ```
/// use raptaboard::widgets::list_layout::{menu_names, new_list};
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 0.0, y: 0.0, width: 256.0, height: 256.0 };
/// let mut lists = vec![new_list(at, vec![]), new_list(at, vec![]), new_list(at, vec![])];
/// lists[1].title = "Drive".into();
/// assert_eq!(menu_names(&lists), ["List Layout (1)", "Drive", "List Layout (2)"]);
/// ```
pub fn menu_names(lists: &[LayoutContainer]) -> Vec<String> {
    let titles: Vec<&str> = lists.iter().map(|l| l.title.as_str()).collect();
    numbered(&titles)
}

/// `titles` for a menu: each as it is, with a number added where two
/// share one ("Drive (2)").
pub fn numbered(titles: &[&str]) -> Vec<String> {
    let title = |i: usize| titles[i];
    (0..titles.len())
        .map(|i| {
            let same = (0..titles.len()).filter(|&j| title(j) == title(i)).count();
            if same > 1 {
                let nth = (0..=i).filter(|&j| title(j) == title(i)).count();
                format!("{} ({nth})", title(i))
            } else {
                title(i).to_owned()
            }
        })
        .collect()
}

/// Move the child at `from` to `to` in `list`, shifting the ones between.
/// Does nothing if either is out of range.
///
/// ```
/// use raptaboard::widgets::list_layout::move_child;
/// # let child = |t: &str| serde_json::from_value(serde_json::json!({"title": t,
/// #     "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0, "type": "Text Display"})).unwrap();
/// # let mut list: raptaboard_layout::LayoutContainer = serde_json::from_value(serde_json::json!({
/// #     "title": "L", "x": 0.0, "y": 0.0, "width": 256.0, "height": 256.0,
/// #     "type": "List Layout"})).unwrap();
/// # list.children = vec![child("a"), child("b"), child("c")];
/// move_child(&mut list, 2, 0);
/// let titles: Vec<_> = list.children.iter().map(|c| c.title.as_str()).collect();
/// assert_eq!(titles, ["c", "a", "b"]);
/// ```
pub fn move_child(list: &mut LayoutContainer, from: usize, to: usize) {
    if from < list.children.len() && to < list.children.len() {
        let child = list.children.remove(from);
        list.children.insert(to, child);
    }
}

/// Settings never copied between children: what a child shows (and the
/// topics and data its settings name), and whether it's hidden.
const NOT_COPIED: [&str; 8] = [
    "series",
    "layers",
    "attachments",
    "enum_values",
    "enum_source",
    "struct_meta",
    props::DATA_TYPE,
    HIDDEN,
];

/// Whether `key` is a display setting [`copy_settings`] copies: one of its
/// type's own setting keys (or the update period), not naming a topic or
/// what it shows.
fn copied(key: &str) -> bool {
    key != "topic" && !key.ends_with("_topic") && !NOT_COPIED.contains(&key)
}

/// Give every other child of `list` of the same widget type as child
/// `from` its display settings, so they match it: every display setting
/// either has (Elastic's too, such as a Boolean Box's colors, and the
/// update period) set to the source's value, or removed where the source
/// has none (it uses the default). Never what a child shows (its topic, `data_type`, struct field,
/// or settings naming other topics, graph lines, field layers, enum names),
/// its title, or whether it's hidden. Returns how many children changed.
///
/// ```
/// use raptaboard::widgets::list_layout::copy_settings;
/// use raptaboard_layout::{LayoutContainer, WidgetContainer};
/// let child = |topic: &str, places: Option<i64>| -> WidgetContainer {
///     let mut p = serde_json::json!({"topic": topic, "period": 0.06});
///     if let Some(n) = places { p["decimal_places"] = n.into(); }
///     serde_json::from_value(serde_json::json!({"title": topic, "x": 0.0, "y": 0.0,
///         "width": 128.0, "height": 64.0, "type": "Text Display", "properties": p})).unwrap()
/// };
/// let mut list: LayoutContainer = serde_json::from_value(serde_json::json!({
///     "title": "L", "x": 0.0, "y": 0.0, "width": 256.0, "height": 256.0,
///     "type": "List Layout"})).unwrap();
/// list.children = vec![child("/a", Some(1)), child("/b", None), child("/c", Some(3))];
/// assert_eq!(copy_settings(&mut list, 0), 2);
/// assert!(list.children.iter().all(|c| c.properties["decimal_places"] == 1));
/// assert_eq!(list.children[1].topic(), Some("/b"));
/// ```
pub fn copy_settings(list: &mut LayoutContainer, from: usize) -> usize {
    let Some(source) = list.children.get(from).cloned() else {
        return 0;
    };
    if crate::widgets::find(&source.widget_type).is_none() {
        return 0;
    }
    let mut changed = 0;
    for (i, child) in list.children.iter_mut().enumerate() {
        if i == from || child.widget_type != source.widget_type {
            continue;
        }
        // Every display setting either has (Elastic's too, such as a
        // Boolean Box's colors): the source's value, or taken off where the
        // source has none, so the child ends up the same as the source.
        let keys: Vec<String> = source
            .properties
            .keys()
            .chain(child.properties.keys())
            .filter(|k| copied(k))
            .cloned()
            .collect();
        let before = child.properties.clone();
        for key in &keys {
            set_property(
                &mut child.properties,
                key,
                source.properties.get(key).cloned(),
            );
        }
        if child.properties != before {
            changed += 1;
        }
    }
    changed
}

/// What the list settings dialog asks the window to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAction {
    /// Open the settings of the child at this index.
    EditChild(usize),
}

/// Draw the settings for `list` and apply changes at once: its title, the
/// label position, and its children in order, each with a Shown checkbox
/// and buttons to move it up or down, edit it, copy its settings to the
/// others of its type ([`copy_settings`]), or delete it. Edit… is
/// returned as [`ListAction::EditChild`] for the window to carry out.
pub fn settings(ui: &mut egui::Ui, list: &mut LayoutContainer) -> Option<ListAction> {
    let mut action = None;
    egui::Grid::new("list_settings")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            let name = ui.label("Title").id;
            ui.add(egui::TextEdit::singleline(&mut list.title).desired_width(180.0))
                .labelled_by(name);
            ui.end_row();
            let text_color = ui.visuals().text_color();
            crate::widgets::shared::text_style::title_style_row(
                ui,
                &mut list.properties,
                text_color,
            );

            let row_name = ui.label("Labels").id;
            let mut position = label_position(&list.properties);
            egui::ComboBox::from_id_salt("label_position")
                .selected_text(position.label())
                .show_ui(ui, |ui| {
                    for choice in LabelPosition::ALL {
                        ui.selectable_value(&mut position, choice, choice.label());
                    }
                })
                .response
                .labelled_by(row_name);
            if position != label_position(&list.properties) {
                // Elastic always saves it, so it's always written.
                set_property(
                    &mut list.properties,
                    LABEL_POSITION,
                    Some(position.key().into()),
                );
            }
            let mut inside = labels(&list.properties).inside;
            let checkbox = ui
                .add_enabled(
                    position != LabelPosition::Hidden,
                    egui::Checkbox::new(&mut inside, "Inside"),
                )
                .on_hover_text("Write each label over its value, to save space")
                .on_disabled_hover_text("Labels are hidden");
            if checkbox.changed() {
                set_property(
                    &mut list.properties,
                    LABEL_INSIDE,
                    inside.then_some(true.into()),
                );
            }
            ui.end_row();

            ui.label("Dividers");
            let mut lines = dividers(&list.properties);
            if ui.checkbox(&mut lines, "Lines between children").changed() {
                set_property(&mut list.properties, DIVIDERS, lines.then_some(true.into()));
            }
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.strong("Widgets inside");
    ui.weak(
        "Turned on, these replace each widget's own (unless it opts out); Labels styles each \
         label.",
    );
    crate::widgets::group::shared_rows(ui, &mut list.properties, true);

    ui.add_space(8.0);
    ui.strong("Children");
    if list.children.is_empty() {
        ui.weak("None yet.");
        return action;
    }
    let count = list.children.len();
    let mut change = None;
    egui::Grid::new("list_children")
        .num_columns(4)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for (i, child) in list.children.iter().enumerate() {
                let mut shown = !is_hidden(child);
                if ui
                    .checkbox(&mut shown, "")
                    .on_hover_text("Shown in the list. Unticked, it stays in the list, hidden.")
                    .changed()
                {
                    change = Some((i, Change::Show(shown)));
                }
                if shown {
                    ui.label(&child.title);
                } else {
                    ui.weak(&child.title);
                }
                ui.weak(&child.widget_type);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(i > 0, egui::Button::new("↑"))
                        .on_hover_text("Move up")
                        .clicked()
                    {
                        change = Some((i, Change::Move(i - 1)));
                    }
                    if ui
                        .add_enabled(i + 1 < count, egui::Button::new("↓"))
                        .on_hover_text("Move down")
                        .clicked()
                    {
                        change = Some((i, Change::Move(i + 1)));
                    }
                    if ui.button("Edit…").clicked() {
                        action = Some(ListAction::EditChild(i));
                    }
                    let same = list
                        .children
                        .iter()
                        .filter(|c| c.widget_type == child.widget_type)
                        .count()
                        - 1;
                    if ui
                        .add_enabled(same > 0, egui::Button::new("Copy to same type"))
                        .on_hover_text(format!(
                            "Give the other {same} {} in this list its display settings \
                             (colors, text, number format, period...); never what they \
                             show or their titles.",
                            child.widget_type
                        ))
                        .on_disabled_hover_text("No other child of this type")
                        .clicked()
                    {
                        change = Some((i, Change::CopyFrom));
                    }
                    if ui
                        .button("Delete")
                        .on_hover_text(
                            "Delete it. Cancel or undo brings it back; to keep it but not \
                             show it, untick Shown.",
                        )
                        .clicked()
                    {
                        change = Some((i, Change::Delete));
                    }
                });
                ui.end_row();
            }
        });
    match change {
        Some((i, Change::Move(to))) => move_child(list, i, to),
        Some((i, Change::Delete)) => {
            list.children.remove(i);
        }
        Some((i, Change::CopyFrom)) => {
            copy_settings(list, i);
        }
        Some((i, Change::Show(shown))) => {
            set_property(
                &mut list.children[i].properties,
                HIDDEN,
                (!shown).then_some(true.into()),
            );
        }
        None => {}
    }
    action
}

/// A change to the children list, made after drawing it.
enum Change {
    Move(usize),
    Show(bool),
    Delete,
    CopyFrom,
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::widgets::group;

    #[test]
    fn copying_settings_never_copies_what_a_child_shows() {
        let child = |ty: &str, props: serde_json::Value| -> WidgetContainer {
            serde_json::from_value(serde_json::json!({
                "title": "t", "x": 0.0, "y": 0.0, "width": 128.0, "height": 64.0,
                "type": ty, "properties": props}))
            .unwrap()
        };
        let mut l = list(
            vec![
                child(
                    "Enum Dropdown",
                    serde_json::json!({
                    "topic": "/a", "data_type": "string", "period": 0.02,
                    "font_size": 20.0, "enum_source": "list", "enum_values": ["X"],
                    "options_topic": "/a/options", "hidden": true}),
                ),
                child(
                    "Enum Dropdown",
                    serde_json::json!({
                    "topic": "/b", "data_type": "int", "period": 0.06,
                    "enum_source": "topic", "options_topic": "/b/names"}),
                ),
                child(
                    "Text Display",
                    serde_json::json!({"topic": "/c", "period": 0.06}),
                ),
            ],
            None,
        );
        assert_eq!(copy_settings(&mut l, 0), 1, "only the other Enum Dropdown");
        let b = &l.children[1].properties;
        assert_eq!(b["font_size"], 20.0);
        assert_eq!(b["period"], 0.02);
        // What it shows, and where its names come from, stay its own.
        assert_eq!(b["topic"], "/b");
        assert_eq!(b["data_type"], "int");
        assert_eq!(b["enum_source"], "topic");
        assert_eq!(b["options_topic"], "/b/names");
        assert!(!b.contains_key("enum_values") && !b.contains_key("hidden"));
        // Another type is left alone.
        assert_eq!(l.children[2].properties["period"], 0.06);
        // Elastic's keys too: a Boolean Box's colors, which aren't among
        // its type's own setting keys (Elastic writes them in every one).
        let mut boxes = list(
            vec![
                child(
                    "Boolean Box",
                    serde_json::json!({
                    "topic": "/x", "true_color": 4294967295u32, "false_color": 4294198070u32}),
                ),
                child(
                    "Boolean Box",
                    serde_json::json!({
                    "topic": "/y", "true_color": 4283215696u32, "false_color": 4294198070u32}),
                ),
            ],
            None,
        );
        assert_eq!(copy_settings(&mut boxes, 0), 1);
        assert_eq!(boxes.children[1].properties["true_color"], 4294967295u32);
        assert_eq!(boxes.children[1].properties["topic"], "/y");
        // From a child with no color of its own (the default): the others
        // go back to the default too.
        boxes.children[0].properties.remove("true_color");
        assert_eq!(copy_settings(&mut boxes, 0), 1);
        assert!(!boxes.children[1].properties.contains_key("true_color"));
        // A setting the source doesn't have is taken off the others.
        l.children[0].properties.remove("font_size");
        copy_settings(&mut l, 0);
        assert!(!l.children[1].properties.contains_key("font_size"));
    }

    fn child(title: &str, height: f64) -> WidgetContainer {
        serde_json::from_value(serde_json::json!({
            "title": title, "x": 0.0, "y": 0.0, "width": 256.0, "height": height,
            "type": "Text Display"}))
        .unwrap()
    }

    fn list(children: Vec<WidgetContainer>, position: Option<&str>) -> LayoutContainer {
        let mut list: LayoutContainer = serde_json::from_value(serde_json::json!({
            "title": "List", "x": 0.0, "y": 0.0, "width": 256.0, "height": 512.0,
            "type": TYPE_NAME}))
        .unwrap();
        list.children = children;
        if let Some(p) = position {
            list.properties.insert(LABEL_POSITION.into(), p.into());
        }
        list
    }

    fn body() -> Rect {
        Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 1000.0))
    }

    #[test]
    fn label_positions_read_in_any_case() {
        for (saved, position) in [
            ("TOP", LabelPosition::Top),
            ("Left", LabelPosition::Left),
            ("right", LabelPosition::Right),
            ("BOTTOM", LabelPosition::Bottom),
            ("HIDDEN", LabelPosition::Hidden),
            ("SIDEWAYS", LabelPosition::Top),
        ] {
            let l = list(vec![], Some(saved));
            assert_eq!(label_position(&l.properties), position, "{saved}");
        }
    }

    #[test]
    fn rows_stack_with_elastics_heights() {
        // A one-cell child gets 128 - 48 = 80 for its value; a tiny one
        // still gets 32.
        let children = [child("a", 128.0), child("b", 10.0)];
        let top = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Top,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 30.0,
        );
        assert_eq!(top[0].label.unwrap().height(), LABEL_HEIGHT);
        assert_eq!(top[0].content.height(), 80.0);
        assert_eq!(top[0].content.min.y, LABEL_HEIGHT);
        // The next row starts after the first and the gap.
        assert_eq!(top[1].row.min.y, LABEL_HEIGHT + 80.0 + CHILD_GAP);
        assert_eq!(top[1].content.height(), MIN_CHILD_CONTENT);

        // Below: value first, then the label.
        let bottom = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Bottom,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 30.0,
        );
        assert_eq!(bottom[0].content.min.y, 0.0);
        assert_eq!(bottom[0].label.unwrap().min.y, 80.0);

        // Hidden: the value takes the whole row, and rows are shorter.
        let hidden = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Hidden,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 30.0,
        );
        assert_eq!(hidden[0].label, None);
        assert_eq!(hidden[0].content, hidden[0].row);
        assert_eq!(hidden[1].row.min.y, 80.0 + CHILD_GAP);
    }

    #[test]
    fn side_labels_take_their_width_up_to_half() {
        let children = [child("a", 128.0)];
        let left = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Left,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 30.0,
        );
        assert_eq!(left[0].label.unwrap().width(), 30.0);
        assert_eq!(left[0].content.min.x, 30.0 + SIDE_LABEL_GAP);
        assert_eq!(left[0].content.height(), 80.0);
        // A long title is cut to half the row.
        let right = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Right,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 500.0,
        );
        assert_eq!(right[0].label.unwrap().width(), 100.0);
        assert_eq!(right[0].content.max.x, 100.0 - SIDE_LABEL_GAP);
    }

    #[test]
    fn children_move_and_stay_in_range() {
        let mut l = list(
            vec![child("a", 128.0), child("b", 128.0), child("c", 128.0)],
            None,
        );
        let titles = |l: &LayoutContainer| -> Vec<String> {
            l.children.iter().map(|c| c.title.clone()).collect()
        };
        move_child(&mut l, 0, 2);
        assert_eq!(titles(&l), ["b", "c", "a"]);
        move_child(&mut l, 1, 0);
        assert_eq!(titles(&l), ["c", "b", "a"]);
        move_child(&mut l, 0, 9);
        assert_eq!(titles(&l), ["c", "b", "a"]);
    }

    /// Draw the list settings once in a window-less egui frame.
    fn draw_settings(l: &mut LayoutContainer) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            settings(ui, l);
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn settings_list_the_children_and_change_nothing_by_themselves() {
        let mut l = list(
            vec![child("speed", 128.0), child("angle", 128.0)],
            Some("TOP"),
        );
        let before = l.clone();
        let text = draw_settings(&mut l);
        assert_eq!(l, before);
        for expected in [
            "Labels", "Top", "Children", "speed", "angle", "Edit…", "Delete",
        ] {
            assert!(text.iter().any(|t| t == expected), "{expected} in {text:?}");
        }
        // An empty list says so.
        let mut empty = list(vec![], None);
        assert!(draw_settings(&mut empty).iter().any(|t| t == "None yet."));
    }

    #[test]
    fn hidden_children_take_no_space() {
        let mut children = vec![child("a", 128.0), child("b", 128.0), child("c", 128.0)];
        children[1].properties.insert(HIDDEN.into(), true.into());
        assert!(is_hidden(&children[1]));
        assert!(!is_hidden(&children[0]));
        let placed = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Hidden,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 0.0,
        );
        // "b" is skipped, and "c" moves up into its place.
        assert_eq!(placed.iter().map(|r| r.index).collect::<Vec<_>>(), [0, 2]);
        assert_eq!(placed[1].row.min.y, 80.0 + CHILD_GAP);
    }

    #[test]
    fn drop_lines_sit_between_rows() {
        let children = [child("a", 128.0), child("b", 128.0)];
        let placed = rows(
            body(),
            &children,
            Labels {
                position: LabelPosition::Hidden,
                inside: false,
                size: LABEL_FONT_SIZE,
            },
            |_| 0.0,
        );
        // Rows are 80 tall with a 6 gap: 0..80 and 86..166.
        assert_eq!(insert_line_y(&placed, 0, body()), -CHILD_GAP / 2.0);
        assert_eq!(insert_line_y(&placed, 1, body()), 83.0);
        assert_eq!(insert_line_y(&placed, 2, body()), 166.0 + CHILD_GAP / 2.0);
        assert_eq!(insert_line_y(&[], 0, body()), 0.0);
        // The drop index follows the rows' middles.
        assert_eq!(insert_index(&placed, 2, 39.0), 0);
        assert_eq!(insert_index(&placed, 2, 41.0), 1);
        assert_eq!(insert_index(&placed, 2, 127.0), 2);
        // The body sits below the card's title, inside its margin.
        let card = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(256.0, 512.0));
        let inside = body_rect(card);
        assert_eq!(inside.min.y, card::TITLE_HEIGHT + card::BODY_MARGIN);
        assert_eq!(inside.width(), 256.0 - 2.0 * card::BODY_MARGIN);
    }

    #[test]
    fn inside_labels_take_no_room() {
        let children = [child("a", 128.0), child("b", 128.0)];
        let inside = |position| {
            rows(
                body(),
                &children,
                Labels {
                    position,
                    inside: true,
                    size: LABEL_FONT_SIZE,
                },
                |_| 30.0,
            )
        };
        // Top: rows are just the value's height, and the label sits at the
        // top of the value.
        let top = inside(LabelPosition::Top);
        assert_eq!(top[0].content, top[0].row);
        assert_eq!(top[0].row.height(), 80.0);
        assert_eq!(top[1].row.min.y, 80.0 + CHILD_GAP);
        let label = top[0].label.unwrap();
        assert_eq!((label.min.y, label.height()), (0.0, LABEL_HEIGHT));
        assert!(top[0].content.contains_rect(label));
        // Bottom and the sides put it at that edge of the value.
        let bottom = inside(LabelPosition::Bottom)[0].label.unwrap();
        assert_eq!(bottom.max.y, 80.0);
        let left = inside(LabelPosition::Left)[0].label.unwrap();
        assert_eq!((left.min.x, left.width()), (0.0, 30.0));
        let right = inside(LabelPosition::Right)[0].label.unwrap();
        assert_eq!(right.max.x, 200.0);
        assert_eq!(inside(LabelPosition::Hidden)[0].label, None);
    }

    #[test]
    fn the_inside_box_is_saved_only_when_ticked() {
        let off = list(vec![], Some("TOP"));
        assert!(!labels(&off.properties).inside);
        let mut on = off.clone();
        on.properties.insert(LABEL_INSIDE.into(), true.into());
        assert!(labels(&on.properties).inside);
        // Drawing the settings adds nothing.
        let mut drawn = off.clone();
        let text = draw_settings(&mut drawn);
        assert_eq!(drawn, off);
        assert!(text.iter().any(|t| t == "Inside"), "{text:?}");
    }

    #[test]
    fn dividers_sit_in_the_gaps() {
        let children = [child("a", 128.0), child("b", 128.0), child("c", 128.0)];
        let hidden = Labels {
            position: LabelPosition::Hidden,
            inside: false,
            size: LABEL_FONT_SIZE,
        };
        let placed = rows(body(), &children, hidden, |_| 0.0);
        // Rows 0..80, 86..166, 172..252: lines at 83, 169, and 255 below
        // the last.
        assert_eq!(divider_ys(&placed), [83.0, 169.0, 255.0]);
        assert_eq!(divider_ys(&placed[..1]), [83.0]);
        assert!(divider_ys(&[]).is_empty());
        // Off unless ticked, and drawing the settings adds nothing.
        let mut l = list(children.to_vec(), Some("TOP"));
        assert!(!dividers(&l.properties));
        let before = l.clone();
        let text = draw_settings(&mut l);
        assert_eq!(l, before);
        assert!(
            text.iter().any(|t| t == "Lines between children"),
            "{text:?}"
        );
        l.properties.insert(DIVIDERS.into(), true.into());
        assert!(dividers(&l.properties));
    }

    /// Draw `l` once in a window-less frame and return each piece of text
    /// drawn: its text, size and color.
    fn drawn_text(l: &LayoutContainer) -> Vec<(String, f32, egui::Color32)> {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(256.0, 512.0));
            draw(
                ui.painter(),
                ui.visuals(),
                rect,
                l,
                &|_| None,
                &HashMap::new(),
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::epaint::Shape::Text(t) => {
                    let format = &t.galley.job.sections.first()?.format;
                    Some((
                        t.galley.text().to_owned(),
                        format.font_id.size,
                        format.color,
                    ))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_lists_shared_title_text_styles_its_labels() {
        let red = egui::Color32::from_rgb(255, 0, 0);
        let mut l = list(vec![child("a", 128.0), child("b", 128.0)], Some("TOP"));
        let label = |text: &[(String, f32, egui::Color32)], title: &str| {
            text.iter()
                .find(|(t, _, _)| t == title)
                .map(|(_, size, color)| (*size, *color))
                .unwrap_or_else(|| panic!("no label {title}: {text:?}"))
        };
        // Unset: the usual small labels.
        assert_eq!(labels(&l.properties).height(), LABEL_HEIGHT);
        let plain = drawn_text(&l);
        assert_eq!(label(&plain, "a").0, LABEL_FONT_SIZE);
        // Shared: every label bigger and red, the strips taller to fit.
        l.properties.insert(
            group::SHARED.into(),
            serde_json::json!({"title_font_size": 18.0, "title_color": 4294901760u32}),
        );
        // Kept but unused until turned on.
        assert_eq!(labels(&l.properties).size, LABEL_FONT_SIZE);
        l.properties.insert(group::SHARED_ON.into(), true.into());
        let l18 = labels(&l.properties);
        assert_eq!(l18.size, 18.0);
        assert_eq!(l18.height(), LABEL_HEIGHT + 5.0);
        let top = rows(body(), &l.children, l18, |_| 0.0);
        assert_eq!(top[0].label.unwrap().height(), LABEL_HEIGHT + 5.0);
        assert_eq!(label(&drawn_text(&l), "a"), (18.0, red));
        // The list's color wins over a widget's own, unless the widget
        // doesn't use the shared settings; the size is the list's either way.
        l.children[1]
            .properties
            .insert("title_color".into(), 4278255360u32.into());
        assert_eq!(label(&drawn_text(&l), "b"), (18.0, red));
        l.children[1]
            .properties
            .insert(group::USE_SHARED.into(), false.into());
        let text = drawn_text(&l);
        assert_eq!(label(&text, "a"), (18.0, red));
        assert_eq!(
            label(&text, "b"),
            (18.0, egui::Color32::from_rgb(0, 255, 0))
        );
    }

    /// A list whose first child, "a", has a yellow background and a border
    /// rule turning red while `/Other` is true; "b" has neither.
    fn list_with_rules() -> LayoutContainer {
        use crate::widgets::shared::border::{self, Rule, Test};
        let mut a = child("a", 128.0);
        a.properties
            .insert(border::BACKGROUND_DEFAULT.into(), props::color_json(YELLOW));
        border::set_rules(
            &mut a.properties,
            &[Rule {
                topic: Some("/Other".into()),
                test: Test::True,
                color: RED,
                blink: false,
            }],
        );
        list(vec![a, child("b", 128.0)], Some("TOP"))
    }

    const YELLOW: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xEB, 0x3B);
    const RED: egui::Color32 = egui::Color32::from_rgb(0xF4, 0x43, 0x36);

    /// What one frame of `run` painted: the rectangles' fills and stroke
    /// colors, and each text with its color.
    #[derive(Default, Debug)]
    struct Painted {
        fills: Vec<(Rect, egui::Color32)>,
        strokes: Vec<(Rect, egui::Color32)>,
        texts: Vec<(String, egui::Color32)>,
    }

    fn painted(run: impl FnMut(&mut egui::Ui)) -> Painted {
        fn walk(shape: egui::epaint::Shape, out: &mut Painted) {
            match shape {
                egui::epaint::Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, out)),
                egui::epaint::Shape::Rect(r) => {
                    out.fills.push((r.rect, r.fill));
                    if r.stroke.width > 0.0 {
                        out.strokes.push((r.rect, r.stroke.color));
                    }
                }
                egui::epaint::Shape::Text(t) => {
                    let color = t
                        .override_text_color
                        .or_else(|| t.galley.job.sections.first().map(|s| s.format.color))
                        .unwrap_or_default();
                    out.texts.push((t.galley.text().to_owned(), color));
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), run);
        output.textures_delta.clear();
        let mut out = Painted::default();
        for s in output.shapes {
            walk(s.shape, &mut out);
        }
        out
    }

    /// Checks one list's drawing: "a"'s row filled yellow, its label black
    /// on it, a red border round the row while `/Other` is true, and
    /// nothing of the kind for "b".
    fn check_rules_drawn(p: &Painted, other_true: bool) {
        let rows = rows_on_screen(card_rect(), &list_with_rules());
        let (a, b) = (rows[0].row, rows[1].row);
        let filled = |row: Rect| {
            p.fills
                .iter()
                .any(|(r, c)| *c == YELLOW && r.contains_rect(row))
        };
        assert!(filled(a), "a's row filled yellow: {:?}", p.fills);
        assert!(!filled(b), "b's row left plain");
        let label = p.texts.iter().find(|(t, _)| t == "a").expect("a's label");
        assert_eq!(label.1, egui::Color32::BLACK, "black text on yellow");
        let bordered = |row: Rect| p.strokes.iter().any(|(r, c)| *c == RED && *r == row);
        assert_eq!(bordered(a), other_true, "a's border: {:?}", p.strokes);
        assert!(!bordered(b));
    }

    fn card_rect() -> Rect {
        Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(256.0, 512.0))
    }

    #[test]
    fn a_childs_background_and_border_rules_are_drawn_round_its_row() {
        let l = list_with_rules();
        for other_true in [true, false] {
            let other = Value::Boolean(other_true);
            let others = HashMap::from([("/Other", &other)]);
            let traces = crate::traces::Traces::default();
            let effects = std::cell::RefCell::new(Vec::new());
            let frame = crate::widgets::Frame {
                traces: &traces,
                now_us: 0,
                others: &others,
                connected: true,
                effects: &effects,
                structs: None,
            };
            // On the grid, children taking input.
            let shown = painted(|ui| {
                show(ui, card_rect(), &l, &|_| None, &frame, Default::default());
            });
            check_rules_drawn(&shown, other_true);
            // With a painter only: a drag's preview, or drawn whole on the deck.
            let drawn = painted(|ui| {
                draw(
                    ui.painter(),
                    ui.visuals(),
                    card_rect(),
                    &l,
                    &|_| None,
                    &others,
                );
            });
            check_rules_drawn(&drawn, other_true);
        }
    }
}
