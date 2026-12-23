//! The deck thread: one thread owns the deck (a `StreamDeck` can't be
//! shared between threads), finds it when it's plugged in, notices when it
//! goes, sends it pictures (only the keys that changed), passes on presses,
//! and stays away while Elgato's Stream Deck app runs (`docs/streamdeck.md`
//! F1 to F3, F5).
//!
//! The UI talks to it through [`Deck`]: [`Deck::show`] hands it the whole
//! deck's picture, [`Deck::events`] gives what happened since the last
//! call, and [`Deck::status`] what's true now.
//!
//! Written by Claude.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::RgbImage;

use crate::Grid;
use crate::device::{Device, Found, Press, Usb};

/// Something that happened at the deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckEvent {
    /// A deck was found and opened. Its keys show the latest picture.
    Connected(Found),
    /// The open deck went away: unplugged, Elgato's app started, or an error
    /// (the text says which).
    Disconnected(String),
    /// A key went down or came up.
    Press(Press),
    /// Elgato's Stream Deck app started (`true`) or quit (`false`).
    ElgatoRunning(bool),
}

/// What's true at the deck now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// USB couldn't be opened at all; the text says why.
    Unavailable(String),
    /// No deck open: looking for one.
    Searching,
    /// Elgato's Stream Deck app is running, so the deck is left alone.
    ElgatoRunning,
    /// This deck is open.
    Connected(Found),
}

/// How often the deck thread does things. The defaults suit a real deck;
/// tests make them short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How often to look for a deck while none is open.
    pub scan_every: Duration,
    /// How often to check the open deck is still on USB's list (a platform
    /// might not report an unplug as a read error).
    pub listed_every: Duration,
    /// How often to check for Elgato's app.
    pub elgato_every: Duration,
    /// How long one read waits for presses; also how soon a new picture is
    /// sent while the deck is quiet.
    pub read_timeout: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            scan_every: Duration::from_millis(500),
            listed_every: Duration::from_secs(1),
            elgato_every: Duration::from_secs(2),
            read_timeout: Duration::from_millis(10),
        }
    }
}

/// The deck brightness until [`Deck::set_brightness`] says otherwise, percent.
pub const DEFAULT_BRIGHTNESS: u8 = 70;

enum Command {
    Show(RgbImage),
    Brightness(u8),
    Goodbye(Goodbye),
    /// Stop now; the sender is dropped once the keys show their last picture.
    Stop(Sender<()>),
}

/// Draws the picture left on a deck with these keys ([`Deck::set_goodbye`]).
type Goodbye = Box<dyn Fn(Grid) -> RgbImage + Send>;

/// The longest [`Stopper::stop`] waits for the deck, so a stuck one can't
/// keep a program from quitting.
const STOP_WITHIN: Duration = Duration::from_secs(1);

/// Stops a [`Deck`]'s thread from anywhere, for a program told to quit at
/// once (Ctrl+C) that won't drop its `Deck`: see [`Deck::stopper`].
#[derive(Clone)]
pub struct Stopper(Sender<Command>);

impl Stopper {
    /// Leaves the deck as dropping its [`Deck`] does, and returns when
    /// that's done, or after a second if the deck doesn't answer.
    pub fn stop(&self) {
        let (done, wait) = mpsc::channel();
        if self.0.send(Command::Stop(done)).is_ok() {
            let _ = wait.recv_timeout(STOP_WITHIN);
        }
    }
}

/// The deck thread's handle. Dropping it leaves the goodbye picture on the
/// deck's keys ([`Deck::set_goodbye`]; none: they're cleared) and stops the
/// thread.
pub struct Deck {
    commands: Option<Sender<Command>>,
    events: Receiver<DeckEvent>,
    status: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<()>>,
}

impl Deck {
    /// Starts the deck thread on this computer's USB.
    pub fn start(wake: impl Fn() + Send + 'static) -> Deck {
        Deck::start_with(
            || crate::hid::HidUsb::new().map(|usb| Box::new(usb) as Box<dyn Usb>),
            Timing::default(),
            wake,
        )
    }

