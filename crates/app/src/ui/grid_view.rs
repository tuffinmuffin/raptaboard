//! The widget grid: drawing widgets and handling clicks, drags and menus on it.
//!
//! [`DashboardApp::grid`] runs once a frame in steps: input on empty grid,
//! input on each widget, drawing the widgets, drawing outlines and what's
//! being dragged, then [`DashboardApp::apply`] makes the changes asked for.
//! Steps that only look record what they want in [`Requests`], so the layout
//! changes in one place, after everything is drawn.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::emath::TSTransform;
use eframe::egui::{self, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2};
use nt4::Value;
use raptaboard_layout::{GridLayout, Rect as LayoutRect, Tab, TabScale, WidgetContainer};

use crate::binding::{self, WidgetValues, WriteTarget};
use crate::deck::keys;
use crate::deck::model::{self as deck_model, DeckModel};
use crate::edit::EditAction;
use crate::grid::{self, Item, WidgetAt};
use crate::traces::SeriesKey;
use crate::tree::DraggedTopics;
use crate::widgets::shared::{card, convert, pointer, sharp_text};
use crate::widgets::{self, group, list_layout};

use super::DashboardApp;
use super::dialogs::Editing;
use super::drag::{ChildDrag, Drag, DragMode, DropTarget, draw_resize_handle};
use super::style::{
    CELL_GAP, FAILED_COLOR, FLASH_S, FLASH_STEP_S, FLASH_WIDTH, FOUND_COLOR, GRID_LINE_STRENGTH,
    GRID_LINE_WIDTH, OUTLINE_WIDTH, RESIZE_HANDLE, SELECTION_INSET,
};

