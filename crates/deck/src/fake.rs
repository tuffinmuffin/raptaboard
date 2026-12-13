//! A pretend Stream Deck and USB for tests, here and in the app (with the
//! `fake` feature): a test plugs it in and out, presses keys, and looks at
//! what each key shows, with no deck attached.
//!
//! ```
//! use raptaboard_deck::fake::{Fake, FakeUsb};
//! use raptaboard_deck::{Deck, Timing};
//! let fake = Fake::shared(true);
//! let deck = Deck::start_with(FakeUsb::opener(&fake), Timing::default(), || {});
//! # drop(deck);
//! ```
//!
//! Written by Claude.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use image::RgbImage;

use crate::device::{Device, Found, Gone, Press, Usb};
use crate::{Grid, Kind};

/// What the fake deck and fake USB share with the test.
#[derive(Debug)]
pub struct Fake {
    /// Which model it pretends to be.
    pub kind: Kind,
    /// Whether it's plugged in.
    pub plugged: bool,
    /// Whether Elgato's app pretends to run.
    pub elgato: bool,
    /// Presses the deck will report.
    pub presses: VecDeque<Press>,
    /// What each key shows (after a flush).
    pub shown: Vec<Option<RgbImage>>,
    /// Pictures set and not yet flushed.
    pub pending: Vec<(u8, RgbImage)>,
    /// Every key set, in order, across the whole test.
    pub set_log: Vec<u8>,
    /// The brightness last set, percent.
    pub brightness: Option<u8>,
    /// How many times it was opened.
    pub opened: usize,
    /// How many times its keys were cleared.
    pub cleared: usize,
    /// Opening fails while this is set.
    pub refuse_open: bool,
    /// A read fails (as a real one does when unplugged) while set.
    pub fail_reads: bool,
    /// Setting a key's picture or the brightness fails while set.
    pub fail_writes: bool,
}

impl Default for Fake {
    fn default() -> Fake {
        Fake {
            kind: Kind::Mk2,
            plugged: false,
            elgato: false,
            presses: VecDeque::new(),
            shown: Vec::new(),
            pending: Vec::new(),
            set_log: Vec::new(),
            brightness: None,
            opened: 0,
            cleared: 0,
            refuse_open: false,
            fail_reads: false,
            fail_writes: false,
        }
    }
}

/// A [`Fake`] shared between the test and the deck thread.
pub type Shared = Arc<Mutex<Fake>>;

/// The fake deck's serial number.
pub const SERIAL: &str = "FAKE01";

impl Fake {
    /// A fake MK.2, plugged in or not, to share.
    pub fn shared(plugged: bool) -> Shared {
        Arc::new(Mutex::new(Fake {
            plugged,
            ..Fake::default()
        }))
    }

    /// The keys' count for its model.
    fn keys(&self) -> usize {
        usize::from(Grid::of(self.kind).keys())
    }
}

/// Fake USB: finds the fake deck while it's plugged in.
pub struct FakeUsb(Shared);

impl FakeUsb {
    /// What [`crate::Deck::start_with`] opens USB with: USB with `fake` on it.
    pub fn opener(fake: &Shared) -> impl FnOnce() -> Result<Box<dyn Usb>, Gone> + Send + 'static {
        let fake = Arc::clone(fake);
        move || Ok(Box::new(FakeUsb(fake)) as Box<dyn Usb>)
    }
}

struct FakeDevice(Shared);

impl Usb for FakeUsb {
    fn scan(&mut self) -> Vec<Found> {
        let fake = self.0.lock().unwrap();
        if fake.plugged {
            vec![Found {
                kind: fake.kind,
                serial: SERIAL.into(),
            }]
        } else {
            Vec::new()
        }
    }

    fn open(&mut self, _: &Found) -> Result<Box<dyn Device>, Gone> {
        let mut fake = self.0.lock().unwrap();
        if fake.refuse_open || !fake.plugged {
            return Err(Gone("can't open".into()));
        }
        fake.opened += 1;
        fake.shown = vec![None; fake.keys()];
        Ok(Box::new(FakeDevice(Arc::clone(&self.0))))
    }

    fn elgato_running(&mut self) -> bool {
        self.0.lock().unwrap().elgato
    }
}

impl FakeDevice {
    fn check(&self) -> Result<MutexGuard<'_, Fake>, Gone> {
        let fake = self.0.lock().unwrap();
        if fake.plugged && !fake.fail_reads {
            Ok(fake)
        } else {
            Err(Gone("unplugged".into()))
        }
    }
}

impl Device for FakeDevice {
    fn set_key(&mut self, key: u8, picture: &RgbImage) -> Result<(), Gone> {
        let mut fake = self.check()?;
        if fake.fail_writes {
            return Err(Gone("write failed".into()));
        }
        fake.pending.push((key, picture.clone()));
        fake.set_log.push(key);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Gone> {
        let mut fake = self.check()?;
        for (key, picture) in std::mem::take(&mut fake.pending) {
            fake.shown[key as usize] = Some(picture);
        }
        Ok(())
    }

    fn read(&mut self, timeout: Duration) -> Result<Vec<Press>, Gone> {
        let presses: Vec<Press> = self.check()?.presses.drain(..).collect();
        if presses.is_empty() {
            std::thread::sleep(timeout);
        }
        Ok(presses)
    }

    fn set_brightness(&mut self, percent: u8) -> Result<(), Gone> {
        let mut fake = self.check()?;
        if fake.fail_writes {
            return Err(Gone("write failed".into()));
        }
        fake.brightness = Some(percent);
        Ok(())
    }

    fn clear(&mut self) -> Result<(), Gone> {
        let mut fake = self.check()?;
        fake.cleared += 1;
        fake.shown = vec![None; fake.keys()];
        Ok(())
    }

    fn firmware(&mut self) -> String {
        "1.00.000".into()
    }
}
