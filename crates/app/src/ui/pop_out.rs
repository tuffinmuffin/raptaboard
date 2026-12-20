//! Pop-out tabs: a tab torn off into a window of its own (a second screen,
//! a pit display, a coach's monitor) while the main window shows another.
//!
//! The main window goes on as before: it can show the same tab too (a
//! second view, with its own scrolling and selection).
//!
//! A popped-out tab keeps `"window"` in the layout (`Tab::window`: where it
//! was and its size), so it opens in its window again next time. Each
//! window is an egui viewport drawn with the main window's grid code: while
//! it draws, its own grid state (scroll, drags, what's visible) and
//! selection take the main window's place. Locked or not follows the main
//! window. The window's bar sets its grid to an exact size (for pictures)
//! and saves a picture of the grid. Headless (tests), egui draws the window
//! inside the main one.
//!
//! Written by Claude.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui;
use raptaboard_layout::TabWindow;

use super::DashboardApp;
use super::state::GridState;
use crate::grid::Item;
use crate::{edit, layout_file};
use nt4::Value;

/// How near the window's top edge the pointer brings a hidden bar back, in
/// points.
const REVEAL: f32 = 24.0;

/// The bar's height before it has been drawn, in points.
const BAR_GUESS: f32 = 30.0;

/// A new pop-out's grid size when the main window's isn't known, in points.
const NEW_SIZE: egui::Vec2 = egui::vec2(1024.0, 768.0);

/// The grid sizes the window's Size menu offers, in points: the sizes of
/// common screens and pictures.
pub(super) const SIZES: [(f32, f32); 4] = [
    (1280.0, 720.0),
    (1920.0, 1080.0),
    (1024.0, 768.0),
    (800.0, 600.0),
];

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

/// One pop-out window's state between frames, apart from the layout's.
#[derive(Default)]
pub(super) struct PopOut {
    /// Its grid's drags, scroll and size (the main window's are
    /// `DashboardApp::grid`).
    grid: GridState,
    /// The widget picked in it.
    selected: Option<Item>,
    /// The bar's height when last shown, in points: with the bar shown,
    /// the window is the grid's size plus this.
    bar_height: f32,
    /// A picture to take this frame, and where to save it: asked for a
    /// frame after the click, so a bar shown over the grid is gone.
    capture: Option<PathBuf>,
    /// Whether its window has opened (it's given its place and size then).
    opened: bool,
    /// Where the hidden bar was shown over the grid last frame, if it was.
    overlay: Option<egui::Rect>,
    /// What became of the last "Save picture…", once known, for the bar.
    picture: Arc<Mutex<Option<String>>>,
    /// The bar's last message.
    message: String,
}

#[cfg(test)]
impl PopOut {
    /// The part of its grid on screen last frame, in points.
    pub(super) fn grid_seen(&self) -> egui::Rect {
        self.grid.visible
    }
}

/// What a pop-out's window asked for this frame.
enum Asked {
    Nothing,
    /// Back into the main window (its close button, or the bar's).
    PutBack,
}

impl DashboardApp {
    /// Whether tab `tab` is in a window of its own.
    pub(super) fn popped_out(&self, tab: usize) -> bool {
        self.layout
            .tabs
            .get(tab)
            .is_some_and(|t| t.window().is_some())
    }

    /// The tabs on screen: the main window's, then those in windows of
    /// their own, each once.
    pub(super) fn shown_tabs(&self) -> Vec<usize> {
        let mut shown = Vec::new();
        if self.current_tab < self.layout.tabs.len() {
            shown.push(self.current_tab);
        }
        shown.extend(
            (0..self.layout.tabs.len()).filter(|&i| i != self.current_tab && self.popped_out(i)),
        );
        shown
    }

    /// Pops tab `tab` out into a window of its own, the size of the main
    /// window's grid. The main window stays as it is.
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
                bar: true,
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
    pub(super) fn focus_pop_out(&self, ctx: &egui::Context, tab: usize) {
        if let Some(t) = self.layout.tabs.get(tab) {
            ctx.send_viewport_cmd_to(viewport_id(&t.name), egui::ViewportCommand::Focus);
        }
    }

