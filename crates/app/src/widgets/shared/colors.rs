//! Colors used all over raptaboard: the Material Design palette the widgets
//! draw with, colors written as hex text, and blending one color into
//! another.
//!
//! Use these names instead of writing a color's numbers again, so the same
//! red is the same red everywhere. A file can still give a color a name of
//! its own for what it means (`const NEEDLE: Color32 = colors::BLUE;`).

use eframe::egui::Color32;

/// Material red 500: errors, "false", low values.
pub const RED: Color32 = Color32::from_rgb(0xF4, 0x43, 0x36);
/// Material green 500: "true", good values.
pub const GREEN: Color32 = Color32::from_rgb(0x4C, 0xAF, 0x50);
/// Material blue 500: plain fills, information.
pub const BLUE: Color32 = Color32::from_rgb(0x21, 0x96, 0xF3);
/// Material yellow 500: middle values.
pub const YELLOW: Color32 = Color32::from_rgb(0xFF, 0xEB, 0x3B);
/// Material amber 500: warnings.
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xC1, 0x07);
/// Material orange 500: waiting, requested values, past the scale.
pub const ORANGE: Color32 = Color32::from_rgb(0xFF, 0x98, 0x00);
/// Material deep orange 900: orange text on a light background, where
/// [`ORANGE`] is hard to read.
pub const DARK_ORANGE: Color32 = Color32::from_rgb(0xBF, 0x36, 0x0C);
/// Material cyan 500: graph lines, parts on the field.
pub const CYAN: Color32 = Color32::from_rgb(0x00, 0xBC, 0xD4);
/// Material purple 500.
pub const PURPLE: Color32 = Color32::from_rgb(0x9C, 0x27, 0xB0);
/// Material grey 500: unknown or missing.
pub const GREY: Color32 = Color32::from_rgb(0x9E, 0x9E, 0x9E);

/// A color from hex text: `RRGGBB` or `AARRGGBB`, with or without `#`, in
/// any case, spaces around it ignored. `None` if it isn't one (`"none"`,
/// `"orange"`, `"#FFF"`).
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::widgets::shared::colors::parse_hex;
/// assert_eq!(parse_hex("#ff8800"), Some(Color32::from_rgb(0xFF, 0x88, 0x00)));
/// assert_eq!(parse_hex("80FF0000"), Some(Color32::from_rgba_unmultiplied(0xFF, 0, 0, 0x80)));
/// assert_eq!(parse_hex("none"), None);
/// ```
pub fn parse_hex(text: &str) -> Option<Color32> {
    let hex = text.trim().trim_start_matches('#');
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let argb = match hex.len() {
        6 => 0xFF00_0000 | u32::from_str_radix(hex, 16).ok()?,
        8 => u32::from_str_radix(hex, 16).ok()?,
        _ => return None,
    };
    let [a, r, g, b] = argb.to_be_bytes();
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

/// `a` blended toward `b` by `t`: 0 is `a`, 1 is `b`, 0.5 halfway. `t` is
/// kept between 0 and 1. Each channel, see-through-ness included, is
/// blended on its own.
///
/// ```
/// use eframe::egui::Color32;
/// use raptaboard::widgets::shared::colors::mix;
/// let black = Color32::BLACK;
/// let white = Color32::WHITE;
/// assert_eq!(mix(black, white, 0.0), black);
/// assert_eq!(mix(black, white, 0.5), Color32::from_rgb(128, 128, 128));
/// assert_eq!(mix(black, white, 2.0), white);
/// ```
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(ch(ar, br), ch(ag, bg), ch(ab, bb), ch(aa, ba))
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn hex_text_needs_six_or_eight_hex_digits() {
        assert_eq!(parse_hex("00FF00"), Some(Color32::from_rgb(0, 255, 0)));
        assert_eq!(parse_hex("  #0000ff "), Some(Color32::from_rgb(0, 0, 255)));
        assert_eq!(
            parse_hex("#C62828"),
            Some(Color32::from_rgb(0xC6, 0x28, 0x28))
        );
        for bad in ["#FFF", "#GG0000", "", "none", "+12345", "#-12345"] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn blending_keeps_see_through_colors_see_through() {
        let clear = Color32::from_rgba_unmultiplied(255, 0, 0, 0);
        let solid = Color32::from_rgba_unmultiplied(255, 0, 0, 255);
        // Color32 is premultiplied, so a fully clear color has no red left
        // to blend: only its see-through-ness is checked.
        assert_eq!(mix(clear, solid, 0.5).a(), 128);
        assert_eq!(mix(RED, GREEN, -1.0), RED);
    }
}
