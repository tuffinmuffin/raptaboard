//! Pop-out tabs, the main window's side: a tab in a window of its own (a
//! second screen, a pit display, a coach's monitor).
//!
//! Each window is a raptaboard program of its own (`raptaboard window`,
//! [`crate::window_link`]), so it has its own icon on the taskbar or Dock
//! and can be picked like any program. The main window keeps the layout:
//! it starts a window for each tab with `"window"` in the layout
//! (`Tab::window`: where it was, its size and its lock), sends it the
//! layout whenever it changes, and takes back the window's edits (undoable
//! here), its place and its lock. When the main window closes, the windows'
//! input ends and they close too. The window's own side is
//! `ui/window_mode.rs`.
//!
//! The main window goes on as before: its tabs work normally, and it can
//! show a popped-out tab too.
//!
//! Written by Claude.

use std::io::{BufReader, Read, Write};
use std::sync::mpsc;

use eframe::egui;
use raptaboard_layout::TabWindow;

use super::DashboardApp;
use crate::edit::EditAction;
use crate::layout_file::FileAction;
use crate::window_link::{self, FromWindow, Showing, ToWindow};

/// A new pop-out's grid size when the main window's isn't known, in points.
const NEW_SIZE: egui::Vec2 = egui::vec2(1024.0, 768.0);

/// Room before a popped-out tab's name in the main tab bar for its mark
/// ([`draw_mark`]).
pub(super) const MARK_ROOM: &str = "     ";

/// The mark of a tab in a window of its own, at the left of its place in
/// the tab bar `tab`: two small windows, one over the other. Drawn rather
/// than a symbol, as raptaboard's fonts have no such sign.
pub(super) fn draw_mark(painter: &egui::Painter, tab: egui::Rect, color: egui::Color32) {
    let side = (tab.height() * 0.42).round();
    let back = egui::Rect::from_min_size(
        egui::pos2(tab.left() + 5.0, tab.center().y - side * 0.7),
        egui::vec2(side, side * 0.8),
    );
    let front = back.translate(egui::vec2(side * 0.35, side * 0.45));
    let stroke = egui::Stroke::new(1.3, color);
    painter.rect_stroke(back, 1.5, stroke, egui::StrokeKind::Inside);
    painter.rect_filled(front, 1.5, painter.ctx().global_style().visuals.panel_fill);
    painter.rect_stroke(front, 1.5, stroke, egui::StrokeKind::Inside);
}

/// A tab's window just started: its input, its output, and the program
/// (none when it isn't one, as in tests).
pub struct Launched {
    /// The window's input: [`ToWindow`] messages.
    pub to: Box<dyn Write + Send>,
    /// The window's output: [`FromWindow`] messages.
    pub from: Box<dyn Read + Send>,
    /// The window's program, waited for once it's closed.
    pub child: Option<std::process::Child>,
}

/// Starts tabs' windows.
pub trait Launch {
    /// Starts the window for the tab called `tab`.
    fn launch(&self, tab: &str) -> std::io::Result<Launched>;
}

/// Starts each window as this program run again: `raptaboard window`.
pub struct ProcessLaunch {
    /// Plugin folders given with `--plugin`, given to each window too.
    plugins: Vec<std::path::PathBuf>,
}

impl ProcessLaunch {
    /// Windows started with the same `--plugin` folders as this program.
    pub fn new(plugins: Vec<std::path::PathBuf>) -> Self {
        ProcessLaunch { plugins }
    }
}

impl Launch for ProcessLaunch {
    fn launch(&self, _tab: &str) -> std::io::Result<Launched> {
        let mut command = std::process::Command::new(std::env::current_exe()?);
        for folder in &self.plugins {
            command.arg("--plugin").arg(folder);
        }
        let mut child = command
            .arg(window_link::WINDOW_COMMAND)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        let missing = || std::io::Error::other("the window's pipes didn't open");
        let to = child.stdin.take().ok_or_else(missing)?;
        let from = child.stdout.take().ok_or_else(missing)?;
        Ok(Launched {
            to: Box::new(to),
            from: Box::new(from),
            child: Some(child),
        })
    }
}