    /// Sets where tab `tab`'s window is, or (`None`) that it has none. Not
    /// a change undo takes back (moving a window isn't editing the layout),
    /// but saved with the layout.
    fn set_tab_window(&mut self, tab: usize, window: Option<TabWindow>) {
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

    /// Draws every popped-out tab's window, each from its own viewport.
    pub(super) fn pop_out_windows(
        &mut self,
        ctx: &egui::Context,
        values: &HashMap<&str, &Value>,
        now: Instant,
    ) {
        let popped: Vec<(usize, String, TabWindow)> = self
            .layout
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((i, t.name.clone(), t.window()?)))
            .collect();
        // Windows of tabs that are gone or back in the main window.
        self.pop_outs
            .retain(|name, _| popped.iter().any(|(_, n, _)| n == name));
        for (tab, name, window) in popped {
            let mut state = self.pop_outs.remove(&name).unwrap_or_default();
            // Its grid's egui ids apart from the main window's.
            state.grid.view = viewport_id(&name).0.value();
            let mut builder =
                egui::ViewportBuilder::default().with_title(format!("{name} - raptaboard"));
            // Its place and size only when it opens: given every frame, egui
            // would move the window back while it's being dragged.
            if !state.opened {
                let bar = if window.bar { state.bar_height } else { 0.0 };
                let size = egui::vec2(window.width, window.height + bar);
                builder = builder
                    .with_inner_size(size)
                    .with_icon(crate::app_icon::window_icon());
                if let (Some(x), Some(y)) = (window.x, window.y) {
                    builder = builder.with_position(egui::pos2(x, y));
                }
            }
            let asked = ctx.show_viewport_immediate(viewport_id(&name), builder, |ui, class| {
                let embedded = class == egui::ViewportClass::EmbeddedWindow;
                self.pop_out_window(ui, tab, &mut state, embedded, values, now)
            });
            state.opened = true;
            match asked {
                Asked::PutBack => self.put_back(tab),
                Asked::Nothing => {
                    self.pop_outs.insert(name, state);
                }
            }
        }
    }

