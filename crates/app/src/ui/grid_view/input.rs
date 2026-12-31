//! Clicks, drags and right-click menus on the grid, recorded in [`Requests`].

use std::sync::Arc;

use eframe::egui::{self, CursorIcon, Rect, Sense, Vec2};
use nt4::Value;
use raptaboard_layout::{Rect as LayoutRect, WidgetContainer};

use crate::edit::EditAction;
use crate::grid::{self, Item, WidgetAt};
use crate::traces::SeriesKey;
use crate::tree::DraggedTopics;
use crate::ui::DashboardApp;
use crate::ui::drag::{ChildDrag, Drag, DragMode, DropTarget};
use crate::ui::style::{CELL_GAP, RESIZE_HANDLE};
use crate::widgets::{self, group, list_layout};

use super::GridView;

/// What the grid's input asked for this frame, done by
/// [`DashboardApp::apply`] once everything is drawn.
#[derive(Default)]
pub(in crate::ui) struct Requests {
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
    /// Clicks on empty grid: a click drops the selection, and (unlocked) a
    /// right-click opens a menu to make a new list there.
    pub(super) fn empty_grid_input(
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
    pub(super) fn item_input(
        &mut self,
        ui: &mut egui::Ui,
        view: GridView,
        requests: &mut Requests,
    ) {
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
}
