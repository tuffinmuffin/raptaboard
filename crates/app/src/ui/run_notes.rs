//! What the window tells the run's log (`crate::run_log`), for working out
//! later what led to a problem: the open tab, the messages in the bar, the
//! connection, the Stream Deck, and frames that took too long.
//!
//! Written by Claude.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Once};
use std::time::{Duration, Instant};

use raptaboard_deck::Status as DeckStatus;

use super::DashboardApp;
use crate::nt::ConnectionStatus;
use crate::run_log;

/// A frame longer than this is noted.
const SLOW: Duration = Duration::from_secs(1);
/// One that goes on this long is noted before it's over, as it may never be:
/// the window is frozen, and the user will close it by force.
const FROZEN: Duration = Duration::from_secs(5);

/// What was last noted, to note only changes.
#[derive(Default)]
pub(super) struct RunNotes {
    tab: String,
    status: String,
    connection: String,
    deck: String,
}

/// Notes `now` if it isn't what it was.
fn note_change(was: &mut String, now: String) {
    if *was != now {
        if !now.is_empty() {
            run_log::note(&now);
        }
        *was = now;
    }
}

fn connection(status: &ConnectionStatus) -> String {
    match status {
        ConnectionStatus::NoTarget => "no server to connect to yet".to_owned(),
        ConnectionStatus::Connecting { host, port } => {
            format!("not connected, looking for {host}:{port}")
        }
        ConnectionStatus::Connected { host, port, .. } => format!("connected to {host}:{port}"),
    }
}

impl DashboardApp {
    /// After each frame: notes what changed.
    pub(super) fn note_changes(&mut self) {
        // Not on the terminal either, where nobody asked for it.
        if run_log::path().is_none() {
            return;
        }
        let tab = self.layout.tabs.get(self.current_tab);
        let tab = tab.map(|t| format!("on tab \"{}\"", t.name));
        note_change(&mut self.notes.tab, tab.unwrap_or_default());
        let status = match self.status.as_str() {
            "" => String::new(),
            said => format!("said: {said}"),
        };
        note_change(&mut self.notes.status, status);
        note_change(&mut self.notes.connection, connection(&self.nt.status()));
        let deck = match self.deck_out.deck_status() {
            None | Some(DeckStatus::Searching) => String::new(),
            Some(DeckStatus::Unavailable(why)) => format!("no Stream Decks: {why}"),
            Some(DeckStatus::ElgatoRunning) => "Elgato's app has the Stream Deck".to_owned(),
            Some(DeckStatus::Connected(found)) => format!("Stream Deck: {found:?}"),
        };
        if deck.is_empty() && self.notes.deck.starts_with("Stream Deck: ") {
            run_log::note("the Stream Deck is gone");
        }
        note_change(&mut self.notes.deck, deck);
    }
}

/// When the program started, about.
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
/// When the frame being drawn began, in milliseconds since [`START`]; 0 for none.
static BUSY_SINCE: AtomicU64 = AtomicU64::new(0);

/// The window is busy with a frame, until this is dropped.
pub(super) struct Busy(Instant);

impl Busy {
    pub(super) fn now() -> Busy {
        let since = START.elapsed().as_millis() as u64 + 1;
        BUSY_SINCE.store(since, Ordering::Relaxed);
        static WATCH: Once = Once::new();
        if run_log::path().is_some() {
            WATCH.call_once(watch);
        }
        Busy(Instant::now())
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY_SINCE.store(0, Ordering::Relaxed);
        let took = self.0.elapsed();
        if took >= SLOW && run_log::path().is_some() {
            run_log::note(format!(
                "a frame took {:.1} s (with any file dialog open meanwhile)",
                took.as_secs_f32()
            ));
        }
    }
}

/// Notes a frame that goes on and on, from a thread of its own.
fn watch() {
    let look = || {
        let mut told = 0;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let since = BUSY_SINCE.load(Ordering::Relaxed);
            let now = START.elapsed().as_millis() as u64;
            let long = Duration::from_millis(now.saturating_sub(since)) >= FROZEN;
            if since != 0 && since != told && long {
                told = since;
                run_log::note("the window isn't answering, or a file dialog is open");
            }
        }
    };
    let _ = std::thread::Builder::new()
        .name("raptaboard-watch".into())
        .spawn(look);
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn the_topics_announced_are_not_a_change_of_connection() {
        let with = |topics| ConnectionStatus::Connected {
            host: "10.32.0.2".into(),
            port: 5810,
            topics,
        };
        assert_eq!(connection(&with(1)), "connected to 10.32.0.2:5810");
        assert_eq!(connection(&with(1)), connection(&with(300)));
    }

    #[test]
    fn a_frame_is_busy_until_it_ends() {
        let busy = Busy::now();
        assert_ne!(BUSY_SINCE.load(Ordering::Relaxed), 0);
        drop(busy);
    }
}
