//! Stream Deck support in the app (`docs/streamdeck.md`): [`model`], the
//! decks a Deck tab can be for and keeping widgets on their keys, and
//! [`raster`], which draws egui's output on the CPU for keys. The
//! `deck_render` example compares it with the GPU and shows it on a deck.

pub mod action;
pub mod choice;
pub mod keys;
pub mod model;
pub mod radio;
pub mod raster;
pub mod splash;
pub mod tint;
