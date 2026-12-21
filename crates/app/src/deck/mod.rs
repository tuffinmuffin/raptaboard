//! Stream Deck support in the app (`docs/streamdeck.md`). The USB side, the
//! deck thread, is the `raptaboard-deck` crate; here are the rules, with no
//! window of their own:
//!
//! - [`model`]: the decks a Deck tab can be for, and keeping widgets on
//!   their keys.
//! - [`choice`]: which Deck tab the deck shows, picked in the top bar or by
//!   the robot.
//! - [`keys`]: drawing a Deck tab for the keys, and the lit, missed and
//!   held marks over them.
//! - [`raster`]: egui's output drawn on the CPU for keys. The
//!   `deck_render` example compares it with the GPU and shows it on a deck.
//! - [`action`]: what pressing (or holding) a key does.
//! - [`radio`] and [`tint`]: Radio groups, made by the Radio wizard, and
//!   their tints.
//! - [`splash`]: what the deck shows on its own (the splash, no robot).
//!
//! The window's side is in `ui/`: `deck_out.rs` (the deck thread, drawing
//! and presses), `deck_select.rs` (the top bar's dropdown),
//! `deck_settings.rs` (the "Deck key" settings page) and `radio_wizard.rs`.

pub mod action;
pub mod choice;
pub mod keys;
pub mod model;
pub mod radio;
pub mod raster;
pub mod splash;
pub mod tint;