    /// Starts the deck thread on the USB `make_usb` opens (on the thread
    /// itself), with its own timing. `wake` is called after each event, so
    /// a window can redraw.
    pub fn start_with(
        make_usb: impl FnOnce() -> Result<Box<dyn Usb>, crate::Gone> + Send + 'static,
        timing: Timing,
        wake: impl Fn() + Send + 'static,
    ) -> Deck {
        let (commands, commands_in) = mpsc::channel();
        let (events_out, events) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::Searching));
        let shared = Arc::clone(&status);
        let thread = std::thread::Builder::new()
            .name("raptaboard-deck".into())
            .spawn(move || {
                let usb = match make_usb() {
                    Ok(usb) => usb,
                    Err(e) => {
                        *shared.lock().unwrap() = Status::Unavailable(e.0);
                        wake();
                        // Nothing to do; wait to be stopped.
                        while !matches!(commands_in.recv(), Ok(Command::Stop(_)) | Err(_)) {}
                        return;
                    }
                };
                Worker {
                    usb,
                    timing,
                    commands: commands_in,
                    events: events_out,
                    status: shared,
                    wake: Box::new(wake),
                    open: None,
                    picture: None,
                    sent: Vec::new(),
                    brightness: DEFAULT_BRIGHTNESS,
                    elgato: false,
                    goodbye: None,
                }
                .run();
            })
            .expect("start the deck thread");
        Deck {
            commands: Some(commands),
            events,
            status,
            thread: Some(thread),
        }
    }

    /// Shows `picture` on the deck: the whole deck, keys side by side with no
    /// gaps (5 × 72 by 3 × 72 pixels on an MK.2). Only keys whose part
    /// changed are sent. A newer picture replaces one not yet sent.
    pub fn show(&self, picture: RgbImage) {
        self.send(Command::Show(picture));
    }

    /// Sets the deck's brightness, 0 to 100 percent (kept for decks plugged
    /// in later).
    pub fn set_brightness(&self, percent: u8) {
        self.send(Command::Brightness(percent.min(100)));
    }

    /// Sets the picture left on the deck when raptaboard is done with it: a
    /// deck keeps showing its last picture for as long as it has power.
    /// `draw` makes it for the open deck's keys, on the deck thread.
    pub fn set_goodbye(&self, draw: impl Fn(Grid) -> RgbImage + Send + 'static) {
        self.send(Command::Goodbye(Box::new(draw)));
    }

    /// A way to stop the deck thread without this handle.
    pub fn stopper(&self) -> Option<Stopper> {
        self.commands.clone().map(Stopper)
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }

    /// What happened since the last call, oldest first.
    pub fn events(&self) -> Vec<DeckEvent> {
        self.events.try_iter().collect()
    }

    /// What's true at the deck now.
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
}

