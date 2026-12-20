//! Pictures the deck shows on its own, not from a Deck tab
//! (`docs/streamdeck.md` B6): the splash when it's found (raptaboard's icon,
//! its gear turning), ending in a circle growing from the middle that
//! dissolves it into the Deck tab's keys; and the sign over the keys while
//! NetworkTables is disconnected (a circle with an X, fading in and out).
//!
//! Drawn on the CPU with `resvg`, on the whole deck's picture (keys side by
//! side, as `raptaboard_deck::tiles` cuts it), sized to each model's keys.
//! No egui here.
//!
//! Written by Claude.

use image::RgbImage;
use raptaboard_deck::Grid;
use resvg::{tiny_skia, usvg};

/// raptaboard's icon (`media/icon/raptaboard.svg`).
const ICON: &str = include_str!("../../../../media/icon/raptaboard.svg");

/// The splash's background, the icon's dark middle.
pub const BACKGROUND: [u8; 3] = [0x0F, 0x17, 0x20];

/// How long the splash shows when the deck is found, in seconds.
pub const SPLASH_S: f64 = 2.0;

/// How far the gear turns while the splash shows, in degrees.
const GEAR_TURN: f32 = 120.0;

/// How long the icon takes to pop up to its size, in seconds.
const POP_S: f64 = 0.35;

/// How long the circle at the splash's end takes to show the whole Deck
/// tab, in seconds.
pub const REVEAL_S: f64 = 0.5;

/// How long the disconnected sign takes to fade in and out once, in
/// seconds.
pub const FADE_S: f64 = 2.0;

/// The icon in two parts: the gear (which turns) and the rest (its dark
/// middle and the raptor, which stay still).
struct Icon {
    gear: usvg::Tree,
    middle: usvg::Tree,
}

impl Icon {
    /// The icon split at its first circle: the gear's teeth and outer ring
    /// before it, the middle from the dark circle on.
    fn load() -> Option<Icon> {
        let open_end = ICON.find('>')? + 1;
        let head = &ICON[..open_end];
        let ring = ICON.find("<circle cx=\"128\" cy=\"128\" r=\"103\"")?;
        let middle_at = ICON.find("<circle cx=\"128\" cy=\"128\" r=\"88\"")?;
        let gear = format!("{head}{}</svg>", &ICON[open_end..middle_at]);
        let middle = format!("{head}{}", &ICON[middle_at..]);
        debug_assert!(ring < middle_at);
        let options = usvg::Options::default();
        Some(Icon {
            gear: usvg::Tree::from_str(&gear, &options).ok()?,
            middle: usvg::Tree::from_str(&middle, &options).ok()?,
        })
    }
}

thread_local! {
    static LOADED: Option<Icon> = Icon::load();
}

/// The splash on a deck with `grid`'s keys, `t` seconds after it started:
/// the icon in the middle, as tall as the deck, popping up to its size and
/// its gear turning (slowing to a stop at [`SPLASH_S`]).
pub fn splash(grid: Grid, t: f64) -> RgbImage {
    let (w, h) = grid.picture_size();
    let Some(mut pixmap) = tiny_skia::Pixmap::new(w, h) else {
        return RgbImage::new(w, h);
    };
    let [r, g, b] = BACKGROUND;
    pixmap.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    // Popping up: a little past its size, then back.
    let pop = (t / POP_S).clamp(0.0, 1.0);
    let grow = 1.0 - (1.0 - pop).powi(3);
    let size = 0.92 * (0.55 + 0.45 * grow + 0.06 * (std::f64::consts::PI * pop).sin());
    // Turning: fast at first, easing to a stop.
    let along = (t / SPLASH_S).clamp(0.0, 1.0) as f32;
    let angle = GEAR_TURN * (1.0 - (1.0 - along).powi(2));
    let side = h.min(w) as f32 * size as f32;
    let scale = side / 256.0;
    let (x, y) = ((w as f32 - side) / 2.0, (h as f32 - side) / 2.0);
    let placed = tiny_skia::Transform::from_translate(x, y).pre_scale(scale, scale);
    LOADED.with(|icon| {
        if let Some(icon) = icon {
            let turned =
                placed.pre_concat(tiny_skia::Transform::from_rotate_at(angle, 128.0, 128.0));
            resvg::render(&icon.gear, turned, &mut pixmap.as_mut());
            resvg::render(&icon.middle, placed, &mut pixmap.as_mut());
        }
    });
    to_rgb(&pixmap)
}

