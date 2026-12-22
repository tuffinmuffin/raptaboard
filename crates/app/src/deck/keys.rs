//! Drawing a Deck tab for the deck's keys (`docs/streamdeck.md` B1, B3,
//! "Rendering"): the tab's widgets are drawn with egui on a context of the
//! deck's own, laid out as on screen (one grid cell a key) and scaled to the
//! keys' pixels, then made into pixels on the CPU with [`Raster`], ready for
//! [`raptaboard_deck::Deck::show`].
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use image::RgbImage;
use nt4::Value;
use raptaboard_deck::Grid;
use raptaboard_layout::{GridLayout, Rect as LayoutRect, Tab, WidgetContainer};
use raptaboard_plugin_host::runtime::Shape;

use std::borrow::Cow;
use std::collections::HashMap;

use super::action::KeyAction;
use super::model::DeckModel;
use super::raster::Raster;
use crate::grid::{self, Item};
use crate::widgets::shared::{card, text_style};
use crate::widgets::{Frame, Place, group, list_layout};

/// The room left around each widget on a key, in grid pixels, as on screen
/// (`ui::style::CELL_GAP`).
const KEY_GAP: f32 = 4.0;

/// How dark keys are made while NetworkTables isn't connected, 0 to 255
/// (the deck's sign over them says why: `deck::splash::disconnected`).
const NO_ROBOT_DIM: u8 = 170;

/// A lit key's frame (a Radio key whose topic holds its value, C2): green.
pub const LIT: Color32 = Color32::from_rgb(60, 210, 100);

/// How wide a lit key's frame is, in grid pixels (a key is 128).
const LIT_WIDTH: f32 = 8.0;

/// The outline flashed on a key whose press didn't take (C4): amber.
pub const MISSED: Color32 = Color32::from_rgb(255, 170, 0);

/// How wide the missed-press outline is, in grid pixels.
const MISSED_WIDTH: f32 = 5.0;

/// The ring filling round a key held for its long press (C6): white.
pub const HOLD: Color32 = Color32::WHITE;

/// How wide the hold ring is, in grid pixels.
const HOLD_WIDTH: f32 = 6.0;

/// The look widgets have on keys: egui's dark visuals on black, as the deck
/// is. The screen's Deck tabs use it too (A6), so keys look the same there,
/// whatever the app's theme.
pub fn key_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::BLACK;
    visuals
}

/// Whether `widget`'s key is lit: its press action is a Radio whose topic
/// holds its value in `values` (the topics' newest values, by name).
///
/// ```
/// use std::collections::HashMap;
/// use nt4::Value;
/// use raptaboard::deck::keys::is_lit;
/// let w: raptaboard_layout::WidgetContainer = serde_json::from_value(serde_json::json!({
///     "title": "Level 2", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
///     "type": "Text Display", "properties": {"topic": "/Scoring/Level",
///         "deck_action": {"kind": "radio", "value": 2}}
/// })).unwrap();
/// let level = Value::Int(2);
/// let values = HashMap::from([("/Scoring/Level", &level)]);
/// assert!(is_lit(&w, &values));
/// ```
pub fn is_lit(widget: &WidgetContainer, values: &HashMap<&str, &Value>) -> bool {
    KeyAction::of(widget).is_some_and(|a| {
        a.target(widget)
            .is_some_and(|t| a.lit(values.get(t).copied()))
    })
}

/// Where a widget's border rules' border goes on its card at `rect`: at
/// its edge, or inside the lit frame's place on a Radio key, whether lit or
/// not, so the selection is the outer ring and the border the inner one
/// (D, C2).
pub fn border_rect(widget: &WidgetContainer, rect: Rect) -> Rect {
    let radio =
        KeyAction::of(widget).is_some_and(|a| matches!(a.kind, super::action::Kind::Radio(_)));
    if radio { rect.shrink(LIT_WIDTH) } else { rect }
}

/// What's drawn over a key's widget beyond the widget itself, from
/// outside the widget: its press state. Both the deck and the screen's Deck
/// tab draw them with [`decorate`].
pub struct KeyMarks<'a> {
    /// The keys whose press didn't take, outlined (C4).
    pub missed: &'a [KeyWidget],
    /// The keys held for a long press and how far along each is, 0 to 1 (C6).
    pub holding: &'a [(KeyWidget, f32)],
}

/// Draws over the key widget `w` (`key` on Deck tab `tab`, its card at
/// `rect`) what the deck and the screen both show on it: its Radio group's
/// tint, the green frame if it's a lit Radio key (`values` being the topics'
/// values), the missed-press outline and the hold ring, from `marks`.
pub fn decorate(
    painter: &egui::Painter,
    rect: Rect,
    tab: &Tab,
    key: KeyWidget,
    w: &WidgetContainer,
    values: &HashMap<&str, &Value>,
    marks: &KeyMarks,
) {
    if let Some(t) = super::tint::key_tint(tab, w) {
        super::tint::draw_tint(painter, rect, t);
    }
    if is_lit(w, values) {
        draw_lit(painter, rect);
    }
    if marks.missed.contains(&key) {
        draw_missed(painter, rect);
    }
    if let Some((_, p)) = marks.holding.iter().find(|(k, _)| *k == key) {
        draw_hold(painter, rect, *p);
    }
}

/// Draws a lit key's green frame just inside `rect` (a widget's card).
fn draw_lit(painter: &egui::Painter, rect: Rect) {
    let width = LIT_WIDTH;
    painter.rect_stroke(
        rect.shrink(width / 2.0),
        4.0,
        egui::Stroke::new(width, LIT),
        egui::StrokeKind::Middle,
    );
}

