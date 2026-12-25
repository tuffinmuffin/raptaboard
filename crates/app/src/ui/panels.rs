//! The settings bar (connection status, lock, undo and redo, the gear, the
//! alert history, file, the `Deck:` dropdown and the content notice) and
//! the tab bar (tab marks, a Deck tab's model, a popped-out tab's window).

use crate::deck::model::{DeckModel, MODELS};
use std::collections::HashMap;

use eframe::egui::{self, Color32, Sense};

use crate::connection::{AddressMode, resolve};
use crate::driver_station::DsLookup;
use crate::edit::EditAction;
use crate::layout_file::{self, FileAction};
use crate::nt::ConnectionStatus;
use crate::tabs::{self, TabAction};
use crate::types::alerts::Level;
use crate::widgets;
use crate::widgets::shared::alert_sign;

use super::DashboardApp;

/// A row of a bar that goes on below when it's full, at the window's edge
/// (another bar's row may be wider). Buttons and names stay whole.
pub(super) fn wrapped_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let edge = ui.ctx().content_rect().right() - ui.spacing().item_spacing.x;
    let mut room = ui.available_rect_before_wrap();
    room.max.x = room.max.x.min(edge);
    let bar = egui::UiBuilder::new().max_rect(room);
    ui.scope_builder(bar, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            add(ui)
        })
        .inner
    })
    .inner
}

/// Keeps what `add` draws on one row of a [`wrapped_row`]: all of it goes on
/// the next row if it was too wide for this one last frame. `id` names it.
pub(super) fn together(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::unique(("bar_together", id));
    let width = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    if ui.available_size_before_wrap().x < width {
        ui.end_row();
    }
    let start = ui.cursor().min;
    add(ui);
    let end = ui.cursor().min;
    // Split over two rows: it needs one to itself.
    let width = if end.y > start.y {
        f32::INFINITY
    } else {
        end.x - start.x - ui.spacing().item_spacing.x
    };
    ui.data_mut(|d| d.insert_temp(id, width));
}

/// The least room, in points, the bar's message is cut to; with less left
/// on the row it goes on the next one.
const MESSAGE_ROOM: f32 = 160.0;

/// The last thing that happened, cut to what's left of the row (all of it on
/// hover), so a long message doesn't move everything under the bar.
fn message(ui: &mut egui::Ui, text: &str) {
    if text.is_empty() {
        return;
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().weak_text_color();
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    let whole = ui.painter().layout_job(job.clone()).size().x;
    if ui.available_size_before_wrap().x < whole.min(MESSAGE_ROOM) {
        ui.end_row();
    }
    // A point less, as a label rounded up past the edge would go below.
    let room = ui.available_size_before_wrap().x - 1.0;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.painter().layout_job(job);
    let cut = galley.elided;
    let label = ui.add(egui::Label::new(galley));
    label.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, text));
    if cut {
        label.on_hover_text(text);
    }
}

/// Show the connection state as a colored dot and a line of text.
/// `no_team` says the address is by team number but none is set.
///
/// `systemcore` is the SystemCore alerts connection's state
/// ([`crate::nt::NtConnection::systemcore_connected`]): "+ SystemCore
/// alerts" is added while it's connected, and hovering says which it is.
///
/// Without `details`, only the dot shows while connected, the text on hover.
/// Not connected, the text always shows: it says what to do.
pub(super) fn status_label(
    ui: &mut egui::Ui,
    status: &ConnectionStatus,
    no_team: bool,
    systemcore: Option<bool>,
    details: bool,
) {
    let (color, text) = match status {
        ConnectionStatus::NoTarget if no_team => (Color32::GRAY, "Set a team number".to_owned()),
        ConnectionStatus::NoTarget => (Color32::GRAY, "Waiting for Driver Station".to_owned()),
        ConnectionStatus::Connecting { host, port } => (
            Color32::from_rgb(230, 160, 40),
            format!("Connecting to {host}:{port}..."),
        ),
        ConnectionStatus::Connected { host, port, topics } => (
            Color32::from_rgb(60, 180, 90),
            format!("Connected to {host}:{port}, {topics} topics"),
        ),
    };
    let connected = matches!(status, ConnectionStatus::Connected { .. });
    let (text, hover) = match systemcore {
        Some(true) if connected => (
            format!("{text} + SystemCore alerts"),
            format!(
                "SystemCore's alerts come from its own server, port {}.",
                crate::nt::SYSTEMCORE_PORT
            ),
        ),
        Some(_) => (
            text,
            format!(
                "No SystemCore alerts server on port {}: normal for a 2026 robot or a sim without one.",
                crate::nt::SYSTEMCORE_PORT
            ),
        ),
        None => (text, String::new()),
    };
    if connected && !details {
        let label = ui.colored_label(color, "●");
        label.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, &text));
        label.on_hover_text(format!("{text}\n{hover}").trim_end());
        return;
    }
    // One label, so the dot stays with its text.
    let mut job = egui::text::LayoutJob::default();
    for part in [
        egui::RichText::new("● ").color(color),
        egui::RichText::new(&text),
    ] {
        part.append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    }
    let label = ui.add(egui::Label::new(job).truncate());
    label.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, &text));
    if !hover.is_empty() {
        label.on_hover_text(hover);
    }
}

