//! Drawing the grid's lines, its widgets, and the outlines and pins over them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use eframe::egui::{self, Rect, Stroke, Vec2};
use nt4::Value;
use raptaboard_layout::{GridLayout, Rect as LayoutRect, Tab, WidgetContainer};

use crate::grid::{self, Item, WidgetAt};
use crate::ui::DashboardApp;
use crate::ui::drag::draw_resize_handle;
use crate::ui::style::{
    CELL_GAP, FAILED_COLOR, FLASH_S, FLASH_STEP_S, FLASH_WIDTH, FOUND_COLOR, GRID_LINE_STRENGTH,
    GRID_LINE_WIDTH, OUTLINE_WIDTH, RESIZE_HANDLE, SELECTION_INSET,
};
use crate::widgets::shared::card;
use crate::widgets::{self, group, list_layout};

use super::GridView;

/// Draw one grid item (a widget, or a List Layout with its children) in
/// `rect`, in screen points.
pub(in crate::ui) fn draw_item(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    grid: &GridLayout,
    item: Item,
    value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
    others: &HashMap<&str, &Value>,
) {
    let rect = rect.shrink(CELL_GAP);
    match item {
        Item::Widget(i) => {
            let Some(w) = grid.containers.get(i) else {
                return;
            };
            card::draw(painter, visuals, rect, w, value_of(w).as_ref(), others);
        }
        Item::List(i) => {
            let Some(l) = grid.layouts.get(i) else { return };
            if group::is_group(l) {
                group::draw(painter, visuals, rect, l, value_of, others);
            } else {
                list_layout::draw(painter, visuals, rect, l, value_of, others);
            }
        }
    }
}

/// A small pin in `card`'s top-left corner: the item is pinned in place.
fn draw_pin(painter: &egui::Painter, visuals: &egui::Visuals, card: Rect) {
    let head = card.min + Vec2::new(PIN_INSET + PIN_HEAD, PIN_INSET + PIN_HEAD);
    let color = visuals.text_color();
    let tip = head + Vec2::new(-PIN_LENGTH, PIN_LENGTH) * std::f32::consts::FRAC_1_SQRT_2;
    painter.line_segment([head, tip], Stroke::new(2.0, color));
    painter.circle_filled(head, PIN_HEAD, color);
}

/// How far the pin sits in from a card's corner, its head's radius and its
/// length, in points.
const PIN_INSET: f32 = 5.0;

pub(super) const PIN_HEAD: f32 = 4.5;

const PIN_LENGTH: f32 = 10.0;

/// The grid lines, one every cell across and down the grid's area.
pub(super) fn draw_lines(painter: &egui::Painter, visuals: &egui::Visuals, view: GridView) {
    let line = Stroke::new(
        GRID_LINE_WIDTH,
        visuals.weak_text_color().gamma_multiply(GRID_LINE_STRENGTH),
    );
    // Only over the part on screen, lined up with the grid's origin.
    let (area, shown, step) = (view.area, view.visible, view.cell as f32);
    let first = |from: f32, origin: f32| origin + ((from - origin) / step).floor().max(0.0) * step;
    let mut x = first(shown.min.x, area.min.x);
    while x <= shown.max.x.min(area.max.x) {
        painter.vline(x, shown.y_range(), line);
        x += step;
    }
    let mut y = first(shown.min.y, area.min.y);
    while y <= shown.max.y.min(area.max.y) {
        painter.hline(shown.x_range(), y, line);
        y += step;
    }
}

/// Where to outline each widget in a List Layout or Group whose card is at
/// `card`, by its index: a list's rows, a group's cells.
fn child_outlines(card: Rect, l: &raptaboard_layout::LayoutContainer) -> Vec<(usize, Rect)> {
    if group::is_group(l) {
        let m = group::Mapping::of(card, l);
        let cells = |w: &WidgetContainer| m.to_screen(&w.rect).intersect(card);
        return l.children.iter().map(cells).enumerate().collect();
    }
    list_layout::rows_on_screen(card, l)
        .into_iter()
        .map(|row| (row.index, row.row.expand(2.0).intersect(card)))
        .collect()
}

