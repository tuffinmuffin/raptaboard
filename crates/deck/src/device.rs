//! What the deck thread ([`crate::Deck`]) needs from USB, as traits: finding
//! decks ([`Usb`]) and using an open one ([`Device`]). [`crate::hid`] is the
//! real one, over `hidapi`; tests use a fake, so the thread is tested
//! without a deck plugged in.

use std::time::Duration;

use image::RgbImage;

use crate::Kind;

/// A Stream Deck that's plugged in: its model and serial number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Which model it is, like `Kind::Mk2` (15 keys).
    pub kind: Kind,
    /// Its serial number, which tells two decks of the same model apart.
    pub serial: String,
}

/// A key going down or coming up, numbered from 0 at the top left along
/// each row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// The key went down.
    Down(u8),
    /// The key came up.
    Up(u8),
}

/// Why a deck couldn't be used any more: it was unplugged, or something
/// else went wrong talking to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone(pub String);

/// Finding decks, and whether Elgato's Stream Deck app is running.
pub trait Usb {
    /// The decks plugged in now.
    fn scan(&mut self) -> Vec<Found>;
    /// Opens a deck [`scan`](Self::scan) found.
    fn open(&mut self, deck: &Found) -> Result<Box<dyn Device>, Gone>;
    /// Whether Elgato's Stream Deck app is running. It drives the deck too
    /// (on Windows both can open it), so raptaboard leaves the deck alone
    /// while it runs.
    fn elgato_running(&mut self) -> bool;
}

/// An open deck.
pub trait Device {
    /// Sets one key's picture, its size the model's key size. Shown after
    /// [`flush`](Self::flush).
    fn set_key(&mut self, key: u8, picture: &RgbImage) -> Result<(), Gone>;
    /// Sends the pictures set since the last flush.
    fn flush(&mut self) -> Result<(), Gone>;
    /// Presses and releases, waiting up to `timeout` for the first.
    fn read(&mut self, timeout: Duration) -> Result<Vec<Press>, Gone>;
    /// The screen brightness, 0 to 100 percent.
    fn set_brightness(&mut self, percent: u8) -> Result<(), Gone>;
    /// Makes every key black.
    fn clear(&mut self) -> Result<(), Gone>;
    /// The deck's firmware version, like `1.02.000`, or empty if it won't
    /// say.
    fn firmware(&mut self) -> String;
}