    /// One pop-out window's frame: its bar and its tab's grid, drawn with
    /// its own grid state in the main window's place.
    fn pop_out_window(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        state: &mut PopOut,
        embedded: bool,
        values: &HashMap<&str, &Value>,
        now: Instant,
    ) -> Asked {
        let ctx = ui.ctx().clone();
        let main_tab = std::mem::replace(&mut self.current_tab, tab);
        std::mem::swap(&mut self.grid, &mut state.grid);
        std::mem::swap(&mut self.selected, &mut state.selected);
        let mut asked = Asked::Nothing;
        let bar_shown = self
            .layout
            .tabs
            .get(tab)
            .and_then(|t| t.window())
            .is_none_or(|w| w.bar);
        // A picture asked for last frame: taken now, with no bar over the
        // grid.
        let capture = state.capture.take();
        if let Some(path) = &capture {
            self.save_picture(&ctx, path.clone(), state);
        }
        let area = ui.max_rect();
        if bar_shown {
            let bar = egui::Panel::top(("pop-out bar", tab))
                .show(ui, |ui| self.pop_out_bar(ui, tab, state, true));
            state.bar_height = bar.response.rect.height();
            if bar.inner {
                asked = Asked::PutBack;
            }
        }
        // Its own shortcuts (a native window has its own keyboard; drawn
        // inside the main window, the main window's take them).
        let dialog_open = self.editing.is_some() || self.file.unsaved_prompt.is_some();
        if !embedded && !dialog_open {
            if let Some(action) = layout_file::shortcut(&ctx) {
                self.run_file_action(action);
            }
            if let Some(action) = edit::shortcut(&ctx) {
                self.run_edit_action(&ctx, action);
            }
        }
        // A widget's settings opened in this window show here.
        let name = self.layout.tabs.get(tab).map(|t| t.name.clone());
        let editing_here = self.editing.is_some() && self.editing_window == name;
        if editing_here {
            self.widget_dialog(&ctx);
        }
        let was_editing = self.editing.is_some();
        egui::CentralPanel::default().show(ui, |ui| match self.tab_plugin() {
            Some(ty) => self.plugin_tab(ui, ty, values),
            None => self.grid(ui, values, now),
        });
        if !was_editing && self.editing.is_some() {
            self.editing_window = name;
        }
        // The bar hidden: it shows over the grid while the pointer is at the
        // window's top edge (or on it, or in one of its menus).
        if !bar_shown && capture.is_none() {
            let pointer = ctx.input(|i| i.pointer.hover_pos());
            let near = pointer.is_some_and(|p| {
                area.contains(p)
                    && (p.y <= area.top() + REVEAL || state.overlay.is_some_and(|r| r.contains(p)))
            });
            if near || (state.overlay.is_some() && egui::Popup::is_any_open(&ctx)) {
                let shown = egui::Area::new(egui::Id::unique(("pop-out bar over", tab)))
                    .order(egui::Order::Foreground)
                    .fixed_pos(area.left_top())
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style())
                            .show(ui, |ui| self.pop_out_bar(ui, tab, state, false))
                            .inner
                    });
                state.overlay = Some(shown.response.rect);
                if shown.inner {
                    asked = Asked::PutBack;
                }
            } else {
                state.overlay = None;
            }
        }
        if !embedded {
            if ctx.input(|i| i.viewport().close_requested()) {
                asked = Asked::PutBack;
            }
            let bar = if bar_shown { state.bar_height } else { 0.0 };
            self.remember_window(&ctx, tab, bar);
        }
        std::mem::swap(&mut self.grid, &mut state.grid);
        std::mem::swap(&mut self.selected, &mut state.selected);
        self.current_tab = main_tab.min(self.layout.tabs.len().saturating_sub(1));
        asked
    }

    /// The window's bar: the tab's name, the Size menu, Save picture… and
    /// Close (the tab back in the main window). True when it's to go back.
    fn pop_out_bar(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        state: &mut PopOut,
        bar_shown: bool,
    ) -> bool {
        let mut back = false;
        if let Some(done) = state.picture.lock().ok().and_then(|mut p| p.take()) {
            state.message = done;
        }
        ui.horizontal(|ui| {
            let name = self
                .layout
                .tabs
                .get(tab)
                .map(|t| t.name.clone())
                .unwrap_or_default();
            ui.strong(&name);
            ui.separator();
            let shown = self.grid.visible.size();
            ui.menu_button("Size", |ui| {
                for (w, h) in SIZES {
                    if ui
                        .button(format!("{w:.0} × {h:.0}"))
                        .on_hover_text("The grid this size, for pictures and screens of that size")
                        .clicked()
                    {
                        let bar = if bar_shown { state.bar_height } else { 0.0 };
                        self.resize_pop_out(ui.ctx(), tab, egui::vec2(w, h), bar);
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
                .button("Save picture…")
                .on_hover_text("Save the grid as a PNG picture")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG picture", &["png"])
                    .set_file_name(format!("{}.png", picture_name(&name)))
                    .save_file()
            {
                state.capture = Some(path);
                ui.ctx().request_repaint();
            }
            let (label, hint) = if bar_shown {
                (
                    "Hide bar",
                    "Just the grid: the bar shows again at the window's top edge",
                )
            } else {
                ("Show bar", "Keep this bar above the grid")
            };
            if ui.button(label).on_hover_text(hint).clicked() {
                self.show_pop_out_bar(ui.ctx(), tab, !bar_shown, state.bar_height);
            }
            if ui
                .button("Close")
                .on_hover_text("Close this window: the tab shows in the main window again")
                .clicked()
            {
                back = true;
            }
            if !state.message.is_empty() {
                ui.weak(&state.message);
            }
        });
        back
    }

    /// Makes tab `tab`'s grid `size` points: the window, that plus its bar.
    fn resize_pop_out(&mut self, ctx: &egui::Context, tab: usize, size: egui::Vec2, bar: f32) {
        let Some(mut window) = self.layout.tabs.get(tab).and_then(|t| t.window()) else {
            return;
        };
        window.width = size.x;
        window.height = size.y;
        self.set_tab_window(tab, Some(window));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            size.x,
            size.y + bar,
        )));
    }

    /// Shows or hides tab `tab`'s window's bar, keeping its grid's size:
    /// the window grows or shrinks by the bar (`bar` points high).
    fn show_pop_out_bar(&mut self, ctx: &egui::Context, tab: usize, show: bool, bar: f32) {
        let Some(mut window) = self.layout.tabs.get(tab).and_then(|t| t.window()) else {
            return;
        };
        window.bar = show;
        self.set_tab_window(tab, Some(window));
        let bar = if show { bar.max(BAR_GUESS) } else { 0.0 };
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            window.width,
            window.height + bar,
        )));
    }

    /// Asks for a picture of this window and saves its grid at `path` when
    /// it comes, saying how it went in the window's bar.
    fn save_picture(&self, ctx: &egui::Context, path: PathBuf, state: &PopOut) {
        let grid = self.grid.visible;
        let pixels_per_point = ctx.pixels_per_point();
        let done = state.picture.clone();
        let repaint = ctx.clone();
        let callback = egui::ScreenshotCallback::new(move |image| {
            let said = match save_grid_picture(&image, grid, pixels_per_point, &path) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(why) => format!("The picture wasn't saved: {why}"),
            };
            if let Ok(mut slot) = done.lock() {
                *slot = Some(said);
            }
            repaint.request_repaint();
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
    }

    /// Keeps the window's place and its grid's size in the layout when the
    /// window was moved or resized.
    fn remember_window(&mut self, ctx: &egui::Context, tab: usize, bar: f32) {
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        let (Some(outer), Some(inner)) = (outer, inner) else {
            return;
        };
        let Some(saved) = self.layout.tabs.get(tab).and_then(|t| t.window()) else {
            return;
        };
        let now = TabWindow {
            x: Some(outer.min.x),
            y: Some(outer.min.y),
            width: inner.width(),
            height: (inner.height() - bar).max(1.0),
            bar: saved.bar,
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
            self.set_tab_window(tab, Some(now));
        }
    }
}

