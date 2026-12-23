//! Elgato Stream Deck support for raptaboard: finding the decks plugged in,
//! sending pictures to their keys, and reading key presses, over USB with
//! no Elgato software (`docs/streamdeck.md`).
//!
//! [`Deck`] runs the deck thread, which owns the deck: the app hands it the
//! whole deck's picture and gets presses back. The USB side is behind the
//! [`Usb`] and [`Device`] traits; [`hid::HidUsb`] is the real one (which the
//! examples use to try a real deck), and tests use the `fake` module (here,
//! and in the app with the `fake` feature).

pub mod device;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod hid;
pub mod list;
mod thread;

pub use device::{Device, Found, Gone, Press, Usb};
pub use elgato_streamdeck::info::Kind;
pub use thread::{DEFAULT_BRIGHTNESS, Deck, DeckEvent, Status, Stopper, Timing};

use image::RgbImage;

/// A deck model's key grid: columns, rows and key size in pixels.
///
/// ```
/// use raptaboard_deck::{Kind, Grid};
/// let grid = Grid::of(Kind::Mk2);
/// assert_eq!((grid.columns, grid.rows, grid.key_pixels), (5, 3, 72));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// Keys across.
    pub columns: u8,
    /// Keys down.
    pub rows: u8,
    /// The width (and height) of one key's picture, in pixels.
    pub key_pixels: u32,
}

impl Grid {
    /// The key grid of a model.
    pub fn of(kind: Kind) -> Grid {
        Grid {
            columns: kind.column_count(),
            rows: kind.row_count(),
            key_pixels: kind.key_image_format().size.0 as u32,
        }
    }

    /// How many keys there are.
    ///
    /// ```
    /// use raptaboard_deck::{Kind, Grid};
    /// assert_eq!(Grid::of(Kind::Xl).keys(), 32);
    /// ```
    pub fn keys(&self) -> u8 {
        self.columns * self.rows
    }

    /// The size of a picture of the whole deck, keys side by side with no
    /// gaps: width and height in pixels.
    ///
    /// ```
    /// use raptaboard_deck::{Kind, Grid};
    /// assert_eq!(Grid::of(Kind::Mk2).picture_size(), (360, 216));
    /// ```
    pub fn picture_size(&self) -> (u32, u32) {
        (
            u32::from(self.columns) * self.key_pixels,
            u32::from(self.rows) * self.key_pixels,
        )
    }
}

/// Cuts a picture of the whole deck into one picture per key, numbered from
/// the top left along each row. A picture of another size is stretched to
/// [`Grid::picture_size`] first.
///
/// ```
/// use image::{Rgb, RgbImage};
/// use raptaboard_deck::{Grid, Kind, tiles};
/// let grid = Grid::of(Kind::Mk2);
/// let picture = RgbImage::from_pixel(360, 216, Rgb([255, 0, 0]));
/// let keys = tiles(&picture, grid);
/// assert_eq!(keys.len(), 15);
/// assert_eq!(keys[14].dimensions(), (72, 72));
/// ```
pub fn tiles(picture: &RgbImage, grid: Grid) -> Vec<RgbImage> {
    let (width, height) = grid.picture_size();
    let resized;
    let picture = if picture.dimensions() == (width, height) {
        picture
    } else {
        resized = image::imageops::resize(
            picture,
            width,
            height,
            image::imageops::FilterType::Triangle,
        );
        &resized
    };
    let px = grid.key_pixels;
    (0..u32::from(grid.keys()))
        .map(|key| {
            let (column, row) = (key % u32::from(grid.columns), key / u32::from(grid.columns));
            image::imageops::crop_imm(picture, column * px, row * px, px, px).to_image()
        })
        .collect()
}

/// Whether a process name is Elgato's Stream Deck app: `StreamDeck.exe` on
/// Windows, `Stream Deck` on macOS. Its helpers (`streamdeck-mcp`) don't
/// count: they don't drive the deck.
///
/// ```
/// use raptaboard_deck::is_elgato_app;
/// assert!(is_elgato_app("StreamDeck.exe"));
/// assert!(is_elgato_app("Stream Deck"));
/// assert!(!is_elgato_app("streamdeck-mcp.exe"));
/// ```
pub fn is_elgato_app(process: &str) -> bool {
    let name = process.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    name == "streamdeck" || name == "stream deck"
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use image::Rgb;

    #[test]
    fn every_model_has_a_grid_that_fits_its_keys() {
        for (kind, keys, px) in [
            (Kind::Original, 15, 72),
            (Kind::OriginalV2, 15, 72),
            (Kind::Mk2, 15, 72),
            (Kind::Mini, 6, 80),
            (Kind::Xl, 32, 96),
            (Kind::Neo, 8, 96),
        ] {
            let grid = Grid::of(kind);
            assert_eq!(grid.keys(), keys, "{kind:?}");
            assert_eq!(grid.key_pixels, px, "{kind:?}");
        }
    }

    #[test]
    fn tiles_go_along_each_row_from_the_top_left() {
        let grid = Grid::of(Kind::Mk2);
        // Each key's square a color of its own: red is the column, green the row.
        let picture = RgbImage::from_fn(360, 216, |x, y| Rgb([(x / 72) as u8, (y / 72) as u8, 0]));
        let keys = tiles(&picture, grid);
        assert_eq!(keys.len(), 15);
        for (key, tile) in keys.iter().enumerate() {
            let expected = Rgb([(key % 5) as u8, (key / 5) as u8, 0]);
            assert!(tile.pixels().all(|p| *p == expected), "key {key}");
        }
    }

    #[test]
    fn a_picture_of_another_size_is_stretched_to_the_deck() {
        let grid = Grid::of(Kind::Mini);
        let keys = tiles(&RgbImage::from_pixel(10, 10, Rgb([0, 0, 200])), grid);
        assert_eq!(keys.len(), 6);
        assert!(keys.iter().all(|k| k.dimensions() == (80, 80)));
        assert_eq!(keys[5].get_pixel(40, 40), &Rgb([0, 0, 200]));
    }

    #[test]
    fn only_elgatos_app_counts_as_elgatos_app() {
        for name in [
            "StreamDeck.exe",
            "streamdeck.EXE",
            "Stream Deck",
            "StreamDeck",
        ] {
            assert!(is_elgato_app(name), "{name}");
        }
        for name in ["streamdeck-mcp.exe", "raptaboard", "Stream Deck Helper", ""] {
            assert!(!is_elgato_app(name), "{name}");
        }
    }
}