impl Drop for Deck {
    fn drop(&mut self) {
        // A Stopper may keep the channel open, so the thread is told.
        let (done, _) = mpsc::channel();
        self.send(Command::Stop(done));
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The deck thread's state.
struct Worker {
    usb: Box<dyn Usb>,
    timing: Timing,
    commands: Receiver<Command>,
    events: Sender<DeckEvent>,
    status: Arc<Mutex<Status>>,
    wake: Box<dyn Fn() + Send>,
    /// The open deck, its details and its key grid.
    open: Option<(Box<dyn Device>, Found, Grid)>,
    /// The newest picture asked for.
    picture: Option<RgbImage>,
    /// What each key of the open deck shows now (`None`: not sent yet).
    sent: Vec<Option<RgbImage>>,
    brightness: u8,
    elgato: bool,
    /// Draws the picture to leave on the deck.
    goodbye: Option<Goodbye>,
}

impl Worker {
    fn run(mut self) {
        let now = Instant::now();
        let mut next_scan = now;
        let mut next_listed = now + self.timing.listed_every;
        let mut next_elgato = now;
        // Whoever asked it to stop: told by dropping these, at the end.
        let mut stopping = Vec::new();
        loop {
            // Commands: wait for one while no deck is open, so the thread
            // sleeps; with a deck open, reading it does the waiting.
            let first = if self.open.is_none() {
                match self.commands.recv_timeout(self.timing.read_timeout) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                None
            };
            let mut stop = false;
            let more = std::iter::from_fn(|| match self.commands.try_recv() {
                Ok(command) => Some(command),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    stop = true;
                    None
                }
            });
            let commands: Vec<Command> = first.into_iter().chain(more).collect();
            for command in commands {
                match command {
                    Command::Stop(done) => {
                        stopping.push(done);
                        stop = true;
                    }
                    command => self.apply(command),
                }
            }
            if stop {
                break;
            }

            let now = Instant::now();
            if now >= next_elgato {
                next_elgato = now + self.timing.elgato_every;
                self.check_elgato();
            }
            if self.open.is_none() {
                if !self.elgato && now >= next_scan {
                    next_scan = now + self.timing.scan_every;
                    self.try_open();
                }
                continue;
            }
            if now >= next_listed {
                next_listed = now + self.timing.listed_every;
                self.check_listed();
            }
            self.send_picture();
            self.read();
        }
        self.leave();
    }

    /// The last thing the deck is sent: the goodbye picture, or cleared keys.
    fn leave(&mut self) {
        let Some((device, _, grid)) = &mut self.open else {
            return;
        };
        if let Some(goodbye) = &self.goodbye {
            self.picture = Some(goodbye(*grid));
            self.send_picture();
        } else {
            let _ = device.clear();
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Show(picture) => self.picture = Some(picture),
            Command::Goodbye(draw) => self.goodbye = Some(draw),
            // Handled by `run`.
            Command::Stop(_) => {}
            Command::Brightness(percent) => {
                self.brightness = percent;
                if let Some((device, _, _)) = &mut self.open
                    && let Err(e) = device.set_brightness(percent)
                {
                    self.lost(e.0);
                }
            }
        }
    }

    fn emit(&self, event: DeckEvent) {
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn set_status(&self, status: Status) {
        *self.status.lock().unwrap() = status;
    }

    fn check_elgato(&mut self) {
        let running = self.usb.elgato_running();
        if running == self.elgato {
            return;
        }
        self.elgato = running;
        if running {
            if self.open.is_some() {
                // Let go without clearing: Elgato's app draws its own keys.
                self.open = None;
                self.emit(DeckEvent::Disconnected(
                    "Elgato's Stream Deck app started".into(),
                ));
            }
            self.set_status(Status::ElgatoRunning);
        } else {
            self.set_status(Status::Searching);
        }
        self.emit(DeckEvent::ElgatoRunning(running));
    }

    fn try_open(&mut self) {
        let Some(found) = self.usb.scan().into_iter().next() else {
            return;
        };
        let Ok(mut device) = self.usb.open(&found) else {
            return; // tried again at the next scan
        };
        if device.set_brightness(self.brightness).is_err() {
            return; // gone already; tried again at the next scan
        }
        let grid = Grid::of(found.kind);
        self.sent = vec![None; grid.keys() as usize];
        self.open = Some((device, found.clone(), grid));
        self.set_status(Status::Connected(found.clone()));
        self.emit(DeckEvent::Connected(found));
    }

    fn check_listed(&mut self) {
        let Some((_, found, _)) = &self.open else {
            return;
        };
        let serial = found.serial.clone();
        if !self.usb.scan().iter().any(|f| f.serial == serial) {
            self.lost("unplugged".into());
        }
    }

    /// Sends the keys whose part of the newest picture differs from what
    /// they show.
    fn send_picture(&mut self) {
        let (Some(picture), Some((device, _, grid))) = (&self.picture, &mut self.open) else {
            return;
        };
        let tiles = crate::tiles(picture, *grid);
        let mut changed = false;
        let mut failed = None;
        for (key, tile) in tiles.into_iter().enumerate() {
            if self.sent[key].as_ref() == Some(&tile) {
                continue;
            }
            if let Err(e) = device.set_key(key as u8, &tile) {
                failed = Some(e);
                break;
            }
            self.sent[key] = Some(tile);
            changed = true;
        }
        if failed.is_none() && changed {
            failed = device.flush().err();
        }
        if let Some(e) = failed {
            self.lost(e.0);
        }
    }

    fn read(&mut self) {
        let Some((device, _, _)) = &mut self.open else {
            return;
        };
        match device.read(self.timing.read_timeout) {
            Ok(presses) => {
                for press in presses {
                    self.emit(DeckEvent::Press(press));
                }
            }
            Err(e) => self.lost(e.0),
        }
    }

    fn lost(&mut self, why: String) {
        self.open = None;
        self.sent.clear();
        self.set_status(if self.elgato {
            Status::ElgatoRunning
        } else {
            Status::Searching
        });
        self.emit(DeckEvent::Disconnected(why));
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::Kind;
    use crate::device::Gone;
    use crate::fake::{Fake, FakeUsb, SERIAL, Shared};
    use image::Rgb;

    /// Short times, so a test takes milliseconds.
    const FAST: Timing = Timing {
        scan_every: Duration::from_millis(5),
        listed_every: Duration::from_millis(10),
        elgato_every: Duration::from_millis(5),
        read_timeout: Duration::from_millis(1),
    };

    fn start(plugged: bool) -> (Deck, Shared) {
        let fake = Fake::shared(plugged);
        let deck = Deck::start_with(FakeUsb::opener(&fake), FAST, || {});
        (deck, fake)
    }

    /// Waits up to 2 s for `done` to hold, collecting events meanwhile.
    fn wait(deck: &Deck, events: &mut Vec<DeckEvent>, done: impl Fn(&[DeckEvent]) -> bool) {
        let start = Instant::now();
        loop {
            events.extend(deck.events());
            if done(events) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "timed out; events so far: {events:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_for(deck: &Deck, wanted: DeckEvent) -> Vec<DeckEvent> {
        let mut events = Vec::new();
        wait(deck, &mut events, |e| e.contains(&wanted));
        events
    }

    /// Waits until the fake holds `check`.
    fn wait_fake(fake: &Shared, check: impl Fn(&Fake) -> bool) {
        let start = Instant::now();
        while !check(&fake.lock().unwrap()) {
            assert!(start.elapsed() < Duration::from_secs(2), "timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn connected() -> DeckEvent {
        DeckEvent::Connected(Found {
            kind: Kind::Mk2,
            serial: SERIAL.into(),
        })
    }

    /// The MK.2's whole picture: one color everywhere, with key `odd` (if
    /// any) another.
    fn picture(color: [u8; 3], odd: Option<(u8, [u8; 3])>) -> RgbImage {
        RgbImage::from_fn(360, 216, |x, y| {
            let key = (y / 72 * 5 + x / 72) as u8;
            match odd {
                Some((k, c)) if k == key => Rgb(c),
                _ => Rgb(color),
            }
        })
    }

    #[test]
    fn a_deck_plugged_in_is_opened_at_the_set_brightness() {
        let (deck, fake) = start(true);
        assert_eq!(wait_for(&deck, connected()), [connected()]);
        assert_eq!(
            deck.status(),
            Status::Connected(Found {
                kind: Kind::Mk2,
                serial: SERIAL.into()
            })
        );
        assert_eq!(fake.lock().unwrap().brightness, Some(DEFAULT_BRIGHTNESS));
        deck.set_brightness(150);
        wait_fake(&fake, |f| f.brightness == Some(100));
    }

    #[test]
    fn only_keys_that_change_are_sent() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        deck.show(picture([10, 10, 10], None));
        wait_fake(&fake, |f| f.shown.iter().all(Option::is_some));
        assert_eq!(
            fake.lock().unwrap().set_log.len(),
            15,
            "all keys the first time"
        );

        fake.lock().unwrap().set_log.clear();
        deck.show(picture([10, 10, 10], Some((7, [200, 0, 0]))));
        wait_fake(&fake, |f| !f.set_log.is_empty());
        std::thread::sleep(Duration::from_millis(20));
        let fake = fake.lock().unwrap();
        assert_eq!(fake.set_log, [7], "only the key that changed");
        assert_eq!(
            fake.shown[7].as_ref().unwrap().get_pixel(0, 0),
            &Rgb([200, 0, 0])
        );
    }

    #[test]
    fn presses_are_passed_on_in_order() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        fake.lock().unwrap().presses.extend([
            Press::Down(3),
            Press::Down(4),
            Press::Up(3),
            Press::Up(4),
        ]);
        let mut events = Vec::new();
        wait(&deck, &mut events, |e| e.len() >= 4);
        assert_eq!(
            events,
            [Press::Down(3), Press::Down(4), Press::Up(3), Press::Up(4)].map(DeckEvent::Press)
        );
    }

    #[test]
    fn an_unplugged_deck_is_found_again_and_shows_the_picture_again() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        deck.show(picture([0, 90, 0], None));
        wait_fake(&fake, |f| f.shown.iter().all(Option::is_some));

        fake.lock().unwrap().plugged = false;
        let events = wait_for(&deck, DeckEvent::Disconnected("unplugged".into()));
        assert!(!events.contains(&connected()));
        assert_eq!(deck.status(), Status::Searching);

        fake.lock().unwrap().plugged = true;
        wait_for(&deck, connected());
        // Every key is sent again, without a new picture being asked for.
        wait_fake(&fake, |f| {
            f.opened == 2 && f.shown.iter().all(Option::is_some)
        });
    }

    #[test]
    fn an_unplug_seen_only_in_the_usb_list_still_counts() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        // Reads keep working (as if the platform didn't report an error),
        // but the deck is gone from USB's list.
        {
            let mut f = fake.lock().unwrap();
            f.plugged = false;
        }
        wait_for(&deck, DeckEvent::Disconnected("unplugged".into()));
    }

    #[test]
    fn a_read_error_counts_as_unplugged() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        fake.lock().unwrap().fail_reads = true;
        wait_for(&deck, DeckEvent::Disconnected("unplugged".into()));
        fake.lock().unwrap().fail_reads = false;
        wait_for(&deck, connected());
    }

    #[test]
    fn a_deck_that_wont_open_is_tried_again() {
        let fake_refusing = {
            let (deck, fake) = start(false);
            {
                let mut f = fake.lock().unwrap();
                f.plugged = true;
                f.refuse_open = true;
            }
            std::thread::sleep(Duration::from_millis(30));
            assert!(deck.events().is_empty());
            assert_eq!(deck.status(), Status::Searching);
            fake.lock().unwrap().refuse_open = false;
            wait_for(&deck, connected());
            fake
        };
        assert_eq!(fake_refusing.lock().unwrap().opened, 1);
    }

    #[test]
    fn the_deck_is_left_alone_while_elgatos_app_runs() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        fake.lock().unwrap().elgato = true;
        let events = wait_for(&deck, DeckEvent::ElgatoRunning(true));
        assert!(events.contains(&DeckEvent::Disconnected(
            "Elgato's Stream Deck app started".into()
        )));
        assert_eq!(deck.status(), Status::ElgatoRunning);
        // Not cleared (Elgato's app draws its keys), and not opened again.
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(fake.lock().unwrap().cleared, 0);
        assert_eq!(fake.lock().unwrap().opened, 1);

        fake.lock().unwrap().elgato = false;
        let events = wait_for(&deck, connected());
        assert!(events.contains(&DeckEvent::ElgatoRunning(false)));
        assert_eq!(fake.lock().unwrap().opened, 2);
    }

