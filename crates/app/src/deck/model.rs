//! Deck tabs' models: which Stream Decks a Deck tab can be for, their key
//! grids, and keeping widgets on the deck's keys (`docs/streamdeck.md` A1,
//! A2). A Deck tab's grid has one cell per key.
//!
//! Written by Claude.

use raptaboard_deck::{Grid, Kind};
use raptaboard_layout::{GridLayout, Rect, Tab};

use crate::grid::{self, Item};
use crate::widgets::group;

/// A Stream Deck model a Deck tab can be for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckModel {
    /// The name saved in layout files, like `"mk2"`.
    pub id: &'static str,
    /// The name shown in menus.
    pub name: &'static str,
    /// The deck it is, for [`DeckModel::grid`]; the keys across and down
    /// below match it (a test checks).
    pub kind: Kind,
    /// Keys across.
    pub columns: u8,
    /// Keys down.
    pub rows: u8,
}

/// How many keys' worth of parking area a Deck tab's grid has past the
/// deck, to the right and below ([`DeckModel::parking`]).
pub const PARK_KEYS: u8 = 2;

/// The models Deck tabs can be for (`docs/streamdeck.md` F1: no Plus or
/// Pedal yet). The first is the default.
pub const MODELS: [DeckModel; 4] = [
    DeckModel {
        id: "mk2",
        name: "Stream Deck MK.2 / Original (15 keys)",
        kind: Kind::Mk2,
        columns: 5,
        rows: 3,
    },
    DeckModel {
        id: "mini",
        name: "Stream Deck Mini (6 keys)",
        kind: Kind::Mini,
        columns: 3,
        rows: 2,
    },
    DeckModel {
        id: "xl",
        name: "Stream Deck XL (32 keys)",
        kind: Kind::Xl,
        columns: 8,
        rows: 4,
    },
    DeckModel {
        id: "neo",
        name: "Stream Deck Neo (8 keys)",
        kind: Kind::Neo,
        columns: 4,
        rows: 2,
    },
];

impl DeckModel {
    /// The model saved as `id`, or the default (the MK.2) for a name this
    /// version doesn't know.
    ///
    /// ```
    /// use raptaboard::deck::model::DeckModel;
    /// assert_eq!(DeckModel::of("xl").columns, 8);
    /// assert_eq!(DeckModel::of("future-deck").id, "mk2");
    /// ```
    pub fn of(id: &str) -> DeckModel {
        MODELS
            .iter()
            .copied()
            .find(|m| m.id == id)
            .unwrap_or(MODELS[0])
    }

    /// The model of a Deck tab, or `None` for a plain tab.
    pub fn of_tab(tab: &Tab) -> Option<DeckModel> {
        tab.deck_model().map(DeckModel::of)
    }

    /// The real deck's key grid: its keys across and down and each key
    /// picture's size in pixels.
    ///
    /// ```
    /// use raptaboard::deck::model::DeckModel;
    /// assert_eq!(DeckModel::of("xl").grid().key_pixels, 96);
    /// ```
    pub fn grid(&self) -> Grid {
        Grid::of(self.kind)
    }

    /// The deck's size on the grid, in grid pixels, with `cell` pixels a key.
    ///
    /// ```
    /// use raptaboard::deck::model::DeckModel;
    /// assert_eq!(DeckModel::of("mk2").size(128.0), (640.0, 384.0));
    /// ```
    pub fn size(&self, cell: f64) -> (f64, f64) {
        (f64::from(self.columns) * cell, f64::from(self.rows) * cell)
    }

    /// The deck's keys and the parking area past them ([`PARK_KEYS`] keys
    /// to the right and below), as a model of that size: where a Deck tab's
    /// widgets can be dragged. Widgets parked off the keys aren't shown on
    /// the deck or pressed, so a layout can keep them for later.
    ///
    /// ```
    /// use raptaboard::deck::model::DeckModel;
    /// let area = DeckModel::of("mk2").parking();
    /// assert_eq!((area.columns, area.rows), (7, 5));
    /// ```
    pub fn parking(&self) -> DeckModel {
        DeckModel {
            columns: self.columns + PARK_KEYS,
            rows: self.rows + PARK_KEYS,
            ..*self
        }
    }

