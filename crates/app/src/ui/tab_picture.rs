//! A picture of a tab: the tab's right-click menu's Save picture… shows the
//! tab in the main window and saves its grid (not the bars or panels) as a
//! PNG, from a screenshot egui takes of the window.
//!
//! Written by Claude.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui;

use super::DashboardApp;

/// A picture asked for and not taken yet.
pub(super) struct PendingPicture {
    /// Where to save it.
    path: PathBuf,
    /// Frames to wait first: the menu that asked closes, and the tab shown
    /// is drawn once.
    wait: u8,
}

/// Pictures asked for in the main window: the one to take, and what became
/// of the last (the screenshot comes back a frame or so later).
#[derive(Default)]
pub(super) struct TabPictures {
    pending: Option<PendingPicture>,
    done: Arc<Mutex<Option<String>>>,
}

#[cfg(test)]
impl TabPictures {
    /// Whether a picture is waiting to be taken.
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }
}

impl DashboardApp {
    /// Asks where to save a picture of tab `tab`, and shows the tab so its
    /// picture is taken a frame later.
    pub(super) fn ask_tab_picture(&mut self, tab: usize) {
        let Some(name) = self.layout.tabs.get(tab).map(|t| t.name.clone()) else {
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG picture", &["png"])
            .set_file_name(format!("{}.png", picture_name(&name)))
            .save_file()
        else {
            return;
        };
        self.picture_of(tab, path);
    }

    /// Shows tab `tab` and takes its picture for `path` when it has been
    /// drawn.
    pub(super) fn picture_of(&mut self, tab: usize, path: PathBuf) {
        if tab != self.current_tab {
            self.current_tab = tab;
            self.selected = None;
        }
        self.hide_page();
        self.pictures.pending = Some(PendingPicture { path, wait: 2 });
    }

    /// After the main window's grid is drawn: takes a picture asked for,
    /// once it's time, and says in the status bar how the last one went.
    pub(super) fn take_tab_picture(&mut self, ctx: &egui::Context) {
        if let Some(said) = self.pictures.done.lock().ok().and_then(|mut d| d.take()) {
            self.status = said;
        }
        let Some(pending) = &mut self.pictures.pending else {
            return;
        };
        if pending.wait > 0 {
            pending.wait -= 1;
            ctx.request_repaint();
            return;
        }
        let Some(PendingPicture { path, .. }) = self.pictures.pending.take() else {
            return;
        };
        let grid = self.grid.on_screen();
        let pixels_per_point = ctx.pixels_per_point();
        let done = self.pictures.done.clone();
        let repaint = ctx.clone();
        let callback = egui::ScreenshotCallback::new(move |image| {
            let said = match save_grid_picture(&image, grid, pixels_per_point, &path) {
                Ok(()) => format!("Saved a picture of the tab: {}", path.display()),
                Err(why) => format!("The picture wasn't saved: {why}"),
            };
            if let Ok(mut slot) = done.lock() {
                *slot = Some(said);
            }
            repaint.request_repaint();
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
    }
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
