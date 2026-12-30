//! A tab's own window, the window's side (`raptaboard window`, started by
//! the main window: see `ui/pop_out.rs` and [`crate::window_link`]).
//!
//! It shows one tab, with no tab bar, tree or settings bar, from the layout
//! the main window sends, and sends back its edits, its place and size, and
//! its lock. Undo, redo and saving are the main window's (it keeps the
//! layout), so Ctrl+Z and Ctrl+S here ask it.
//!
//! Each window has a lock of its own, saved with it. Locked, it has no bar:
//! the grid has the whole window, and a lock button shows over its top left
//! corner while the pointer is there. Unlocked, its bar has the tab's name,
//! Size (the grid an exact size: a screen's), the lock and Close.
//!
//! Written by Claude.

use std::collections::HashMap;
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use nt4::Value;
use raptaboard_layout::{Tab, TabWindow, WINDOW_KEY};

use super::{DashboardApp, MIN_REDRAW, robot_state_view};
use crate::cli::StartupOptions;
use crate::edit::{self, EditAction};
use crate::layout_file::{self, FileAction};
use crate::window_link::{self, FromWindow, Showing, ToWindow};

/// A locked window's corner where the pointer shows its lock's button, in
/// points from the window's top left.
const CORNER: egui::Vec2 = egui::vec2(64.0, 48.0);

/// The grid sizes the window's Size menu offers, in points: the sizes of
/// common screens and pictures.
pub(super) const SIZES: [(f32, f32); 4] = [
    (1280.0, 720.0),
    (1920.0, 1080.0),
    (1024.0, 768.0),
    (800.0, 600.0),
];

/// A guess at an unlocked window's bar height before it's drawn, in
/// points, for its first size.
const BAR_GUESS: f32 = 30.0;

/// The native window for a tab's own window: titled with the tab's name,
/// its grid the size saved, where it was (if it has been placed).
pub fn window_viewport(showing: &Showing) -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{} - raptaboard", showing.tab))
        .with_icon(crate::app_icon::window_icon())
        // On Linux (Wayland), its own app id: its own icon in the dock.
        .with_app_id(window_link::app_id(&showing.tab));
    if showing.checklists.is_some() {
        viewport = viewport.with_min_inner_size(super::checkout_window::SMALLEST);
    }
    if let Some(w) = showing.window() {
        let bar = if w.locked { 0.0 } else { BAR_GUESS };
        viewport = viewport.with_inner_size([w.width, w.height + bar]);
        if let (Some(x), Some(y)) = (w.x, w.y) {
            viewport = viewport.with_position([x, y]);
        }
    }
    viewport
}

/// What a tab's window keeps beside the app's state.
pub(super) struct WindowMode {
    to: window_link::Sender<FromWindow>,
    from: mpsc::Receiver<ToWindow>,
    /// What the main window sent last, as shown.
    pub(super) showing: Showing,
    /// What it sent while an edit was under way here, shown once it ends.
    pending: Option<Showing>,
    /// The tab as the main window last had it (sent or received).
    agreed: Option<Tab>,
    /// The bar's height last frame, in points (0 while locked).
    bar_height: f32,
}

impl DashboardApp {
    /// A tab's own window: the app showing the tab in `showing` (the main
    /// window's first message), sending to `to` (the program's output) and
    /// reading `from` (made by [`window_link::receive`] from its input).
    ///
    /// Content packs' plugins and sounds load as in the main window, but it
    /// checks for no updates and offers nothing. Fails only if the tokio
    /// runtime for the NT client cannot start.
    pub fn new_window(
        mut options: StartupOptions,
        showing: Showing,
        to: Box<dyn Write + Send>,
        from: mpsc::Receiver<ToWindow>,
    ) -> std::io::Result<Self> {
        let content_dir = options.content_dir.take();
        options.layout_path = None;
        options.store.file = None;
        let mut app = DashboardApp::new(options)?;
        if let Some(dir) = content_dir {
            app.content = Some(crate::content::Content::new(dir, app.sound.files()));
        }
        app.window_mode = Some(WindowMode {
            to: window_link::Sender::new(to),
            from,
            showing: showing.clone(),
            pending: None,
            agreed: None,
            bar_height: 0.0,
        });
        // The main window saves the runs; this one only shows them.
        app.checklists.runs.read_only();
        // The checklists' window is always their screen.
        app.checklists.open = showing.checklists.is_some();
        app.show_from_main(showing);
        Ok(app)
    }

    /// Whether this is a tab's own window.
    pub(super) fn is_window(&self) -> bool {
        self.window_mode.is_some()
    }