    /// Whether `rect` (grid pixels) lies wholly on the deck's keys.
    pub fn holds(&self, rect: Rect, cell: f64) -> bool {
        let (width, height) = self.size(cell);
        rect.x >= 0.0
            && rect.y >= 0.0
            && rect.x + rect.width <= width + 0.5
            && rect.y + rect.height <= height + 0.5
    }

    /// `rect` (grid pixels) moved, and shrunk if it's bigger than the deck,
    /// so it lies wholly on the deck's keys, on whole cells.
    ///
    /// ```
    /// use raptaboard::deck::model::DeckModel;
    /// use raptaboard_layout::Rect;
    /// let mk2 = DeckModel::of("mk2");
    /// // A 2 x 2 widget dropped at the deck's right edge moves left onto it.
    /// let dropped = Rect { x: 512.0, y: 0.0, width: 256.0, height: 256.0 };
    /// assert_eq!(mk2.clamp(dropped, 128.0).x, 384.0);
    /// ```
    pub fn clamp(&self, rect: Rect, cell: f64) -> Rect {
        let (width, height) = self.size(cell);
        let fit = |size: f64, room: f64| ((size / cell).round().max(1.0) * cell).min(room);
        let (w, h) = (fit(rect.width, width), fit(rect.height, height));
        let place =
            |pos: f64, size: f64, room: f64| ((pos / cell).round() * cell).clamp(0.0, room - size);
        Rect {
            x: place(rect.x, w, width),
            y: place(rect.y, h, height),
            width: w,
            height: h,
        }
    }
}

/// Keeps what an edit just moved, resized or added within a Deck tab's
/// grid, the deck's keys and its parking area ([`DeckModel::parking`]):
/// anything whose place differs from `before` (the grid's items before the
/// edit, [`grid::items`]) and now lies past that area is moved to its edge
/// ([`DeckModel::clamp`]). If that spot is taken, a moved item goes back
/// where it was, and a new one goes to the nearest free key (or, with the
/// deck full, a free spot in the parking area). Items the edit didn't touch
/// stay put, even past the area (after the tab's model changed). Returns
/// how many items it moved.
pub fn keep_on_deck(
    grid: &mut GridLayout,
    before: &[(Item, Rect)],
    model: DeckModel,
    cell: f64,
) -> usize {
    let area = model.parking();
    let mut moved = 0;
    for (item, rect) in grid::items(grid) {
        let was = before.iter().find(|(i, _)| *i == item).map(|(_, r)| *r);
        if was == Some(rect) || area.holds(rect, cell) {
            continue;
        }
        let clamped = area.clamp(rect, cell);
        let free_in = |m: DeckModel| {
            grid::free_spot_near(grid, m.clamp(rect, cell), cell, m.size(cell))
                .filter(|r| m.holds(*r, cell))
        };
        let to = if grid::fits(grid, item, clamped) {
            Some(clamped)
        } else if let Some(was) = was.filter(|r| area.holds(*r, cell)) {
            Some(was)
        } else {
            free_in(model).or_else(|| free_in(area))
        };
        if let Some(to) = to {
            item.set_rect(grid, to);
            moved += 1;
        }
    }
    moved
}