/// Draw one grid item (a widget, or a List Layout with its children) in
/// `rect`, in screen points.
pub(super) fn draw_item(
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

/// What the grid's input asked for this frame, done by
/// [`DashboardApp::apply`] once everything is drawn.
#[derive(Default)]
pub(super) struct Requests {
    /// "New List Layout" from the empty grid's menu.
    pub new_list: bool,
    /// Make a new Label where the menu was opened, and open its settings.
    pub new_label: bool,
    /// "New radio group…" on a Deck tab's key: open the Radio wizard there.
    pub new_radio: bool,
    /// "Edit radio group…" on a Radio key or its Group on a Deck tab: the
    /// topic its keys write, to open the Radio wizard on them.
    pub edit_radio: Option<String>,
    /// "Radio keys from its names…" on an enum widget's key on a Deck tab
    /// (C7): its topic, to open the Radio wizard filled with its names.
    pub enum_radio: Option<String>,
    /// "Pack widgets" from the empty grid's menu.
    pub pack: bool,
    /// "New Group" from the empty grid's menu.
    pub new_group: bool,
    /// "Remove from group" from a group child's menu: (group, child).
    pub remove_child: Option<(usize, usize)>,
    /// "Fill space" from a widget's or list's menu.
    pub fill: Option<Item>,
    /// "Pin in place" ticked or unticked in a widget's or list's menu.
    pub pin: Option<(Item, bool)>,
    /// "Bring to front" (`true`) or "Send to back" from a widget's or list's
    /// menu, when it overlaps another.
    pub front_back: Option<(Item, bool)>,
    /// A widget or list let go after a drag.
    pub dropped: Option<Drag>,
    /// A list child let go, and where (if anywhere it can go).
    pub child_dropped: Option<(ChildDrag, Option<DropTarget>)>,
    /// Topics let go after dragging from the tree, and where: a list or
    /// graph, or else the grid cell under the pointer.
    pub topics_dropped: Option<(Arc<DraggedTopics>, Option<DropTarget>, LayoutRect)>,
    /// An action from a widget's menu, or a double-click (Edit).
    pub menu_action: Option<(Item, EditAction)>,
    /// A list child double-clicked: (list, child), to edit.
    pub edit_child: Option<(usize, usize)>,
    /// "Put in a new list" from a widget's menu.
    pub wrap: Option<usize>,
    /// "Put in a new group" from a widget's menu.
    pub wrap_group: Option<usize>,
    /// A widget clicked, to find its topic in the tree.
    pub find_in_tree: Option<WidgetContainer>,
    /// A widget whose click it used itself, to find in the tree without
    /// saying anything if it isn't there.
    pub find_quietly: Option<WidgetContainer>,
    /// Values widgets want sent, and which widget sent each.
    pub writes: Vec<(WidgetAt, Value)>,
    /// Series whose range and statistics to start again: "Reset scale" or
    /// "Reset min/max" from a widget's menu.
    pub reset_ranges: Vec<SeriesKey>,
}

/// The topic `widget`'s key writes as one of a Radio group, if it is one.
fn radio_topic_of(widget: Option<&WidgetContainer>) -> Option<String> {
    crate::deck::tint::radio_topic(widget?)
}

/// "Edit radio group…" in a menu on a Deck tab (`tab`), for the group
/// writing `topic`, if there is one.
fn edit_radio_button(
    ui: &mut egui::Ui,
    tab: &raptaboard_layout::Tab,
    topic: Option<String>,
    requests: &mut Requests,
) {
    if tab.deck_model().is_none() {
        return;
    }
    let Some(topic) = topic else { return };
    if ui
        .button("Edit radio group…")
        .on_hover_text(format!(
            "Change the keys writing {topic}: their names, values, layout and tint"
        ))
        .clicked()
    {
        requests.edit_radio = Some(topic);
    }
}

/// "Radio keys from its names…" in an enum `widget`'s menu on a Deck tab
/// (`tab`, C7): a Radio group of keys, one per name.
fn enum_radio_button(
    ui: &mut egui::Ui,
    tab: &raptaboard_layout::Tab,
    widget: Option<&WidgetContainer>,
    requests: &mut Requests,
) {
    if tab.deck_model().is_none() {
        return;
    }
    let Some(w) = widget.filter(|w| crate::deck::action::has_enum(&w.widget_type)) else {
        return;
    };
    let Some(topic) = w.topic() else { return };
    if ui
        .button("Radio keys from its names…")
        .on_hover_text("A key per name, each lit while it's the one picked: the Radio wizard")
        .clicked()
    {
        requests.enum_radio = Some(topic.to_owned());
    }
}

/// `item`'s settings on `grid`, to change.
fn item_props(
    grid: &mut GridLayout,
    item: Item,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    match item {
        Item::Widget(i) => grid.containers.get_mut(i).map(|w| &mut w.properties),
        Item::List(i) => grid.layouts.get_mut(i).map(|l| &mut l.properties),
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
const PIN_HEAD: f32 = 4.5;
const PIN_LENGTH: f32 = 10.0;

/// The reset in a widget's right-click menu ("Reset scale", "Reset
/// min/max"), if it has one ([`widgets::WidgetType::resettable`]); clicked,
/// its series go in `reset`.
fn reset_button(ui: &mut egui::Ui, widget: Option<&WidgetContainer>, reset: &mut Vec<SeriesKey>) {
    let Some(w) = widget else { return };
    let Some(r) = widgets::find(&w.widget_type).and_then(|ty| ty.resettable(w)) else {
        return;
    };
    if ui.button(r.label).on_hover_text(r.hover).clicked() {
        reset.extend(r.series);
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

    /// "Pack widgets", "Fill space" and "Pin in place" from the right-click
    /// menus, each one undo step, said in the status line.
    fn arrange(
        &mut self,
        pack: bool,
        fill: Option<Item>,
        pin: Option<(Item, bool)>,
        view: GridView,
    ) {
        let Some(tab) = self.layout.tabs.get_mut(self.current_tab) else {
            return;
        };
        let grid = &mut tab.grid_layout;
        if let Some((item, pinned)) = pin {
            item.set_pinned(grid, pinned);
            self.selected = Some(item);
        }
        if let Some(item) = fill {
            self.selected = Some(item);
            self.status = match grid::fill_space(grid, item, view.cell, view.room) {
                Some(rect) => {
                    item.set_rect(grid, rect);
                    String::new()
                }
                None => "No empty space next to it".to_owned(),
            };
        }
        if pack {
            let moves = grid::pack(grid, view.cell);
            for &(item, rect) in &moves {
                item.set_rect(grid, rect);
            }
            self.status = match moves.len() {
                0 => "Already packed".to_owned(),
                1 => "Packed: moved 1 widget".to_owned(),
                n => format!("Packed: moved {n} widgets"),
            };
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

    /// Dims the widgets on a Deck tab that aren't on the deck's keys (parked,
    /// or left off when the tab's model changed to a smaller deck) and says
    /// so: they aren't shown on the deck or pressed.
    fn mark_off_deck(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        view: GridView,
        deck: DeckModel,
    ) {
        let Some(tab) = self.tab() else { return };
        let visuals = ui.visuals();
        for (item, r) in grid::items(&tab.grid_layout) {
            if deck.holds(r, view.cell) {
                continue;
            }
            let rect = view.to_screen(&r).shrink(CELL_GAP);
            // Named for screen readers (and tests), as painted text isn't.
            ui.interact(rect, ui.scope_id().with(("off_deck", item)), Sense::hover())
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, OFF_DECK)
                });
            painter.rect_filled(rect, 4.0, visuals.extreme_bg_color.gamma_multiply(0.7));
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                OFF_DECK,
                egui::FontId::proportional(13.0),
                visuals.warn_fg_color,
            );
        }
    }

    /// Clicks on the open Deck tab's keys, locked (A6): the mouse going down
    /// on a key presses it and coming up anywhere lets it go, as the deck's
    /// keys do, so momentary keys work. The key held is shaded.
    fn screen_key_input(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        view: GridView,
        deck: DeckModel,
        values: &HashMap<&str, &Value>,
    ) {
        use super::deck_out::KeySource;
        use raptaboard_deck::Press;
        let (pressed, released, at) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
            )
        });
        // A right-click is the long press at once (C6): it's what a Mac's
        // touchscreen sends for a long touch.
        let (long_pressed, long_released) = ui.input(|i| {
            (
                i.pointer.secondary_pressed(),
                i.pointer.secondary_released(),
            )
        });
        let long_pressed = long_pressed && !pressed;
        let keys = view.to_screen(&LayoutRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(deck.columns) * view.cell,
            height: f64::from(deck.rows) * view.cell,
        });
        if (pressed || long_pressed)
            && let Some(at) = at
            && keys.contains(at)
            && ui.rect_contains_pointer(view.visible)
        {
            let size = keys.width() / f32::from(deck.columns);
            let column = ((at.x - keys.min.x) / size) as u8;
            let row = ((at.y - keys.min.y) / size) as u8;
            let key = row * deck.columns + column.min(deck.columns - 1);
            if let Some(old) = self.deck_out.screen_key.replace(key) {
                self.press_key(KeySource::Screen, Press::Up(old), values);
            }
            if pressed {
                self.press_key(KeySource::Screen, Press::Down(key), values);
            } else {
                self.long_press_key(KeySource::Screen, key, values);
            }
        }
        if (released || long_released)
            && let Some(key) = self.deck_out.screen_key.take()
        {
            self.press_key(KeySource::Screen, Press::Up(key), values);
        }
        // A key held for its long press (C6): done once held long enough,
        // its ring moving till then.
        self.fire_holds(values);
        if !self.hold_progress(self.current_tab).is_empty() {
            ui.ctx().request_repaint();
        }
        if let Some(key) = self.deck_out.screen_key {
            let (column, row) = (key % deck.columns, key / deck.columns);
            let rect = view.to_screen(&LayoutRect {
                x: f64::from(column) * view.cell,
                y: f64::from(row) * view.cell,
                width: view.cell,
                height: view.cell,
            });
            painter.rect_filled(
                rect.shrink(CELL_GAP),
                8.0,
                egui::Color32::from_white_alpha(40),
            );
        }
    }

    /// A Deck tab's keys as the deck shows them: lit Radio keys' green
    /// frames, and the outline of a key whose press didn't take (C2, C4).
    fn mark_deck_keys(
        &self,
        painter: &egui::Painter,
        view: GridView,
        deck: DeckModel,
        values: &HashMap<&str, &Value>,
    ) {
        let Some(tab) = self.tab() else { return };
        let missed = self.missed_keys(self.current_tab);
        let holding = self.hold_progress(self.current_tab);
        let marks = keys::KeyMarks {
            missed: &missed,
            holding: &holding,
        };
        for (key_widget, r) in keys::key_widgets(tab) {
            if !deck.holds(r, view.cell) {
                continue;
            }
            let Some(w) = key_widget.get(&tab.grid_layout) else {
                continue;
            };
            let rect = view.to_screen(&r).shrink(CELL_GAP);
            keys::decorate(painter, rect, tab, key_widget, &w, values, &marks);
        }
    }

    /// Clicks on empty grid: a click drops the selection, and (unlocked) a
    /// right-click opens a menu to make a new list there.
    fn empty_grid_input(
        &mut self,
        response: &egui::Response,
        view: GridView,
        requests: &mut Requests,
    ) {
        if response.clicked() {
            self.selected = None;
            self.tree.selection.clear();
        }
        self.page_menu(response);
        if self.locked {
            return;
        }
        if response.secondary_clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            self.grid.menu_at = view.to_grid(p);
            self.selected = None;
        }
        let deck = self.deck_model().is_some_and(|d| {
            d.holds(
                raptaboard_layout::Rect {
                    x: self.grid.menu_at.0,
                    y: self.grid.menu_at.1,
                    width: 1.0,
                    height: 1.0,
                },
                view.cell,
            )
        });
        response.context_menu(|ui| {
            if ui
                .button("New List Layout")
                .on_hover_text("An empty list here, to drag widgets into")
                .clicked()
            {
                requests.new_list = true;
            }
            if ui
                .button("New Label")
                .on_hover_text(
                    "Fixed text, bound to no topic: a heading, a note, or a Stream Deck key's name",
                )
                .clicked()
            {
                requests.new_label = true;
            }
            if deck
                && ui
                    .button("New radio group…")
                    .on_hover_text(
                        "Keys from this one on, each writing its own value to one topic and lit \
                         while the topic holds it",
                    )
                    .clicked()
            {
                requests.new_radio = true;
            }
            if ui
                .button("New Group")
                .on_hover_text("An empty group here: a card with a small grid of its own")
                .clicked()
            {
                requests.new_group = true;
            }
            if ui
                .button("Pack widgets")
                .on_hover_text(
                    "Slide every widget up, then left, closing the gaps (pinned ones stay put)",
                )
                .clicked()
            {
                requests.pack = true;
            }
        });
    }

    /// Input on each widget and list (unlocked only): selecting, dragging
    /// to move, dragging the corner to resize, dragging list children,
    /// double-clicking to edit, and the right-click menu. Each item's corner
    /// is registered after its body so the corner wins where they overlap.
    fn item_input(&mut self, ui: &mut egui::Ui, view: GridView, requests: &mut Requests) {
        let Some(tab) = self.layout.tabs.get(self.current_tab) else {
            return;
        };
        for (item, r) in grid::draw_order(&tab.grid_layout) {
            let rect = view.to_screen(&r);
            let id = ui.scope_id().with(("grid_item", self.current_tab, item));
            let corner = Rect::from_min_max(rect.max - Vec2::splat(RESIZE_HANDLE), rect.max);
            let body = ui.interact(rect, id, Sense::click_and_drag());
            // A group's children: each moved by dragging it, resized by its
            // own corner, on top of the group's body.
            if let Item::List(index) = item
                && let Some(g) = tab.grid_layout.layouts.get(index)
                && group::is_group(g)
            {
                let card = rect.shrink(CELL_GAP);
                let m = group::Mapping::of(card, g);
                for (c, child) in g.children.iter().enumerate() {
                    let at = m.to_screen(&child.rect).intersect(card);
                    let child_id = group::Handles::id(id, c);
                    let corner_id = group::Handles::corner_id(child_id);
                    let (body, corner) = if widgets::only_changes_view(child) {
                        // It takes input itself, so its handles are on its
                        // own layer ([`group::show`]), from the last frame.
                        let handle = |id| ui.ctx().read_response(id);
                        let (Some(body), Some(corner)) = (handle(child_id), handle(corner_id))
                        else {
                            continue;
                        };
                        (body, corner)
                    } else {
                        let body = ui.interact(at, child_id, Sense::click_and_drag());
                        let corner =
                            Rect::from_min_max(at.max - Vec2::splat(RESIZE_HANDLE), at.max);
                        (body, ui.interact(corner, corner_id, Sense::drag()))
                    };
                    for (handle, resize) in [(&body, false), (&corner, true)] {
                        // Not the handle's own position, which is in its
                        // layer's coordinates.
                        if handle.drag_started()
                            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
                        {
                            self.grid.child_drag = Some(ChildDrag {
                                list: index,
                                child: c,
                                grab: self.grid.in_grid(p) - at.min,
                                resize,
                            });
                        }
                    }
                    if body.clicked() || body.secondary_clicked() || body.drag_started() {
                        self.selected = Some(item);
                    }
                    if body.clicked() {
                        requests.find_in_tree = Some(child.clone());
                    }
                    if body.double_clicked() {
                        requests.edit_child = Some((index, c));
                    }
                    body.context_menu(|ui| {
                        if ui
                            .button("Edit…")
                            .on_hover_text("This widget's settings")
                            .clicked()
                        {
                            requests.edit_child = Some((index, c));
                        }
                        if ui
                            .button("Edit group…")
                            .on_hover_text("The group's settings")
                            .clicked()
                        {
                            requests.menu_action = Some((item, EditAction::Edit));
                        }
                        if ui
                            .button("Remove from group")
                            .on_hover_text("Put it on the grid, in the nearest free space")
                            .clicked()
                        {
                            requests.remove_child = Some((index, c));
                        }
                        edit_radio_button(ui, tab, radio_topic_of(Some(child)), requests);
                        enum_radio_button(ui, tab, Some(child), requests);
                        reset_button(ui, Some(child), &mut requests.reset_ranges);
                    });
                    if corner.hovered() || corner.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
                    } else if body.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    } else if body.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grab);
                    }
                }
            }
            // A list's children, on top of its body so a child can be
            // dragged on its own, but under its resize corner.
            if let Item::List(index) = item
                && let Some(list) = tab.grid_layout.layouts.get(index)
                && !group::is_group(list)
            {
                let card = rect.shrink(CELL_GAP);
                for row in list_layout::rows_on_screen(card, list) {
                    let area = row.row.intersect(card);
                    let child_id = id.with(("child", row.index));
                    let child = ui.interact(area, child_id, Sense::click_and_drag());
                    if child.drag_started()
                        && let Some(p) = child.interact_pointer_pos()
                    {
                        self.grid.child_drag = Some(ChildDrag {
                            list: index,
                            child: row.index,
                            grab: p - row.row.min,
                            resize: false,
                        });
                    }
                    if child.clicked() || child.secondary_clicked() || child.drag_started() {
                        self.selected = Some(item);
                    }
                    if child.clicked()
                        && let Some(w) = list.children.get(row.index)
                    {
                        requests.find_in_tree = Some(w.clone());
                    }
                    if child.double_clicked() {
                        requests.edit_child = Some((index, row.index));
                    }
                    // Its own right-click menu: the child sits over the
                    // list, so the list's menu can't open here.
                    child.context_menu(|ui| {
                        if ui
                            .button("Edit…")
                            .on_hover_text("This widget's settings")
                            .clicked()
                        {
                            requests.edit_child = Some((index, row.index));
                        }
                        if ui
                            .button("Edit list…")
                            .on_hover_text("The list's settings")
                            .clicked()
                        {
                            requests.menu_action = Some((item, EditAction::Edit));
                        }
                        reset_button(ui, list.children.get(row.index), &mut requests.reset_ranges);
                    });
                    if child.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    } else if child.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grab);
                    }
                }
            }
            let corner = ui.interact(corner, id.with("resize"), Sense::drag());
            for (handle, mode) in [(&body, DragMode::Move), (&corner, DragMode::Resize)] {
                if handle.drag_started() {
                    self.grid.drag = Some(Drag {
                        item,
                        mode,
                        start: r,
                        moved: Vec2::ZERO,
                    });
                }
                if let Some(drag) = &mut self.grid.drag
                    && drag.item == item
                    && drag.mode == mode
                {
                    drag.moved += handle.drag_delta();
                    if handle.drag_stopped() {
                        requests.dropped = self.grid.drag.take();
                    }
                }
            }
            if body.clicked() || body.secondary_clicked() || body.drag_started() {
                self.selected = Some(item);
            }
            // Clicking a widget finds its topic in the tree.
            if body.clicked()
                && let Item::Widget(i) = item
                && let Some(w) = tab.grid_layout.containers.get(i)
            {
                requests.find_in_tree = Some(w.clone());
            }
            if body.double_clicked() {
                requests.menu_action = Some((item, EditAction::Edit));
            }
            body.context_menu(|ui| {
                let ctx = ui.ctx().clone();
                let actions = [
                    ("Edit…", EditAction::Edit),
                    ("Duplicate", EditAction::Duplicate),
                    ("Delete", EditAction::Delete),
                ];
                for (label, action) in actions {
                    let button = egui::Button::new(label)
                        .shortcut_text(ctx.format_shortcut(&action.shortcut()));
                    if ui.add(button).clicked() {
                        requests.menu_action = Some((item, action));
                    }
                }
                let radio = match item {
                    Item::Widget(i) => radio_topic_of(tab.grid_layout.containers.get(i)),
                    Item::List(l) => tab.grid_layout.layouts.get(l).and_then(|l| {
                        let topic = radio_topic_of(l.children.first())?;
                        l.children
                            .iter()
                            .all(|c| radio_topic_of(Some(c)).as_ref() == Some(&topic))
                            .then_some(topic)
                    }),
                };
                edit_radio_button(ui, tab, radio, requests);
                if let Item::Widget(i) = item {
                    enum_radio_button(ui, tab, tab.grid_layout.containers.get(i), requests);
                }
                if let Item::Widget(widget) = item
                    && ui
                        .button("Put in a new list")
                        .on_hover_text("Make a List Layout here holding this widget")
                        .clicked()
                {
                    requests.wrap = Some(widget);
                }
                if let Item::Widget(widget) = item
                    && ui
                        .button("Put in a new group")
                        .on_hover_text("Make a Group here holding this widget")
                        .clicked()
                {
                    requests.wrap_group = Some(widget);
                }
                if ui
                    .button("Fill space")
                    .on_hover_text("Grow into the empty cells around it")
                    .clicked()
                {
                    requests.fill = Some(item);
                }
                // Overlapping another: front and back.
                let overlaps = grid::items(&tab.grid_layout)
                    .into_iter()
                    .any(|(other, o)| other != item && o.overlaps(&r));
                if overlaps {
                    if ui.button("Bring to front").clicked() {
                        requests.front_back = Some((item, true));
                    }
                    if ui.button("Send to back").clicked() {
                        requests.front_back = Some((item, false));
                    }
                }
                let mut pinned = item.pinned(&tab.grid_layout);
                if ui
                    .checkbox(&mut pinned, "Pin in place")
                    .on_hover_text(
                        "Never pushed aside by another widget or moved by Pack widgets; \
                         it still moves when you drag it",
                    )
                    .clicked()
                {
                    requests.pin = Some((item, pinned));
                }
                if let Item::Widget(widget) = item {
                    reset_button(
                        ui,
                        tab.grid_layout.containers.get(widget),
                        &mut requests.reset_ranges,
                    );
                }
            });
            if corner.hovered() || corner.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
            } else if body.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if body.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }
    }

    /// Draw every item but the one being dragged (drawn on top later),
    /// front to back ([`grid::draw_order`]), with resize corners when
    /// unlocked. A group's widgets are on a layer of their own above the
    /// grid's ([`group::show`]), so whatever comes after a group in the
    /// order is drawn on a new layer above that, keeping things in front of
    /// a group in front of it. Returns the values widgets (and list
    /// children) want sent, and a painter over everything drawn, for the
    /// outlines.
    fn draw_items(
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
                // changes the view take any).
                let layers = [next_layer(on.ctx()), next_layer(on.ctx())];
                let handles = group::Handles {
                    item: grid_id.with(("grid_item", tab_id, item)),
                    corner: RESIZE_HANDLE,
                };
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
    fn draw_outlines(&self, painter: &egui::Painter, visuals: &egui::Visuals, view: GridView) {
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
        // Widgets whose value just failed to send flash red a few times.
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

    /// Make the changes the grid's input asked for this frame.
    fn apply(&mut self, ui: &egui::Ui, view: GridView, requests: Requests) {
        let before = self.tab().map(|t| grid::items(&t.grid_layout));
        let Requests {
            new_list,
            new_label,
            new_radio,
            edit_radio,
            enum_radio,
            pack,
            new_group,
            remove_child,
            fill,
            pin,
            front_back,
            dropped,
            child_dropped,
            topics_dropped,
            menu_action,
            edit_child,
            wrap,
            wrap_group,
            find_in_tree,
            find_quietly,
            writes,
            reset_ranges,
        } = requests;
        for key in &reset_ranges {
            self.traces.reset(key);
            self.traces.trails.clear(key);
        }
        self.arrange(pack, fill, pin, view);
        if let Some((item, front)) = front_back
            && let Some(tab) = self.layout.tabs.get_mut(self.current_tab)
        {
            let grid = &mut tab.grid_layout;
            let was = item.z(grid);
            item.to_front_or_back(grid, front);
            // Sent back, it mustn't end up hidden; nor may it hide one.
            if grid.overlap_problem().is_some() {
                if let Some(props) = item_props(grid, item) {
                    if was == 0 {
                        props.remove(raptaboard_layout::overlap::Z);
                    } else {
                        props.insert(raptaboard_layout::overlap::Z.into(), was.into());
                    }
                }
                self.status = "That would hide a widget completely".to_owned();
            }
            self.selected = Some(item);
        }
        for (sender, value) in writes {
            self.send(sender, value);
        }
        if let Some((topics, into, target)) = topics_dropped {
            let over = super::drag::overlapping(ui.ctx());
            self.add_dropped_topics(&topics, into, target, view, over);
        }
        if let Some(drag) = dropped {
            // Worked out here, where it's let go: the preview stops
            // drawing on the frame the drag ends, so it can't say.
            let into = self.drag_into_list(ui.ctx(), drag, view);
            self.drop_dragged(drag, into, view, super::drag::overlapping(ui.ctx()));
        }
        if let Some((cd, target)) = child_dropped {
            self.grid.child_drag = None;
            if let Some(tab) = self.layout.tabs.get_mut(self.current_tab) {
                let grid = &mut tab.grid_layout;
                match target {
                    Some(DropTarget::List { list, at, .. }) => {
                        if grid::child_to_list(grid, cd.list, cd.child, list, at).is_some() {
                            self.selected = Some(Item::List(list));
                        }
                    }
                    // A group's child resized within it.
                    Some(DropTarget::Group {
                        group,
                        rect,
                        ok: true,
                        ..
                    }) if cd.resize => {
                        grid::resize_in_group(grid, group, cd.child, rect);
                        self.selected = Some(Item::List(group));
                    }
                    Some(DropTarget::Group {
                        group,
                        rect,
                        ok: true,
                        ..
                    }) => {
                        if grid::child_into_group(grid, cd.list, cd.child, group, rect).is_some() {
                            self.selected = Some(Item::List(group));
                        }
                    }
                    // Alt held: over what's there, in front.
                    Some(DropTarget::Grid { rect, free: true })
                        if super::drag::overlapping(ui.ctx()) =>
                    {
                        if let Some(w) = grid::child_out_of_list(grid, cd.list, cd.child, rect) {
                            grid::place_over(grid, Item::Widget(w), rect);
                            self.selected = Some(Item::Widget(w));
                        }
                    }
                    Some(DropTarget::Grid { rect, free: true }) => {
                        // Room first, pushing what's in the way aside.
                        let pushed = grid::make_room(grid, rect, view.cell, view.room);
                        for &(item, to) in pushed.iter().flatten() {
                            item.set_rect(grid, to);
                        }
                        if let Some(w) = grid::child_out_of_list(grid, cd.list, cd.child, rect) {
                            self.selected = Some(Item::Widget(w));
                        }
                    }
                    // Not over the grid, or no room there: it stays put.
                    _ => {}
                }
            }
        }
        if let Some((list, child)) = edit_child
            && let Some(l) = self
                .layout
                .tabs
                .get(self.current_tab)
                .and_then(|t| t.grid_layout.layouts.get(list))
            && let Some(c) = l.children.get(child)
        {
            // Straight to the child's settings, and closing them closes
            // the dialog (the list's settings weren't asked for).
            self.selected = Some(Item::List(list));
            self.editing = Some(Editing::List {
                tab: self.current_tab,
                index: list,
                original: Box::new(l.clone()),
                child: Some((child, c.clone())),
                child_only: true,
            });
        }
        if (new_list || wrap.is_some())
            && let Some(tab) = self.layout.tabs.get_mut(self.current_tab)
        {
            let grid = &mut tab.grid_layout;
            let made = match wrap {
                Some(widget) => grid::wrap_in_list(grid, widget, view.cell, view.room),
                None => grid::add_list(grid, self.grid.menu_at, view.cell, view.room),
            };
            match made {
                Some(list) => self.selected = Some(Item::List(list)),
                None => self.status = "No free space for a new list".to_owned(),
            }
        }
        if let Some(widget) = wrap_group
            && let Some(tab) = self.layout.tabs.get_mut(self.current_tab)
        {
            match grid::wrap_in_group(&mut tab.grid_layout, widget, view.cell, view.room) {
                Some(g) => self.selected = Some(Item::List(g)),
                None => self.status = "No free space for a new group".to_owned(),
            }
        }
        if let Some((g, c)) = remove_child
            && let Some(tab) = self.layout.tabs.get_mut(self.current_tab)
        {
            match grid::child_beside_group(&mut tab.grid_layout, g, c, view.cell, view.room) {
                Some(w) => self.selected = Some(Item::Widget(w)),
                None => self.status = "No free space on the grid for it".to_owned(),
            }
        }
        if new_label && let Some(tab) = self.layout.tabs.get_mut(self.current_tab) {
            // On a Deck tab, on the keys (`grid.room`), not in the parking.
            let grid = &mut tab.grid_layout;
            match grid::add_label(grid, self.grid.menu_at, view.cell, self.grid.room) {
                Some(index) => {
                    self.selected = Some(Item::Widget(index));
                    // Straight to its settings, to type the text.
                    self.editing = Some(super::dialogs::Editing::Widget {
                        tab: self.current_tab,
                        index,
                        original: grid.containers[index].clone(),
                        new: true,
                    });
                }
                None => self.status = "No free space for a new label".to_owned(),
            }
        }
        if let Some(topic) = edit_radio {
            self.edit_radio_group(&topic);
        }
        if let Some(topic) = enum_radio {
            self.open_radio_wizard_on(topic);
            if let Some(w) = &mut self.radio_wizard {
                w.fill_names = true;
            }
        }
        if new_radio {
            let (x, y) = self.grid.menu_at;
            let key = |p: f64| (p / view.cell).floor().clamp(0.0, 255.0) as u8;
            self.radio_wizard = Some(super::radio_wizard::RadioWizard::new(
                self.current_tab,
                (key(x), key(y)),
                view.cell,
            ));
        }
        if new_group && let Some(tab) = self.layout.tabs.get_mut(self.current_tab) {
            match grid::add_group(
                &mut tab.grid_layout,
                self.grid.menu_at,
                view.cell,
                view.room,
            ) {
                Some(g) => self.selected = Some(Item::List(g)),
                None => self.status = "No free space for a new group".to_owned(),
            }
        }
        if let Some(widget) = find_quietly {
            self.find_in_tree_quietly(&widget);
        }
        if let Some(widget) = find_in_tree {
            self.find_in_tree(&widget);
        }
        // On a Deck tab, what was just dropped or added stays on the keys.
        if let (Some(deck), Some(before)) = (self.deck_model(), before)
            && let Some(tab) = self.layout.tabs.get_mut(self.current_tab)
        {
            deck_model::keep_on_deck(&mut tab.grid_layout, &before, deck, view.cell);
        }
        // Groups on a Deck tab are on its keys, a key an inner cell, even
        // as they're made or resized.
        if self.deck_model().is_some()
            && let Some(tab) = self.layout.tabs.get_mut(self.current_tab)
        {
            deck_model::fit_key_groups(&mut tab.grid_layout, view.cell);
        }
        if let Some((item, action)) = menu_action {
            self.selected = Some(item);
            self.run_edit_action(ui.ctx(), action);
        }
    }

    /// Send `value` from widget `index` on the open tab to its topic. If it
    /// can't be sent, say why in the status line, flash the widget's border
    /// red and play the alert tone.
    fn send(&mut self, sender: WidgetAt, value: Value) {
        let grid = self.tab().map(|t| &t.grid_layout);
        let widget = match sender {
            WidgetAt::Widget(i) => grid.and_then(|g| g.containers.get(i)),
            WidgetAt::Child { list, child } => grid
                .and_then(|g| g.layouts.get(list))
                .and_then(|l| l.children.get(child)),
        };
        let Some(widget) = widget else {
            return;
        };
        // In the robot's own unit, whatever the widget shows.
        let value = convert::sent(widget, self.topic_unit(widget), value);
        // Worked out first, so the widget's borrow of the layout ends
        // before the connection is used.
        let topics = self.nt.topics();
        let has = |t: &str| topics.iter().any(|x| &*x.name == t);
        let result = match binding::write_target(widget, &has) {
            Ok(WriteTarget::Topic(topic)) => self.nt.write(&topic, value),
            Ok(WriteTarget::Publish(topic, ty)) => self.nt.write_or_publish(&topic, value, ty),
            Err(why) => Err(why),
        };
        let key = (self.current_tab, sender);
        match &result {
            Ok(()) => _ = self.sends.failed.remove(&key),
            Err(_) => _ = self.sends.failed.insert(key, Instant::now()),
        }
        self.sent(result);
    }

    /// After sending a value, from a widget or the tree: if it couldn't be
    /// sent, says why in the status line and plays the alert tone.
    pub(super) fn sent(&mut self, result: Result<(), crate::nt::WriteError>) {
        match result {
            Ok(()) => {
                // A failure's message is out of date once a send works
                // (unless something else has said something since).
                if self
                    .sends
                    .last_failure
                    .take()
                    .is_some_and(|m| m == self.status)
                {
                    self.status.clear();
                }
            }
            Err(why) => {
                self.status = why.to_string();
                self.sends.last_failure = Some(self.status.clone());
                if self.alert_sound {
                    self.sound.play();
                }
            }
        }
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

/// What a widget off a Deck tab's keys says.
pub(super) const OFF_DECK: &str = "Parked: not on the deck";

/// The note in a Deck tab's parking area.
const PARKING_NOTE: &str = "Parking: widgets here are off the deck";

/// A Deck tab's keys, a rounded outline for each, and its parking area
/// past them shaded and outlined, so it's clear which cells are on the deck.
fn draw_keys(painter: &egui::Painter, visuals: &egui::Visuals, view: GridView, deck: DeckModel) {
    let screen = |(w, h): (f64, f64)| {
        view.to_screen(&LayoutRect {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        })
    };
    let keys = screen(deck.size(view.cell));
    let area = screen(deck.parking().size(view.cell));
    let shade = visuals.extreme_bg_color.gamma_multiply(0.5);
    let parking = [
        Rect::from_min_max(Pos2::new(keys.max.x, area.min.y), area.max),
        Rect::from_min_max(
            Pos2::new(area.min.x, keys.max.y),
            Pos2::new(keys.max.x, area.max.y),
        ),
    ];
    for r in parking {
        painter.rect_filled(r.intersect(view.visible), 0.0, shade);
    }
    let line = Stroke::new(
        GRID_LINE_WIDTH,
        visuals
            .weak_text_color()
            .gamma_multiply(GRID_LINE_STRENGTH * 2.0),
    );
    painter.rect_stroke(area, 0.0, line, egui::StrokeKind::Inside);
    painter.text(
        Pos2::new(area.min.x + 8.0, area.max.y - 8.0),
        egui::Align2::LEFT_BOTTOM,
        PARKING_NOTE,
        egui::FontId::proportional(12.0),
        visuals.weak_text_color(),
    );
    // The deck's body and its keys are black, as the keys' pictures are
    // drawn on black (A6); the parking area keeps the app's background.
    painter.rect_filled(keys.intersect(view.visible), 8.0, egui::Color32::BLACK);
    let line = Stroke::new(GRID_LINE_WIDTH, egui::Color32::from_gray(60));
    for row in 0..deck.rows {
        for column in 0..deck.columns {
            let key = view.to_screen(&LayoutRect {
                x: f64::from(column) * view.cell,
                y: f64::from(row) * view.cell,
                width: view.cell,
                height: view.cell,
            });
            painter.rect_stroke(key.shrink(CELL_GAP), 8.0, line, egui::StrokeKind::Inside);
        }
    }
}

/// The grid lines, one every cell across and down the grid's area.
fn draw_lines(painter: &egui::Painter, visuals: &egui::Visuals, view: GridView) {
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

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn a_drag_near_an_edge_pushes_that_way_harder_closer() {
        let shown = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(400.0, 300.0));
        let push = |x: f32, y: f32| edge_push(shown, Some(Pos2::new(x, y)));
        assert_eq!(push(300.0, 200.0), Vec2::ZERO, "the middle");
        assert!(push(495.0, 200.0).x > 0.8 && push(495.0, 200.0).y == 0.0);
        assert!(push(480.0, 200.0).x < push(495.0, 200.0).x, "harder closer");
        assert!(push(105.0, 200.0).x < -0.8, "left");
        assert!(push(300.0, 345.0).y > 0.8, "bottom");
        let corner = push(495.0, 55.0);
        assert!(
            corner.x > 0.8 && corner.y < -0.8,
            "a corner pushes both ways"
        );
        // Past the edge (the pointer left the grid) it pushes fully.
        assert_eq!(push(520.0, 200.0).x, 1.0);
        // Far away, or no pointer: nothing.
        assert_eq!(push(900.0, 200.0), Vec2::ZERO);
        assert_eq!(edge_push(shown, None), Vec2::ZERO);
    }

    #[test]
    fn the_extent_is_how_far_widgets_and_lists_reach() {
        let mut grid = raptaboard_layout::GridLayout::default();
        assert_eq!(extent(&grid), Vec2::ZERO);
        let mut w: WidgetContainer = serde_json::from_value(serde_json::json!({
            "title": "A", "x": 3200, "y": 128, "width": 256, "height": 128,
            "type": "Text Display", "properties": {}
        }))
        .unwrap();
        grid.containers.push(w.clone());
        w.rect.x = 0.0;
        w.rect.y = 2400.0;
        grid.containers.push(w);
        assert_eq!(extent(&grid), Vec2::new(3456.0, 2528.0));
    }
    use crate::cli::StartupOptions;
    use eframe::egui::{Event, PointerButton, RawInput};
    use raptaboard_layout::ElasticLayout;

    /// A 128-pixel grid with a Text Display at (0, 0), another at (384, 0),
    /// and an empty List Layout at (0, 256), all one cell (the list two
    /// tall).
    const LAYOUT: &str = r#"{
        "version": 1.0, "grid_size": 128,
        "tabs": [{ "name": "Test", "grid_layout": {
            "layouts": [{ "title": "List", "x": 0, "y": 256, "width": 128, "height": 256,
                          "type": "List Layout", "properties": {}, "children": [] }],
            "containers": [
                { "title": "A", "x": 0, "y": 0, "width": 128, "height": 128,
                  "type": "Text Display", "properties": { "topic": "/A" } },
                { "title": "B", "x": 384, "y": 0, "width": 128, "height": 128,
                  "type": "Text Display", "properties": { "topic": "/B" } }
            ]
        }}]
    }"#;

    /// The app with [`LAYOUT`] open and unlocked, and nowhere to save
    /// settings.
    fn app() -> DashboardApp {
        let mut app = DashboardApp::new(StartupOptions::default()).expect("app starts");
        app.layout = ElasticLayout::from_json(LAYOUT).expect("test layout parses");
        app.current_tab = 0;
        app.locked = false;
        app
    }

    /// One frame of just the grid, with `events`; returns the grid's top
    /// left on screen.
    fn frame(ctx: &egui::Context, app: &mut DashboardApp, events: Vec<Event>) -> Pos2 {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut origin = Pos2::ZERO;
        let mut output = ctx.run_ui(raw, |ui| {
            origin = ui.available_rect_before_wrap().min;
            app.grid(ui, &HashMap::new(), Instant::now());
        });
        output.textures_delta.clear();
        origin
    }

    /// One frame with `events`, and where the text `title` was drawn (its
    /// left edge on screen), if it was.
    fn drawn_at(
        ctx: &egui::Context,
        app: &mut DashboardApp,
        events: Vec<Event>,
        title: &str,
    ) -> Option<f32> {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            app.grid(ui, &HashMap::new(), Instant::now());
        });
        output.textures_delta.clear();
        fn find(shape: &egui::Shape, title: &str) -> Option<f32> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == title => Some(t.pos.x),
                egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, title)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|s| find(&s.shape, title))
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    /// Press at `from` (grid pixels), move to `to` in steps, and let go.
    fn drag(ctx: &egui::Context, app: &mut DashboardApp, from: (f32, f32), to: (f32, f32)) {
        let origin = frame(ctx, app, vec![]);
        let start = origin + Vec2::new(from.0, from.1);
        let end = origin + Vec2::new(to.0, to.1);
        frame(ctx, app, vec![Event::PointerMoved(start)]);
        frame(ctx, app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + (end - start) * (step as f32 / 8.0);
            frame(ctx, app, vec![Event::PointerMoved(at)]);
        }
        frame(ctx, app, vec![button(end, false)]);
        frame(ctx, app, vec![]);
    }

    fn click(ctx: &egui::Context, app: &mut DashboardApp, at: (f32, f32)) {
        let origin = frame(ctx, app, vec![]);
        let p = origin + Vec2::new(at.0, at.1);
        frame(ctx, app, vec![Event::PointerMoved(p)]);
        frame(ctx, app, vec![button(p, true)]);
        frame(ctx, app, vec![button(p, false)]);
        frame(ctx, app, vec![]);
    }

    fn rect_of(app: &DashboardApp, widget: usize) -> (f64, f64, f64, f64) {
        let r = app.layout.tabs[0].grid_layout.containers[widget].rect;
        (r.x, r.y, r.width, r.height)
    }

    #[test]
    fn dragging_a_widget_moves_it_to_the_nearest_cell() {
        let ctx = egui::Context::default();
        let mut app = app();
        // Two cells right and a bit: snaps to x = 256.
        drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 270.0, 40.0));
        assert_eq!(rect_of(&app, 0), (256.0, 0.0, 128.0, 128.0));
        assert_eq!(app.selected, Some(Item::Widget(0)));
        assert!(app.grid.drag.is_none());
    }

    #[test]
    fn dragging_the_corner_resizes() {
        let ctx = egui::Context::default();
        let mut app = app();
        // The resize corner is the bottom right few points of the widget.
        drag(&ctx, &mut app, (124.0, 124.0), (124.0 + 128.0, 124.0));
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 256.0, 128.0));
    }

    #[test]
    fn a_drop_onto_another_widget_pushes_it_aside_in_one_undo() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.history = crate::edit::History::new(&app.layout);
        // A onto B: A goes there, and B to the nearest free cell, beside it
        // on the left (as near as right; on the same row, the left wins).
        drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
        assert_eq!(rect_of(&app, 0), (384.0, 0.0, 128.0, 128.0));
        assert_eq!(rect_of(&app, 1), (256.0, 0.0, 128.0, 128.0));
        assert_eq!(
            app.status,
            "Moved 1 widget out of the way (hold Alt to overlap instead)"
        );
        // One undo puts both back.
        app.history.record(&app.layout);
        assert!(app.history.undo(&mut app.layout));
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
    }

    /// The grid's view in a window 768 by 512 points, as the tests draw it.
    fn test_view(origin: Pos2) -> GridView {
        let window = Rect::from_min_size(origin, egui::vec2(768.0, 512.0));
        GridView {
            area: window,
            visible: window,
            cell: 128.0,
            room: (768.0, 512.0),
        }
    }

    #[test]
    fn pack_fill_and_pin_from_the_menus_each_say_what_they_did() {
        let ctx = egui::Context::default();
        let mut app = app();
        let origin = frame(&ctx, &mut app, vec![]);
        let view = test_view(origin);
        // B pinned: Pack slides A and the list but not B.
        app.arrange(false, None, Some((Item::Widget(1), true)), view);
        assert!(Item::Widget(1).pinned(&app.layout.tabs[0].grid_layout));
        app.layout.tabs[0].grid_layout.containers[0].rect.y = 128.0;
        app.arrange(true, None, None, view);
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0), "pinned");
        let list = app.layout.tabs[0].grid_layout.layouts[0].rect;
        assert_eq!((list.x, list.y), (0.0, 128.0), "the list slid up under A");
        assert_eq!(app.status, "Packed: moved 2 widgets");
        app.arrange(true, None, None, view);
        assert_eq!(app.status, "Already packed");
        // A fills the space left of B: three columns, the whole window's
        // height but the list's column below it.
        app.arrange(false, Some(Item::Widget(0)), None, view);
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 384.0, 128.0));
        assert_eq!(app.selected, Some(Item::Widget(0)));
        app.arrange(false, Some(Item::Widget(0)), None, view);
        assert_eq!(app.status, "No empty space next to it");
    }

    #[test]
    fn a_drop_onto_a_pinned_widget_is_refused_and_pins_show_while_unlocked() {
        let ctx = egui::Context::default();
        let mut app = app();
        Item::Widget(1).set_pinned(&mut app.layout.tabs[0].grid_layout, true);
        drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0), "refused");
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
        // The pin is drawn unlocked, not locked.
        let pins = |app: &mut DashboardApp| {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| app.grid(ui, &HashMap::new(), Instant::now()));
            output.textures_delta.clear();
            fn count(shape: &egui::Shape) -> usize {
                match shape {
                    egui::Shape::Circle(c) if c.radius == PIN_HEAD => 1,
                    egui::Shape::Vec(v) => v.iter().map(count).sum(),
                    _ => 0,
                }
            }
            output.shapes.iter().map(|s| count(&s.shape)).sum::<usize>()
        };
        assert_eq!(pins(&mut app), 1);
        app.locked = true;
        assert_eq!(pins(&mut app), 0);
    }

    /// [`drag`] with Alt held all the way.
    fn alt_drag(ctx: &egui::Context, app: &mut DashboardApp, from: (f32, f32), to: (f32, f32)) {
        let held = |m| Event::ModifiersChanged(m);
        let origin = frame(ctx, app, vec![held(egui::Modifiers::ALT)]);
        let start = origin + Vec2::new(from.0, from.1);
        let end = origin + Vec2::new(to.0, to.1);
        frame(ctx, app, vec![Event::PointerMoved(start)]);
        frame(ctx, app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + (end - start) * (step as f32 / 8.0);
            frame(ctx, app, vec![Event::PointerMoved(at)]);
        }
        frame(ctx, app, vec![button(end, false)]);
        frame(ctx, app, vec![held(egui::Modifiers::NONE)]);
    }

    #[test]
    fn with_alt_a_widget_goes_over_others_instead_of_pushing_them() {
        let ctx = egui::Context::default();
        let mut app = app();
        // B made two cells wide, so A can cover half of it.
        app.layout.tabs[0].grid_layout.containers[1].rect.width = 256.0;
        // Alt: A over B's left half, nothing pushed, A in front.
        alt_drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
        assert_eq!(rect_of(&app, 0), (384.0, 0.0, 128.0, 128.0));
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 256.0, 128.0), "B stayed");
        let grid = &app.layout.tabs[0].grid_layout;
        assert!(Item::Widget(0).may_overlap(grid));
        assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(0));
        assert_eq!(grid.overlap_problem(), None);
        // A click there picks A, drawn on top.
        click(&ctx, &mut app, (430.0, 60.0));
        assert_eq!(app.selected, Some(Item::Widget(0)));

        // Alt over all of B would hide it: refused, and said.
        app.layout.tabs[0].grid_layout.containers[0].rect.width = 256.0;
        alt_drag(&ctx, &mut app, (420.0, 40.0), (420.0, 40.0 + 128.0));
        alt_drag(&ctx, &mut app, (420.0, 168.0), (420.0, 40.0));
        assert_eq!(app.status, "It would hide a widget completely there");

        // Without Alt, A moved back onto B pushes B aside as before.
        let mut app = super::tests::app();
        drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 384.0, 40.0));
        assert_ne!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
        assert!(
            app.status.ends_with("(hold Alt to overlap instead)"),
            "{}",
            app.status
        );
    }

    #[test]
    fn with_alt_a_widget_goes_over_a_list_not_into_it() {
        let ctx = egui::Context::default();
        let mut app = app();
        // A onto the list's top half (the list is two cells tall).
        alt_drag(&ctx, &mut app, (40.0, 40.0), (40.0, 256.0 + 40.0));
        let grid = &app.layout.tabs[0].grid_layout;
        assert!(grid.layouts[0].children.is_empty(), "not put in the list");
        assert_eq!(grid.containers.len(), 2);
        assert_eq!(rect_of(&app, 0), (0.0, 256.0, 128.0, 128.0));
        assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(0));
    }

    /// The texts drawn in one frame, in the order they're painted (layer
    /// by layer, bottom to top).
    fn painted_texts(ctx: &egui::Context, app: &mut DashboardApp) -> Vec<String> {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| app.grid(ui, &HashMap::new(), Instant::now()));
        output.textures_delta.clear();
        fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for s in &output.shapes {
            texts(&s.shape, &mut out);
        }
        out
    }

    #[test]
    fn a_widget_over_a_group_is_drawn_in_front_or_behind_its_widgets_by_its_place() {
        let ctx = egui::Context::default();
        let mut app = app();
        // A group, four cells by two, at (256, 256), with a widget inside;
        // A moved over the group's top-left cell, in front.
        let grid = &mut app.layout.tabs[0].grid_layout;
        let g = grid::add_group(grid, (256.0, 256.0), 128.0, (768.0, 512.0)).unwrap();
        let mut inside = grid.containers[1].clone();
        inside.title = "Inside".into();
        inside.rect = LayoutRect {
            x: 0.0,
            y: 0.0,
            width: group::INNER_CELL,
            height: group::INNER_CELL,
        };
        grid.layouts[g].children.push(inside);
        let over = LayoutRect {
            x: 256.0,
            y: 256.0,
            width: 128.0,
            height: 128.0,
        };
        assert!(grid::fits_over(grid, Item::Widget(0), over));
        grid::place_over(grid, Item::Widget(0), over);
        assert_eq!(grid.overlap_problem(), None);
        let at = |texts: &[String], t: &str| {
            texts
                .iter()
                .position(|x| x == t)
                .unwrap_or_else(|| panic!("{t} not drawn: {texts:?}"))
        };
        // In front: painted after the group's widgets.
        frame(&ctx, &mut app, vec![]);
        let texts = painted_texts(&ctx, &mut app);
        assert!(at(&texts, "A") > at(&texts, "Inside"), "{texts:?}");
        // Sent back: painted before them, under the group.
        Item::Widget(0).to_front_or_back(&mut app.layout.tabs[0].grid_layout, false);
        frame(&ctx, &mut app, vec![]);
        let texts = painted_texts(&ctx, &mut app);
        assert!(at(&texts, "A") < at(&texts, "Inside"), "{texts:?}");
        // A click where it's in front of the group picks it; behind, the
        // group.
        click(&ctx, &mut app, (256.0 + 20.0, 256.0 + 60.0));
        assert_eq!(app.selected, Some(Item::List(g)));
        Item::Widget(0).to_front_or_back(&mut app.layout.tabs[0].grid_layout, true);
        click(&ctx, &mut app, (256.0 + 20.0, 256.0 + 60.0));
        assert_eq!(app.selected, Some(Item::Widget(0)));
    }

    #[test]
    fn with_alt_a_widget_goes_over_part_of_a_group_and_a_group_over_a_widget() {
        let ctx = egui::Context::default();
        let mut app = app();
        let g = grid::add_group(
            &mut app.layout.tabs[0].grid_layout,
            (256.0, 256.0),
            128.0,
            (768.0, 512.0),
        )
        .unwrap();
        // A, Alt-dragged onto the group's top-left cell: over it, nothing
        // pushed, and not into it.
        alt_drag(&ctx, &mut app, (40.0, 40.0), (256.0 + 40.0, 256.0 + 40.0));
        let grid = &app.layout.tabs[0].grid_layout;
        assert_eq!(rect_of(&app, 0), (256.0, 256.0, 128.0, 128.0));
        assert!(grid.layouts[g].children.is_empty(), "not into the group");
        assert_eq!(
            (grid.layouts[g].rect.x, grid.layouts[g].rect.y),
            (256.0, 256.0)
        );
        assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(0));

        // A group two cells wide, Alt-dragged by its title over half of B
        // (two cells wide too): over it, B stays.
        let mut app = super::tests::app();
        let grid = &mut app.layout.tabs[0].grid_layout;
        grid.containers[1].rect.width = 256.0;
        let g = grid::add_group(grid, (256.0, 256.0), 128.0, (768.0, 512.0)).unwrap();
        grid.layouts[g].rect.width = 256.0;
        let b = grid.containers[1].rect;
        alt_drag(
            &ctx,
            &mut app,
            (256.0 + 40.0, 256.0 + 12.0),
            (512.0 + 40.0, 12.0),
        );
        let grid = &app.layout.tabs[0].grid_layout;
        assert_eq!(
            (grid.layouts[g].rect.x, grid.layouts[g].rect.y),
            (512.0, 0.0),
            "{}",
            app.status
        );
        assert_eq!(grid.containers[1].rect, b, "B stayed");
        assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::List(g));
        assert_eq!(grid.overlap_problem(), None);
    }

    #[test]
    fn a_widget_goes_into_a_group_moves_and_resizes_there_and_comes_back_out() {
        let ctx = egui::Context::default();
        let mut app = app();
        // A group, four cells by two, at (256, 256); inside, a 4 by 2 grid.
        let g = grid::add_group(
            &mut app.layout.tabs[0].grid_layout,
            (256.0, 256.0),
            128.0,
            (768.0, 512.0),
        )
        .unwrap();
        let grid_of = |app: &DashboardApp| app.layout.tabs[0].grid_layout.clone();
        let group_rect = grid_of(&app).layouts[g].rect;
        assert_eq!((group_rect.x, group_rect.y), (256.0, 256.0));
        // Inner cells in grid coordinates (the tests' drag positions).
        let m = |app: &DashboardApp| {
            let l = &grid_of(app).layouts[g];
            let card = Rect::from_min_size(
                Pos2::new(l.rect.x as f32, l.rect.y as f32),
                egui::vec2(l.rect.width as f32, l.rect.height as f32),
            )
            .shrink(CELL_GAP);
            group::Mapping::of(card, l)
        };
        let cell = |app: &DashboardApp, c: f64, r: f64| {
            let p = m(app)
                .to_screen(&LayoutRect {
                    x: c * group::INNER_CELL,
                    y: r * group::INNER_CELL,
                    width: group::INNER_CELL,
                    height: group::INNER_CELL,
                })
                .center();
            (p.x, p.y)
        };
        let inner = |c: f64, r: f64, w: f64, h: f64| LayoutRect {
            x: c * group::INNER_CELL,
            y: r * group::INNER_CELL,
            width: w * group::INNER_CELL,
            height: h * group::INNER_CELL,
        };

        // A into the group's second cell.
        let to = cell(&app, 1.0, 0.0);
        drag(&ctx, &mut app, (40.0, 40.0), to);
        let now = grid_of(&app);
        assert_eq!(now.containers.len(), 1, "A left the grid");
        assert_eq!(now.layouts[g].children.len(), 1);
        assert_eq!(now.layouts[g].children[0].title, "A");
        assert_eq!(now.layouts[g].children[0].rect, inner(1.0, 0.0, 1.0, 1.0));

        // Moved within the group, to the last cell of the second row.
        let from = cell(&app, 1.0, 0.0);
        let to = cell(&app, 3.0, 1.0);
        drag(&ctx, &mut app, from, to);
        assert_eq!(
            grid_of(&app).layouts[g].children[0].rect,
            inner(3.0, 1.0, 1.0, 1.0)
        );
        // And back to the first cell.
        let from = cell(&app, 3.0, 1.0);
        let to = cell(&app, 0.0, 0.0);
        drag(&ctx, &mut app, from, to);
        assert_eq!(
            grid_of(&app).layouts[g].children[0].rect,
            inner(0.0, 0.0, 1.0, 1.0)
        );

        // Its corner dragged to the middle of the second row's second cell:
        // two cells by two.
        let corner = m(&app).to_screen(&inner(0.0, 0.0, 1.0, 1.0)).max - egui::vec2(3.0, 3.0);
        let to = cell(&app, 1.0, 1.0);
        drag(&ctx, &mut app, (corner.x, corner.y), to);
        assert_eq!(
            grid_of(&app).layouts[g].children[0].rect,
            inner(0.0, 0.0, 2.0, 2.0)
        );

        // Out onto the empty grid at the top right.
        let from = cell(&app, 0.0, 0.0);
        drag(&ctx, &mut app, from, (from.0 + 300.0, 20.0));
        let now = grid_of(&app);
        assert!(now.layouts[g].children.is_empty(), "out of the group");
        let a = now.containers.iter().find(|w| w.title == "A").unwrap();
        assert_eq!(
            (a.rect.width, a.rect.height),
            (256.0, 256.0),
            "two cells by two"
        );
    }

    #[test]
    fn escape_calls_a_drag_off_and_letting_go_then_drops_nothing() {
        let escape = Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut app = app();
        app.selected = None;
        // Hold A over B (pushing B aside), then Escape, then let go there.
        let origin = frame(&ctx, &mut app, vec![]);
        let start = origin + Vec2::new(40.0, 40.0);
        let over_b = start + Vec2::new(384.0, 0.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
        frame(&ctx, &mut app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + (over_b - start) * (step as f32 / 8.0);
            frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        }
        assert!(app.grid.drag.is_some());
        frame(&ctx, &mut app, vec![escape.clone()]);
        assert!(app.grid.drag.is_none(), "called off");
        assert_eq!(app.status, "Drag cancelled");
        // B is drawn back in its own place at once.
        let b_x = drawn_at(&ctx, &mut app, vec![], "B").expect("B drawn") - origin.x;
        assert!(b_x >= 384.0, "B's title at {b_x}");
        frame(&ctx, &mut app, vec![button(over_b, false)]);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));

        // A resize called off the same way keeps the old size.
        let corner = origin + Vec2::new(124.0, 124.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(corner)]);
        frame(&ctx, &mut app, vec![button(corner, true)]);
        for step in 1..=8 {
            let at = corner + Vec2::new(256.0 * step as f32 / 8.0, 0.0);
            frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        }
        frame(&ctx, &mut app, vec![escape]);
        frame(
            &ctx,
            &mut app,
            vec![button(corner + Vec2::new(256.0, 0.0), false)],
        );
        frame(&ctx, &mut app, vec![]);
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
    }

    #[test]
    fn a_list_child_dragged_out_onto_a_widget_pushes_it_aside() {
        let ctx = egui::Context::default();
        let mut app = app();
        let child: WidgetContainer = serde_json::from_value(serde_json::json!({
            "title": "C", "x": 0, "y": 0, "width": 128, "height": 128,
            "type": "Text Display", "properties": { "topic": "/C" }
        }))
        .unwrap();
        app.layout.tabs[0].grid_layout.layouts[0]
            .children
            .push(child);
        let origin = frame(&ctx, &mut app, vec![]);
        let list = app.layout.tabs[0].grid_layout.layouts[0].clone();
        let card = Rect::from_min_size(
            origin + Vec2::new(list.rect.x as f32, list.rect.y as f32),
            Vec2::new(list.rect.width as f32, list.rect.height as f32),
        )
        .shrink(CELL_GAP);
        let row = list_layout::rows_on_screen(card, &list)[0].row;
        // Hold the row in its middle, and move it so its corner lands on
        // B's cell.
        let start = row.center();
        let b_corner = origin + Vec2::new(384.0, 0.0);
        let end = start + (b_corner - row.min);
        frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
        frame(&ctx, &mut app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + (end - start) * (step as f32 / 8.0);
            frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        }
        assert!(app.grid.child_drag.is_some(), "the child is being dragged");
        frame(&ctx, &mut app, vec![button(end, false)]);
        frame(&ctx, &mut app, vec![]);
        let grid = &app.layout.tabs[0].grid_layout;
        assert!(grid.layouts[0].children.is_empty(), "out of the list");
        let c = grid.containers.iter().find(|w| w.title == "C").unwrap();
        assert_eq!((c.rect.x, c.rect.y), (384.0, 0.0));
        assert_ne!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0), "B moved");
    }

    #[test]
    fn with_alt_list_children_go_over_widgets_and_lists_not_aside_or_into_them() {
        let ctx = egui::Context::default();
        let mut app = app();
        // B two cells wide, so the child can cover half of it.
        app.layout.tabs[0].grid_layout.containers[1].rect.width = 256.0;
        let child: WidgetContainer = serde_json::from_value(serde_json::json!({
            "title": "C", "x": 0, "y": 0, "width": 128, "height": 128,
            "type": "Text Display", "properties": { "topic": "/C" }
        }))
        .unwrap();
        let mut d = child.clone();
        d.title = "D".into();
        app.layout.tabs[0].grid_layout.layouts[0]
            .children
            .extend([child, d]);
        let held = |m| Event::ModifiersChanged(m);
        let origin = frame(&ctx, &mut app, vec![held(egui::Modifiers::ALT)]);
        let list = app.layout.tabs[0].grid_layout.layouts[0].clone();
        let card = Rect::from_min_size(
            origin + Vec2::new(list.rect.x as f32, list.rect.y as f32),
            Vec2::new(list.rect.width as f32, list.rect.height as f32),
        )
        .shrink(CELL_GAP);
        let row = list_layout::rows_on_screen(card, &list)[0].row;
        let start = row.center();
        let end = start + (origin + Vec2::new(384.0, 0.0) - row.min);
        frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
        frame(&ctx, &mut app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + (end - start) * (step as f32 / 8.0);
            frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        }
        // Nothing drawn pushed aside while it's held over B.
        assert!(app.grid.child_drag.is_some());
        frame(&ctx, &mut app, vec![button(end, false)]);
        frame(&ctx, &mut app, vec![held(egui::Modifiers::NONE)]);
        let grid = &app.layout.tabs[0].grid_layout;
        assert_eq!(grid.layouts[0].children.len(), 1, "C out of the list");
        let c = grid.containers.iter().position(|w| w.title == "C").unwrap();
        assert_eq!(rect_of(&app, c), (384.0, 0.0, 128.0, 128.0));
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 256.0, 128.0), "B stayed");
        assert!(Item::Widget(c).may_overlap(grid));
        assert_eq!(grid::draw_order(grid).last().unwrap().0, Item::Widget(c));
        assert_eq!(grid.overlap_problem(), None);
        // D, held over its own list with Alt (one cell by two): onto the
        // grid over the list's top cell, not back into the list.
        frame(&ctx, &mut app, vec![held(egui::Modifiers::ALT)]);
        let list = app.layout.tabs[0].grid_layout.layouts[0].clone();
        let card = Rect::from_min_size(
            origin + Vec2::new(list.rect.x as f32, list.rect.y as f32),
            Vec2::new(list.rect.width as f32, list.rect.height as f32),
        )
        .shrink(CELL_GAP);
        let row = list_layout::rows_on_screen(card, &list)[0].row;
        let start = row.center();
        let corner = origin + Vec2::new(list.rect.x as f32, list.rect.y as f32);
        let end = start + (corner - row.min);
        frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
        frame(&ctx, &mut app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + (end - start) * (step as f32 / 8.0);
            frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        }
        frame(&ctx, &mut app, vec![button(end, false)]);
        frame(&ctx, &mut app, vec![held(egui::Modifiers::NONE)]);
        let grid = &app.layout.tabs[0].grid_layout;
        assert!(grid.layouts[0].children.is_empty(), "D out of the list");
        let d = grid.containers.iter().position(|w| w.title == "D").unwrap();
        assert_eq!(rect_of(&app, d), (list.rect.x, list.rect.y, 128.0, 128.0));
        assert_eq!(grid.overlap_problem(), None);
    }

    #[test]
    fn widgets_in_the_way_are_drawn_where_they_will_go_during_the_drag() {
        let ctx = egui::Context::default();
        let mut app = app();
        // Press on A and hold it over B.
        let origin = frame(&ctx, &mut app, vec![]);
        let start = origin + Vec2::new(40.0, 40.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(start)]);
        frame(&ctx, &mut app, vec![button(start, true)]);
        for step in 1..=8 {
            let at = start + Vec2::new(384.0 * step as f32 / 8.0, 0.0);
            frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        }
        let window = Rect::from_min_size(origin, egui::vec2(768.0, 512.0));
        let grid_view = GridView {
            area: window,
            visible: window,
            cell: 128.0,
            room: (768.0, 512.0),
        };
        let view = |app: &DashboardApp| app.pushed_aside(&ctx, grid_view, None);
        let pushed = view(&app);
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].0, Item::Widget(1));
        assert_eq!(pushed[0].1.x, 256.0);
        // Nothing has moved yet, but B is drawn where it would go: a cell
        // and a half left of its own middle.
        assert_eq!(rect_of(&app, 1), (384.0, 0.0, 128.0, 128.0));
        let b_x = drawn_at(&ctx, &mut app, vec![], "B").expect("B drawn") - origin.x;
        assert!((256.0..384.0).contains(&b_x), "B's title at {b_x}");
        // Back off B: it stays put.
        let back = start + Vec2::new(128.0, 0.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(back)]);
        assert!(view(&app).is_empty());
        let b_x = drawn_at(&ctx, &mut app, vec![], "B").expect("B drawn") - origin.x;
        assert!(b_x >= 384.0, "B's title back at {b_x}");
        frame(&ctx, &mut app, vec![button(back, false)]);
    }

    #[test]
    fn a_widget_dropped_on_a_list_goes_into_it() {
        let ctx = egui::Context::default();
        let mut app = app();
        drag(&ctx, &mut app, (40.0, 40.0), (40.0, 256.0 + 100.0));
        let grid = &app.layout.tabs[0].grid_layout;
        assert_eq!(grid.layouts[0].children.len(), 1);
        assert_eq!(grid.layouts[0].children[0].title, "A");
        assert_eq!(grid.containers.len(), 1);
        assert_eq!(app.selected, Some(Item::List(0)));
    }

    #[test]
    fn clicks_select_widgets_and_empty_grid_clears_the_selection() {
        let ctx = egui::Context::default();
        let mut app = app();
        click(&ctx, &mut app, (420.0, 60.0));
        assert_eq!(app.selected, Some(Item::Widget(1)));
        click(&ctx, &mut app, (650.0, 400.0));
        assert_eq!(app.selected, None);
    }

    #[test]
    fn nothing_moves_while_locked() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.locked = true;
        drag(&ctx, &mut app, (40.0, 40.0), (40.0 + 270.0, 40.0));
        assert_eq!(rect_of(&app, 0), (0.0, 0.0, 128.0, 128.0));
    }
}