/// Starts no windows (tests that aren't about them, and a tab's window
/// itself, whose layout has windows too).
pub struct NoLaunch;

impl Launch for NoLaunch {
    fn launch(&self, _tab: &str) -> std::io::Result<Launched> {
        Err(std::io::Error::other("windows aren't started here"))
    }
}

/// One popped-out tab's window, from the main window.
pub(super) struct PopOut {
    to: window_link::Sender<ToWindow>,
    from: mpsc::Receiver<FromWindow>,
    child: Option<std::process::Child>,
    /// What it was sent last.
    sent: Option<Showing>,
}

impl Drop for PopOut {
    /// Its input closes (so it closes); its program is waited for on a
    /// thread, so it doesn't linger as a finished process.
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = std::thread::Builder::new()
                .name("raptaboard-window-wait".into())
                .spawn(move || child.wait());
        }
    }
}

impl DashboardApp {
    /// Whether tab `tab` is in a window of its own.
    pub(super) fn popped_out(&self, tab: usize) -> bool {
        self.layout
            .tabs
            .get(tab)
            .is_some_and(|t| t.window().is_some())
    }

    /// Pops tab `tab` out into a window of its own, the size of the main
    /// window's grid, locked if the main window is. The main window stays
    /// as it is.
    pub(super) fn pop_out(&mut self, tab: usize) {
        if tab >= self.layout.tabs.len() || self.popped_out(tab) {
            return;
        }
        let seen = self.grid.visible.size();
        let size = if seen.x >= 100.0 && seen.y >= 100.0 {
            seen
        } else {
            NEW_SIZE
        };
        self.set_tab_window(
            tab,
            Some(TabWindow {
                x: None,
                y: None,
                width: size.x,
                height: size.y,
                locked: self.locked,
            }),
        );
        let name = &self.layout.tabs[tab].name;
        self.status = format!("\"{name}\" is in a window of its own too");
    }

    /// Closes tab `tab`'s window (the tab stays in the main window).
    pub(super) fn put_back(&mut self, tab: usize) {
        if !self.popped_out(tab) {
            return;
        }
        self.set_tab_window(tab, None);
        if let Some(name) = self.layout.tabs.get(tab).map(|t| t.name.clone()) {
            self.pop_outs.remove(&name);
        }
    }

    /// Brings tab `tab`'s window to the front.
    pub(super) fn focus_pop_out(&mut self, tab: usize) {
        let Some(name) = self.layout.tabs.get(tab).map(|t| &t.name) else {
            return;
        };
        if let Some(window) = self.pop_outs.get_mut(name) {
            let _ = window.to.send(&ToWindow::Focus);
        }
    }

    /// Sets where tab `tab`'s window is, or (`None`) that it has none. Not
    /// a change undo takes back (moving a window isn't editing the layout),
    /// but saved with the layout.
    pub(super) fn set_tab_window(&mut self, tab: usize, window: Option<TabWindow>) {
        let Some(name) = self.layout.tabs.get(tab).map(|t| t.name.clone()) else {
            return;
        };
        // Every version undo and redo keep, by the tab's name: undoing an
        // edit doesn't move a window or close it.
        let index = tab;
        self.history.set_everywhere(&mut self.layout, |layout| {
            let found = match layout.tabs.get(index) {
                Some(t) if t.name == name => Some(index),
                _ => layout.tabs.iter().position(|t| t.name == name),
            };
            if let Some(t) = found.and_then(|i| layout.tabs.get_mut(i)) {
                t.set_window(window);
            }
        });
    }