    /// Shows what the main window sent.
    fn show_from_main(&mut self, showing: Showing) {
        let Some(mode) = &mut self.window_mode else {
            return;
        };
        self.nt.set_target(showing.host.as_deref(), showing.port);
        self.server_host.clone_from(&showing.host);
        self.nt.set_systemcore_port(showing.alerts_port);
        self.alert_sound = showing.sound;
        if showing.checklists.is_some() {
            // Only for what the layout says about the robot's state.
            self.layout = showing.layout.clone();
            // Its place is this side's to say.
            let place = mode.showing.checklists;
            mode.showing = showing;
            mode.showing.checklists = place;
            return;
        }
        let Some(tab) = showing
            .layout
            .tabs
            .iter()
            .position(|t| t.name == showing.tab)
        else {
            mode.showing = showing;
            return;
        };
        let theirs = &showing.layout.tabs[tab];
        // Only what changed: the main window echoes this window's own
        // edits back, and those shouldn't drop the selection.
        let changed = self
            .layout
            .tabs
            .get(self.current_tab)
            .is_none_or(|ours| !same_but_window(ours, theirs) || ours.name != theirs.name);
        mode.agreed = Some(theirs.clone());
        self.layout = showing.layout.clone();
        self.current_tab = tab;
        if changed {
            self.selected = None;
            self.grid.drag = None;
            self.grid.child_drag = None;
        }
        mode.showing = showing;
    }

    /// Takes in what the main window sent: a layout waits while an edit is
    /// under way here (a drag or a settings dialog).
    pub(super) fn window_inbox(&mut self, ctx: &egui::Context) {
        let Some(mode) = &mut self.window_mode else {
            return;
        };
        while let Ok(message) = mode.from.try_recv() {
            match message {
                ToWindow::Show(showing) => mode.pending = Some(*showing),
                ToWindow::Focus => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                ToWindow::OpenList { list } => self.checklists.open_list(list),
                ToWindow::OpenRuns => self.checklists.open_past(),
                ToWindow::ChecklistLists(lists) => self.checklists.board.lists = *lists,
                ToWindow::ChecklistNow(now) => self.checklists.board.now = *now,
            }
        }
        if self.editing_here() {
            return;
        }
        if let Some(showing) = self.window_mode.as_mut().and_then(|m| m.pending.take()) {
            self.show_from_main(showing);
        }
    }

    /// Whether an edit is under way: a drag or a dialog.
    fn editing_here(&self) -> bool {
        self.editing.is_some()
            || self.radio_wizard.is_some()
            || self.grid.drag.is_some()
            || self.grid.child_drag.is_some()
    }

    /// Sends the main window a message; a failure means it's gone, and the
    /// window closes when its input ends.
    pub(super) fn tell_main(&mut self, message: &FromWindow) {
        if let Some(mode) = &mut self.window_mode {
            let _ = mode.to.send(message);
        }
    }

