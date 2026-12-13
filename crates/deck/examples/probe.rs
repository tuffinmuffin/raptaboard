//! The Stream Deck spike's probe (`docs/streamdeck.md` "Spike"): finds the
//! first deck plugged in, describes it, times sending key pictures, then
//! shows key presses for a while.
//!
//! ```sh
//! cargo run -p raptaboard-deck --release --example probe          # 20 s of presses
//! cargo run -p raptaboard-deck --release --example probe -- 60    # 60 s
//! ```
//!
//! Quit Elgato's Stream Deck app first: it holds the deck while it runs.
//!
//! Written by Claude.

use std::sync::Arc;
use std::time::{Duration, Instant};

use elgato_streamdeck::DeviceStateUpdate;
use elgato_streamdeck::images::convert_image;
use image::{DynamicImage, Rgb, RgbImage};
use raptaboard_deck::{Grid, Kind, StreamDeck, find};

/// How many times each timing is repeated.
const RUNS: u32 = 30;

fn main() {
    let listen_s: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);

    let (hid, found) = find().expect("couldn't open USB (hidapi)");
    let Some(first) = found.first() else {
        eprintln!("No Stream Deck found. Is it plugged in?");
        std::process::exit(1);
    };
    for deck in &found {
        println!("found {:?}, serial {}", deck.kind, deck.serial);
    }
    let deck = match StreamDeck::connect(&hid, first.kind, &first.serial) {
        // `get_reader` wants an Arc. StreamDeck isn't Sync, so it stays on
        // this one thread (the app's deck thread will own it the same way).
        #[allow(clippy::arc_with_non_send_sync)]
        Ok(deck) => Arc::new(deck),
        Err(e) => {
            eprintln!(
                "Couldn't open the {:?}: {e}. Is Elgato's Stream Deck app running? Quit it and try again.",
                first.kind
            );
            std::process::exit(1);
        }
    };
    let grid = Grid::of(first.kind);
    let format = first.kind.key_image_format();
    println!(
        "product {:?}, firmware {:?}",
        deck.product().unwrap_or_default(),
        deck.firmware_version().unwrap_or_default()
    );
    println!(
        "{} x {} keys, {} px, picture format {:?}, rotation {:?}, mirror {:?}",
        grid.columns, grid.rows, grid.key_pixels, format.mode, format.rotation, format.mirror
    );
    deck.set_brightness(70).expect("set brightness");

    time_keys(&deck, first.kind, grid);
    listen(&deck, grid, Duration::from_secs(listen_s));

    deck.clear_all_button_images().ok();
    deck.flush().ok();
    println!("done; keys cleared");
}

/// Times encoding and sending: one key, then every key (a whole frame),
/// with plain colors and with busy pictures (JPEG size depends on detail).
fn time_keys(deck: &StreamDeck, kind: Kind, grid: Grid) {
    let px = grid.key_pixels;
    let keys = grid.keys();

    for (name, busy) in [("plain", false), ("busy", true)] {
        // Encoding alone.
        let start = Instant::now();
        let mut bytes = 0;
        for run in 0..RUNS {
            let data = convert_image(kind, key_picture(px, run, 0, busy)).expect("encode");
            bytes += data.len();
        }
        let encode = start.elapsed() / RUNS;
        println!(
            "{name}: encode one key {:.2} ms, {} bytes",
            ms(encode),
            bytes / RUNS as usize
        );

        // One key, encoded and sent.
        let start = Instant::now();
        for run in 0..RUNS {
            deck.set_button_image(0, key_picture(px, run, 0, busy))
                .expect("set image");
            deck.flush().expect("flush");
        }
        let one = start.elapsed() / RUNS;
        println!("{name}: one key, encode + send {:.2} ms", ms(one));

        // Every key, each frame different.
        let start = Instant::now();
        for run in 0..RUNS {
            for key in 0..keys {
                deck.set_button_image(key, key_picture(px, run, key, busy))
                    .expect("set image");
            }
            deck.flush().expect("flush");
        }
        let frame = start.elapsed() / RUNS;
        println!(
            "{name}: all {keys} keys, encode + send {:.1} ms a frame = {:.1} frames/s",
            ms(frame),
            1.0 / frame.as_secs_f64()
        );
    }
}

/// Shows presses: a key turns white while held, and each press and release
/// is printed with the time since the probe started listening and how long
/// lighting the key took.
fn listen(deck: &Arc<StreamDeck>, grid: Grid, how_long: Duration) {
    let px = grid.key_pixels;
    for key in 0..grid.keys() {
        deck.set_button_image(key, key_picture(px, 0, key, false))
            .expect("set image");
    }
    deck.flush().expect("flush");
    println!(
        "press keys for {} s (each lights while held)…",
        how_long.as_secs()
    );

    let reader = deck.get_reader();
    let start = Instant::now();
    let white = DynamicImage::ImageRgb8(RgbImage::from_pixel(px, px, Rgb([255, 255, 255])));
    while start.elapsed() < how_long {
        let updates = match reader.read(Some(Duration::from_millis(100))) {
            Ok(updates) => updates,
            Err(e) => {
                eprintln!("read failed (unplugged?): {e}");
                return;
            }
        };
        for update in updates {
            let at = ms(start.elapsed());
            let (key, down) = match update {
                DeviceStateUpdate::ButtonDown(key) => (key, true),
                DeviceStateUpdate::ButtonUp(key) => (key, false),
                _ => continue,
            };
            let picture = if down {
                white.clone()
            } else {
                key_picture(px, 0, key, false)
            };
            let sent = Instant::now();
            deck.set_button_image(key, picture).expect("set image");
            deck.flush().expect("flush");
            println!(
                "{at:>9.1} ms  key {key:>2} (row {}, column {}) {}  lit in {:.1} ms",
                key / grid.columns,
                key % grid.columns,
                if down { "down" } else { "up  " },
                ms(sent.elapsed())
            );
        }
    }
}

/// A key's test picture: a color by key number, shifted each run so every
/// frame really is new. A busy one adds a fine checker and a gradient, for
/// JPEG's worst case.
fn key_picture(px: u32, run: u32, key: u8, busy: bool) -> DynamicImage {
    let hue = (key as u32 * 47 + run * 13) % 360;
    let [r, g, b] = hue_to_rgb(hue);
    let picture = RgbImage::from_fn(px, px, |x, y| {
        if busy {
            let checker = if (x / 3 + y / 3 + run).is_multiple_of(2) {
                60
            } else {
                0
            };
            let ramp = (x * 255 / px) as u8;
            Rgb([
                r.saturating_sub(checker),
                g.wrapping_add(ramp / 2),
                b.saturating_sub(checker),
            ])
        } else {
            Rgb([r, g, b])
        }
    });
    DynamicImage::ImageRgb8(picture)
}

/// A bright color around the color wheel, `hue` in degrees.
fn hue_to_rgb(hue: u32) -> [u8; 3] {
    let x = ((60 - (hue % 120) as i32).unsigned_abs() * 255 / 60).min(255) as u8;
    let x = 255 - x;
    match hue / 60 {
        0 => [255, x, 0],
        1 => [x, 255, 0],
        2 => [0, 255, x],
        3 => [0, x, 255],
        4 => [x, 0, 255],
        _ => [255, 0, x],
    }
}

/// A duration in milliseconds.
fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}
