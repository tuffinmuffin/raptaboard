//! Times key presses reaching NetworkTables (`docs/streamdeck.md` "Spike",
//! step 1): each press writes `true` to its key's topic (`/Deck/Key0` for the
//! top left) and each release writes `false`, through the dashboard's own connection
//! ([`NtConnection::write`]). An NT server in this program, standing in for
//! the robot, notes every value that arrives, in order.
//!
//! What's timed: from the write to the server having the value. A real
//! deck's report period (10 ms on an MK.2) comes before that, and robot code
//! reading the value adds up to one loop (20 ms) after.
//!
//! ```sh
//! # A real deck: starts at the first press (waits up to 2 minutes), then 30 s.
//! cargo run -p raptaboard --release --example deck_press
//! cargo run -p raptaboard --release --example deck_press -- 60
//! # No deck: press-and-release pairs written by the program, held 1 to 50 ms.
//! cargo run -p raptaboard --release --example deck_press -- --auto
//! ```
//!
//! Written by Claude.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use image::{DynamicImage, Rgb, RgbImage};
use nt4::{ServerEvent, Value};
use raptaboard::nt::{ConnectionStatus, NtConnection};
use raptaboard_deck::DeviceStateUpdate;

/// Keys with a topic each (an XL's 32 is the most).
const KEYS: u8 = 32;

/// Key `key`'s topic, like `/Deck/Key0`.
fn topic(key: u8) -> String {
    format!("/Deck/Key{key}")
}

/// A value written or arrived: the key, pressed or not, and when.
type Stamp = (u8, bool, Instant);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let auto = args.iter().any(|a| a == "--auto");
    let listen_s: u64 = args.iter().find_map(|a| a.parse().ok()).unwrap_or(30);

    // The "robot": a server publishing the topic (so the dashboard can write
    // it, as robot code would) and noting every value that arrives.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let server = runtime
        .block_on(nt4::Server::start(nt4::ServerConfig {
            listen_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            persist_file: None,
        }))
        .expect("server");
    let port = server.local_addr().port();
    let mut keep = Vec::new();
    for key in 0..KEYS {
        let publisher = server.publish::<bool>(&topic(key));
        publisher.set(false);
        // The server hears values only for topics it subscribes to.
        let subscribed = server.subscribe::<bool>(&topic(key), Default::default());
        keep.push((publisher, subscribed));
    }
    let mut events = server.events();
    let (arrived, arrivals) = mpsc::channel::<Stamp>();
    runtime.spawn(async move {
        while let Some(event) = events.recv().await {
            if let ServerEvent::Value {
                name, value, local, ..
            } = event
                && !local
                && let Some(key) = name.strip_prefix("/Deck/Key")
                && let Ok(key) = key.parse()
                && let Value::Boolean(on) = value.value
            {
                let _ = arrived.send((key, on, Instant::now()));
            }
        }
    });

    // The dashboard's connection.
    let mut nt = NtConnection::new().expect("NT connection");
    nt.set_target(Some("127.0.0.1"), port);
    let start = Instant::now();
    while !matches!(nt.status(), ConnectionStatus::Connected { topics, .. } if topics >= KEYS as usize)
    {
        assert!(start.elapsed() < Duration::from_secs(5), "didn't connect");
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("connected to the in-process server on port {port}");

    let writes = if auto {
        auto_presses(&mut nt)
    } else {
        deck_presses(&mut nt, listen_s)
    };

    std::thread::sleep(Duration::from_millis(500));
    let got: Vec<Stamp> = arrivals.try_iter().collect();
    report(&writes, &got);
}

/// Writes press-and-release pairs held 1 to 50 ms, 20 of each, 30 ms apart.
fn auto_presses(nt: &mut NtConnection) -> Vec<Stamp> {
    let mut writes = Vec::new();
    for held_ms in [1, 2, 5, 10, 20, 50] {
        for _ in 0..20 {
            for (on, wait_ms) in [(true, held_ms), (false, 30)] {
                writes.push((0, on, Instant::now()));
                nt.write(&topic(0), Value::Boolean(on)).expect("write");
                std::thread::sleep(Duration::from_millis(wait_ms));
            }
        }
    }
    println!("wrote {} values (presses held 1 to 50 ms)", writes.len());
    writes
}