/// Makes every group on a Deck tab's grid (`grid`, `cell` pixels a key) a
/// group on keys ([`group::KEYS`]): its inner cells the keys under it, its
/// rows its height in keys. Returns whether anything changed (nothing, for
/// groups already so).
///
/// ```
/// use raptaboard::deck::model::fit_key_groups;
/// use raptaboard::widgets::group::{cells, new_group, on_keys};
/// use raptaboard_layout::{GridLayout, Rect};
/// let mut grid = GridLayout::default();
/// grid.layouts.push(new_group(Rect { x: 0.0, y: 0.0, width: 384.0, height: 128.0 }));
/// assert!(fit_key_groups(&mut grid, 128.0));
/// assert!(on_keys(&grid.layouts[0]));
/// assert_eq!(cells(&grid.layouts[0]), (3, 1));
/// assert!(!fit_key_groups(&mut grid, 128.0));
/// ```
pub fn fit_key_groups(grid: &mut GridLayout, cell: f64) -> bool {
    let mut changed = false;
    for l in grid.layouts.iter_mut().filter(|l| group::is_group(l)) {
        let rows = (l.rect.height / cell).round().max(1.0) as u64;
        let p = &mut l.properties;
        if p.get(group::KEYS) != Some(&true.into()) {
            p.insert(group::KEYS.into(), true.into());
            changed = true;
        }
        if p.get(group::ROWS).and_then(serde_json::Value::as_u64) != Some(rows) {
            p.insert(group::ROWS.into(), rows.into());
            changed = true;
        }
    }
    changed
}

/// Tells each plugin widget in `layout` how many keys it's on: its
/// [`raptaboard_plugin_host::DECK_KEYS`] setting, like `"2x1"`, on a Deck
/// tab, and none anywhere else. It's a setting so that everything that uses
/// the widget (drawing, its topics, its running copy) sees it alike.
pub fn tell_plugins_their_keys(layout: &mut raptaboard_layout::ElasticLayout) {
    use super::keys::key_widgets;
    use crate::grid::WidgetAt;
    use raptaboard_plugin_host::DECK_KEYS;
    let cell = f64::from(layout.grid_size());
    for tab in &mut layout.tabs {
        let spans: Vec<(WidgetAt, String)> = if tab.deck_model().is_some() {
            let keys = |length: f64| (length / cell).round().clamp(1.0, 255.0) as u8;
            key_widgets(tab)
                .into_iter()
                .map(|(w, r)| (w, format!("{}x{}", keys(r.width), keys(r.height))))
                .collect()
        } else {
            Vec::new()
        };
        let span = |at: WidgetAt| spans.iter().find(|(w, _)| *w == at).map(|(_, s)| s);
        let grid = &mut tab.grid_layout;
        let single = grid.containers.iter_mut().enumerate();
        let single = single.map(|(i, w)| (WidgetAt::Widget(i), w));
        let inside = grid.layouts.iter_mut().enumerate().flat_map(|(group, l)| {
            let children = l.children.iter_mut().enumerate();
            children.map(move |(child, w)| (WidgetAt::Child { list: group, child }, w))
        });
        for (at, w) in single.chain(inside) {
            if !super::action::is_plugin(&w.widget_type) {
                continue;
            }
            match span(at) {
                Some(s) if w.properties.get(DECK_KEYS).and_then(|k| k.as_str()) == Some(s) => {}
                Some(s) => {
                    w.properties.insert(DECK_KEYS.into(), s.clone().into());
                }
                None => {
                    w.properties.remove(DECK_KEYS);
                }
            }
        }
    }
}