/// The viewport of the window for the tab called `name`.
fn viewport_id(name: &str) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("pop-out", name))
}

/// A file name for a picture of the tab called `name`: its letters and
/// numbers, the rest as dashes.
///
/// ```ignore
/// assert_eq!(picture_name("Deck: driver"), "Deck-driver");
/// ```
fn picture_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() {
        "tab".to_owned()
    } else {
        out
    }
}

/// Saves the part of `image` (a window's picture, `pixels_per_point`
/// pixels a point) under `grid` (in points) as a PNG at `path`.
fn save_grid_picture(
    image: &egui::ColorImage,
    grid: egui::Rect,
    pixels_per_point: f32,
    path: &Path,
) -> Result<(), String> {
    let [width, height] = image.size;
    let px = |v: f32, most: usize| ((v * pixels_per_point).round().max(0.0) as usize).min(most);
    let (left, top) = (px(grid.left(), width), px(grid.top(), height));
    let (right, bottom) = (px(grid.right(), width), px(grid.bottom(), height));
    if right <= left || bottom <= top {
        return Err("the grid wasn't on screen".to_owned());
    }
    let (w, h) = (right - left, bottom - top);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in top..bottom {
        for pixel in &image.pixels[y * width + left..y * width + right] {
            rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
        }
    }
    let picture = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
        .ok_or_else(|| "the picture came out the wrong size".to_owned())?;
    picture
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn a_picture_name_keeps_letters_and_numbers() {
        assert_eq!(picture_name("Deck: driver"), "Deck-driver");
        assert_eq!(picture_name("Pit 2"), "Pit-2");
        assert_eq!(picture_name("::"), "tab");
    }

    #[test]
    fn a_saved_picture_is_the_grids_part_of_the_window() {
        // A 6 by 4 pixel window at 2 pixels a point: red, with the grid's
        // part (points 1..2 across, 1..2 down) blue.
        let mut image = egui::ColorImage::filled([6, 4], egui::Color32::RED);
        for y in 2..4 {
            for x in 2..4 {
                image.pixels[y * 6 + x] = egui::Color32::BLUE;
            }
        }
        let dir = std::env::temp_dir().join(format!("raptaboard-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("grid.png");
        let grid = egui::Rect::from_min_max(egui::pos2(1.0, 1.0), egui::pos2(2.0, 2.0));
        save_grid_picture(&image, grid, 2.0, &path).unwrap();
        let saved = image::open(&path).unwrap().to_rgba8();
        assert_eq!(saved.dimensions(), (2, 2));
        assert!(saved.pixels().all(|p| p.0 == [0, 0, 255, 255]));
        // A grid off the picture saves nothing.
        let off = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(1.0, 1.0));
        assert!(save_grid_picture(&image, off, 2.0, &dir.join("off.png")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
