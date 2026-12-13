//! Watches for a Stream Deck being plugged in and unplugged
//! (`docs/streamdeck.md` "Spike", step 4): looks for one twice a second,
//! opens it, lights it, and notices when it goes away (a read error, or gone
//! from USB's list, checked each second), printing each step with the time.
//! It starts at the first key press (waiting up to 3 minutes); unplug and
//! plug the deck back in while it runs.
//!
//! ```sh
//! cargo run -p raptaboard-deck --release --example watch          # 60 s
//! cargo run -p raptaboard-deck --release --example watch -- 120   # 120 s
//! ```
//!
//! Written by Claude.

use std::sync::Arc;
use std::time::{Duration, Instant};

use image::{DynamicImage, Rgb, RgbImage};
use raptaboard_deck::{DeviceStateUpdate, Grid, HidApi, StreamDeck, find, rescan};

/// The open deck and its serial number.
type Open = (Arc<StreamDeck>, String);

fn main() {
    let run_s: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let (mut hid, _) = find().expect("couldn't open USB (hidapi)");
    println!("press a key to start; then {run_s} s: unplug and replug the deck");

    let mut start = Instant::now();
    let mut started = false;
    let mut open: Option<Open> = None;
    let mut times_opened = 0usize;
    let mut checked = Instant::now();
    loop {
        let limit = if started { run_s } else { 180 };
        if start.elapsed() > Duration::from_secs(limit) {
            break;
        }
        let at = format!("{:>7.2} s", start.elapsed().as_secs_f64());

        let Some((deck, serial)) = &open else {
            // No deck open: look again twice a second.
            open = try_open(&mut hid, &at, times_opened);
            if open.is_some() {
                times_opened += 1;
            } else {
                std::thread::sleep(Duration::from_millis(500));
            }
            continue;
        };

        // A deck is open: is it still on USB's list?
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            let listed = rescan(&mut hid).unwrap_or_default();
            if !listed.iter().any(|f| &f.serial == serial) {
                println!("{at} the deck is gone from USB's list");
                open = None;
                continue;
            }
        }
        // Read it; an error means it's gone.
        match deck.get_reader().read(Some(Duration::from_millis(100))) {
            Ok(updates) => {
                for update in updates {
                    if let DeviceStateUpdate::ButtonDown(key) = update {
                        if !started {
                            started = true;
                            start = Instant::now();
                            println!("started: {run_s} s");
                        }
                        println!("{:>7.2} s key {key} pressed", start.elapsed().as_secs_f64());
                    }
                }
            }
            Err(e) => {
                println!("{at} lost the deck: {e}");
                open = None;
            }
        }
    }
    if let Some((deck, _)) = open {
        deck.clear_all_button_images().ok();
        deck.flush().ok();
    }
    println!("done");
}

/// Looks for a deck and opens and lights the first one found.
fn try_open(hid: &mut HidApi, at: &str, times_opened: usize) -> Option<Open> {
    let found = match rescan(hid) {
        Ok(found) => found,
        Err(e) => {
            println!("{at} rescan failed: {e}");
            return None;
        }
    };
    let first = found.first()?;
    let opening = Instant::now();
    match StreamDeck::connect(hid, first.kind, &first.serial) {
        Ok(deck) => {
            // `get_reader` wants an Arc; the deck stays on this thread.
            #[allow(clippy::arc_with_non_send_sync)]
            let deck = Arc::new(deck);
            let lit = light(&deck, times_opened);
            println!(
                "{at} found {:?} {}, opened in {:.1} ms, keys lit in {:.1} ms",
                first.kind,
                first.serial,
                opening.elapsed().as_secs_f64() * 1000.0,
                lit.as_secs_f64() * 1000.0
            );
            Some((deck, first.serial.clone()))
        }
        Err(e) => {
            println!(
                "{at} found {:?} but couldn't open it: {e} (Elgato's app?)",
                first.kind
            );
            None
        }
    }
}

/// Lights every key in a color that changes each time the deck is opened,
/// and says how long it took.
fn light(deck: &StreamDeck, times_opened: usize) -> Duration {
    let start = Instant::now();
    let px = Grid::of(deck.kind()).key_pixels;
    let colors = [[200, 60, 40], [40, 160, 60], [40, 90, 200], [200, 160, 40]];
    let color = colors[times_opened % colors.len()];
    let picture = DynamicImage::ImageRgb8(RgbImage::from_pixel(px, px, Rgb(color)));
    for key in 0..deck.kind().key_count() {
        if deck.set_button_image(key, picture.clone()).is_err() {
            break;
        }
    }
    deck.flush().ok();
    start.elapsed()
}
