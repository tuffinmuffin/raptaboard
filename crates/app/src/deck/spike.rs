//! The Stream Deck renderer spike (`docs/streamdeck.md` "Spike", step 3):
//! real widgets drawn for a whole 5 × 3 deck by egui, made into pixels on
//! the GPU (wgpu, as egui_kittest does) and on the CPU ([`super::raster`]),
//! timed, saved as PNGs, and sent to a deck if one is plugged in.
//!
//! ```sh
//! cargo test -p raptaboard --release --lib deck_render_spike -- --ignored --nocapture
//! ```
//!
//! Pictures go to `target/deck-spike/` (or `RAPTABOARD_DECK_OUT`).
//!
//! Written by Claude.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, vec2};
use egui_kittest::TestRenderer;
use nt4::Value;
use raptaboard_layout::{Rect as LayoutRect, WidgetContainer};
use serde_json::{Map, json};

use super::raster::Raster;
use crate::widgets;

/// Key size, pixels (the MK.2's).
const KEY: f32 = 72.0;
/// Keys across and down.
const COLUMNS: usize = 5;
const ROWS: usize = 3;
/// Frames timed for each route.
const FRAMES: u32 = 60;

/// One widget on the deck: its type, title, settings, the keys it covers
/// (column, row, columns wide, rows high) and its value in frame `i`.
struct Key {
    widget: WidgetContainer,
    keys: [usize; 4],
    value: fn(u32) -> Value,
}

fn key(type_name: &str, title: &str, keys: [usize; 4], value: fn(u32) -> Value) -> Key {
    let mut properties = Map::new();
    properties.insert("topic".into(), json!("/Spike/value"));
    properties.insert("period".into(), json!(0.02));
    let widget = WidgetContainer {
        title: title.into(),
        rect: LayoutRect {
            x: 0.0,
            y: 0.0,
            width: KEY as f64 * keys[2] as f64,
            height: KEY as f64 * keys[3] as f64,
        },
        widget_type: type_name.into(),
        properties,
        extra: Map::new(),
    };
    Key {
        widget,
        keys,
        value,
    }
}

/// The deck: one-key widgets and a 2 × 2 gauge.
fn deck() -> Vec<Key> {
    vec![
        key("Boolean Box", "Intake", [0, 0, 1, 1], |i| {
            Value::Boolean(i / 15 % 2 == 0)
        }),
        key("Boolean Box", "Field rel", [1, 0, 1, 1], |_| {
            Value::Boolean(false)
        }),
        key("Text Display", "Speed", [2, 0, 1, 1], |i| {
            Value::Double([1.0, 0.5, 0.25][(i / 20 % 3) as usize])
        }),
        key("Radial Gauge", "Shooter", [3, 0, 2, 2], |i| {
            Value::Double(f64::from(i % 60) / 60.0)
        }),
        key("Number Bar", "Arm", [0, 1, 1, 1], |i| {
            Value::Double(f64::from(i % 30) / 30.0)
        }),
        key("Text Display", "Mode", [1, 1, 1, 1], |_| {
            Value::String("AUTO".into())
        }),
        key("Match Time", "Time", [2, 1, 1, 1], |i| {
            Value::Double(135.0 - f64::from(i) / 10.0)
        }),
        key("Voltage View", "Battery", [0, 2, 2, 1], |i| {
            Value::Double(12.5 - f64::from(i % 40) / 20.0)
        }),
        key("Text Display", "Target", [2, 2, 1, 1], |_| Value::Int(7)),
        key("Boolean Box", "Vision", [3, 2, 1, 1], |i| {
            Value::Boolean(i % 10 < 5)
        }),
        key("Text Display", "Pieces", [4, 2, 1, 1], |i| {
            Value::Int(i64::from(i / 30))
        }),
    ]
}

/// Runs one egui frame drawing every key's widget with frame `i`'s values.
fn frame(ctx: &egui::Context, keys: &[Key], i: u32) -> egui::FullOutput {
    let size = vec2(KEY * COLUMNS as f32, KEY * ROWS as f32);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(f64::from(i) / 30.0),
        ..Default::default()
    };
    ctx.run_ui(input, |ui| {
        let painter = ui.painter().clone();
        painter.rect_filled(ui.max_rect(), 0, Color32::BLACK);
        let visuals = ui.visuals().clone();
        for k in keys {
            let ty = widgets::find(&k.widget.widget_type).expect("built-in type");
            let [c, r, w, h] = k.keys;
            let rect = Rect::from_min_size(
                Pos2::new(c as f32 * KEY, r as f32 * KEY),
                vec2(w as f32 * KEY, h as f32 * KEY),
            );
            let value = (k.value)(i);
            ty.draw(&painter, &visuals, rect, &k.widget, Some(&value));
        }
    })
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("RAPTABOARD_DECK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/deck-spike")
        });
    std::fs::create_dir_all(&dir).expect("make the output folder");
    dir
}

fn to_rgba(image: &ColorImage) -> image::RgbaImage {
    let [w, h] = image.size;
    let bytes = image
        .pixels
        .iter()
        .flat_map(|c| c.to_srgba_unmultiplied())
        .collect();
    image::RgbaImage::from_raw(w as u32, h as u32, bytes).expect("size")
}

