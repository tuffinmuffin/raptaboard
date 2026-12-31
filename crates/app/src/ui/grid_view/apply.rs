//! Making the changes the grid's input asked for ([`Requests`]), and sending
//! widgets' values.

use std::time::Instant;

use eframe::egui;
use nt4::Value;
use raptaboard_layout::GridLayout;

use crate::binding::{self, WriteTarget};
use crate::deck::model as deck_model;
use crate::grid::{self, Item, WidgetAt};
use crate::ui::DashboardApp;
use crate::ui::dialogs::Editing;
use crate::ui::drag::DropTarget;
use crate::widgets::shared::convert;

use super::{GridView, Requests};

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

impl DashboardApp {
    /// "Pack widgets", "Fill space" and "Pin in place" from the right-click
    /// menus, each one undo step, said in the status line.
    pub(super) fn arrange(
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

    /// Make the changes the grid's input asked for this frame.
    pub(super) fn apply(&mut self, ui: &egui::Ui, view: GridView, requests: Requests) {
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
            let over = crate::ui::drag::overlapping(ui.ctx());
            self.add_dropped_topics(&topics, into, target, view, over);
        }
        if let Some(drag) = dropped {
            // Worked out here, where it's let go: the preview stops
            // drawing on the frame the drag ends, so it can't say.
            let into = self.drag_into_list(ui.ctx(), drag, view);
            self.drop_dragged(drag, into, view, crate::ui::drag::overlapping(ui.ctx()));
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
                        if crate::ui::drag::overlapping(ui.ctx()) =>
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
                    self.editing = Some(crate::ui::dialogs::Editing::Widget {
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
            self.radio_wizard = Some(crate::ui::radio_wizard::RadioWizard::new(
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
    pub(in crate::ui) fn sent(&mut self, result: Result<(), crate::nt::WriteError>) {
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