/// Puts each of `layout`'s groups right for its tab, as a file is opened:
/// on keys on Deck tabs ([`fit_key_groups`]), not on keys anywhere else
/// (a group copied in from a Deck tab by hand).
pub fn fit_layout_groups(layout: &mut raptaboard_layout::ElasticLayout) {
    let cell = f64::from(layout.grid_size());
    for tab in &mut layout.tabs {
        if tab.deck_model().is_some() {
            fit_key_groups(&mut tab.grid_layout, cell);
        } else {
            for l in &mut tab.grid_layout.layouts {
                l.properties.remove(group::KEYS);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    const CELL: f64 = 128.0;

    #[test]
    fn every_model_has_the_keys_of_its_real_deck() {
        for model in MODELS {
            let grid = model.grid();
            assert_eq!(
                (model.columns, model.rows),
                (grid.columns, grid.rows),
                "{}",
                model.id
            );
        }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect {
            x,
            y,
            width: w,
            height: h,
        }
    }

    #[test]
    fn every_model_matches_the_deck_crates_grid() {
        use raptaboard_deck::{Grid, Kind};
        for (id, kind) in [
            ("mk2", Kind::Mk2),
            ("mini", Kind::Mini),
            ("xl", Kind::Xl),
            ("neo", Kind::Neo),
        ] {
            let model = DeckModel::of(id);
            let grid = Grid::of(kind);
            assert_eq!(
                (model.columns, model.rows),
                (grid.columns, grid.rows),
                "{id}"
            );
        }
    }

    #[test]
    fn a_tab_is_a_deck_tab_only_with_a_model() {
        assert_eq!(DeckModel::of_tab(&Tab::new("Pit")), None);
        assert_eq!(
            DeckModel::of_tab(&Tab::new_deck("Deck", "mini")),
            Some(DeckModel::of("mini"))
        );
        // An unknown model still makes a Deck tab, of the default model.
        assert_eq!(
            DeckModel::of_tab(&Tab::new_deck("Deck", "plus")).map(|m| m.id),
            Some("mk2")
        );
    }

    #[test]
    fn holds_only_what_is_wholly_on_the_keys() {
        let mk2 = DeckModel::of("mk2");
        assert!(mk2.holds(rect(0.0, 0.0, 640.0, 384.0), CELL));
        assert!(mk2.holds(rect(512.0, 256.0, 128.0, 128.0), CELL));
        assert!(!mk2.holds(rect(640.0, 0.0, 128.0, 128.0), CELL));
        assert!(!mk2.holds(rect(0.0, 256.0, 128.0, 256.0), CELL));
        assert!(!mk2.holds(rect(-128.0, 0.0, 128.0, 128.0), CELL));
    }

    #[test]
    fn clamp_moves_onto_the_deck_and_snaps_to_keys() {
        let mk2 = DeckModel::of("mk2");
        assert_eq!(
            mk2.clamp(rect(700.0, 500.0, 128.0, 128.0), CELL),
            rect(512.0, 256.0, 128.0, 128.0)
        );
        assert_eq!(
            mk2.clamp(rect(-40.0, 80.0, 128.0, 128.0), CELL),
            rect(0.0, 128.0, 128.0, 128.0)
        );
        // Already on the deck: unchanged.
        let on = rect(128.0, 128.0, 256.0, 128.0);
        assert_eq!(mk2.clamp(on, CELL), on);
    }

    #[test]
    fn clamp_shrinks_what_is_bigger_than_the_deck() {
        let mini = DeckModel::of("mini");
        assert_eq!(
            mini.clamp(rect(0.0, 0.0, 640.0, 512.0), CELL),
            rect(0.0, 0.0, 384.0, 256.0)
        );
        // Never smaller than one key.
        assert_eq!(
            mini.clamp(rect(0.0, 0.0, 10.0, 10.0), CELL),
            rect(0.0, 0.0, 128.0, 128.0)
        );
    }

    fn widget(r: Rect) -> raptaboard_layout::WidgetContainer {
        raptaboard_layout::WidgetContainer {
            title: "W".into(),
            rect: r,
            widget_type: "Text Display".into(),
            properties: Default::default(),
            extra: Default::default(),
        }
    }

    fn grid_of(rects: &[Rect]) -> GridLayout {
        GridLayout {
            containers: rects.iter().copied().map(widget).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_widget_moved_into_the_parking_area_stays_there() {
        let mk2 = DeckModel::of("mk2");
        let mut g = grid_of(&[rect(0.0, 0.0, 128.0, 128.0)]);
        let before = grid::items(&g);
        g.containers[0].rect = rect(640.0, 0.0, 128.0, 128.0); // just past the keys
        assert_eq!(keep_on_deck(&mut g, &before, mk2, CELL), 0);
        assert_eq!(g.containers[0].rect.x, 640.0);
        assert!(!mk2.holds(g.containers[0].rect, CELL), "parked");
    }

    #[test]
    fn a_widget_moved_past_the_parking_area_comes_back_to_its_edge() {
        let mk2 = DeckModel::of("mk2");
        let mut g = grid_of(&[rect(0.0, 0.0, 128.0, 128.0)]);
        let before = grid::items(&g);
        g.containers[0].rect = rect(1280.0, 0.0, 128.0, 128.0);
        assert_eq!(keep_on_deck(&mut g, &before, mk2, CELL), 1);
        assert_eq!(g.containers[0].rect, rect(768.0, 0.0, 128.0, 128.0));
    }

    #[test]
    fn a_moved_widget_whose_clamped_spot_is_taken_goes_back() {
        let mk2 = DeckModel::of("mk2");
        let mut g = grid_of(&[rect(0.0, 0.0, 128.0, 128.0), rect(768.0, 0.0, 128.0, 128.0)]);
        let before = grid::items(&g);
        g.containers[0].rect = rect(1024.0, 0.0, 128.0, 128.0);
        keep_on_deck(&mut g, &before, mk2, CELL);
        assert_eq!(g.containers[0].rect, rect(0.0, 0.0, 128.0, 128.0));
    }

    #[test]
    fn a_new_widget_past_the_area_with_its_spot_taken_goes_to_a_free_key() {
        let mk2 = DeckModel::of("mk2");
        let mut g = grid_of(&[rect(768.0, 0.0, 128.0, 128.0)]);
        let before = grid::items(&g);
        g.containers.push(widget(rect(1024.0, 0.0, 128.0, 128.0)));
        assert_eq!(keep_on_deck(&mut g, &before, mk2, CELL), 1);
        let placed = g.containers[1].rect;
        assert!(mk2.holds(placed, CELL), "{placed:?}");
    }

    #[test]
    fn with_the_deck_full_a_new_widget_parks() {
        let mini = DeckModel::of("mini");
        let mut g = grid_of(&[rect(0.0, 0.0, 384.0, 256.0), rect(640.0, 0.0, 128.0, 128.0)]);
        let before = grid::items(&g);
        g.containers.push(widget(rect(900.0, 0.0, 128.0, 128.0)));
        assert_eq!(keep_on_deck(&mut g, &before, mini, CELL), 1);
        let placed = g.containers[2].rect;
        assert!(mini.parking().holds(placed, CELL), "{placed:?}");
        assert!(!placed.overlaps(&g.containers[1].rect));
    }

    #[test]
    fn widgets_the_edit_didnt_touch_stay_off_the_deck() {
        // The tab became a Mini: the widget at column 7 is past even its
        // parking area now.
        let mini = DeckModel::of("mini");
        let mut g = grid_of(&[rect(896.0, 0.0, 128.0, 128.0)]);
        let before = grid::items(&g);
        assert_eq!(keep_on_deck(&mut g, &before, mini, CELL), 0);
        assert_eq!(g.containers[0].rect.x, 896.0);
    }

    #[test]
    fn groups_are_on_keys_on_deck_tabs_only() {
        use raptaboard_layout::{ElasticLayout, Tab};
        let g = || group::new_group(rect(0.0, 0.0, 2.0 * CELL, 2.0 * CELL));
        let mut deck = Tab::new_deck("Deck", "mk2");
        deck.grid_layout.layouts.push(g());
        let mut plain = Tab::new("Pit");
        let mut copied = g();
        copied.properties.insert(group::KEYS.into(), true.into());
        plain.grid_layout.layouts.push(copied);
        let mut layout = ElasticLayout {
            tabs: vec![deck, plain],
            ..Default::default()
        };
        fit_layout_groups(&mut layout);
        let on_deck = &layout.tabs[0].grid_layout.layouts[0];
        assert!(group::on_keys(on_deck));
        assert_eq!(group::cells(on_deck), (2, 2));
        assert!(!group::on_keys(&layout.tabs[1].grid_layout.layouts[0]));
        // A taller group gets more rows, a key each.
        let grid = &mut layout.tabs[0].grid_layout;
        grid.layouts[0].rect.height = 3.0 * CELL;
        assert!(fit_key_groups(grid, CELL));
        assert_eq!(group::cells(&grid.layouts[0]), (2, 3));
        // Lists are left alone.
        let mut list = g();
        list.layout_type = crate::widgets::list_layout::TYPE_NAME.into();
        grid.layouts = vec![list];
        assert!(!fit_key_groups(grid, CELL));
    }
}
