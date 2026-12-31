//! The widget grid: drawing widgets and handling clicks, drags and menus on it.
//!
//! [`DashboardApp::grid`] runs once a frame in steps: input on empty grid,
//! input on each widget, drawing the widgets, drawing outlines and what's
//! being dragged, then [`DashboardApp::apply`] makes the changes asked for.
//! Steps that only look record what they want in [`Requests`], so the layout
//! changes in one place, after everything is drawn.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use eframe::egui::emath::TSTransform;
use eframe::egui::{self, Pos2, Rect, Sense, Vec2};
use nt4::Value;
use raptaboard_layout::{Rect as LayoutRect, Tab, TabScale, WidgetContainer};

use crate::binding::WidgetValues;
use crate::deck::keys;
use crate::deck::model::DeckModel;
use crate::grid::{self, Item};
use crate::tree::DraggedTopics;
use crate::ui::DashboardApp;
use crate::ui::style::CELL_GAP;
use crate::widgets::shared::{card, pointer, sharp_text};
use crate::widgets::{group, list_layout};

mod apply;
mod deck;
mod draw;
mod input;

#[cfg(test)]
pub(super) use deck::OFF_DECK;
pub(super) use draw::draw_item;
pub(super) use input::Requests;

use deck::draw_keys;
use draw::draw_lines;

/// Where the grid is on screen this frame, and its cell size, for turning
/// grid pixels into screen points and back.
#[derive(Debug, Clone, Copy)]
pub(super) struct GridView {
    /// The whole grid's area, in screen points, scrolled: its top left is
    /// the grid's origin, and it can reach past what's on screen.
    pub area: Rect,
    /// The part of the grid on screen, in screen points.
    pub visible: Rect,
    /// Grid cell size, in grid pixels.
    pub cell: f64,
    /// How far right and down the grid shows, in grid pixels: drags and
    /// new widgets stay within it.
    pub room: (f64, f64),
}

impl GridView {
    /// A rect in grid pixels, on screen.
    pub(super) fn to_screen(self, r: &LayoutRect) -> Rect {
        Rect::from_min_size(
            self.area.min + Vec2::new(r.x as f32, r.y as f32),
            Vec2::new(r.width as f32, r.height as f32),
        )
    }

    /// A screen point, in grid pixels from the grid's top left.
    pub(super) fn to_grid(self, p: Pos2) -> (f64, f64) {
        (
            f64::from(p.x - self.area.min.x),
            f64::from(p.y - self.area.min.y),
        )
    }
}

impl DashboardApp {
    /// Whether the grid is drawn as locked: it is, or a settings dialog is
    /// open with "Preview" on. Only the look: input follows the lock.
    pub(super) fn looks_locked(&self) -> bool {
        let deck = self.tab().is_some_and(|t| t.deck_model().is_some());
        let preview = if deck {
            self.preview.deck
        } else {
            self.preview.normal
        };
        self.locked || (preview && self.editing.is_some())
    }

    /// How big the open tab is drawn, 1 for the usual size, with `shown` of
    /// the window for its grid. A Deck tab is always the usual size.
    fn tab_scale(&self, shown: Vec2) -> f32 {
        let Some(tab) = self.tab().filter(|t| t.deck_model().is_none()) else {
            return 1.0;
        };
        let fit = || {
            let all = extent(&tab.grid_layout);
            if all.x <= 0.0 || all.y <= 0.0 {
                return 1.0;
            }
            // A hair less, so rounding never brings scroll bars.
            (shown.x / all.x).min(shown.y / all.y) * 0.999
        };
        let (low, high) = raptaboard_layout::SCALE_RANGE;
        match tab.scale() {
            TabScale::Percent(n) => n as f32 / 100.0,
            TabScale::Fit => fit().clamp(low as f32 / 100.0, high as f32 / 100.0),
            TabScale::Shrink => fit().clamp(low as f32 / 100.0, 1.0),
        }
    }