/// Draws the missed-press outline just inside `rect` (a widget's card).
fn draw_missed(painter: &egui::Painter, rect: Rect) {
    let width = MISSED_WIDTH;
    painter.rect_stroke(
        rect.shrink(width / 2.0),
        4.0,
        egui::Stroke::new(width, MISSED),
        egui::StrokeKind::Middle,
    );
}

/// The points of the ring round `rect` (a widget's card) for a hold
/// `progress` of the way (0 to 1) to its long press: from the top middle,
/// clockwise, just inside the card's edge. Empty at 0, the whole ring at 1.
///
/// ```
/// use eframe::egui::{Rect, pos2};
/// use raptaboard::deck::keys::hold_ring;
/// let key = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
/// // A quarter of the way: from the top middle round to the middle of the right.
/// let quarter = hold_ring(key, 0.25, 0.0);
/// assert_eq!(quarter.first(), Some(&pos2(50.0, 0.0)));
/// assert_eq!(quarter.last(), Some(&pos2(100.0, 50.0)));
/// assert!(hold_ring(key, 0.0, 0.0).is_empty());
/// ```
pub fn hold_ring(rect: Rect, progress: f32, inset: f32) -> Vec<egui::Pos2> {
    let r = rect.shrink(inset);
    if progress <= 0.0 || r.width() <= 0.0 || r.height() <= 0.0 {
        return Vec::new();
    }
    let corners = [
        egui::pos2(r.center().x, r.top()),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
        egui::pos2(r.center().x, r.top()),
    ];
    let perimeter = 2.0 * (r.width() + r.height());
    let mut left = progress.min(1.0) * perimeter;
    let mut points = vec![corners[0]];
    for pair in corners.windows(2) {
        let length = pair[0].distance(pair[1]);
        if left >= length {
            points.push(pair[1]);
            left -= length;
        } else {
            points.push(pair[0] + (pair[1] - pair[0]) * (left / length));
            break;
        }
    }
    points
}

/// Draws the hold ring (C6) just inside `rect` (a widget's card), `progress`
/// of the way round over a faint whole ring.
fn draw_hold(painter: &egui::Painter, rect: Rect, progress: f32) {
    let width = HOLD_WIDTH;
    painter.rect_stroke(
        rect.shrink(width / 2.0),
        0.0,
        egui::Stroke::new(width, HOLD.gamma_multiply(0.2)),
        egui::StrokeKind::Middle,
    );
    let points = hold_ring(rect, progress, width / 2.0);
    if points.len() > 1 {
        painter.add(egui::Shape::line(points, egui::Stroke::new(width, HOLD)));
    }
}

/// A widget on a Deck tab that's on keys of its own: one on the tab, or one
/// in a group on the keys ([`group::on_keys`]), drawn and pressed the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyWidget {
    /// The tab's widget `containers[i]`.
    Widget(usize),
    /// Widget `child` of the tab's group `layouts[group]`.
    Child {
        /// The group's index in the tab's `layouts`.
        group: usize,
        /// The widget's index in the group's `children`.
        child: usize,
    },
}

impl KeyWidget {
    /// The widget in `grid`, as it's shown (a group's shared settings
    /// applied), if it's still there.
    pub fn get(self, grid: &GridLayout) -> Option<Cow<'_, WidgetContainer>> {
        match self {
            KeyWidget::Widget(i) => grid.containers.get(i).map(Cow::Borrowed),
            KeyWidget::Child { group: g, child } => {
                let l = grid.layouts.get(g)?;
                Some(group::with_shared(l, l.children.get(child)?))
            }
        }
    }
}

/// Every widget on Deck tab `tab` with keys of its own, wherever it is
/// (parked too), with where it is on the tab (in the tab's pixels): the
/// tab's widgets and its groups' widgets ([`group::child_on_tab`]), in
/// drawing order. Lists, and groups not on keys, are left out.
pub fn key_widgets(tab: &Tab) -> Vec<(KeyWidget, LayoutRect)> {
    let grid = &tab.grid_layout;
    let mut out = Vec::new();
    for (item, r) in grid::draw_order(grid) {
        match item {
            Item::Widget(i) => out.push((KeyWidget::Widget(i), r)),
            Item::List(g) => {
                let Some(l) = grid.layouts.get(g).filter(|l| group::on_keys(l)) else {
                    continue;
                };
                for (child, c) in l.children.iter().enumerate() {
                    out.push((
                        KeyWidget::Child { group: g, child },
                        group::child_on_tab(l, c.rect),
                    ));
                }
            }
        }
    }
    out
}

/// Draws Deck tabs as pictures of the whole deck. It keeps its own egui
/// context (fonts, textures, widgets' state) from one picture to the next.
pub struct KeyRenderer {
    ctx: egui::Context,
    raster: Raster,
    /// Frames drawn so far: the first only loads egui's fonts.
    frames: u64,
    /// When the last picture's widgets asked to be drawn again (an
    /// animation), from when it was drawn.
    redraw: Option<std::time::Duration>,
    /// The widgets (by index on the tab) whose last press didn't take,
    /// outlined in the next pictures (C4); set by the caller.
    pub missed: Vec<KeyWidget>,
    /// The widgets whose keys are held for a long press, and how far along
    /// (0 to 1), ringed in the next pictures (C6); set by the caller.
    pub holding: Vec<(KeyWidget, f32)>,
}

impl Default for KeyRenderer {
    fn default() -> Self {
        KeyRenderer::new()
    }
}

