//! Watches for a Stream Deck being plugged in and unplugged
//! (`docs/streamdeck.md` "Spike", step 4), through the deck thread
//! ([`Deck`]) the app uses: prints each event with the time, lights the
//! deck in a new color each time it's found, and says when Elgato's app
//! starts or quits. It starts at the first key press (waiting up to 3
//! minutes); unplug and plug the deck back in while it runs.
//!
//! ```sh
//! cargo run -p raptaboard-deck --release --example watch          # 60 s
//! cargo run -p raptaboard-deck --release --example watch -- 120   # 120 s
//! ```
//!
//! Written by Claude.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use raptaboard_deck::{Deck, DeckEvent, Grid, Press};

fn main() {
    let run_s: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let deck = Deck::start(|| {});
    println!("press a key to start; then {run_s} s: unplug and replug the deck");

    let colors = [[200, 60, 40], [40, 160, 60], [40, 90, 200], [200, 160, 40]];
    let mut times_found = 0;
    let mut start = Instant::now();
    let mut started = false;
    loop {
        let limit = if started { run_s } else { 180 };
        if start.elapsed() > Duration::from_secs(limit) {
            break;
        }
        for event in deck.events() {
            if !started && matches!(event, DeckEvent::Press(Press::Down(_))) {
                started = true;
                start = Instant::now();
                println!("started: {run_s} s");
            }
            println!("{:>7.2} s {event:?}", start.elapsed().as_secs_f64());
            if let DeckEvent::Connected(found) = event {
                let (w, h) = Grid::of(found.kind).picture_size();
                let color = colors[times_found % colors.len()];
                deck.show(RgbImage::from_pixel(w, h, Rgb(color)));
                times_found += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("done (keys cleared as the deck thread stops)");
}