    /// Ctrl and the mouse wheel (or a pinch) over the unlocked grid change
    /// its tab's scale, 10 percent at a time, from the `scale` it has now.
    fn zoom_tab(&mut self, ui: &egui::Ui, whole: Rect, scale: f32) {
        let turned = ui.input(|i| i.zoom_delta());
        let idle = self.grid.drag.is_none() && self.grid.child_drag.is_none();
        if turned == 1.0 || self.locked || !idle || pointer::zoom_used(ui.ctx()) {
            return;
        }
        let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| {
            // Not in a dialog or menu over the grid.
            whole.contains(p)
                && (ui.ctx().layer_id_at(p)).is_none_or(|l| l.order == ui.layer_id().order)
        });
        let deck = self.deck_model().is_some();
        let Some(tab) = self.layout.tabs.get_mut(self.current_tab) else {
            return;
        };
        if !over || deck {
            return;
        }
        self.grid.zoomed *= turned;
        let tens = (scale * 10.0).round();
        let next = if self.grid.zoomed >= ZOOM_STEP {
            tens + 1.0
        } else if self.grid.zoomed <= 1.0 / ZOOM_STEP {
            tens - 1.0
        } else {
            return;
        };
        self.grid.zoomed = 1.0;
        let percent = (next * 10.0).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1) as u32;
        tab.set_scale(TabScale::Percent(percent));
        self.status = format!("Scale {percent}%");
        ui.ctx().request_repaint();
    }

    /// The open tab's grid, drawn at its tab's scale: at any but the usual
    /// size, on a layer of its own that egui draws larger or smaller, and
    /// turns clicks and drags on back into the grid's points. So everything
    /// in [`Self::grid_scrolled`] works as at 100 percent; only positions
    /// read straight from the pointer are the screen's
    /// ([`super::state::GridState::in_grid`]).
    pub(super) fn grid(&mut self, ui: &mut egui::Ui, values: &HashMap<&str, &Value>, now: Instant) {
        let whole = ui.available_rect_before_wrap();
        let scale = self.tab_scale(whole.size());
        self.scaled_grid(ui, whole, scale, values, now);
        // After the widgets, as one may take the zoom for itself.
        self.zoom_tab(ui, whole, scale);
    }

    /// [`Self::grid`] at `scale`, filling `whole`.
    fn scaled_grid(
        &mut self,
        ui: &mut egui::Ui,
        whole: Rect,
        scale: f32,
        values: &HashMap<&str, &Value>,
        now: Instant,
    ) {
        let base = ui.layer_id();
        self.grid.base = Some(base);
        // The grid's top left stays where it is.
        let to_screen = match scale {
            1.0 => TSTransform::IDENTITY,
            s => TSTransform::new(whole.min.to_vec2() * (1.0 - s), s),
        };
        if self.grid.to_screen != to_screen {
            self.grid.to_screen = to_screen;
            // What showed last frame was measured in other points.
            self.grid.visible = Rect::NOTHING;
        }
        self.grid.above.take();
        if scale == 1.0 {
            self.grid_scrolled(ui, values, now);
            return;
        }
        ui.allocate_rect(whole, Sense::hover());
        let ctx = ui.ctx().clone();
        let clip = to_screen.inverse() * ui.clip_rect().intersect(whole);
        let local = to_screen.inverse() * whole;
        let id = egui::Id::unique("scaled_grid");
        let layer = egui::LayerId::new(base.order, id);
        ctx.set_transform_layer(layer, to_screen);
        ctx.set_sublayer(base, layer);
        egui::Area::new(id)
            .order(base.order)
            .fixed_pos(local.min)
            .default_size(local.size())
            .constrain(false)
            .fade_in(false)
            .show(&ctx, |ui| {
                ui.set_clip_rect(clip);
                let mut grid = ui.new_child(egui::UiBuilder::new().max_rect(local));
                self.grid_scrolled(&mut grid, values, now);
                ui.allocate_rect(local, Sense::hover());
            });
        // Groups' widgets are done already ([`group::show`]).
        let above = self.grid.above.take();
        for layer in above.into_iter().chain([layer, preview_layer()]) {
            sharp_text::sharpen(&ctx, layer, scale);
        }
    }

    /// The open tab's grid: lines, widgets, and (when unlocked) dragging to
    /// move widgets and their bottom-right corner to resize them. Drops snap
    /// to the grid and are refused if they would cover another widget.
    fn grid_scrolled(&mut self, ui: &mut egui::Ui, values: &HashMap<&str, &Value>, now: Instant) {
        self.cancel_drag_on_escape(ui.ctx());
        // Unlocked, cards keep their title bar to drag widgets by.
        card::set_editing(ui.ctx(), !self.looks_locked());
        let tab = self.current_tab;
        let shown = ui.available_size();
        let mut offset = self.grid.scroll.get(&tab).copied().unwrap_or_default();
        // Dragging near an edge scrolls that way, and the grid grows a cell
        // past what shows, so a widget can be dragged beyond the screen.
        let dragging = !self.locked
            && (self.grid.drag.is_some()
                || self.grid.child_drag.is_some()
                || egui::DragAndDrop::has_any_payload(ui.ctx()));
        let push = if dragging {
            let pointer = ui.ctx().pointer_hover_pos();
            edge_push(self.grid.visible, pointer.map(|p| self.grid.in_grid(p)))
        } else {
            Vec2::ZERO
        };
        let dt = ui.ctx().input(|i| i.stable_dt).min(0.05);
        if push != Vec2::ZERO {
            offset = (offset + push * dt * EDGE_SCROLL_SPEED).max(Vec2::ZERO);
            ui.ctx().request_repaint();
        }
        let cell = self.layout.grid_size() as f32;
        // What showed last frame (the bars take some of `shown`).
        let seen = if self.grid.visible.is_positive() {
            self.grid.visible.size()
        } else {
            shown
        };
        // At least what shows (not counting the bars, or the grid would
        // always be a bar's width wider and scroll a little), and as far as
        // the widgets reach.
        let mut content = seen.max(self.tab().map_or(Vec2::ZERO, |t| extent(&t.grid_layout)));
        if let Some(deck) = self.deck_model() {
            // A Deck tab's grid is the deck's keys: it doesn't grow past
            // them while dragging (widgets left off it still show).
            let (w, h) = deck.parking().size(f64::from(cell));
            content = content.max(Vec2::new(w as f32, h as f32));
        } else if dragging {
            content = content.max(offset + seen + Vec2::splat(cell));
        }
        let mut scroll = egui::ScrollArea::both()
            .id_salt(("grid", tab))
            .auto_shrink([false, false]);
        scroll = if self.locked {
            // Locked for driving: the grid stays where it is, so a stray
            // swipe can't move it, and there are no bars to grab.
            scroll
                .scroll_source(egui::scroll_area::ScrollSource::NONE)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        } else {
            // Dragging moves widgets; only the bars and the wheel scroll.
            scroll.scroll_source(egui::scroll_area::ScrollSource {
                scroll_bar: true,
                mouse_wheel: true,
                ..egui::scroll_area::ScrollSource::NONE
            })
        };
        if push != Vec2::ZERO {
            scroll = scroll.scroll_offset(offset);
        }
        let out = ui
            .scope(|ui| {
                // Solid bars, so a grid that runs off screen shows it.
                ui.style_mut().spacing.scroll = super::scrolling::solid_bars();
                scroll.show(ui, |ui| self.grid_content(ui, values, now, content))
            })
            .inner;
        let now = out.state.clamped_offset();
        // A widget being moved or resized keeps up with the grid scrolling
        // under it (its drag counts pointer moves on screen).
        if let Some(drag) = &mut self.grid.drag {
            drag.moved += now - self.grid.scroll.get(&tab).copied().unwrap_or_default();
        }
        self.grid.scroll.insert(tab, now);
        self.grid.visible = out.inner_rect;
    }

    /// Escape while dragging calls the drag off: a widget or list moved or
    /// resized, a list child, or topics from the tree. Nothing changes, and
    /// letting go afterwards drops nothing. Escape is used up, so it doesn't
    /// also deselect.
    fn cancel_drag_on_escape(&mut self, ctx: &egui::Context) {
        let tree = egui::DragAndDrop::has_payload_of_type::<DraggedTopics>(ctx);
        if self.grid.drag.is_none() && self.grid.child_drag.is_none() && !tree {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.grid.drag = None;
            self.grid.child_drag = None;
            egui::DragAndDrop::clear_payload(ctx);
            self.status = "Drag cancelled".to_owned();
        }
    }

    /// The grid itself, `content` points big, inside its scroll area.
    fn grid_content(
        &mut self,
        ui: &mut egui::Ui,
        values: &HashMap<&str, &Value>,
        now: Instant,
        content: Vec2,
    ) {
        let (response, painter) = ui.allocate_painter(content, Sense::click());
        let area = response.rect;
        let visible = ui.clip_rect().intersect(area);
        let cell = f64::from(self.layout.grid_size());
        let deck = self.deck_model();
        let view = GridView {
            area,
            visible,
            cell,
            // A Deck tab's widgets go on its keys or in its parking area;
            // others anywhere on screen.
            room: deck.map_or(
                (
                    f64::from(visible.max.x - area.min.x),
                    f64::from(visible.max.y - area.min.y),
                ),
                |d| d.parking().size(cell),
            ),
        };
        self.grid.area = area;
        ui.ctx()
            .set_transform_layer(preview_layer(), self.grid.to_screen);
        let mut requests = Requests::default();
        self.empty_grid_input(&response, view, &mut requests);
        match deck {
            Some(deck) => draw_keys(&painter, ui.visuals(), view, deck),
            None => draw_lines(&painter, ui.visuals(), view),
        }
        if self.tab().is_none() {
            return;
        }
        // A Deck tab's widgets look as they do on the keys (A6), in any theme.
        if deck.is_some() {
            *ui.visuals_mut() = keys::key_visuals();
        }
        // New widgets placed for the user (Add to grid, Duplicate) go on a
        // Deck tab's keys, not in its parking area.
        self.grid.room = deck.map_or(view.room, |d| d.size(cell));
        if !self.locked {
            self.item_input(ui, view, &mut requests);
        }

        // The drawing steps only look at the app, so lend them the sampler.
        let sampler = RefCell::new(std::mem::take(&mut self.sampler));
        let effects = RefCell::new(Vec::new());
        {
            let bound =
                WidgetValues::new(&sampler, values, self.nt.structs(), self.nt.units(), now);
            let value_of = |w: &WidgetContainer| bound.of(w);
            let (writes, top) = self.draw_items(ui, &painter, view, &value_of, values, &effects);
            // Locked, a Deck tab's widgets act as their keys do (A6): a click
            // presses the key, and the widget's own input is left out.
            if deck.is_none() || !self.locked {
                requests.writes = writes;
            }
            // Over every item, groups' widgets too.
            self.draw_outlines(&top, ui.visuals(), view);
            self.tint_findings(ui, &top, |r| view.to_screen(r));
            // Parked widgets dimmed on the same layer: above the grid, below
            // dialogs (the drag preview's layer is in front of dialogs).
            if let Some(deck) = deck {
                self.mark_off_deck(ui, &top, view, deck);
                self.mark_deck_keys(&top, view, deck, values);
            }
            // Over everything on the grid, groups' layers too.
            let top = painter.clone().with_layer_id(preview_layer());
            self.drag_preview(&top, ui.visuals(), view, &value_of, values);
            self.child_drag_preview(ui, &top, view, &value_of, values, &mut requests);
        }
        self.sampler = sampler.into_inner();
        for effect in effects.into_inner() {
            self.apply_effect(effect);
        }
        if let Some(deck) = deck
            && self.locked
        {
            self.screen_key_input(ui, &painter, view, deck, values);
        }
        let top = painter.clone().with_layer_id(preview_layer());
        self.tree_drop(ui, &top, view, &mut requests);
        // Unlocked, any click on a widget finds it in the tree, whatever the
        // widget does with the click (a toggle, a chooser's button). Locked
        // (driving), a click only does what the widget does and the tree
        // stays put (decided 2026-12-14). Clicks in a popup or dialog over
        // the grid don't count.
        if !self.locked
            && requests.find_in_tree.is_none()
            && let Some(pos) = ui
                .input(|i| i.pointer.primary_clicked())
                .then(|| {
                    // Where it was let go: after a touchscreen tap the
                    // pointer is already back where the mouse was.
                    crate::widgets::shared::pointer::released_in(ui.ctx())
                        .or(ui.input(|i| i.pointer.interact_pos()))
                })
                .flatten()
            && visible.contains(self.grid.in_grid(pos))
            && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
        {
            requests.find_quietly = self.widget_under(view, self.grid.in_grid(pos));
        }

        self.apply(ui, view, requests);
        // A switch-tab key clicked on the screen opens its tab, now the
        // grid's work on this one is done.
        if let Some(tab) = self.deck_out.open_after.take() {
            // Its key isn't held on the new tab (a switch key writes nothing
            // when let go).
            self.deck_out.screen_key = None;
            self.run_tab_action(crate::tabs::TabAction::Select(tab));
        }
    }

    /// The widget (or List Layout child) under `pos` on screen, if any.
    fn widget_under(&self, view: GridView, pos: Pos2) -> Option<WidgetContainer> {
        let grid = &self.tab()?.grid_layout;
        // Front first: what's drawn on top is what's under the pointer.
        for (item, r) in grid::draw_order(grid).into_iter().rev() {
            let rect = view.to_screen(&r);
            if !rect.contains(pos) {
                continue;
            }
            return match item {
                Item::Widget(i) => grid.containers.get(i).cloned(),
                Item::List(i) => {
                    let list = grid.layouts.get(i)?;
                    if group::is_group(list) {
                        let m = group::Mapping::of(rect.shrink(CELL_GAP), list);
                        return list
                            .children
                            .iter()
                            .find(|c| m.to_screen(&c.rect).contains(pos))
                            .cloned();
                    }
                    list_layout::rows_on_screen(rect.shrink(CELL_GAP), list)
                        .into_iter()
                        .find(|row| row.row.contains(pos))
                        .and_then(|row| list.children.get(row.index).cloned())
                }
            };
        }
        None
    }

    /// The open tab, if there is one.
    pub(super) fn tab(&self) -> Option<&Tab> {
        self.layout.tabs.get(self.current_tab)
    }

    /// The open tab's deck model, if it's a Deck tab.
    pub(super) fn deck_model(&self) -> Option<DeckModel> {
        self.tab().and_then(DeckModel::of_tab)
    }
}