/// Whether a rectangle on Deck tab `tab` (`cell` pixels a key) is on keys of
/// both the tab's model and the deck `keys`.
fn on_deck_keys(tab: &Tab, keys: Grid, cell: f64) -> impl Fn(&LayoutRect) -> bool {
    let model = DeckModel::of_tab(tab).unwrap_or(DeckModel::of(""));
    let deck = DeckModel {
        columns: keys.columns,
        rows: keys.rows,
        ..model
    };
    move |r| model.holds(*r, cell) && deck.holds(*r, cell)
}

/// The part of a plugin's picture, drawn for `size` pixels, to show on the
/// deck: a lone image's rectangle, or all of it.
fn plugin_area(shapes: &[Shape], size: Vec2) -> Rect {
    let whole = Rect::from_min_size(Pos2::ZERO, size.max(Vec2::splat(1.0)));
    match shapes {
        [Shape::Pixels(p)] => {
            let image =
                Rect::from_two_pos(Pos2::new(p.min.x, p.min.y), Pos2::new(p.max.x, p.max.y))
                    .intersect(whole);
            if image.width() >= 1.0 && image.height() >= 1.0 {
                image
            } else {
                whole
            }
        }
        _ => whole,
    }
}

/// What a tab plugin is told a key on a deck with `keys` is called, `key`
/// counting from 0 at the top left along each row: the deck's size is in the
/// name, so a plugin can lay out its controls for it. The plugin SDK's
/// `deck_key` reads it.
///
/// ```
/// use raptaboard::deck::keys::plugin_key_name;
/// use raptaboard_deck::{Grid, Kind};
/// assert_eq!(plugin_key_name(Grid::of(Kind::Mk2), 7), "Deck 5x3 key 7");
/// ```
pub fn plugin_key_name(keys: Grid, key: u8) -> String {
    format!("Deck {}x{} key {key}", keys.columns, keys.rows)
}

impl KeyRenderer {
    /// A renderer with dark visuals on black, as the deck is.
    pub fn new() -> KeyRenderer {
        let ctx = egui::Context::default();
        ctx.set_visuals(key_visuals());
        KeyRenderer {
            ctx,
            raster: Raster::new(),
            frames: 0,
            redraw: None,
            missed: Vec::new(),
            holding: Vec::new(),
        }
    }

    /// The widgets on `tab` that are on keys of both the tab's model and the
    /// deck `keys`: not parked, and not past a smaller deck's keys.
    pub fn on_keys(tab: &Tab, keys: Grid, cell: f64) -> Vec<(Item, LayoutRect)> {
        let on = on_deck_keys(tab, keys, cell);
        grid::items(&tab.grid_layout)
            .into_iter()
            .filter(|(_, r)| on(r))
            .collect()
    }

    /// The widgets with keys of their own ([`key_widgets`]) that are on keys
    /// of both the tab's model and the deck `keys`.
    pub fn key_widgets_on(tab: &Tab, keys: Grid, cell: f64) -> Vec<(KeyWidget, LayoutRect)> {
        let on = on_deck_keys(tab, keys, cell);
        key_widgets(tab)
            .into_iter()
            .filter(|(_, r)| on(r))
            .collect()
    }