/// The splash's end, `progress` of the way (0 to 1) through it: the Deck
/// tab's picture `tab` inside a circle growing from the middle, over
/// `splash` (both the same size), its edge soft so one dissolves into the
/// other. At 1 it's all `tab`.
pub fn reveal(splash: &RgbImage, tab: &RgbImage, progress: f64) -> RgbImage {
    if splash.dimensions() != tab.dimensions() {
        return tab.clone();
    }
    let (w, h) = tab.dimensions();
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    // Far enough to reach the corners, soft edge included.
    let soft = f64::from(h.min(w)) * 0.25;
    let reach = cx.hypot(cy) + soft;
    let eased = 1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(2);
    let radius = reach * eased;
    if progress <= 0.0 {
        return splash.clone();
    }
    let mut out = splash.clone();
    for (x, y, px) in out.enumerate_pixels_mut() {
        let d = (f64::from(x) + 0.5 - cx).hypot(f64::from(y) + 0.5 - cy);
        // 1 well inside the circle, 0 outside it, between across its edge.
        let inside = ((radius - d) / soft + 0.5).clamp(0.0, 1.0);
        if inside <= 0.0 {
            continue;
        }
        let t = tab.get_pixel(x, y).0;
        for c in 0..3 {
            let mixed = f64::from(px.0[c]) * (1.0 - inside) + f64::from(t[c]) * inside;
            px.0[c] = mixed.round() as u8;
        }
    }
    out
}

/// How strongly the disconnected sign shows `t` seconds after the
/// connection dropped: fading in from nothing, then gently in and out
/// between a third and all of it, once every [`FADE_S`].
pub fn disconnected_strength(t: f64) -> f32 {
    let wave = 0.5 - 0.5 * (std::f64::consts::TAU * t / FADE_S).cos();
    let first = (t / (FADE_S / 2.0)).clamp(0.0, 1.0);
    let steady = if t < FADE_S / 2.0 {
        first
    } else {
        1.0 / 3.0 + 2.0 / 3.0 * wave
    };
    steady.clamp(0.0, 1.0) as f32
}

/// Lays the disconnected sign over `picture` (a deck with `grid`'s keys),
/// `t` seconds after the connection dropped: a red circle with an X across
/// the middle, as tall as the deck, fading in and out
/// ([`disconnected_strength`]). The keys under it are already dimmed
/// (`deck::keys`, C5).
pub fn disconnected(picture: &mut RgbImage, grid: Grid, t: f64) {
    let (w, h) = grid.picture_size();
    if picture.dimensions() != (w, h) {
        return;
    }
    let Some(mut pixmap) = tiny_skia::Pixmap::new(w, h) else {
        return;
    };
    for (to, from) in pixmap.pixels_mut().iter_mut().zip(picture.pixels()) {
        let [r, g, b] = from.0;
        *to = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap_or(*to);
    }
    let strength = disconnected_strength(t);
    // The circle and its X, as tall as the deck less a margin.
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let radius = h.min(w) as f32 * 0.42;
    let width = (radius * 0.16).max(3.0);
    let cross = radius * 0.5;
    let mut path = tiny_skia::PathBuilder::new();
    path.push_circle(cx, cy, radius);
    path.move_to(cx - cross, cy - cross);
    path.line_to(cx + cross, cy + cross);
    path.move_to(cx + cross, cy - cross);
    path.line_to(cx - cross, cy + cross);
    if let Some(path) = path.finish() {
        let mut paint = tiny_skia::Paint {
            anti_alias: true,
            ..tiny_skia::Paint::default()
        };
        paint.set_color(
            tiny_skia::Color::from_rgba(0.88, 0.22, 0.20, 0.9 * strength)
                .unwrap_or(tiny_skia::Color::TRANSPARENT),
        );
        let stroke = tiny_skia::Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            ..tiny_skia::Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            tiny_skia::Transform::identity(),
            None,
        );
    }
    *picture = to_rgb(&pixmap);
}