    /// Each frame: starts a window for each newly popped-out tab, closes
    /// those of tabs gone or put back, sends each what changed, and takes
    /// in what they sent.
    pub(super) fn pop_out_windows(&mut self, ctx: &egui::Context) {
        let popped: Vec<String> = self
            .layout
            .tabs
            .iter()
            .filter(|t| t.window().is_some())
            .map(|t| t.name.clone())
            .collect();
        // Windows of tabs gone, renamed or put back: their input closes,
        // and they close.
        self.pop_outs.retain(|name, _| popped.contains(name));
        for name in popped {
            if !self.pop_outs.contains_key(&name) {
                match self.launch_window(ctx, &name) {
                    Ok(window) => {
                        self.pop_outs.insert(name.clone(), window);
                    }
                    Err(e) => {
                        self.status = format!("The window for \"{name}\" didn't open: {e}");
                        if let Some(tab) = self.tab_named(&name) {
                            self.set_tab_window(tab, None);
                        }
                        continue;
                    }
                }
            }
            let Some(window) = self.pop_outs.get_mut(&name) else {
                continue;
            };
            let mut gone = false;
            // Compared first, copied only when something changed.
            let same = window.sent.as_ref().is_some_and(|s| {
                s.layout == self.layout
                    && s.tab == name
                    && s.host == self.server_host
                    && s.port == self.address.port
                    && s.sound == self.alert_sound
            });
            if !same {
                let showing = Showing {
                    layout: self.layout.clone(),
                    tab: name.clone(),
                    host: self.server_host.clone(),
                    port: self.address.port,
                    sound: self.alert_sound,
                };
                gone = window
                    .to
                    .send(&ToWindow::Show(Box::new(showing.clone())))
                    .is_err();
                window.sent = Some(showing);
            }
            let mut messages = Vec::new();
            loop {
                match window.from.try_recv() {
                    Ok(message) => messages.push(message),
                    Err(mpsc::TryRecvError::Empty) => break,
                    // Its program ended without saying so (it stopped).
                    Err(mpsc::TryRecvError::Disconnected) => {
                        gone = true;
                        break;
                    }
                }
            }
            for message in messages {
                self.window_asked(ctx, &name, message);
            }
            if gone && let Some(tab) = self.tab_named(&name) {
                self.status = format!("The window for \"{name}\" closed");
                self.put_back(tab);
            }
        }
    }

    /// Starts the window for the tab called `name`.
    fn launch_window(&mut self, ctx: &egui::Context, name: &str) -> std::io::Result<PopOut> {
        let launched = self.launcher.launch(name)?;
        let wake = ctx.clone();
        let from = window_link::receive(
            Box::new(BufReader::new(launched.from)),
            Box::new(move || wake.request_repaint()),
            Box::new(|| {}),
        );
        Ok(PopOut {
            to: window_link::Sender::new(launched.to),
            from,
            child: launched.child,
            sent: None,
        })
    }

    /// Does what the window for the tab called `name` asked.
    fn window_asked(&mut self, ctx: &egui::Context, name: &str, message: FromWindow) {
        let Some(tab) = self.tab_named(name) else {
            return;
        };
        match message {
            // Its edits, as edits here (undo takes them back); its window
            // stays as this side has it.
            FromWindow::Tab(mut edited) => {
                if edited.name != *name {
                    return;
                }
                edited.set_window(self.layout.tabs[tab].window());
                self.layout.tabs[tab] = *edited;
            }
            FromWindow::Window(window) => {
                if self.layout.tabs[tab].window() != Some(window) {
                    self.set_tab_window(tab, Some(window));
                }
            }
            FromWindow::Undo | FromWindow::Redo => {
                // Unlocked there, whatever the main window is.
                let locked = std::mem::replace(&mut self.locked, false);
                let action = if message == FromWindow::Undo {
                    EditAction::Undo
                } else {
                    EditAction::Redo
                };
                self.run_edit_action(ctx, action);
                self.locked = locked;
            }
            FromWindow::Save => self.run_file_action(FileAction::Save),
            FromWindow::Close => self.put_back(tab),
        }
    }

    /// The index of the tab called `name`.
    fn tab_named(&self, name: &str) -> Option<usize> {
        self.layout.tabs.iter().position(|t| t.name == name)
    }
}