    /// `tab` drawn for a deck with `keys`, its grid `cell` pixels a key, as
    /// a picture of the whole deck ([`Grid::picture_size`]). Widgets draw
    /// from `frame` and `value_of`, as on screen; `seconds` is the time for
    /// animations. What widgets send is ignored: presses come from keys.
    pub fn draw(
        &mut self,
        tab: &Tab,
        keys: Grid,
        cell: f64,
        frame: &Frame<'_>,
        value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
        seconds: f64,
    ) -> RgbImage {
        let ppp = keys.key_pixels as f32 / cell as f32;
        let shown = KeyRenderer::on_keys(tab, keys, cell);
        let widgets = KeyRenderer::key_widgets_on(tab, keys, cell);
        let place = Place {
            locked: true,
            ..Default::default()
        };
        let (missed, holding) = (self.missed.clone(), self.holding.clone());
        self.run(keys, ppp, seconds, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, Color32::BLACK);
            let to_rect = |r: &LayoutRect| {
                Rect::from_min_size(
                    Pos2::new(r.x as f32, r.y as f32),
                    Vec2::new(r.width as f32, r.height as f32),
                )
                .shrink(KEY_GAP)
            };
            let grid = &tab.grid_layout;
            // Lists (and groups not on keys) drawn whole, as on screen.
            for (item, r) in &shown {
                let Item::List(i) = *item else { continue };
                let Some(l) = grid.layouts.get(i).filter(|l| !group::on_keys(l)) else {
                    continue;
                };
                let (painter, visuals) = (ui.painter(), ui.visuals());
                if group::is_group(l) {
                    group::draw(painter, visuals, to_rect(r), l, value_of, frame.others);
                } else {
                    list_layout::draw(painter, visuals, to_rect(r), l, value_of, frame.others);
                }
            }
            let marks = KeyMarks {
                missed: &missed,
                holding: &holding,
            };
            for (key_widget, r) in &widgets {
                let Some(w) = key_widget.get(grid) else {
                    continue;
                };
                let rect = to_rect(r);
                let value = value_of(&w);
                let live = frame.live(value.as_ref(), place);
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .scope_id(egui::Id::unique(("deck_key", *key_widget))),
                );
                child.set_clip_rect(rect);
                let _ = card::show(&mut child, rect, &w, &live);
                decorate(
                    ui.painter(),
                    rect,
                    tab,
                    *key_widget,
                    &w,
                    frame.others,
                    &marks,
                );
            }
            if !frame.connected {
                // No robot: every key dimmed, as presses do nothing (C5);
                // the deck's sign over them says why (`deck::splash`).
                let painter = ui.painter();
                let lists = shown.iter().filter(|(item, _)| match *item {
                    Item::List(i) => grid.layouts.get(i).is_some_and(|l| !group::on_keys(l)),
                    Item::Widget(_) => false,
                });
                for (_, r) in widgets
                    .iter()
                    .map(|(_, r)| ((), r))
                    .chain(lists.map(|(_, r)| ((), r)))
                {
                    let rect = Rect::from_min_size(
                        Pos2::new(r.x as f32, r.y as f32),
                        Vec2::new(r.width as f32, r.height as f32),
                    );
                    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(NO_ROBOT_DIM));
                }
            }
        })
    }

    /// A tab plugin's picture drawn for a deck with `keys`, across them all:
    /// `shapes`, drawn for `size` pixels, as large as fits with its shape
    /// kept, black either side. A game's picture (one image and nothing
    /// else) fits by the image, not the room its tab left round it.
    /// `number` says which picture it is (`Latest::picture_number`).
    pub fn draw_plugin(
        &mut self,
        keys: Grid,
        shapes: &[Shape],
        size: Vec2,
        number: u64,
        seconds: f64,
    ) -> RgbImage {
        let (width, height) = keys.picture_size();
        let deck = Vec2::new(width as f32, height as f32);
        let area = plugin_area(shapes, size);
        let ppp = (deck / area.size()).min_elem();
        let picture = self.run(keys, ppp, seconds, |ui| {
            let whole = Rect::from_min_size(Pos2::ZERO, deck / ppp);
            ui.painter().rect_filled(whole, 0.0, Color32::BLACK);
            let shown = Rect::from_center_size(whole.center(), area.size());
            let painter = ui.painter().with_clip_rect(shown);
            let origin = shown.min - area.min.to_vec2();
            let pixels = (egui::Id::unique("deck plugin pixels"), number);
            crate::plugins::draw::shapes(&painter, origin, shapes, pixels);
        });
        // The plugin says when it's drawn next, not egui.
        self.redraw = None;
        picture
    }

    /// `text` across a deck with `keys`, on black: why a plugin stopped.
    pub fn draw_message(&mut self, keys: Grid, text: &str, seconds: f64) -> RgbImage {
        self.run(keys, 1.0, seconds, |ui| {
            let rect = ui.max_rect();
            ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
            card::draw_message(ui.painter(), ui.visuals(), rect, text);
        })
    }

    /// One picture of a deck with `keys`, at `ppp` of its pixels a point,
    /// with what `body` draws from the top left.
    fn run(
        &mut self,
        keys: Grid,
        ppp: f32,
        seconds: f64,
        body: impl FnMut(&mut egui::Ui),
    ) -> RgbImage {
        let (width, height) = keys.picture_size();
        let points = Vec2::new(width as f32, height as f32) / ppp;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, points)),
            time: Some(seconds),
            // The largest image a plugin may draw.
            max_texture_side: Some(crate::plugins::draw::MAX_PIXELS_SIDE as usize),
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        if self.frames == 0 {
            // egui takes fonts only after its first frame.
            let mut first = self.ctx.run_ui(input.clone(), |_| {});
            self.raster.apply(&mut first.textures_delta);
            text_style::install_fonts(&self.ctx);
        }
        self.frames += 1;
        let mut out = self.ctx.run_ui(input, body);
        self.raster.apply(&mut out.textures_delta);
        self.redraw = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay)
            .filter(|d| *d < std::time::Duration::MAX);
        let ppp = out.pixels_per_point;
        let primitives = self.ctx.tessellate(std::mem::take(&mut out.shapes), ppp);
        let picture = self.raster.draw(
            &primitives,
            ppp,
            [width as usize, height as usize],
            Color32::BLACK,
        );
        RgbImage::from_fn(width, height, |x, y| {
            // Opaque on black, so premultiplied is the color itself.
            let c = picture.pixels[(y * width + x) as usize];
            image::Rgb([c.r(), c.g(), c.b()])
        })
    }

    /// Whether egui wants to draw again soon (an animation), and when.
    pub fn wants_redraw(&self) -> Option<std::time::Duration> {
        self.redraw
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::traces::Traces;
    use crate::widgets::builtin::boolean_box::DEFAULT_TRUE_COLOR;
    use raptaboard_deck::Kind;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const CELL: f64 = 128.0;

    fn boolean(topic: &str, column: f64, row: f64) -> WidgetContainer {
        let mut properties = serde_json::Map::new();
        properties.insert("topic".into(), topic.into());
        WidgetContainer {
            title: topic.into(),
            rect: LayoutRect {
                x: column * CELL,
                y: row * CELL,
                width: CELL,
                height: CELL,
            },
            widget_type: "Boolean Box".into(),
            properties,
            extra: Default::default(),
        }
    }

    /// The deck's picture of `tab` with every widget's value true.
    fn draw(renderer: &mut KeyRenderer, tab: &Tab, keys: Grid) -> RgbImage {
        draw_connected(renderer, tab, keys, true)
    }

    fn draw_connected(
        renderer: &mut KeyRenderer,
        tab: &Tab,
        keys: Grid,
        connected: bool,
    ) -> RgbImage {
        let traces = Traces::default();
        let others = HashMap::new();
        let effects = RefCell::new(Vec::new());
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected,
            effects: &effects,
            structs: None,
            units: None,
        };
        renderer.draw(
            tab,
            keys,
            CELL,
            &frame,
            &|_| Some(Value::Boolean(true)),
            0.0,
        )
    }

    /// How many of key (`column`, `row`)'s pixels are the Boolean Box's
    /// true color, of 72 × 72.
    fn green_in(picture: &RgbImage, column: u32, row: u32) -> usize {
        let c = DEFAULT_TRUE_COLOR;
        let mut n = 0;
        for y in row * 72..(row + 1) * 72 {
            for x in column * 72..(column + 1) * 72 {
                let p = picture.get_pixel(x, y).0;
                n += usize::from(p == [c.r(), c.g(), c.b()]);
            }
        }
        n
    }

    /// A picture of one image, `rgba` a pixel, over `min` to `max`.
    fn image(min: (f32, f32), max: (f32, f32), rgba: [u8; 4]) -> Shape {
        use raptaboard_plugin_host::runtime::{Pixels, Point};
        Shape::Pixels(Pixels {
            min: Point { x: min.0, y: min.1 },
            max: Point { x: max.0, y: max.1 },
            width: 4,
            height: 2,
            rgba: rgba.repeat(8),
            smooth: false,
        })
    }

    #[test]
    fn a_games_image_fills_the_deck_whatever_room_its_tab_left() {
        let mk2 = Grid::of(raptaboard_deck::Kind::Mk2);
        let mut renderer = KeyRenderer::new();
        // Half as wide as its tab, but the deck's shape (5 to 3).
        let size = Vec2::new(1000.0, 300.0);
        let red = [image((250.0, 0.0), (750.0, 300.0), [255, 0, 0, 255])];
        let picture = renderer.draw_plugin(mk2, &red, size, 1, 0.0);
        assert_eq!(picture.dimensions(), (360, 216));
        for at in [(2, 2), (357, 2), (180, 108), (2, 213), (357, 213)] {
            assert_eq!(picture.get_pixel(at.0, at.1).0, [255, 0, 0], "{at:?}");
        }
        // The next picture replaces it; a square one has black either side.
        let blue = [image((0.0, 0.0), (300.0, 300.0), [0, 0, 255, 255])];
        let picture = renderer.draw_plugin(mk2, &blue, size, 2, 0.1);
        assert_eq!(picture.get_pixel(180, 108).0, [0, 0, 255]);
        assert_eq!(picture.get_pixel(20, 108).0, [0, 0, 0]);
        assert_eq!(picture.get_pixel(340, 108).0, [0, 0, 0]);
        // With anything beside the image, the whole picture is shown.
        let both = [red[0].clone(), blue[0].clone()];
        assert_eq!(plugin_area(&both, size).size(), size);
        assert!(renderer.wants_redraw().is_none(), "the plugin says when");
    }

    #[test]
    fn widgets_are_drawn_on_their_keys_at_the_decks_size() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.containers = vec![
            boolean("/a", 0.0, 0.0),
            boolean("/b", 4.0, 2.0),
            boolean("/parked", 5.0, 0.0),
        ];
        let mut renderer = KeyRenderer::new();
        let picture = draw(&mut renderer, &tab, Grid::of(Kind::Mk2));
        assert_eq!(picture.dimensions(), (360, 216));
        // Most of each key a widget is on is its fill; the gap is black.
        assert!(
            green_in(&picture, 0, 0) > 2500,
            "{}",
            green_in(&picture, 0, 0)
        );
        assert!(green_in(&picture, 4, 2) > 2500);
        assert_eq!(green_in(&picture, 1, 0), 0, "an empty key");
        assert_eq!(*picture.get_pixel(0, 0), image::Rgb([0, 0, 0]), "the gap");
    }

    #[test]
    fn parked_widgets_and_those_past_a_smaller_deck_are_left_out() {
        let mut tab = Tab::new_deck("Deck", "xl");
        tab.grid_layout.containers = vec![
            boolean("/on", 1.0, 1.0),
            boolean("/past a mini", 2.0, 2.0),
            boolean("/parked", 8.0, 0.0),
        ];
        let mini = Grid::of(Kind::Mini);
        let shown: Vec<_> = KeyRenderer::on_keys(&tab, mini, CELL)
            .into_iter()
            .map(|(item, _)| item)
            .collect();
        assert_eq!(shown, [Item::Widget(0)]);
        let picture = draw(&mut KeyRenderer::new(), &tab, mini);
        assert_eq!(picture.dimensions(), (240, 160), "a Mini's 80 px keys");
    }

    /// How many of key (`column`, `row`)'s pixels are `color`.
    fn count_in(picture: &RgbImage, column: u32, row: u32, color: Color32) -> usize {
        let mut n = 0;
        for y in row * 72..(row + 1) * 72 {
            for x in column * 72..(column + 1) * 72 {
                let p = picture.get_pixel(x, y).0;
                n += usize::from(p == [color.r(), color.g(), color.b()]);
            }
        }
        n
    }

    #[test]
    fn a_radio_key_is_lit_while_its_topic_holds_its_value_and_a_missed_press_outlined() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        let radio = |column: f64, value: i64| {
            let mut w = boolean("/Level", column, 0.0);
            w.widget_type = "Text Display".into();
            w.properties.insert(
                crate::deck::action::DECK_ACTION.into(),
                serde_json::json!({"kind": "radio", "value": value}),
            );
            w
        };
        tab.grid_layout.containers = vec![radio(0.0, 1), radio(1.0, 2), radio(2.0, 3)];
        let level = Value::Int(2);
        let others = HashMap::from([("/Level", &level)]);
        let traces = Traces::default();
        let effects = RefCell::new(Vec::new());
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: true,
            effects: &effects,
            structs: None,
            units: None,
        };
        let mut renderer = KeyRenderer::new();
        renderer.missed = vec![KeyWidget::Widget(2)];
        let picture = renderer.draw(&tab, Grid::of(Kind::Mk2), CELL, &frame, &|_| None, 0.0);
        let lit = |column| count_in(&picture, column, 0, LIT);
        let missed = |column| count_in(&picture, column, 0, MISSED);
        // Level 2 is lit: a frame round the key, about 4 px wide on 72.
        assert!(lit(1) > 600, "{}", lit(1));
        assert_eq!(lit(0), 0);
        assert_eq!(lit(2), 0);
        // Level 3's press didn't take: a thin outline.
        assert!(missed(2) > 150, "{}", missed(2));
        assert_eq!(missed(1), 0);
    }

    #[test]
    fn a_held_keys_ring_fills_as_it_is_held() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.containers = (0..3)
            .map(|c| boolean("/Nothing", f64::from(c), 0.0))
            .collect();
        let others = HashMap::new();
        let traces = Traces::default();
        let effects = RefCell::new(Vec::new());
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: true,
            effects: &effects,
            structs: None,
            units: None,
        };
        let mut renderer = KeyRenderer::new();
        renderer.holding = vec![(KeyWidget::Widget(0), 0.25), (KeyWidget::Widget(1), 1.0)];
        let picture = renderer.draw(&tab, Grid::of(Kind::Mk2), CELL, &frame, &|_| None, 0.0);
        let ring = |column| count_in(&picture, column, 0, HOLD);
        // A quarter of the way round, then all of it; none on a key not held.
        assert_eq!(ring(2), 0);
        assert!(ring(0) > 100, "{}", ring(0));
        assert!(ring(1) > 3 * ring(0), "{} {}", ring(1), ring(0));
    }

    #[test]
    fn a_label_draws_its_text_on_a_key_with_no_topic() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        let mut label = crate::widgets::builtin::label::new_label("Low", 0.0, 0.0, CELL);
        label.properties.insert(
            crate::widgets::builtin::label::BACKGROUND_COLOR.into(),
            crate::widgets::shared::props::color_json(DEFAULT_TRUE_COLOR),
        );
        tab.grid_layout.containers = vec![label, boolean("/b", 1.0, 0.0)];
        let picture = draw(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2));
        // The background fills the key, under black text (the readable ink
        // on green), with no title bar.
        let fill = green_in(&picture, 0, 0);
        assert!(fill > 2500, "{fill}");
        assert!(count_in(&picture, 0, 0, Color32::BLACK) > 50, "the text");
    }

    #[test]
    fn with_no_robot_every_key_is_dimmed() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.containers = vec![boolean("/a", 0.0, 0.0)];
        let mut renderer = KeyRenderer::new();
        let picture = draw_connected(&mut renderer, &tab, Grid::of(Kind::Mk2), false);
        assert_eq!(green_in(&picture, 0, 0), 0, "not its bright fill");
        // But not black: it's still there, dimmed.
        assert_ne!(*picture.get_pixel(36, 20), image::Rgb([0, 0, 0]));
    }

    #[test]
    fn a_hidden_title_gives_the_key_to_the_widget() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.containers = vec![boolean("/a", 0.0, 0.0), boolean("/b", 1.0, 0.0)];
        tab.grid_layout.containers[1].properties.insert(
            crate::widgets::shared::card::TITLE_PLACE.into(),
            "hidden".into(),
        );
        let picture = draw(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2));
        let (bar, hidden) = (green_in(&picture, 0, 0), green_in(&picture, 1, 0));
        // The bar is 24 of the card's 128 points.
        assert!(hidden > bar + 72 * 8, "bar {bar}, hidden {hidden}");
    }

    /// A group 3 keys wide at the second key of the top row, on keys, with
    /// `children` (inner rectangles of one cell each, in order).
    #[test]
    fn a_lists_widget_shows_its_background_rule_on_the_keys() {
        use crate::widgets::shared::border::{self, Rule, Test};
        let magenta = Color32::from_rgb(200, 0, 200);
        let mut label = crate::widgets::builtin::label::new_label("Ready", 0.0, 0.0, CELL);
        border::set_rules_in(
            &mut label.properties,
            &border::BACKGROUND,
            &[Rule {
                topic: Some("/Ready".into()),
                test: Test::True,
                color: magenta,
                blink: false,
            }],
        );
        let list = list_layout::new_list(
            LayoutRect {
                x: 0.0,
                y: 0.0,
                width: 2.0 * CELL,
                height: 2.0 * CELL,
            },
            vec![label],
        );
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.layouts = vec![list];
        let traces = Traces::default();
        let effects = RefCell::new(Vec::new());
        let magenta_in = |ready: bool| {
            let ready = Value::Boolean(ready);
            let others = HashMap::from([("/Ready", &ready)]);
            let frame = Frame {
                traces: &traces,
                now_us: 0,
                others: &others,
                connected: true,
                effects: &effects,
                structs: None,
                units: None,
            };
            let picture =
                KeyRenderer::new().draw(&tab, Grid::of(Kind::Mk2), CELL, &frame, &|_| None, 0.0);
            (0..2)
                .flat_map(|c| (0..2).map(move |r| (c, r)))
                .map(|(c, r)| count_in(&picture, c, r, magenta))
                .sum::<usize>()
        };
        assert!(magenta_in(true) > 1000, "the row's background on the keys");
        assert_eq!(magenta_in(false), 0);
    }

    fn key_group(children: Vec<WidgetContainer>) -> raptaboard_layout::LayoutContainer {
        let mut g = group::new_group(LayoutRect {
            x: CELL,
            y: 0.0,
            width: 3.0 * CELL,
            height: CELL,
        });
        g.children = children
            .into_iter()
            .enumerate()
            .map(|(i, mut w)| {
                w.rect = LayoutRect {
                    x: i as f64 * group::INNER_CELL,
                    y: 0.0,
                    width: group::INNER_CELL,
                    height: group::INNER_CELL,
                };
                w
            })
            .collect();
        let mut grid = raptaboard_layout::GridLayout {
            layouts: vec![g],
            ..Default::default()
        };
        crate::deck::model::fit_key_groups(&mut grid, CELL);
        grid.layouts.remove(0)
    }

    #[test]
    fn a_groups_widgets_are_drawn_on_their_own_keys_as_the_tabs_are() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.containers = vec![boolean("/alone", 0.0, 0.0)];
        tab.grid_layout.layouts = vec![key_group(vec![
            boolean("/a", 0.0, 0.0),
            boolean("/b", 0.0, 0.0),
        ])];
        assert_eq!(
            key_widgets(&tab)
                .into_iter()
                .map(|(w, r)| (w, r.x / CELL, r.width / CELL))
                .collect::<Vec<_>>(),
            [
                (KeyWidget::Widget(0), 0.0, 1.0),
                (KeyWidget::Child { group: 0, child: 0 }, 1.0, 1.0),
                (KeyWidget::Child { group: 0, child: 1 }, 2.0, 1.0),
            ]
        );
        let picture = draw(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2));
        // Each child fills its key just as the widget alone fills its own.
        let alone = green_in(&picture, 0, 0);
        assert!(alone > 2000, "{alone}");
        for column in [1, 2] {
            let n = green_in(&picture, column, 0);
            assert!(
                n.abs_diff(alone) < alone / 20,
                "key {column}: {n} vs {alone}"
            );
        }
        // The group's empty third key is black: no card, title or border.
        assert_eq!(count_in(&picture, 3, 0, Color32::BLACK), 72 * 72);
    }

    #[test]
    fn a_groups_radio_key_is_lit_and_outlined_on_its_key() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        let radio = |value: i64| {
            let mut w = boolean("/Level", 0.0, 0.0);
            w.widget_type = "Label".into();
            w.properties.insert(
                crate::deck::action::DECK_ACTION.into(),
                serde_json::json!({"kind": "radio", "value": value, "topic": "/Level"}),
            );
            w
        };
        tab.grid_layout.layouts = vec![key_group(vec![radio(1), radio(2), radio(3)])];
        let level = Value::Int(2);
        let others = HashMap::from([("/Level", &level)]);
        let traces = Traces::default();
        let effects = RefCell::new(Vec::new());
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: true,
            effects: &effects,
            structs: None,
            units: None,
        };
        let mut renderer = KeyRenderer::new();
        renderer.missed = vec![KeyWidget::Child { group: 0, child: 2 }];
        let picture = renderer.draw(&tab, Grid::of(Kind::Mk2), CELL, &frame, &|_| None, 0.0);
        let lit = |column| count_in(&picture, column, 0, LIT);
        let missed = |column| count_in(&picture, column, 0, MISSED);
        // Level 2, the group's second key, is the tab's third.
        assert!(lit(2) > 600, "{}", lit(2));
        assert_eq!(lit(1) + lit(3), 0);
        assert!(missed(3) > 150, "{}", missed(3));
        assert_eq!(missed(2), 0);
    }

    #[test]
    fn with_no_robot_each_of_a_groups_keys_is_dimmed() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        tab.grid_layout.layouts = vec![key_group(vec![
            boolean("/a", 0.0, 0.0),
            boolean("/b", 0.0, 0.0),
        ])];
        let lit = draw_connected(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2), true);
        let dim = draw_connected(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2), false);
        for column in [1, 2] {
            assert!(green_in(&lit, column, 0) > 2000);
            assert_eq!(green_in(&dim, column, 0), 0, "key {column} dimmed");
        }
    }

    /// How many of key (`column`, `row`)'s pixels are mostly blue.
    fn blue_in(picture: &RgbImage, column: u32, row: u32) -> usize {
        let mut n = 0;
        for y in row * 72..(row + 1) * 72 {
            for x in column * 72..(column + 1) * 72 {
                let [r, g, b] = picture.get_pixel(x, y).0;
                n += usize::from(u16::from(b) > u16::from(r.max(g)) + 20);
            }
        }
        n
    }

    #[test]
    fn a_radio_groups_tint_is_over_its_keys_unless_one_opts_out() {
        use crate::deck::tint::{self, KEY_TINT, PALETTE};
        let mut tab = Tab::new_deck("Deck", "mk2");
        let radio = |column: f64, value: i64| {
            let mut w = crate::widgets::builtin::label::new_label("L", column * CELL, 0.0, CELL);
            w.properties.insert(
                crate::deck::action::DECK_ACTION.into(),
                serde_json::json!({"kind": "radio", "value": value, "topic": "/Level"}),
            );
            w
        };
        let mut out = radio(2.0, 3);
        out.properties.insert(KEY_TINT.into(), false.into());
        let mut other = radio(3.0, 1);
        other.properties.insert(
            crate::deck::action::DECK_ACTION.into(),
            serde_json::json!({"kind": "radio", "value": 1, "topic": "/Other"}),
        );
        tab.grid_layout.containers = vec![radio(0.0, 1), radio(1.0, 2), out, other];
        let untinted = draw(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2));
        assert_eq!(blue_in(&untinted, 0, 0), 0, "no tint yet");
        let mut tints = serde_json::Map::new();
        tint::set_tint_in(&mut tints, "/Level", Some(PALETTE[0]));
        tint::set_tints(&mut tab, tints);
        let picture = draw(&mut KeyRenderer::new(), &tab, Grid::of(Kind::Mk2));
        for column in [0, 1] {
            let n = blue_in(&picture, column, 0);
            assert!(n > 2500, "key {column} tinted: {n}");
        }
        assert_eq!(blue_in(&picture, 2, 0), 0, "opted out");
        assert_eq!(blue_in(&picture, 3, 0), 0, "another group, no tint");
    }

    #[test]
    fn a_border_rules_border_is_inside_a_radio_keys_lit_frame_and_blinks() {
        let mut tab = Tab::new_deck("Deck", "mk2");
        let mut key = crate::widgets::builtin::label::new_label("Low", 0.0, 0.0, CELL);
        key.properties.insert(
            crate::deck::action::DECK_ACTION.into(),
            serde_json::json!({"kind": "radio", "value": 2, "topic": "/Level"}),
        );
        let red = Color32::from_rgb(230, 30, 30);
        let rule = |blink: bool| crate::widgets::shared::border::Rule {
            topic: Some("/AtSetpoint".into()),
            test: crate::widgets::shared::border::Test::True,
            color: red,
            blink,
        };
        crate::widgets::shared::border::set_rules(&mut key.properties, &[rule(false)]);
        tab.grid_layout.containers = vec![key];
        let (level, there) = (Value::Int(2), Value::Boolean(true));
        let others = HashMap::from([("/Level", &level), ("/AtSetpoint", &there)]);
        let traces = Traces::default();
        let effects = RefCell::new(Vec::new());
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: true,
            effects: &effects,
            structs: None,
            units: None,
        };
        let at = |tab: &Tab, seconds: f64| {
            KeyRenderer::new().draw(tab, Grid::of(Kind::Mk2), CELL, &frame, &|_| None, seconds)
        };
        let picture = at(&tab, 0.0);
        let px = |p: &RgbImage, x: u32, y: u32| p.get_pixel(x, y).0;
        // Across the key's middle row: green at the edge, then red inside.
        let row: Vec<[u8; 3]> = (0..36).map(|x| px(&picture, x, 36)).collect();
        let first_red = row
            .iter()
            .position(|c| *c == [230, 30, 30])
            .expect("a red border");
        let first_green = row
            .iter()
            .position(|c| *c == [LIT.r(), LIT.g(), LIT.b()])
            .expect("the lit frame");
        assert!(
            first_green < first_red,
            "green {first_green} outside red {first_red}"
        );
        assert!(count_in(&picture, 0, 0, red) > 300);
        // Blinking: on, then off a quarter second later.
        crate::widgets::shared::border::set_rules(
            &mut tab.grid_layout.containers[0].properties,
            &[rule(true)],
        );
        assert!(count_in(&at(&tab, 0.1), 0, 0, red) > 300);
        assert_eq!(count_in(&at(&tab, 0.35), 0, 0, red), 0);
    }

    #[test]
    fn a_labels_icon_fills_its_key_or_sits_above_its_text() {
        use crate::widgets::builtin::label::{ICON, new_label};
        let mut tab = Tab::new_deck("Deck", "mk2");
        let mut alone = new_label("", 0.0, 0.0, CELL);
        alone
            .properties
            .insert(ICON.into(), "alliance-red.svg".into());
        let mut with_text = new_label("RED", CELL, 0.0, CELL);
        with_text
            .properties
            .insert(ICON.into(), "alliance-red.svg".into());
        tab.grid_layout.containers = vec![alone, with_text];
        let others = HashMap::new();
        let traces = Traces::default();
        let effects = RefCell::new(Vec::new());
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: true,
            effects: &effects,
            structs: None,
            units: None,
        };
        // Red: the icon's bumpers (#E53935), much redder than green or blue.
        let red_rows = |p: &RgbImage, column: u32| -> Vec<u32> {
            (0..72)
                .filter(|y| {
                    (column * 72..(column + 1) * 72).any(|x| {
                        let [r, g, b] = p.get_pixel(x, *y).0;
                        r > 180 && g < 90 && b < 90
                    })
                })
                .collect()
        };
        let mut renderer = KeyRenderer::new();
        // The icon is read on a thread of its own: drawn once it's in.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let picture = loop {
            let p = renderer.draw(&tab, Grid::of(Kind::Mk2), CELL, &frame, &|_| None, 0.0);
            if !red_rows(&p, 0).is_empty() && !red_rows(&p, 1).is_empty() {
                break p;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the icon never showed"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        // Alone, it fills most of the key; with text, it keeps to the top
        // two thirds, smaller, the text below it.
        let alone = red_rows(&picture, 0);
        assert!(alone.len() > 40, "{alone:?}");
        let with_text = red_rows(&picture, 1);
        assert!(*with_text.last().unwrap() < 52, "{with_text:?}");
        assert!(with_text.len() + 8 < alone.len(), "{with_text:?}");
    }
}
