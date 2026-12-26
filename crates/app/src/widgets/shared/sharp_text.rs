//! Sharp text on a layer that egui draws larger or smaller: a Group's
//! widgets, or a tab at a scale of its own.
//!
//! egui draws such a layer at its usual size and then stretches the result,
//! letters too, so large text is blurry and small text rough. [`sharpen`]
//! goes over what's on the layer and lays each text out again at the size
//! it ends up on the screen, shrunk back to the layer's, so the stretching
//! only undoes that.
//!
//! Written by Claude.

use std::sync::Arc;

use eframe::egui::emath::TSTransform;
use eframe::egui::epaint::{Galley, Shape, TextShape, text::LayoutJob};
use eframe::egui::{self, LayerId, Pos2};

/// Scales this near 1 leave text as it is.
const NEAR_ONE: f32 = 0.01;

/// Make the text drawn on `layer` so far this frame sharp at `scale`, how
/// much larger egui draws the layer. Call it once a frame, after the last
/// text is drawn.
pub fn sharpen(ctx: &egui::Context, layer: LayerId, scale: f32) {
    if (scale - 1.0).abs() < NEAR_ONE || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    // Three steps, as egui lends its shapes and its fonts one at a time.
    let mut found = Vec::new();
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get(layer) {
            for entry in list.all_entries() {
                collect(&entry.shape, &mut found);
            }
        }
    });
    if found.is_empty() {
        return;
    }
    let mut sharp = found
        .into_iter()
        .map(|old| lay_out_again(ctx, &old, scale))
        .collect::<Vec<_>>()
        .into_iter();
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        for i in 0..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), |entry| {
                replace(&mut entry.shape, &mut sharp);
            });
        }
    });
}

/// The layouts of the texts in `shape`, in order.
fn collect(shape: &Shape, found: &mut Vec<Arc<Galley>>) {
    match shape {
        Shape::Text(text) => found.push(text.galley.clone()),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, found)),
        _ => {}
    }
}

/// Put `sharp` in place of the texts in `shape`, in [`collect`]'s order.
fn replace(shape: &mut Shape, sharp: &mut impl Iterator<Item = Option<Arc<Galley>>>) {
    match shape {
        Shape::Text(text) => {
            if let Some(Some(galley)) = sharp.next() {
                text.galley = galley;
            }
        }
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| replace(s, sharp)),
        _ => {}
    }
}

/// `old` laid out `scale` times as large, then shrunk to `old`'s size.
/// `None` if its lines break differently at that size.
fn lay_out_again(ctx: &egui::Context, old: &Galley, scale: f32) -> Option<Arc<Galley>> {
    let job = scaled(&old.job, scale);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    if galley.rows.len() != old.rows.len() || galley.elided != old.elided {
        return None;
    }
    let mut text = TextShape::new(Pos2::ZERO, galley, egui::Color32::PLACEHOLDER);
    text.transform(TSTransform::from_scaling(1.0 / scale));
    Some(text.galley)
}

/// `job` with every size in it `scale` times as large.
fn scaled(job: &LayoutJob, scale: f32) -> LayoutJob {
    let mut job = job.clone();
    job.wrap.max_width *= scale;
    job.first_row_min_height *= scale;
    for section in &mut job.sections {
        section.leading_space *= scale;
        let format = &mut section.format;
        format.font_id.size *= scale;
        format.extra_letter_spacing *= scale;
        format.line_height = format.line_height.map(|h| h * scale);
        format.expand_bg *= scale;
        format.underline.width *= scale;
        format.strikethrough.width *= scale;
    }
    job
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn text_is_laid_out_for_its_size_on_the_screen_and_stays_in_place() {
        let ctx = egui::Context::default();
        let layer = LayerId::new(egui::Order::Middle, egui::Id::unique("scaled"));
        let mut sizes = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().clone().with_layer_id(layer);
            let font = egui::FontId::proportional(14.0);
            let white = egui::Color32::WHITE;
            let at = Pos2::new(20.0, 30.0);
            painter.text(at, egui::Align2::LEFT_TOP, "Speed", font.clone(), white);
            let two = painter.layout("one\ntwo".into(), font, white, 100.0);
            painter.add(Shape::Vec(vec![Shape::galley(at, two, white)]));
            let texts = |ctx: &egui::Context| {
                let mut found = Vec::new();
                ctx.graphics(|g| {
                    let list = g.get(layer).expect("drawn");
                    let shapes = list.all_entries();
                    shapes.for_each(|e| collect(&e.shape, &mut found));
                });
                found
            };
            let before = texts(ui.ctx());
            sharpen(ui.ctx(), layer, 2.0);
            let after = texts(ui.ctx());
            assert_eq!((before.len(), after.len()), (2, 2));
            for (old, new) in before.iter().zip(&after) {
                let grew = new.size() - old.size();
                assert!(grew.length() < 2.0, "the same size: {grew:?}");
                sizes.push(new.job.sections[0].format.font_id.size);
            }
            // At the usual size, nothing to do.
            sharpen(ui.ctx(), layer, 1.0);
            assert!(Arc::ptr_eq(&texts(ui.ctx())[0], &after[0]));
        });
        out.textures_delta.clear();
        assert!(sizes.iter().all(|s| *s == 28.0), "{sizes:?}");
    }
}
