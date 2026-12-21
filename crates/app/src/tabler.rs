//! Tabler Icons (<https://tabler.io/icons>, MIT, by Paweł Kuna), built into
//! raptaboard (`docs/streamdeck.md` E2): about 5,700 outline icons and
//! 1,400 filled ones, drawn with an even stroke that reads well on a Stream
//! Deck key. They're named `tabler/arrow-up.svg` (outline) and
//! `tabler/filled/arrow-up.svg`, so they can't collide with images in the
//! images folders, whose names have no `/` (E4); layouts save those names.
//!
//! They're kept compressed in the program (`media/tabler/`, made by
//! `scripts/tabler_icons.py`) and unpacked the first time one is wanted.
//! Each is drawn white (Tabler's `currentColor`), to be tinted when shown.
//!
//! Written by Claude.

use std::sync::OnceLock;

/// What every Tabler icon's name starts with.
pub const PREFIX: &str = "tabler/";

/// What a filled Tabler icon's name starts with.
pub const FILLED_PREFIX: &str = "tabler/filled/";

/// The Tabler Icons version built in.
pub const VERSION: &str = include_str!("../../../media/tabler/VERSION");

/// Tabler Icons' license, for the About window.
pub const LICENSE: &str = include_str!("../../../media/tabler/LICENSE");

/// Every icon, compressed: lines of `style<TAB>name<TAB>words<TAB>body`.
const PACKED: &[u8] = include_bytes!("../../../media/tabler/tabler-icons.zlib");

/// One Tabler icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// Its name as layouts save it: `tabler/arrow-up.svg` or
    /// `tabler/filled/arrow-up.svg`.
    pub name: String,
    /// Words to find it by: its category and Tabler's tags, lower case.
    pub words: String,
    /// Whether it's the filled style (else outline).
    pub filled: bool,
    /// Its shapes: the SVG without its `<svg>` element.
    body: String,
}

/// Every Tabler icon, outline then filled, each in name order. Unpacked
/// the first time (a few milliseconds), then kept.
///
/// ```
/// let icons = raptaboard::tabler::icons();
/// assert!(icons.len() > 7000);
/// assert!(icons.iter().any(|i| i.name == "tabler/arrow-up.svg"));
/// ```
pub fn icons() -> &'static [Icon] {
    static ICONS: OnceLock<Vec<Icon>> = OnceLock::new();
    ICONS.get_or_init(|| {
        let text = miniz_oxide::inflate::decompress_to_vec_zlib(PACKED).unwrap_or_default();
        let text = String::from_utf8(text).unwrap_or_default();
        let mut icons: Vec<Icon> = text
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(4, '\t');
                let (style, name, words, body) =
                    (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
                let filled = style == "filled";
                let name = if filled {
                    format!("{FILLED_PREFIX}{name}.svg")
                } else {
                    format!("{PREFIX}{name}.svg")
                };
                Some(Icon {
                    name,
                    words: words.to_owned(),
                    filled,
                    body: body.to_owned(),
                })
            })
            .collect();
        icons.sort_by(|a, b| a.filled.cmp(&b.filled).then_with(|| a.name.cmp(&b.name)));
        icons
    })
}

/// Whether `name` is a Tabler icon's name (whether or not there is one by
/// that name).
///
/// ```
/// use raptaboard::tabler::is_tabler;
/// assert!(is_tabler("tabler/arrow-up.svg"));
/// assert!(!is_tabler("intake.svg"));
/// ```
pub fn is_tabler(name: &str) -> bool {
    name.starts_with(PREFIX)
}

/// The Tabler icon named `name`, if there is one.
pub fn find(name: &str) -> Option<&'static Icon> {
    if !is_tabler(name) {
        return None;
    }
    let icons = icons();
    let filled = name.starts_with(FILLED_PREFIX);
    icons
        .binary_search_by(|i| {
            i.filled
                .cmp(&filled)
                .then_with(|| i.name.as_str().cmp(name))
        })
        .ok()
        .map(|at| &icons[at])
}

impl Icon {
    /// Its short name: `arrow-up`, for the picker's tiles.
    ///
    /// ```
    /// let icon = raptaboard::tabler::find("tabler/filled/heart.svg").unwrap();
    /// assert_eq!(icon.short_name(), "heart");
    /// ```
    pub fn short_name(&self) -> &str {
        let name = self
            .name
            .strip_prefix(FILLED_PREFIX)
            .or_else(|| self.name.strip_prefix(PREFIX))
            .unwrap_or(&self.name);
        name.strip_suffix(".svg").unwrap_or(name)
    }

    /// The icon as a whole SVG, 24 by 24, drawn in white (to be tinted
    /// when shown).
    ///
    /// ```
    /// let svg = raptaboard::tabler::find("tabler/arrow-up.svg").unwrap().svg();
    /// assert!(svg.starts_with("<svg") && svg.contains("stroke=\"#FFFFFF\""));
    /// ```
    pub fn svg(&self) -> String {
        let paint = if self.filled {
            r##"fill="#FFFFFF""##
        } else {
            r##"fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""##
        };
        let body = self.body.replace("currentColor", "#FFFFFF");
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" {paint}>{body}</svg>"#
        )
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn both_styles_are_there_and_found_by_name() {
        let icons = icons();
        let filled = icons.iter().filter(|i| i.filled).count();
        assert!(filled > 1300, "{filled}");
        assert!(icons.len() - filled > 5500, "{}", icons.len());
        for i in icons.iter().step_by(97) {
            assert_eq!(find(&i.name), Some(i), "{}", i.name);
        }
        assert_eq!(find("tabler/no-such-icon.svg"), None);
        assert_eq!(find("arrow-up.svg"), None);
        // Searchable by Tabler's words.
        let up = find("tabler/arrow-up.svg").unwrap();
        assert!(up.words.contains("north"), "{}", up.words);
        assert_eq!(VERSION.trim().split('.').count(), 3);
        assert!(LICENSE.contains("MIT License"));
    }

    #[test]
    fn every_icon_draws() {
        for i in icons().iter().step_by(13) {
            let decoded = crate::images::decode(i.svg().as_bytes(), &i.name, 48)
                .unwrap_or_else(|| panic!("{} doesn't draw", i.name));
            // Something drawn, and only white.
            let painted: Vec<&[u8]> = decoded.pixels.chunks(4).filter(|p| p[3] > 200).collect();
            assert!(!painted.is_empty(), "{} is empty", i.name);
            assert!(
                painted
                    .iter()
                    .all(|p| p[0] > 200 && p[1] > 200 && p[2] > 200),
                "{} isn't white",
                i.name
            );
        }
    }
}