impl DashboardApp {
    /// Draw every item but the one being dragged (drawn on top later),
    /// front to back ([`grid::draw_order`]), with resize corners when
    /// unlocked. A group's widgets are on a layer of their own above the
    /// grid's ([`group::show`]), so whatever comes after a group in the
    /// order is drawn on a new layer above that, keeping things in front of
    /// a group in front of it. Returns the values widgets (and list
    /// children) want sent, and a painter over everything drawn, for the
    /// outlines.
    pub(super) fn draw_items(
        &self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        view: GridView,
        value_of: &dyn Fn(&WidgetContainer) -> Option<Value>,
        others: &HashMap<&str, &Value>,
        effects: &RefCell<Vec<widgets::Effect>>,
    ) -> (Vec<(WidgetAt, Value)>, egui::Painter) {
        let mut writes = Vec::new();
        let Some(tab) = self.tab() else {
            return (writes, painter.clone());
        };
        let visuals = ui.visuals().clone();
        let dragging = self.grid.drag.map(|d| d.item);
        // What the drag pushes aside shows where it would go.
        let pushed: HashMap<Item, LayoutRect> = self
            .pushed_aside(
                ui.ctx(),
                view,
                ui.ctx().pointer_latest_pos().map(|p| self.grid.in_grid(p)),
            )
            .into_iter()
            .collect();
        let frame = widgets::Frame {
            traces: &self.traces,
            now_us: self.nt.client().map_or(0, |c| c.now_us()),
            others,
            connected: matches!(
                self.nt.status(),
                crate::nt::ConnectionStatus::Connected { .. }
            ),
            effects,
            structs: self.nt.structs(),
            units: self.nt.units(),
        };
        let place = widgets::Place {
            locked: self.locked,
            ..Default::default()
        };
        // egui keeps layers above a layer that isn't above another itself.
        let base = self.grid.base.unwrap_or(ui.layer_id());
        let clip = painter.clip_rect();
        let tab_id = self.current_tab;
        // As in [`Self::item_input`].
        let grid_id = ui.scope_id();
        // The layers above the grid's, bottom to top, named by their place
        // in that stack. egui keeps layers in the order it first saw them,
        // and these are first seen bottom to top; but it moves a layer that
        // asks to be on top (a new area, one clicked) past the others, so
        // each frame every one of them asks, and none passes the others.
        let mut stacked = Vec::new();
        let mut next_layer = |ctx: &egui::Context| {
            let id = egui::Id::unique(("grid_layer", stacked.len()));
            let layer = egui::LayerId::new(base.order, id);
            ctx.set_sublayer(base, layer);
            stacked.push(layer);
            id
        };
        // Where items are drawn: the grid's own Ui until a group, then one
        // on a layer above the last group's.
        let mut above: Option<egui::Ui> = None;
        for (item, r) in grid::draw_order(&tab.grid_layout) {
            if Some(item) == dragging {
                continue;
            }
            let r = pushed.get(&item).copied().unwrap_or(r);
            let rect = view.to_screen(&r).shrink(CELL_GAP);
            let on: &mut egui::Ui = match above.as_mut() {
                Some(layer_ui) => layer_ui,
                None => &mut *ui,
            };
            let mut new_group = false;
            // Single widgets get a Ui of their own, for those that need
            // one (graphs, toggles), and so does each list child. Their ids
            // stay the same whichever layer they're on.
            if let Item::Widget(i) = item
                && let Some(w) = tab.grid_layout.containers.get(i)
            {
                let value = value_of(w);
                let live = frame.live(value.as_ref(), place);
                let mut child = on.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .scope_id(egui::Id::unique(("widget", tab_id, i))),
                );
                child.set_clip_rect(rect.intersect(clip));
                if let Some(value) = card::show(&mut child, rect, w, &live) {
                    writes.push((WidgetAt::Widget(i), value));
                }
            } else if let Item::List(i) = item
                && let Some(l) = tab.grid_layout.layouts.get(i)
                && group::is_group(l)
            {
                // Its card here, its widgets on layers of their own above,
                // scaled onto it; they take input when locked (unlocked,
                // the grid moves them, and only those whose input just
                // changes the view take any; not with something in front
                // of the group, whose input is on the grid's layer, below
                // theirs).
                let layers = [next_layer(on.ctx()), next_layer(on.ctx())];
                let covered = grid::is_covered(&tab.grid_layout, item);
                let handles = (!covered).then(|| group::Handles {
                    item: grid_id.with(("grid_item", tab_id, item)),
                    corner: RESIZE_HANDLE,
                });
                let key = egui::Id::unique(("group", tab_id, i));
                let shown = group::show(
                    on, rect, l, layers, base, key, handles, value_of, &frame, place,
                );
                for (c, value) in shown {
                    writes.push((WidgetAt::Child { list: i, child: c }, value));
                }
                new_group = true;
            } else if let Item::List(i) = item
                && let Some(l) = tab.grid_layout.layouts.get(i)
            {
                let mut child = on.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .scope_id(egui::Id::unique(("list", tab_id, i))),
                );
                child.set_clip_rect(rect.intersect(clip));
                for (c, value) in list_layout::show(&mut child, rect, l, value_of, &frame, place) {
                    writes.push((WidgetAt::Child { list: i, child: c }, value));
                }
            }
            if !self.looks_locked() {
                let corners = on.painter().with_clip_rect(clip);
                draw_resize_handle(&corners, &visuals, view.to_screen(&r));
            }
            if new_group {
                // What comes next goes in front of the group's widgets.
                let id = next_layer(ui.ctx());
                let layer = egui::LayerId::new(base.order, id);
                ui.ctx().set_transform_layer(layer, self.grid.to_screen);
                self.grid.above.borrow_mut().push(layer);
                let mut layer_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .layer_id(egui::LayerId::new(base.order, id))
                        .max_rect(ui.max_rect()),
                );
                layer_ui.set_clip_rect(clip);
                above = Some(layer_ui);
            }
        }
        for layer in stacked {
            ui.ctx().move_to_top(layer);
        }
        let top = above.map_or_else(|| painter.clone(), |u| u.painter().with_clip_rect(clip));
        (writes, top)
    }

    /// Outlines: the selected item in the selection color, and widgets
    /// showing the topics picked in the tree, so it's easy to see where a
    /// value is already shown.
    pub(super) fn draw_outlines(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        view: GridView,
    ) {
        let Some(tab) = self.tab() else { return };
        let dragging = self.grid.drag.map(|d| d.item);
        // Unlocked, a pin in the top-left corner of each pinned item.
        if !self.looks_locked() {
            for (item, r) in grid::draw_order(&tab.grid_layout) {
                if Some(item) != dragging && item.pinned(&tab.grid_layout) {
                    draw_pin(painter, visuals, view.to_screen(&r).shrink(CELL_GAP));
                }
            }
        }
        if let Some(item) = self.selected
            && Some(item) != dragging
            && let Some(r) = item.rect(&tab.grid_layout)
        {
            painter.rect_stroke(
                view.to_screen(&r).shrink(SELECTION_INSET),
                egui::CornerRadius::same(card::CORNER_RADIUS),
                Stroke::new(OUTLINE_WIDTH, visuals.selection.stroke.color),
                egui::StrokeKind::Inside,
            );
        }
        self.draw_failed(painter, tab, view);
        self.draw_found(painter, tab, view);
    }

    /// Widgets whose value just failed to send flash red a few times.
    fn draw_failed(&self, painter: &egui::Painter, tab: &Tab, view: GridView) {
        let now = Instant::now();
        for (&(t, sender), &when) in &self.sends.failed {
            let age = now.duration_since(when).as_secs_f32();
            if t != self.current_tab || age >= FLASH_S {
                continue;
            }
            // The widget's card, or the list child's row.
            let (outline, radius) = match sender {
                WidgetAt::Widget(i) => {
                    let Some(w) = tab.grid_layout.containers.get(i) else {
                        continue;
                    };
                    (
                        view.to_screen(&w.rect).shrink(SELECTION_INSET),
                        card::CORNER_RADIUS,
                    )
                }
                WidgetAt::Child { list, child } => {
                    let Some(l) = tab.grid_layout.layouts.get(list) else {
                        continue;
                    };
                    let card = view.to_screen(&l.rect).shrink(CELL_GAP);
                    let Some((_, outline)) = child_outlines(card, l)
                        .into_iter()
                        .find(|(index, _)| *index == child)
                    else {
                        continue;
                    };
                    (outline, card::BODY_CORNER_RADIUS)
                }
            };
            if ((age / FLASH_STEP_S) as u32).is_multiple_of(2) {
                painter.rect_stroke(
                    outline,
                    egui::CornerRadius::same(radius),
                    Stroke::new(FLASH_WIDTH, FAILED_COLOR),
                    egui::StrokeKind::Inside,
                );
            }
            painter
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    /// An outline around each widget showing what's picked in the tree.
    fn draw_found(&self, painter: &egui::Painter, tab: &Tab, view: GridView) {
        let picked = self.tree.selection.selected();
        if picked.is_empty() {
            return;
        }
        let shows = |w: &WidgetContainer| picked.iter().any(|t| t.is_shown_by(w));
        let stroke = Stroke::new(OUTLINE_WIDTH, FOUND_COLOR);
        for w in tab.grid_layout.containers.iter().filter(|w| shows(w)) {
            painter.rect_stroke(
                view.to_screen(&w.rect).shrink(SELECTION_INSET),
                egui::CornerRadius::same(card::CORNER_RADIUS),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        for l in &tab.grid_layout.layouts {
            let card = view.to_screen(&l.rect).shrink(CELL_GAP);
            for (child, outline) in child_outlines(card, l) {
                if shows(&l.children[child]) {
                    painter.rect_stroke(
                        outline,
                        egui::CornerRadius::same(card::BODY_CORNER_RADIUS),
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
    }
}