/// How close to the grid's edge (points) a drag starts it scrolling.
const EDGE: f32 = 40.0;
/// How fast a drag at the very edge scrolls, points per second.
const EDGE_SCROLL_SPEED: f32 = 900.0;

/// Which way, and how hard (0 to 1 each way), a drag at `pointer` pushes
/// the grid `visible` on screen to scroll: toward an edge it's within
/// [`EDGE`] of, harder the closer.
fn edge_push(visible: Rect, pointer: Option<Pos2>) -> Vec2 {
    let Some(p) = pointer else {
        return Vec2::ZERO;
    };
    if !visible.is_positive() || !visible.expand(EDGE).contains(p) {
        return Vec2::ZERO;
    }
    let toward = |near_min: f32, near_max: f32| {
        if near_max < EDGE {
            1.0 - near_max.max(0.0) / EDGE
        } else if near_min < EDGE {
            -(1.0 - near_min.max(0.0) / EDGE)
        } else {
            0.0
        }
    };
    Vec2::new(
        toward(p.x - visible.min.x, visible.max.x - p.x),
        toward(p.y - visible.min.y, visible.max.y - p.y),
    )
}

/// The layer over everything on the grid, for what's being dragged.
fn preview_layer() -> egui::LayerId {
    egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("grid_drag_preview"),
    )
}

/// How far Ctrl and the wheel turn (as a factor) for a step of scale.
const ZOOM_STEP: f32 = 1.1;
/// The scales they reach, percent.
const ZOOM_RANGE: (f32, f32) = (50.0, 200.0);

/// How far right and down `grid`'s widgets and lists reach, in points.
fn extent(grid: &raptaboard_layout::GridLayout) -> Vec2 {
    grid::items(grid).iter().fold(Vec2::ZERO, |most, (_, r)| {
        most.max(Vec2::new((r.x + r.width) as f32, (r.y + r.height) as f32))
    })
}

#[cfg(test)]
mod tests;