/// Writes the deck's presses and releases for `listen_s` seconds after the
/// first press, lighting each key while it's held.
fn deck_presses(nt: &mut NtConnection, listen_s: u64) -> Vec<Stamp> {
    let (hid, found) = raptaboard_deck::find().expect("USB");
    let Some(first) = found.first() else {
        eprintln!("No Stream Deck found (or use --auto).");
        std::process::exit(1);
    };
    let deck = raptaboard_deck::StreamDeck::connect(&hid, first.kind, &first.serial)
        .expect("open the deck (is Elgato's app running?)");
    // `get_reader` wants an Arc; the deck stays on this thread.
    #[allow(clippy::arc_with_non_send_sync)]
    let deck = std::sync::Arc::new(deck);
    let px = raptaboard_deck::Grid::of(first.kind).key_pixels;
    let key_image = |rgb: [u8; 3]| DynamicImage::ImageRgb8(RgbImage::from_pixel(px, px, Rgb(rgb)));
    let idle = [20, 40, 90];
    for key in 0..first.kind.key_count() {
        deck.set_button_image(key, key_image(idle)).expect("image");
    }
    deck.flush().expect("flush");
    println!("press any key to start (waiting up to 2 minutes); then {listen_s} s of presses");

    let reader = deck.get_reader();
    let mut writes = Vec::new();
    let waiting_since = Instant::now();
    let mut started: Option<Instant> = None;
    loop {
        match started {
            None if waiting_since.elapsed() > Duration::from_secs(120) => {
                println!("no press in 2 minutes; stopping");
                break;
            }
            Some(at) if at.elapsed() > Duration::from_secs(listen_s) => break,
            _ => {}
        }
        let updates = reader
            .read(Some(Duration::from_millis(100)))
            .expect("read the deck");
        for update in updates {
            let (key, down) = match update {
                DeviceStateUpdate::ButtonDown(key) => (key, true),
                DeviceStateUpdate::ButtonUp(key) => (key, false),
                _ => continue,
            };
            if started.is_none() {
                println!("started: {listen_s} s");
                started = Some(Instant::now());
            }
            writes.push((key, down, Instant::now()));
            if let Err(e) = nt.write(&topic(key), Value::Boolean(down)) {
                println!("write failed: {e}");
            }
            let color = if down { [255, 255, 255] } else { idle };
            deck.set_button_image(key, key_image(color)).expect("image");
            deck.flush().expect("flush");
        }
    }
    deck.clear_all_button_images().ok();
    deck.flush().ok();
    println!("{} presses and releases written", writes.len());
    writes
}

/// Matches each key's arrivals to its writes in order and prints how long
/// they took and whether any went missing or came out of order.
fn report(writes: &[Stamp], got: &[Stamp]) {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let mut times: Vec<Duration> = Vec::new();
    let (mut missing, mut wrong) = (0, 0);
    for key in 0..KEYS {
        let wrote = writes.iter().filter(|w| w.0 == key);
        let arrived: Vec<_> = got.iter().filter(|g| g.0 == key).collect();
        let count = wrote.clone().count();
        if count != arrived.len() {
            println!("key {key}: {count} written, {} arrived", arrived.len());
            missing += count.abs_diff(arrived.len());
        }
        for ((_, on, sent), (_, arrived_on, at)) in wrote.zip(arrived) {
            if on != arrived_on {
                wrong += 1;
            }
            times.push(at.saturating_duration_since(*sent));
        }
    }
    if times.is_empty() {
        println!("nothing timed");
        return;
    }
    times.sort();
    let average = times.iter().sum::<Duration>() / times.len() as u32;
    println!(
        "{} values: average {:.2} ms, median {:.2} ms, slowest {:.2} ms; {missing} missing, {wrong} out of order",
        times.len(),
        ms(average),
        ms(times[times.len() / 2]),
        ms(*times.last().expect("not empty"))
    );
}