/// The pixmap's colors on black, as the deck shows them.
fn to_rgb(pixmap: &tiny_skia::Pixmap) -> RgbImage {
    let mut out = RgbImage::new(pixmap.width(), pixmap.height());
    for (to, from) in out.pixels_mut().zip(pixmap.pixels()) {
        // Premultiplied over black: the color as it is.
        to.0 = [from.red(), from.green(), from.blue()];
    }
    out
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use raptaboard_deck::Kind;

    #[test]
    fn the_icon_splits_into_its_gear_and_middle() {
        assert!(Icon::load().is_some());
    }

    #[test]
    fn the_splash_fits_every_deck_and_its_gear_turns() {
        for kind in [Kind::Mini, Kind::Original, Kind::Mk2, Kind::Xl] {
            let grid = Grid::of(kind);
            let start = splash(grid, 0.2);
            assert_eq!(start.dimensions(), grid.picture_size());
            // A corner is the background; the middle is the icon's.
            assert_eq!(start.get_pixel(0, 0).0, BACKGROUND);
        }
        let grid = Grid::of(Kind::Mk2);
        let (w, h) = grid.picture_size();
        // The gear's teeth move, the raptor's middle doesn't.
        // (24° apart: a tooth is 30°, so not a whole number of teeth.)
        let (a, b) = (splash(grid, 0.5), splash(grid, 0.8));
        let tooth_ring = (0..360)
            .map(|d| {
                // The middle of the teeth, 112 of the icon's 256.
                let r = h as f32 * 0.92 * 112.0 / 256.0;
                let a_ = (d as f32).to_radians();
                (
                    (w as f32 / 2.0 + r * a_.cos()) as u32,
                    (h as f32 / 2.0 + r * a_.sin()) as u32,
                )
            })
            .filter(|&(x, y)| a.get_pixel(x, y) != b.get_pixel(x, y))
            .count();
        assert!(tooth_ring > 20, "the gear turned ({tooth_ring} points)");
        // After the splash, it stays still.
        assert_eq!(splash(grid, SPLASH_S), splash(grid, SPLASH_S + 1.0));
    }

    #[test]
    fn the_icon_pops_up_to_its_size() {
        let grid = Grid::of(Kind::Mk2);
        let (w, h) = grid.picture_size();
        let lit = |p: &RgbImage| p.pixels().filter(|px| px.0 != BACKGROUND).count();
        let (early, late) = (splash(grid, 0.0), splash(grid, 1.0));
        assert!(lit(&early) < lit(&late));
        // At full size it fills most of the deck's height.
        // (Its dark middle is the background's color: top edge to bottom.)
        let column: Vec<u32> = (0..h)
            .filter(|&y| late.get_pixel(w / 2, y).0 != BACKGROUND)
            .collect();
        let tall = column.last().unwrap() - column.first().unwrap();
        assert!(tall as f32 > h as f32 * 0.7, "{tall} of {h}");
    }

    #[test]
    fn the_splash_ends_in_a_circle_from_the_middle() {
        let grid = Grid::of(Kind::Mk2);
        let (w, h) = grid.picture_size();
        let from = splash(grid, SPLASH_S);
        let tab = RgbImage::from_pixel(w, h, image::Rgb([10, 200, 30]));
        assert_eq!(reveal(&from, &tab, 0.0), from);
        // A third of the way: the middle is the tab's, the corners still the
        // splash's.
        let part = reveal(&from, &tab, 0.35);
        assert_eq!(part.get_pixel(w / 2, h / 2).0, [10, 200, 30]);
        assert_eq!(part.get_pixel(0, 0).0, BACKGROUND);
        // Then all of it.
        assert_eq!(reveal(&from, &tab, 1.0), tab);
    }

    #[test]
    fn the_disconnected_sign_fades_in_then_breathes() {
        assert_eq!(disconnected_strength(0.0), 0.0);
        assert!((disconnected_strength(FADE_S / 2.0) - 1.0).abs() < 1e-3);
        // Then between a third and all of it, never gone.
        let later: Vec<f32> = (0..40)
            .map(|i| disconnected_strength(FADE_S / 2.0 + i as f64 * 0.1))
            .collect();
        assert!(later.iter().all(|&s| (0.33 - 1e-3..=1.0).contains(&s)));
        assert!(later.iter().any(|&s| s < 0.4) && later.iter().any(|&s| s > 0.95));
    }

    #[test]
    fn the_disconnected_sign_covers_the_middle_and_leaves_the_corners() {
        let grid = Grid::of(Kind::Mk2);
        let (w, h) = grid.picture_size();
        let white = RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
        let mut shown = white.clone();
        disconnected(&mut shown, grid, FADE_S / 2.0);
        // The circle's left edge is red; a corner is as it was.
        let radius = h as f32 * 0.42;
        let edge = shown.get_pixel((w as f32 / 2.0 - radius) as u32, h / 2).0;
        assert!(edge[0] > 180 && edge[1] < 100, "red ring: {edge:?}");
        assert_eq!(shown.get_pixel(2, 2).0, [255, 255, 255]);
        // Not shown at all at the start.
        let mut first = white.clone();
        disconnected(&mut first, grid, 0.0);
        assert_eq!(first, white);
    }
}
