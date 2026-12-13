//! Stream Deck support in the app (`docs/streamdeck.md`). So far only
//! [`raster`], which draws egui's output on the CPU for keys. The
//! `deck_render` example compares it with the GPU and shows it on a deck.

pub mod raster;
