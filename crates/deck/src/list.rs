//! What's plugged in, for `raptaboard-cli deck` (`docs/streamdeck.md` F6):
//! each deck's model, keys, serial number and firmware, and whether Elgato's
//! Stream Deck app is running.
//!
//! Written by Claude.

use crate::device::{Found, Usb};
use crate::{Grid, Kind};

/// One deck plugged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its model and serial number.
    pub found: Found,
    /// Its keys.
    pub grid: Grid,
    /// Its firmware version, like `1.02.000`, or why it wasn't read.
    pub firmware: Result<String, String>,
}

/// The decks plugged in, and whether Elgato's app is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// Whether Elgato's Stream Deck app is running (raptaboard leaves the
    /// deck alone while it does).
    pub elgato_running: bool,
    /// The decks, in the order USB lists them.
    pub decks: Vec<Listed>,
}

/// Lists the decks on `usb`. Each is opened for a moment to read its
/// firmware, which changes nothing on it; not while Elgato's app runs, to
/// leave the deck to it.
///
/// ```
/// use raptaboard_deck::hid::HidUsb;
/// use raptaboard_deck::list::list;
/// if let Ok(mut usb) = HidUsb::new() {
///     println!("{}", list(&mut usb).report());
/// }
/// ```
pub fn list(usb: &mut dyn Usb) -> Listing {
    let elgato_running = usb.elgato_running();
    let decks = usb
        .scan()
        .into_iter()
        .map(|found| {
            let firmware = if elgato_running {
                Err("not read while Elgato's Stream Deck app runs".to_owned())
            } else {
                match usb.open(&found) {
                    Ok(mut device) => {
                        let version = device.firmware();
                        if version.is_empty() {
                            Err("the deck didn't say".to_owned())
                        } else {
                            Ok(version)
                        }
                    }
                    Err(e) => Err(format!(
                        "couldn't open it ({}); is raptaboard using it?",
                        e.0
                    )),
                }
            };
            Listed {
                grid: Grid::of(found.kind),
                found,
                firmware,
            }
        })
        .collect();
    Listing {
        elgato_running,
        decks,
    }
}

/// A model's name as people know it, like "Stream Deck MK.2".
///
/// ```
/// use raptaboard_deck::Kind;
/// use raptaboard_deck::list::model_name;
/// assert_eq!(model_name(Kind::Xl), "Stream Deck XL");
/// ```
pub fn model_name(kind: Kind) -> String {
    match kind {
        Kind::Original => "Stream Deck (original)".into(),
        Kind::OriginalV2 => "Stream Deck (original, v2)".into(),
        Kind::Mk2 => "Stream Deck MK.2".into(),
        Kind::Mk2Scissor => "Stream Deck MK.2 (scissor keys)".into(),
        Kind::Mini => "Stream Deck Mini".into(),
        Kind::MiniMk2 => "Stream Deck Mini MK.2".into(),
        Kind::Xl => "Stream Deck XL".into(),
        Kind::XlV2 => "Stream Deck XL (v2)".into(),
        Kind::Neo => "Stream Deck Neo".into(),
        Kind::Plus => "Stream Deck +".into(),
        Kind::Pedal => "Stream Deck Pedal".into(),
        other => format!("Stream Deck ({other:?})"),
    }
}

impl Listing {
    /// The listing as lines for a terminal.
    ///
    /// ```
    /// use raptaboard_deck::list::Listing;
    /// let none = Listing { elgato_running: false, decks: vec![] };
    /// assert!(none.report().starts_with("No Stream Deck found"));
    /// ```
    pub fn report(&self) -> String {
        let mut out = String::new();
        if self.decks.is_empty() {
            out.push_str("No Stream Deck found. Is it plugged in?");
            if cfg!(target_os = "linux") {
                out.push_str(
                    " On Linux, raptaboard needs the udev rule install.sh offers \
                     (40-streamdeck.rules) to see it.",
                );
            }
            out.push('\n');
        }
        for d in &self.decks {
            let g = d.grid;
            out.push_str(&format!(
                "{}: {} keys ({} by {}, {} px), serial {}, firmware {}\n",
                model_name(d.found.kind),
                g.keys(),
                g.columns,
                g.rows,
                g.key_pixels,
                d.found.serial,
                match &d.firmware {
                    Ok(v) => v.clone(),
                    Err(why) => format!("unknown: {why}"),
                }
            ));
        }
        if self.elgato_running {
            out.push_str(
                "Elgato's Stream Deck app is running: raptaboard leaves the deck alone until \
                 it's quit.\n",
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::fake::{Fake, FakeUsb, SERIAL};

    #[test]
    fn a_plugged_in_deck_is_listed_with_its_keys_and_firmware() {
        let fake = Fake::shared(true);
        let mut usb = FakeUsb::opener(&fake)().unwrap();
        let listing = list(usb.as_mut());
        assert_eq!(listing.decks.len(), 1);
        assert_eq!(listing.decks[0].firmware, Ok("1.00.000".into()));
        assert_eq!(
            listing.report(),
            format!(
                "Stream Deck MK.2: 15 keys (5 by 3, 72 px), serial {SERIAL}, firmware 1.00.000\n"
            )
        );
    }

    #[test]
    fn firmware_isnt_read_while_elgatos_app_runs_or_the_deck_wont_open() {
        let fake = Fake::shared(true);
        fake.lock().unwrap().elgato = true;
        let mut usb = FakeUsb::opener(&fake)().unwrap();
        let listing = list(usb.as_mut());
        assert!(listing.decks[0].firmware.is_err());
        assert_eq!(fake.lock().unwrap().opened, 0, "left alone");
        assert!(
            listing
                .report()
                .contains("Elgato's Stream Deck app is running")
        );
        // Opening refused (another program has it).
        let mut f = fake.lock().unwrap();
        f.elgato = false;
        f.refuse_open = true;
        drop(f);
        let report = list(usb.as_mut()).report();
        assert!(
            report.contains("firmware unknown: couldn't open it"),
            "{report}"
        );
    }

    #[test]
    fn nothing_plugged_in_says_so() {
        let fake = Fake::shared(false);
        let mut usb = FakeUsb::opener(&fake)().unwrap();
        let listing = list(usb.as_mut());
        assert!(listing.decks.is_empty());
        assert!(listing.report().starts_with("No Stream Deck found"));
    }
}
