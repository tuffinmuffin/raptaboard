//! The real [`Usb`] and [`Device`]: Stream Decks over `hidapi`, through the
//! `elgato-streamdeck` crate. Kept thin, as it can only be tried with a deck
//! plugged in (`examples/probe.rs` and `examples/watch.rs` do that).

use std::sync::Arc;
use std::time::Duration;

use elgato_streamdeck::{DeviceStateUpdate, StreamDeck};
use hidapi::HidApi;
use image::{DynamicImage, RgbImage};

use crate::device::{Device, Found, Gone, Press, Usb};

/// Stream Decks on this computer's USB.
pub struct HidUsb {
    hid: HidApi,
    system: sysinfo::System,
}

impl HidUsb {
    /// Opens USB (hidapi). Fails only if the system's HID library can't
    /// start.
    pub fn new() -> Result<HidUsb, Gone> {
        let hid = elgato_streamdeck::new_hidapi().map_err(|e| Gone(e.to_string()))?;
        Ok(HidUsb {
            hid,
            system: sysinfo::System::new().map_err(|e| Gone(e.to_string()))?,
        })
    }
}

impl Usb for HidUsb {
    fn scan(&mut self) -> Vec<Found> {
        if elgato_streamdeck::refresh_device_list(&mut self.hid).is_err() {
            return Vec::new();
        }
        elgato_streamdeck::list_devices(&self.hid)
            .into_iter()
            .map(|(kind, serial)| Found { kind, serial })
            .collect()
    }

    fn open(&mut self, deck: &Found) -> Result<Box<dyn Device>, Gone> {
        let opened = StreamDeck::connect(&self.hid, deck.kind, &deck.serial)
            .map_err(|e| Gone(e.to_string()))?;
        // `get_reader` wants an Arc. StreamDeck isn't Sync, so it stays on
        // the deck thread, which owns this.
        #[allow(clippy::arc_with_non_send_sync)]
        let opened = Arc::new(opened);
        let reader = opened.get_reader();
        Ok(Box::new(HidDevice {
            deck: opened,
            reader,
        }))
    }

    fn elgato_running(&mut self) -> bool {
        self.system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        self.system
            .processes()
            .values()
            .any(|p| crate::is_elgato_app(&p.name().to_string_lossy()))
    }
}

/// An open deck over hidapi.
struct HidDevice {
    deck: Arc<StreamDeck>,
    reader: Arc<elgato_streamdeck::DeviceStateReader>,
}

fn gone(e: impl std::fmt::Display) -> Gone {
    Gone(e.to_string())
}

impl Device for HidDevice {
    fn set_key(&mut self, key: u8, picture: &RgbImage) -> Result<(), Gone> {
        self.deck
            .set_button_image(key, DynamicImage::ImageRgb8(picture.clone()))
            .map_err(gone)
    }

    fn flush(&mut self) -> Result<(), Gone> {
        self.deck.flush().map_err(gone)
    }

    fn read(&mut self, timeout: Duration) -> Result<Vec<Press>, Gone> {
        let updates = self.reader.read(Some(timeout)).map_err(gone)?;
        Ok(updates
            .into_iter()
            .filter_map(|u| match u {
                DeviceStateUpdate::ButtonDown(key) => Some(Press::Down(key)),
                DeviceStateUpdate::ButtonUp(key) => Some(Press::Up(key)),
                _ => None,
            })
            .collect())
    }

    fn set_brightness(&mut self, percent: u8) -> Result<(), Gone> {
        self.deck.set_brightness(percent.min(100)).map_err(gone)
    }

    fn clear(&mut self) -> Result<(), Gone> {
        self.deck.clear_all_button_images().map_err(gone)?;
        self.deck.flush().map_err(gone)
    }

    fn firmware(&mut self) -> String {
        self.deck.firmware_version().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use image::Rgb;

    #[test]
    fn usb_opens_and_scans_with_or_without_a_deck() {
        let mut usb = HidUsb::new().expect("the system's HID library starts");
        // Whatever is plugged in, scanning twice gives the same decks and
        // checking for Elgato's app doesn't fail.
        let first = usb.scan();
        assert_eq!(usb.scan(), first);
        let _ = usb.elgato_running();
    }

    /// Run with a deck plugged in and Elgato's app quit:
    /// `cargo test -p raptaboard-deck -- --ignored real_deck`
    #[test]
    #[ignore = "needs a Stream Deck plugged in"]
    fn a_real_deck_takes_pictures_and_reads() {
        let mut usb = HidUsb::new().unwrap();
        assert!(!usb.elgato_running(), "quit Elgato's app first");
        let found = usb.scan().into_iter().next().expect("a deck plugged in");
        let mut deck = usb.open(&found).unwrap();
        assert!(!deck.firmware().is_empty());
        deck.set_brightness(50).unwrap();
        let px = crate::Grid::of(found.kind).key_pixels;
        deck.set_key(0, &RgbImage::from_pixel(px, px, Rgb([0, 200, 0])))
            .unwrap();
        deck.flush().unwrap();
        // No one is pressing: an empty read after the timeout.
        assert_eq!(deck.read(Duration::from_millis(50)).unwrap(), []);
        deck.clear().unwrap();
    }
}
