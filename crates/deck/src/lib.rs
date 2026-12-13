//! Elgato Stream Deck support for raptaboard: finding the decks plugged in,
//! sending pictures to their keys, and reading key presses, over USB with
//! no Elgato software (`docs/streamdeck.md`).
//!
//! This is the start of the spike (`docs/streamdeck.md` "Spike"): just
//! enough to find a deck and describe it. `examples/probe.rs` uses it to
//! measure a real deck. The deck thread, Deck tabs and key actions come
//! later.

pub use elgato_streamdeck::info::Kind;
pub use elgato_streamdeck::{DeviceStateUpdate, StreamDeck, StreamDeckError};
/// The USB connection [`find`] returns, for [`StreamDeck::connect`].
pub use hidapi::HidApi;

/// A Stream Deck that's plugged in: its model and serial number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Which model it is, like `Kind::Mk2` (15 keys).
    pub kind: Kind,
    /// Its serial number, which tells two decks of the same model apart.
    pub serial: String,
}

/// The decks plugged in now, and a connection to USB for opening them.
///
/// Elgato's Stream Deck app holds a deck while it runs; quit it before
/// opening the deck here.
pub fn find() -> Result<(HidApi, Vec<Found>), StreamDeckError> {
    let hid = elgato_streamdeck::new_hidapi().map_err(StreamDeckError::HidError)?;
    let found = listed(&hid);
    Ok((hid, found))
}

/// The decks plugged in now, looking again: for noticing a deck plugged in
/// after [`find`].
pub fn rescan(hid: &mut HidApi) -> Result<Vec<Found>, StreamDeckError> {
    elgato_streamdeck::refresh_device_list(hid).map_err(StreamDeckError::HidError)?;
    Ok(listed(hid))
}

fn listed(hid: &HidApi) -> Vec<Found> {
    elgato_streamdeck::list_devices(hid)
        .into_iter()
        .map(|(kind, serial)| Found { kind, serial })
        .collect()
}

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
}