    #[test]
    fn elgatos_app_already_running_keeps_the_deck_closed() {
        let fake: Shared = Arc::new(Mutex::new(Fake {
            plugged: true,
            elgato: true,
            ..Default::default()
        }));
        let deck = Deck::start_with(FakeUsb::opener(&fake), FAST, || {});
        wait_for(&deck, DeckEvent::ElgatoRunning(true));
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(fake.lock().unwrap().opened, 0);
        assert_eq!(deck.status(), Status::ElgatoRunning);
    }

    #[test]
    fn stopping_clears_the_keys() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        deck.show(picture([50, 50, 50], None));
        wait_fake(&fake, |f| f.shown.iter().all(Option::is_some));
        drop(deck);
        let fake = fake.lock().unwrap();
        assert_eq!(fake.cleared, 1);
        assert!(fake.shown.iter().all(Option::is_none));
    }

    /// Whether every key of the fake is `color`.
    fn all(fake: &Fake, color: [u8; 3]) -> bool {
        let is =
            |k: &Option<RgbImage>| k.as_ref().is_some_and(|k| *k.get_pixel(5, 5) == Rgb(color));
        fake.shown.iter().all(is)
    }

    #[test]
    fn stopping_leaves_the_goodbye_picture() {
        let (deck, fake) = start(true);
        deck.set_goodbye(|grid| {
            let (w, h) = grid.picture_size();
            RgbImage::from_pixel(w, h, Rgb([1, 2, 3]))
        });
        wait_for(&deck, connected());
        deck.show(picture([50, 50, 50], None));
        wait_fake(&fake, |f| all(f, [50, 50, 50]));
        drop(deck);
        let fake = fake.lock().unwrap();
        assert!(all(&fake, [1, 2, 3]));
        assert_eq!(fake.cleared, 0);
    }

    #[test]
    fn a_stopper_leaves_the_goodbye_picture_with_the_deck_still_held() {
        let (deck, fake) = start(true);
        deck.set_goodbye(|_| picture([1, 2, 3], None));
        let stopper = deck.stopper().unwrap();
        wait_for(&deck, connected());
        deck.show(picture([50, 50, 50], None));
        wait_fake(&fake, |f| all(f, [50, 50, 50]));
        stopper.stop();
        // Done when it returns, and a picture sent later isn't shown.
        assert!(all(&fake.lock().unwrap(), [1, 2, 3]));
        deck.show(picture([50, 50, 50], None));
        // Stopping again returns at once, and so does dropping the deck.
        let start = Instant::now();
        stopper.stop();
        drop(deck);
        assert!(start.elapsed() < STOP_WITHIN);
        assert!(all(&fake.lock().unwrap(), [1, 2, 3]));
    }

    #[test]
    fn dropping_the_deck_stops_it_though_a_stopper_is_kept() {
        let (deck, fake) = start(true);
        let stopper = deck.stopper().unwrap();
        wait_for(&deck, connected());
        drop(deck);
        assert_eq!(fake.lock().unwrap().cleared, 1);
        stopper.stop();
        // And with no USB, where there's no deck to leave.
        let deck = Deck::start_with(|| Err(Gone("no HID library".into())), FAST, || {});
        let stopper = deck.stopper().unwrap();
        drop(deck);
        stopper.stop();
    }

    #[test]
    fn no_usb_says_why_and_stops_cleanly() {
        let woken = Arc::new(Mutex::new(0));
        let count = Arc::clone(&woken);
        let deck = Deck::start_with(
            || Err(Gone("no HID library".into())),
            FAST,
            move || *count.lock().unwrap() += 1,
        );
        let start = Instant::now();
        while deck.status() == Status::Searching {
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(deck.status(), Status::Unavailable("no HID library".into()));
        deck.show(picture([1, 2, 3], None)); // ignored, no panic
        drop(deck);
        assert_eq!(*woken.lock().unwrap(), 1);
    }

    #[test]
    fn each_event_wakes_the_window() {
        let woken = Arc::new(Mutex::new(0));
        let count = Arc::clone(&woken);
        let fake: Shared = Arc::new(Mutex::new(Fake {
            plugged: true,
            ..Default::default()
        }));
        let deck = Deck::start_with(FakeUsb::opener(&fake), FAST, move || {
            *count.lock().unwrap() += 1
        });
        wait_for(&deck, connected());
        fake.lock().unwrap().presses.push_back(Press::Down(0));
        wait_for(&deck, DeckEvent::Press(Press::Down(0)));
        assert_eq!(*woken.lock().unwrap(), 2);
    }

    #[test]
    fn a_picture_asked_for_before_a_deck_is_plugged_in_shows_when_it_is() {
        let (deck, fake) = start(false);
        deck.show(picture([0, 0, 120], None));
        std::thread::sleep(Duration::from_millis(20));
        fake.lock().unwrap().plugged = true;
        wait_for(&deck, connected());
        wait_fake(&fake, |f| {
            f.shown.iter().all(|k| {
                k.as_ref()
                    .is_some_and(|p| p.get_pixel(0, 0) == &Rgb([0, 0, 120]))
            })
        });
    }

    #[test]
    fn a_deck_failing_while_sending_is_dropped_and_opened_again() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        fake.lock().unwrap().fail_writes = true;
        deck.show(picture([90, 0, 0], None));
        wait_for(&deck, DeckEvent::Disconnected("write failed".into()));
        // While writes fail, opening fails too (setting the brightness).
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(deck.status(), Status::Searching);
        fake.lock().unwrap().fail_writes = false;
        wait_for(&deck, connected());
        wait_fake(&fake, |f| f.shown.iter().all(Option::is_some));
    }

    #[test]
    fn a_brightness_that_cant_be_set_drops_the_deck() {
        let (deck, fake) = start(true);
        wait_for(&deck, connected());
        fake.lock().unwrap().fail_writes = true;
        deck.set_brightness(30);
        wait_for(&deck, DeckEvent::Disconnected("write failed".into()));
        fake.lock().unwrap().fail_writes = false;
        wait_for(&deck, connected());
        // The new brightness is kept for the deck when it's opened again.
        wait_fake(&fake, |f| f.brightness == Some(30));
    }

    #[test]
    fn the_default_timing_looks_twice_a_second() {
        let timing = Timing::default();
        assert_eq!(timing.scan_every, Duration::from_millis(500));
        assert!(timing.listed_every <= Duration::from_secs(1));
        assert!(timing.read_timeout <= Duration::from_millis(20));
    }
}