/// Before a Deck tab's name in the tab bar.
pub(super) const DECK_MARK: &str = "⊞";

/// A Deck tab's label: [`DECK_MARK`] and `name`, the mark green
/// ([`on_deck_color`]) if it's the tab the deck shows (B7).
pub(super) fn deck_tab_label(
    style: &egui::Style,
    name: &str,
    on_deck: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mark = egui::RichText::new(DECK_MARK);
    let mark = if on_deck {
        mark.color(on_deck_color(&style.visuals))
    } else {
        mark
    };
    for part in [mark, egui::RichText::new(format!(" {name}"))] {
        part.append_to(
            &mut job,
            style,
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    }
    job
}

/// The color of the Deck tab mark on the tab the deck shows (B7): green,
/// darker on a light theme.
pub(super) fn on_deck_color(visuals: &egui::Visuals) -> egui::Color32 {
    if visuals.dark_mode {
        crate::deck::keys::LIT
    } else {
        egui::Color32::from_rgb(20, 140, 50)
    }
}

impl DashboardApp {
    /// The robot's address from the Driver Station on this computer, once
    /// it has given one, listening to it from the first call (stopped when
    /// another server choice is picked).
    fn driver_station_ip(&mut self) -> Option<String> {
        let at = self.ds_at.clone();
        self.ds
            .get_or_insert_with(|| match at {
                Some((websocket, ni)) => DsLookup::start_at(&websocket, ni),
                None => DsLookup::start(),
            })
            .robot_ip()
    }

    /// The rows above the tabs: the app and the connection, the layout file,
    /// and robot code's own row while it has one. `values` are the server's.
    pub(super) fn settings_bar(&mut self, ui: &mut egui::Ui, values: &HashMap<&str, &nt4::Value>) {
        wrapped_row(ui, |ui| {
            ui.strong("raptaboard");
            let (label, hint) = if self.tree.shown {
                ("◀ Tree", "Hide the NetworkTables tree")
            } else {
                ("▶ Tree", "Show the NetworkTables tree")
            };
            if ui.button(label).on_hover_text(hint).clicked() {
                self.tree.shown = !self.tree.shown;
            }
            let (label, hint) = if self.locked {
                (
                    "🔒 Locked",
                    "Unlock to move, resize and edit widgets and tabs",
                )
            } else {
                (
                    "🔓 Unlocked",
                    "Lock the layout so nothing moves by accident",
                )
            };
            if ui.button(label).on_hover_text(hint).clicked() {
                self.locked = !self.locked;
                self.grid.drag = None;
                self.grid.child_drag = None;
                self.renaming = None;
                self.selected = None;
            }
            let (label, hint) = if self.alert_sound {
                (
                    "🔔",
                    "A tone plays when a value can't be sent. Click to turn it off.",
                )
            } else {
                (
                    "🔕",
                    "No tone when a value can't be sent. Click to turn it on.",
                )
            };
            if ui.button(label).on_hover_text(hint).clicked() {
                self.alert_sound = !self.alert_sound;
            }
            // The gear before the alert history button, whose width changes
            // as alerts come and go, so the gear stays put.
            self.gear_button(ui);
            self.alert_history_button(ui);
            self.checkout_button(ui);
            self.pages_checkbox(ui);
            self.robot_bar_items(ui, values, 1);
            // The address is set in the Settings window; the connection
            // follows it every frame, whether that window is open or not.
            let host = if self.address.mode == AddressMode::DriverStation {
                self.driver_station_ip()
            } else {
                self.ds = None;
                resolve(self.address.mode, self.address.team, &self.address.custom)
            };
            self.nt.set_target(host.as_deref(), self.address.port);
            self.nt.set_systemcore_port(self.address.alerts());
            self.server_host = host;
            ui.separator();
            let no_team = self.address.mode == AddressMode::TeamNumber && self.address.team == 0;
            status_label(
                ui,
                &self.nt.status(),
                no_team,
                self.nt.systemcore_connected(),
                self.bar.connection,
            );
            self.deck_choice_bar(ui);
        });
        wrapped_row(ui, |ui| {
            let ctx = ui.ctx().clone();
            for (label, action) in [
                ("Open…", FileAction::Open),
                ("Save", FileAction::Save),
                ("Save as…", FileAction::SaveAs),
            ] {
                if ui
                    .button(label)
                    .on_hover_text(ctx.format_shortcut(&action.shortcut()))
                    .clicked()
                {
                    self.run_file_action(action);
                }
            }
            ui.separator();
            for (label, action, can) in [
                ("Undo", EditAction::Undo, self.history.can_undo()),
                ("Redo", EditAction::Redo, self.history.can_redo()),
            ] {
                let button = ui.add_enabled(!self.locked && can, egui::Button::new(label));
                if button
                    .on_hover_text(ctx.format_shortcut(&action.shortcut()))
                    .on_disabled_hover_text(if self.locked {
                        "Unlock to change the layout"
                    } else {
                        "Nothing to undo or redo"
                    })
                    .clicked()
                {
                    self.run_edit_action(&ctx, action);
                }
            }
            ui.separator();
            let name = layout_file::display_name(self.file.path.as_deref());
            if self.bar.file_name {
                let text = egui::RichText::new(&name).strong();
                let label = ui.add(egui::Label::new(text).truncate());
                if let Some(path) = &self.file.path {
                    label.on_hover_text(path.display().to_string());
                }
            }
            if self.unsaved() {
                ui.label(egui::RichText::new("●").color(Color32::from_rgb(230, 160, 40)))
                    .on_hover_text(format!("Unsaved changes to {name}"));
            }
            if !self.file.fixes.is_empty() {
                let n = self.file.fixes.len();
                let list = self.file.fixes.join("\n");
                let badge = ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "⚠ fixed {n} problem{}",
                                if n == 1 { "" } else { "s" }
                            ))
                            .color(Color32::from_rgb(230, 160, 40)),
                        )
                        .sense(Sense::click()),
                    )
                    .on_hover_text(format!("{list}\n\nRight-click to copy this list"));
                // Copy the list so it can be pasted into a bug report or chat.
                badge.context_menu(|ui| {
                    if ui.button("Copy list").clicked() {
                        ui.ctx().copy_text(list.clone());
                        self.status = format!(
                            "Copied {n} fix{} to the clipboard",
                            if n == 1 { "" } else { "es" }
                        );
                    }
                });
            }
            self.robot_bar_items(ui, values, 2);
            self.content_notice(ui);
            // Last, as it takes what's left of the row.
            message(ui, &self.status);
        });
        self.robot_row(ui, values);
    }

    /// Each tab's mark from its widgets ([`WidgetType::tab_mark`]): the
    /// most urgent alert they show now, open or not, from the server's
    /// `values`.
    ///
    /// [`WidgetType::tab_mark`]: crate::widgets::WidgetType::tab_mark
    pub(super) fn tab_marks(&self, values: &HashMap<&str, &nt4::Value>) -> Vec<Option<Level>> {
        self.layout
            .tabs
            .iter()
            .map(|t| {
                let grid = &t.grid_layout;
                grid.containers
                    .iter()
                    .chain(grid.layouts.iter().flat_map(|l| &l.children))
                    .filter_map(|w| widgets::find(&w.widget_type)?.tab_mark(w, values))
                    .min()
            })
            .collect()
    }

    /// The row of tabs. Click to switch; when unlocked, double-click to
    /// rename, right-click for more, and "+" adds a tab.
    pub(super) fn tab_bar(
        &mut self,
        ui: &mut egui::Ui,
        values: &HashMap<&str, &nt4::Value>,
    ) -> Option<TabAction> {
        let mut action = None;
        let names: Vec<String> = self.layout.tabs.iter().map(|t| t.name.clone()).collect();
        let count = names.len();
        // Tabs with widgets for the topics picked in the tree get a mark.
        let picked = self.tree.selection.selected();
        let has_picked: Vec<bool> = self
            .layout
            .tabs
            .iter()
            .map(|t| {
                let grid = &t.grid_layout;
                grid.containers
                    .iter()
                    .chain(grid.layouts.iter().flat_map(|l| &l.children))
                    .any(|w| picked.iter().any(|p| p.is_shown_by(w)))
            })
            .collect();
        let alert_marks = self.tab_marks(values);
        // A tab to pop out (true) or put back (false), from its menu.
        let mut pop: Option<(usize, bool)> = None;
        // A tab to save a picture of, from its menu.
        let mut picture: Option<usize> = None;
        // Tabs that don't fit go on another row, so every one can be seen.
        wrapped_row(ui, |ui| {
            // Each tab's place, and a tab being dragged along the bar (and
            // whether it was let go this frame), for moving it.
            let mut rects: Vec<egui::Rect> = Vec::with_capacity(count);
            let mut dragging: Option<(usize, bool)> = None;
            for (i, name) in names.iter().enumerate() {
                if let Some((renaming, text, focused)) = &mut self.renaming
                    && *renaming == i
                {
                    let edit = ui.add(egui::TextEdit::singleline(text).desired_width(120.0));
                    // Focus the box once, when renaming starts. Asking every
                    // frame would keep it from ever losing focus, so Enter
                    // and clicking away would do nothing.
                    if !*focused {
                        edit.request_focus();
                        *focused = true;
                    }
                    rects.push(edit.rect);
                    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                        self.renaming = None;
                    } else if edit.lost_focus() {
                        action = Some(TabAction::Rename(i, text.clone()));
                        self.renaming = None;
                    }
                    continue;
                }
                let marked = has_picked[i] && self.current_tab != i;
                let alert = alert_marks[i];
                let deck = self.layout.tabs.get(i).and_then(DeckModel::of_tab);
                let popped = self.popped_out(i);
                let mut text = if marked {
                    format!("{name} ●")
                } else {
                    name.clone()
                };
                // In a window of its own: room for its mark.
                if popped {
                    text = format!("{}{text}", super::pop_out::MARK_ROOM);
                }
                // Room after the name for the alert's sign.
                if alert.is_some() {
                    text.push_str("     ");
                }
                // A Deck tab's mark, green on the one the deck shows (B7).
                let on_deck =
                    deck.is_some() && self.deck_tab() == Some(i) && self.page_on_deck().is_none();
                let label: egui::WidgetText = match deck {
                    Some(_) => deck_tab_label(ui.style(), &text, on_deck).into(),
                    None => text.into(),
                };
                let mut hint = tabs::tab_hint(ui.ctx(), i, self.locked);
                if marked {
                    hint = format!("{hint}\nHas widgets for the topics picked in the tree");
                }
                if let Some(level) = alert {
                    hint = format!("{hint}\nHas an active {}", level.name(1));
                }
                if popped {
                    hint = format!("{hint}\nAlso in a window of its own");
                }
                if let Some(deck) = deck {
                    hint = format!("{hint}\nDeck tab: {}", deck.name);
                    if on_deck {
                        hint.push_str("\nOn the Stream Deck");
                    }
                }
                let tab = ui
                    .selectable_label(self.current_tab == i && !self.page_shown(), label)
                    .on_hover_text(hint);
                rects.push(tab.rect);
                if let Some(level) = alert {
                    alert_sign::draw_badge(ui.painter(), level, tab.rect, 4.0);
                }
                if popped {
                    let color = ui.style().interact(&tab).text_color();
                    super::pop_out::draw_mark(ui.painter(), tab.rect, color);
                }
                if tab.clicked() {
                    action = Some(TabAction::Select(i));
                }
                if self.locked {
                    continue;
                }
                // Unlocked, a tab drags along the bar to move it.
                let tab = tab.interact(egui::Sense::drag());
                if tab.dragged() || tab.drag_stopped() {
                    dragging = Some((i, tab.drag_stopped()));
                }
                if tab.double_clicked() {
                    self.renaming = Some((i, name.clone(), false));
                }
                tab.context_menu(|ui| {
                    if ui.button("Rename").clicked() {
                        self.renaming = Some((i, name.clone(), false));
                    }
                    if ui
                        .add_enabled(i > 0, egui::Button::new("Move left"))
                        .clicked()
                    {
                        // Moves act on the open tab, so open this one first.
                        self.current_tab = i;
                        action = Some(TabAction::MoveLeft);
                    }
                    if ui
                        .add_enabled(i + 1 < count, egui::Button::new("Move right"))
                        .clicked()
                    {
                        self.current_tab = i;
                        action = Some(TabAction::MoveRight);
                    }
                    if ui
                        .button("Save picture…")
                        .on_hover_text("Save this tab's grid as a PNG picture")
                        .clicked()
                    {
                        picture = Some(i);
                    }
                    if popped {
                        if ui.button("Show its window").clicked() {
                            self.focus_pop_out(i);
                        }
                        if ui
                            .button("Close its window")
                            .on_hover_text("The tab shows in the main window again")
                            .clicked()
                        {
                            pop = Some((i, false));
                        }
                    } else if ui
                        .button("Pop out")
                        .on_hover_text("Show this tab in a window of its own, for another screen")
                        .clicked()
                    {
                        pop = Some((i, true));
                    }
                    if let Some(deck) = deck {
                        ui.menu_button("Deck model", |ui| {
                            for model in MODELS {
                                if ui.radio(deck.id == model.id, model.name).clicked() {
                                    action = Some(TabAction::SetDeckModel(i, model.id.to_owned()));
                                    ui.close();
                                }
                            }
                        });
                    }
                    if ui
                        .add_enabled(count > 1, egui::Button::new("Close"))
                        .clicked()
                    {
                        action = Some(TabAction::Close(i));
                    }
                });
            }
            if let Some((from, released)) = dragging
                && let Some(at) = ui.input(|i| i.pointer.latest_pos())
            {
                let (rows, row) = tab_rows(&rects, at.y);
                let centers: Vec<(usize, f32)> = rows
                    .iter()
                    .zip(&rects)
                    .map(|(&row, r)| (row, r.center().x))
                    .collect();
                let (to, gap) = tabs::drop_place(&centers, from, (row, at.x));
                if released {
                    if to != from {
                        action = Some(TabAction::Move { from, to });
                    }
                } else {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    // A marker in the gap it will land in: after the tab
                    // before it, or at the start of the pointer's row.
                    let starts_row =
                        rows.get(gap) == Some(&row) && (gap == 0 || rows[gap - 1] != row);
                    let edge = if starts_row {
                        rects.get(gap).map(|r| (r.left() - 2.0, r.y_range()))
                    } else {
                        let before = gap.checked_sub(1).and_then(|g| rects.get(g));
                        before.map(|r| (r.right() + 2.0, r.y_range()))
                    };
                    if to != from
                        && let Some((edge, y)) = edge
                    {
                        ui.painter().vline(
                            edge,
                            y,
                            egui::Stroke::new(3.0, ui.visuals().selection.stroke.color),
                        );
                    }
                }
            }
            if !self.locked {
                let plus = ui
                    .small_button("+")
                    .on_hover_text("New tab (right-click for a Deck tab)");
                if plus.clicked() {
                    action = Some(TabAction::New);
                }
                plus.context_menu(|ui| {
                    if ui.button("New tab").clicked() {
                        action = Some(TabAction::New);
                    }
                    ui.menu_button("New Deck tab", |ui| {
                        for model in MODELS {
                            if ui.button(model.name).clicked() {
                                action = Some(TabAction::NewDeck(model.id.to_owned()));
                                ui.close();
                            }
                        }
                    });
                });
            }
            self.page_tabs(ui);
        });
        if let Some(tab) = picture {
            self.ask_tab_picture(tab);
        }
        match pop {
            Some((tab, true)) => self.pop_out(tab),
            Some((tab, false)) => self.put_back(tab),
            None => {}
        }
        action
    }
}

/// Which row of the tab bar each tab is on, from 0, and the row nearest to
/// `y`.
fn tab_rows(rects: &[egui::Rect], y: f32) -> (Vec<usize>, usize) {
    // Each row's middle, by its first tab.
    let mut middles: Vec<f32> = Vec::new();
    let rows = rects
        .iter()
        .map(|r| {
            let same = |m: &f32| r.y_range().contains(*m);
            if !middles.last().is_some_and(same) {
                middles.push(r.center().y);
            }
            middles.len() - 1
        })
        .collect();
    let away = |m: f32| (m - y).abs();
    let near = (0..middles.len()).min_by(|&a, &b| away(middles[a]).total_cmp(&away(middles[b])));
    (rows, near.unwrap_or(0))
}
