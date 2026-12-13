//! Stream Deck support in the app (`docs/streamdeck.md`). So far only the
//! renderer spike: [`raster`] draws egui's output on the CPU, and the
//! ignored `deck_render_spike` test compares it with drawing on the GPU.

pub mod raster;

#[cfg(test)]
mod spike;