    /// One frame of a tab's own window: its bar (unlocked) and its tab.
    pub(super) fn show_window(&mut self, ui: &mut egui::Ui) {
        if self.is_checklist_window() {
            self.show_checklist_window(ui);
            return;
        }
        let ctx = ui.ctx().clone();
        crate::input_log::log_frame(&ctx);
        crate::sound::share_files(&ctx, &self.sound.files());
        self.sound.audio().set_enabled(self.alert_sound);
        crate::plugins::frame_started(&ctx, &self.layout, &[], &self.sound.audio());
        self.share_server(&ctx);
        self.window_plugins(&ctx);
        self.window_inbox(&ctx);
        let topics = self.nt.topics();
        self.nt.update_structs(&topics);
        self.nt.update_units(&topics);
        let values: HashMap<&str, &Value> = topics
            .iter()
            .filter_map(|t| Some((&*t.name, &t.value.as_ref()?.value)))
            .collect();
        let name = self
            .window_mode
            .as_ref()
            .map(|m| m.showing.tab.clone())
            .unwrap_or_default();
        let Some(tab) = self.layout.tabs.iter().position(|t| t.name == name) else {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.label(format!("\"{name}\" isn't in the layout any more"));
            });
            return;
        };
        self.current_tab = tab;
        let window = self.layout.tabs[tab].window();
        let window_locked = window.is_some_and(|w| w.locked);
        self.locked = window_locked;
        let whole = ui.max_rect();
        let mut close = false;
        let bar_height = if window_locked {
            0.0
        } else {
            let bar = egui::Panel::top("window bar").show(ui, |ui| self.window_bar(ui));
            close = bar.inner;
            bar.response.rect.height()
        };
        if let Some(mode) = &mut self.window_mode {
            mode.bar_height = bar_height;
        }
        // Its shortcuts: undo, redo and saving are the main window's.
        let dialog_open = self.editing.is_some() || self.radio_wizard.is_some();
        if !dialog_open && !self.plugin_has_keys(&ctx) {
            match layout_file::shortcut(&ctx) {
                Some(FileAction::Save | FileAction::SaveAs) => self.tell_main(&FromWindow::Save),
                Some(FileAction::Open) | None => {}
            }
            match edit::shortcut(&ctx) {
                Some(EditAction::Undo) if !self.locked => self.tell_main(&FromWindow::Undo),
                Some(EditAction::Redo) if !self.locked => self.tell_main(&FromWindow::Redo),
                Some(action) => self.run_edit_action(&ctx, action),
                None => {}
            }
        }
        if close || ctx.input(|i| i.viewport().close_requested()) {
            self.tell_main(&FromWindow::Close);
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.widget_dialog(&ctx);
        self.radio_wizard_window(&ctx);
        let now = Instant::now();
        self.watch_robot(&topics, &values, now);
        self.estop_dialog(&ctx);
        self.record_traces(&topics);
        match self.tab_plugin() {
            Some(ty) => {
                egui::CentralPanel::default().show(ui, |ui| self.plugin_tab(ui, ty, &values));
            }
            None => {
                egui::CentralPanel::default().show(ui, |ui| self.grid(ui, &values, now));
            }
        }
        if window_locked {
            self.locked_corner(&ctx, whole);
        }
        let next_value = self.sampler.finish_frame(now);
        // Locked or unlocked here: kept with its window.
        if self.locked != window_locked
            && let Some(mut w) = window
        {
            w.locked = self.locked;
            self.set_own_window(w);
        }
        self.remember_place(&ctx);
        self.send_edits();
        let mut wanted = self.tab_topics(&topics);
        wanted.push((robot_state_view::STATE_PERIOD_S, self.robot_topics(&topics)));
        wanted.push((0.1, self.radio_wizard_topics()));
        self.nt.watch_widget_values(wanted);
        self.draw_robot_border(&ctx, Instant::now());
        let idle = Duration::from_millis(250);
        let wait = next_value.map_or(idle, |due| due.min(idle)).max(MIN_REDRAW);
        ctx.request_repaint_after(wait);
    }

    /// Content packs' plugins, loaded at the first frame and whenever the
    /// packs change (no update checks or offers here: the main window's).
    fn window_plugins(&mut self, ctx: &egui::Context) {
        let Some(content) = &mut self.content else {
            return;
        };
        content.poll();
        if std::mem::take(&mut content.plugins_changed) {
            for p in crate::plugins::use_packs(content.dir(), &content.plugins()) {
                crate::run_log::note(format!("plugin not loaded: {p}"));
            }
            ctx.request_repaint();
        }
        // The main window installs the video decoder and turns it on and off.
        let id = egui::Id::unique("video decoder read");
        let now = Instant::now();
        let read: Option<Instant> = ctx.data(|d| d.get_temp(id));
        if read.is_none_or(|at| now - at > Duration::from_secs(2)) {
            ctx.data_mut(|d| d.insert_temp(id, now));
            content.read_decoder();
        }
        super::content_window::share_decoder(ctx, content);
    }

    /// The bar of an unlocked window: the tab's name, the Size menu, the
    /// lock and Close. True when it's to close.
    fn window_bar(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            let name = self
                .layout
                .tabs
                .get(self.current_tab)
                .map(|t| t.name.clone())
                .unwrap_or_default();
            ui.strong(&name);
            ui.separator();
            let shown = self.grid.on_screen().size();
            ui.menu_button("Size", |ui| {
                for (w, h) in SIZES {
                    if ui
                        .button(format!("{w:.0} × {h:.0}"))
                        .on_hover_text("The grid this size, for a screen of that size")
                        .clicked()
                    {
                        self.resize_window(ui.ctx(), egui::vec2(w, h));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(format!(
                "The grid is {:.0} × {:.0} now",
                shown.x.round(),
                shown.y.round()
            ));
            if ui
                .button("🔓 Unlocked")
                .on_hover_text(
                    "Lock this window for driving: no bar; the lock's button shows at the top \
                     left corner when the pointer is there",
                )
                .clicked()
            {
                self.toggle_lock_here();
            }
            if ui
                .button("Close")
                .on_hover_text("Close this window: the tab stays in the main window")
                .clicked()
            {
                close = true;
            }
        });
        close
    }

    /// A locked window's lock button, over the grid's top left corner while
    /// the pointer is there (`whole` is the window's rectangle).
    fn locked_corner(&mut self, ctx: &egui::Context, whole: egui::Rect) {
        let corner = egui::Rect::from_min_size(whole.min, CORNER);
        let near = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| corner.contains(p));
        if !near {
            return;
        }
        egui::Area::new(egui::Id::unique("window lock"))
            .order(egui::Order::Foreground)
            .fixed_pos(whole.min + egui::vec2(4.0, 4.0))
            .show(ctx, |ui| {
                if ui
                    .button("🔒")
                    .on_hover_text("Locked: click to unlock this window")
                    .clicked()
                {
                    self.toggle_lock_here();
                }
            });
    }

    /// Locks or unlocks this window, dropping any drag or pick.
    fn toggle_lock_here(&mut self) {
        self.locked = !self.locked;
        self.grid.drag = None;
        self.grid.child_drag = None;
        self.selected = None;
    }

    /// Makes the grid `size` points: the window, that plus its bar.
    fn resize_window(&mut self, ctx: &egui::Context, size: egui::Vec2) {
        let Some(mut window) = self.own_window() else {
            return;
        };
        window.width = size.x;
        window.height = size.y;
        self.set_own_window(window);
        let bar = self.window_mode.as_ref().map_or(0.0, |m| m.bar_height);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            size.x,
            size.y + bar,
        )));
    }

    /// This window's place, size and lock, as the layout has them.
    fn own_window(&self) -> Option<TabWindow> {
        let checklists = self.window_mode.as_ref().and_then(|m| m.showing.checklists);
        if checklists.is_some() {
            return checklists;
        }
        self.layout.tabs.get(self.current_tab)?.window()
    }

    /// Sets this window's place, size and lock, here and in the main
    /// window.
    fn set_own_window(&mut self, window: TabWindow) {
        if let Some(place) = self
            .window_mode
            .as_mut()
            .and_then(|m| m.showing.checklists.as_mut())
        {
            *place = window;
            self.tell_main(&FromWindow::Window(window));
            return;
        }
        let Some(tab) = self.layout.tabs.get_mut(self.current_tab) else {
            return;
        };
        tab.set_window(Some(window));
        if let Some(agreed) = self.window_mode.as_mut().and_then(|m| m.agreed.as_mut()) {
            agreed.set_window(Some(window));
        }
        self.tell_main(&FromWindow::Window(window));
    }

    /// Tells the main window when this window was moved or resized.
    pub(super) fn remember_place(&mut self, ctx: &egui::Context) {
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        let (Some(outer), Some(inner), Some(saved)) = (outer, inner, self.own_window()) else {
            return;
        };
        let bar = self.window_mode.as_ref().map_or(0.0, |m| m.bar_height);
        let now = TabWindow {
            x: Some(outer.min.x),
            y: Some(outer.min.y),
            width: inner.width(),
            height: (inner.height() - bar).max(1.0),
            locked: saved.locked,
        };
        // Whole points, as saved: no change for a fraction of one.
        let moved = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (Some(a), Some(b)) => (a.round() - b.round()).abs() >= 1.0,
            (a, b) => a.is_some() != b.is_some(),
        };
        if moved(saved.x, now.x)
            || moved(saved.y, now.y)
            || moved(Some(saved.width), Some(now.width))
            || moved(Some(saved.height), Some(now.height))
        {
            self.set_own_window(now);
        }
    }

    /// Sends the tab to the main window when it was edited here, once the
    /// edit is done (not mid-drag, nor while a settings dialog is open).
    fn send_edits(&mut self) {
        if self.editing_here() {
            return;
        }
        let Some(ours) = self.layout.tabs.get(self.current_tab) else {
            return;
        };
        let Some(mode) = &mut self.window_mode else {
            return;
        };
        if mode
            .agreed
            .as_ref()
            .is_some_and(|agreed| same_but_window(agreed, ours))
        {
            return;
        }
        let edited = ours.clone();
        let _ = mode.to.send(&FromWindow::Tab(Box::new(edited.clone())));
        mode.agreed = Some(edited);
    }
}

/// Whether two versions of a tab are the same, but for their windows.
fn same_but_window(a: &Tab, b: &Tab) -> bool {
    let rest = |t: &Tab| {
        t.extra
            .iter()
            .filter(|(k, _)| k.as_str() != WINDOW_KEY)
            .count()
    };
    a.name == b.name
        && a.grid_layout == b.grid_layout
        && rest(a) == rest(b)
        && a.extra
            .iter()
            .filter(|(k, _)| k.as_str() != WINDOW_KEY)
            .all(|(k, v)| b.extra.get(k) == Some(v))
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn a_tab_moved_or_locked_is_the_same_tab() {
        let mut a = Tab::new("Pit");
        a.extra
            .insert("deck".into(), serde_json::json!({"model": "mk2"}));
        let mut b = a.clone();
        b.set_window(Some(TabWindow {
            x: None,
            y: None,
            width: 800.0,
            height: 600.0,
            locked: true,
        }));
        assert!(same_but_window(&a, &b));
        b.extra
            .insert("deck".into(), serde_json::json!({"model": "xl"}));
        assert!(!same_but_window(&a, &b));
    }
}