/// The average difference between two pictures, 0 to 255 a channel, and
/// the largest.
fn difference(a: &image::RgbaImage, b: &image::RgbaImage) -> (f64, u8) {
    let mut sum = 0u64;
    let mut most = 0u8;
    for (x, y) in a.as_raw().iter().zip(b.as_raw()) {
        let d = x.abs_diff(*y);
        sum += u64::from(d);
        most = most.max(d);
    }
    (sum as f64 / a.as_raw().len() as f64, most)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[test]
#[ignore = "the Stream Deck renderer spike: needs a GPU; sends to a deck if one is plugged in"]
fn deck_render_spike() {
    let keys = deck();
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::dark());
    let size = [KEY as usize * COLUMNS, KEY as usize * ROWS];

    let mut gpu = egui_kittest::wgpu::WgpuTestRenderer::new();
    let mut cpu = Raster::new();
    // egui takes fonts only after its first frame.
    let mut first = ctx.run_ui(egui::RawInput::default(), |_| {});
    cpu.apply(&first.textures_delta);
    gpu.handle_delta(&mut first.textures_delta);
    crate::widgets::shared::text_style::install_fonts(&ctx);

    // Warm up: fonts arrive on the second frame.
    for i in 0..3 {
        let mut out = frame(&ctx, &keys, i);
        cpu.apply(&out.textures_delta);
        gpu.handle_delta(&mut out.textures_delta);
        let _ = gpu.render(&ctx, &out);
    }

    let mut egui_time = Duration::ZERO;
    let mut tess_time = Duration::ZERO;
    let mut cpu_time = Duration::ZERO;
    let mut gpu_time = Duration::ZERO;
    let mut last = None;
    for i in 3..3 + FRAMES {
        let start = Instant::now();
        let mut out = frame(&ctx, &keys, i);
        egui_time += start.elapsed();

        let start = Instant::now();
        cpu.apply(&out.textures_delta);
        let primitives = ctx.tessellate(out.shapes.clone(), 1.0);
        tess_time += start.elapsed();
        let start = Instant::now();
        let cpu_picture = cpu.draw(&primitives, 1.0, size, Color32::BLACK);
        cpu_time += start.elapsed();

        let start = Instant::now();
        gpu.handle_delta(&mut out.textures_delta);
        let gpu_picture = gpu.render(&ctx, &out).expect("GPU render");
        gpu_time += start.elapsed();
        last = Some((cpu_picture, gpu_picture, i));
    }
    let n = FRAMES;
    println!(
        "{}x{} px deck, {} widgets, {n} frames:",
        size[0],
        size[1],
        keys.len()
    );
    println!("  egui frame (widgets draw)    {:.2} ms", ms(egui_time / n));
    println!("  tessellate                   {:.2} ms", ms(tess_time / n));
    println!("  CPU raster                   {:.2} ms", ms(cpu_time / n));
    println!(
        "  GPU render + read back       {:.2} ms (tessellates too)",
        ms(gpu_time / n)
    );

    let (cpu_picture, gpu_picture, i) = last.expect("frames ran");
    let cpu_rgba = to_rgba(&cpu_picture);
    let dir = out_dir();
    cpu_rgba.save(dir.join("cpu.png")).expect("save");
    gpu_picture.save(dir.join("gpu.png")).expect("save");
    let (average, most) = difference(&cpu_rgba, &gpu_picture);
    println!("  frame {i}: CPU vs GPU differ by {average:.2} on average, {most} at most (0-255)");
    println!("  saved {}", dir.display());

    send_to_deck(&ctx, &keys, &mut cpu, size);
}

/// If a deck is plugged in, shows the deck there for 10 s with values
/// changing, drawn on the CPU, and prints the whole pipeline's time.
fn send_to_deck(ctx: &egui::Context, keys: &[Key], cpu: &mut Raster, size: [usize; 2]) {
    let Ok((hid, found)) = raptaboard_deck::find() else {
        println!("no USB; not sending");
        return;
    };
    let Some(first) = found.first() else {
        println!("no Stream Deck plugged in; not sending");
        return;
    };
    let deck = match raptaboard_deck::StreamDeck::connect(&hid, first.kind, &first.serial) {
        Ok(deck) => deck,
        Err(e) => {
            println!("couldn't open the deck ({e}); is Elgato's app running?");
            return;
        }
    };
    let grid = raptaboard_deck::Grid::of(first.kind);
    if (grid.columns as usize, grid.rows as usize) != (COLUMNS, ROWS) {
        println!("the spike's layout is for a 5 x 3 deck; not sending");
        return;
    }
    let px = KEY as u32;
    let start = Instant::now();
    let mut frames = 0u32;
    let mut sent_keys = 0u32;
    let mut previous: Vec<Vec<u8>> = vec![Vec::new(); COLUMNS * ROWS];
    let mut i = 0;
    while start.elapsed() < Duration::from_secs(10) {
        let mut out = frame(ctx, keys, i);
        cpu.apply(&out.textures_delta);
        out.textures_delta.clear();
        let primitives = ctx.tessellate(std::mem::take(&mut out.shapes), 1.0);
        let picture = to_rgba(&cpu.draw(&primitives, 1.0, size, Color32::BLACK));
        for (key, before) in previous.iter_mut().enumerate() {
            let (c, r) = ((key % COLUMNS) as u32, (key / COLUMNS) as u32);
            let tile = image::imageops::crop_imm(&picture, c * px, r * px, px, px).to_image();
            // Send only keys whose picture changed (B3).
            if before == tile.as_raw() {
                continue;
            }
            *before = tile.as_raw().clone();
            deck.set_button_image(
                key as u8,
                image::DynamicImage::ImageRgba8(tile).into_rgb8().into(),
            )
            .expect("set image");
            sent_keys += 1;
        }
        deck.flush().expect("flush");
        frames += 1;
        i += 1;
    }
    let took = start.elapsed();
    println!(
        "deck: {frames} frames in {:.1} s = {:.1} frames/s, {:.1} keys changed a frame",
        took.as_secs_f64(),
        f64::from(frames) / took.as_secs_f64(),
        f64::from(sent_keys) / f64::from(frames)
    );
    println!("deck left showing the last frame; run the probe or unplug to clear");
}
