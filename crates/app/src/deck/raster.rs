//! Drawing egui's output into pixels on the CPU, for Stream Deck keys
//! (`docs/streamdeck.md` "Rendering", the CPU route): egui turns shapes into
//! triangles ([`egui::Context::tessellate`]), and [`Raster`] fills them, with
//! each corner's color and the font atlas or an image blended in.
//!
//! egui smooths edges itself (a thin fading strip along each one), so the
//! triangles need no extra smoothing here. Colors are blended as egui's own
//! renderers do: premultiplied alpha, in sRGB (not linear).
//!
//! Written by Claude.

use std::collections::HashMap;

use eframe::egui::{
    self, Color32, ColorImage, Pos2, TextureFilter, TextureId, epaint::ClippedPrimitive,
    epaint::Primitive, epaint::textures::TexturesDelta,
};

/// One of egui's textures, kept on the CPU: the font atlas, or an image.
struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
    /// Whether to take the nearest pixel when scaling (`TextureFilter::Nearest`)
    /// rather than blend the four nearest.
    nearest: bool,
}

/// Draws egui's triangles into pictures, keeping the textures egui gives it.
///
/// Each frame: hand it the frame's texture changes with [`apply`](Self::apply),
/// then draw with [`draw`](Self::draw).
#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
}

impl Raster {
    /// A rasterizer with no textures yet.
    pub fn new() -> Raster {
        Raster::default()
    }

    /// Takes a frame's new, changed and freed textures (its
    /// [`egui::FullOutput::textures_delta`]), leaving `delta` empty, as
    /// egui's own renderers do.
    pub fn apply(&mut self, delta: &mut TexturesDelta) {
        for (id, change) in delta
            .set
            .iter()
            .flat_map(|(id, changes)| changes.iter().map(move |c| (id, c)))
        {
            let egui::ImageData::Color(image) = &change.image;
            let nearest = change.options.magnification == TextureFilter::Nearest;
            match change.pos {
                // A whole new texture.
                None => {
                    self.textures.insert(
                        *id,
                        Texture {
                            size: image.size,
                            pixels: image.pixels.clone(),
                            nearest,
                        },
                    );
                }
                // A part of one already sent (new letters in the font atlas).
                Some([x0, y0]) => {
                    let Some(texture) = self.textures.get_mut(id) else {
                        continue;
                    };
                    let [w, h] = image.size;
                    for y in 0..h {
                        let ty = y0 + y;
                        if ty >= texture.size[1] {
                            break;
                        }
                        for x in 0..w {
                            let tx = x0 + x;
                            if tx < texture.size[0] {
                                texture.pixels[ty * texture.size[0] + tx] = image.pixels[y * w + x];
                            }
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
        delta.clear();
    }

    /// Draws a frame's triangles (from [`egui::Context::tessellate`]) over a
    /// picture `size` pixels big filled with `background`. Positions are in
    /// egui points, `pixels_per_point` pixels each.
    pub fn draw(
        &self,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
        size: [usize; 2],
        background: Color32,
    ) -> ColorImage {
        let mut picture = ColorImage::filled(size, background);
        for clipped in primitives {
            let Primitive::Mesh(mesh) = &clipped.primitive else {
                continue; // paint callbacks are for GPUs only
            };
            let texture = self.textures.get(&mesh.texture_id);
            let clip = clipped.clip_rect * pixels_per_point;
            let clip = [
                clip.min.x.max(0.0).round() as usize,
                clip.min.y.max(0.0).round() as usize,
                (clip.max.x.round().max(0.0) as usize).min(size[0]),
                (clip.max.y.round().max(0.0) as usize).min(size[1]),
            ];
            for corners in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|i| &mesh.vertices[corners[i] as usize]);
                fill_triangle(&mut picture, clip, [a, b, c], pixels_per_point, texture);
            }
        }
        picture
    }
}

/// Twice the signed area of the triangle `a`, `b`, `p`: which side of the
/// line from `a` to `b` the point `p` is on.
fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// Fills one triangle, sampling each pixel at its center.
fn fill_triangle(
    picture: &mut ColorImage,
    clip: [usize; 4],
    corners: [&egui::epaint::Vertex; 3],
    pixels_per_point: f32,
    texture: Option<&Texture>,
) {
    let [p0, p1, p2] = corners.map(|v| (v.pos.to_vec2() * pixels_per_point).to_pos2());
    let area = edge(p0, p1, p2);
    if area.abs() < 1e-6 {
        return;
    }
    let left = p0.x.min(p1.x).min(p2.x).floor().max(clip[0] as f32) as usize;
    let top = p0.y.min(p1.y).min(p2.y).floor().max(clip[1] as f32) as usize;
    let right = (p0.x.max(p1.x).max(p2.x).ceil().max(0.0) as usize).min(clip[2]);
    let bottom = (p0.y.max(p1.y).max(p2.y).ceil().max(0.0) as usize).min(clip[3]);
    let colors = corners.map(|v| v.color.to_array().map(f32::from));
    let uvs = corners.map(|v| v.uv);
    let width = picture.size[0];

    for y in top..bottom {
        for x in left..right {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(p1, p2, p) / area;
            let w1 = edge(p2, p0, p) / area;
            let w2 = edge(p0, p1, p) / area;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let mut color = [0.0; 4];
            for (i, channel) in color.iter_mut().enumerate() {
                *channel = w0 * colors[0][i] + w1 * colors[1][i] + w2 * colors[2][i];
            }
            if let Some(texture) = texture {
                let uv = Pos2::new(
                    w0 * uvs[0].x + w1 * uvs[1].x + w2 * uvs[2].x,
                    w0 * uvs[0].y + w1 * uvs[1].y + w2 * uvs[2].y,
                );
                let sample = sample(texture, uv);
                for (channel, s) in color.iter_mut().zip(sample) {
                    *channel *= s / 255.0;
                }
            }
            let dst = &mut picture.pixels[y * width + x];
            *dst = blend(*dst, color);
        }
    }
}

/// A texture's color at `uv` (0 to 1 across it), premultiplied, 0 to 255 a
/// channel.
fn sample(texture: &Texture, uv: Pos2) -> [f32; 4] {
    let [w, h] = texture.size;
    // Off the edge, the edge pixel (as GPUs' clamp-to-edge does).
    let at = |x: f32, y: f32| {
        let x = (x.max(0.0) as usize).min(w - 1);
        let y = (y.max(0.0) as usize).min(h - 1);
        texture.pixels[y * w + x].to_array()
    };
    let x = uv.x * w as f32 - 0.5;
    let y = uv.y * h as f32 - 0.5;
    if texture.nearest {
        return at(x.round(), y.round()).map(f32::from);
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let [a, b, c, d] = [
        at(x0, y0),
        at(x0 + 1.0, y0),
        at(x0, y0 + 1.0),
        at(x0 + 1.0, y0 + 1.0),
    ];
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
        out[i] = top * (1.0 - fy) + bottom * fy;
    }
    out
}

/// Puts a premultiplied color (0 to 255 a channel) over a pixel.
fn blend(dst: Color32, src: [f32; 4]) -> Color32 {
    let keep = 1.0 - src[3] / 255.0;
    let d = dst.to_array();
    let mix = |i: usize| (src[i] + f32::from(d[i]) * keep).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(mix(0), mix(1), mix(2), mix(3))
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    /// One frame of a small egui window drawing `paint`, rasterized.
    fn rasterize(size: [usize; 2], paint: impl Fn(&egui::Painter)) -> ColorImage {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(size[0] as f32, size[1] as f32),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| paint(ui.painter()));
        let mut raster = Raster::new();
        raster.apply(&mut output.textures_delta);
        let primitives = ctx.tessellate(std::mem::take(&mut output.shapes), 1.0);
        raster.draw(&primitives, 1.0, size, Color32::BLACK)
    }

    #[test]
    fn a_boolean_box_on_a_key_shows_its_color() {
        use crate::widgets::builtin::boolean_box::{DEFAULT_FALSE_COLOR, DEFAULT_TRUE_COLOR};
        let widget = |title: &str| raptaboard_layout::WidgetContainer {
            title: title.into(),
            rect: raptaboard_layout::Rect {
                x: 0.0,
                y: 0.0,
                width: 72.0,
                height: 72.0,
            },
            widget_type: "Boolean Box".into(),
            properties: Default::default(),
            extra: Default::default(),
        };
        let boolean_box = crate::widgets::find("Boolean Box").expect("built in");
        // Two keys side by side, as on a deck: true, then false.
        let picture = rasterize([144, 72], |p| {
            let visuals = egui::Visuals::dark();
            for (i, on) in [true, false].into_iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    Pos2::new(72.0 * i as f32, 0.0),
                    egui::vec2(72.0, 72.0),
                );
                let value = nt4::Value::Boolean(on);
                boolean_box.draw(p, &visuals, rect, &widget("Intake"), Some(&value));
            }
        });
        // The middle of each key's body, below the title.
        assert_eq!(picture.pixels[48 * 144 + 36], DEFAULT_TRUE_COLOR);
        assert_eq!(picture.pixels[48 * 144 + 108], DEFAULT_FALSE_COLOR);
    }

    #[test]
    fn a_filled_rectangle_covers_its_pixels() {
        let picture = rasterize([20, 20], |p| {
            p.rect_filled(
                egui::Rect::from_min_max(Pos2::new(5.0, 5.0), Pos2::new(15.0, 15.0)),
                0,
                Color32::RED,
            );
        });
        assert_eq!(picture.pixels[10 * 20 + 10], Color32::RED, "inside");
        assert_eq!(picture.pixels[20 + 1], Color32::BLACK, "outside");
    }

    #[test]
    fn text_draws_from_the_font_atlas() {
        let picture = rasterize([60, 30], |p| {
            p.text(
                Pos2::new(2.0, 2.0),
                egui::Align2::LEFT_TOP,
                "Hi",
                egui::FontId::proportional(20.0),
                Color32::WHITE,
            );
        });
        let lit = picture.pixels.iter().filter(|c| c.r() > 128).count();
        assert!(lit > 20, "{lit} pixels lit");
    }

    /// A user texture: `size` pixels of `color`.
    fn texture(raster: &mut Raster, id: u64, size: [usize; 2], color: Color32, nearest: bool) {
        let options = if nearest {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };
        let mut delta = TexturesDelta::default();
        delta.set.insert(
            TextureId::User(id),
            [egui::epaint::ImageDelta::full(
                ColorImage::filled(size, color),
                options,
            )]
            .into(),
        );
        raster.apply(&mut delta);
    }

    /// Draws texture `id` over the whole of a `size` picture.
    fn draw_texture(raster: &Raster, id: u64, size: usize) -> ColorImage {
        let mut mesh = egui::Mesh::with_texture(TextureId::User(id));
        let rect = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(size as f32, size as f32));
        mesh.add_rect_with_uv(
            rect,
            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        let primitives = [ClippedPrimitive {
            clip_rect: rect,
            primitive: Primitive::Mesh(mesh),
        }];
        raster.draw(&primitives, 1.0, [size, size], Color32::BLACK)
    }

    #[test]
    fn part_of_a_texture_can_be_replaced() {
        let mut raster = Raster::new();
        texture(&mut raster, 1, [4, 4], Color32::RED, true);
        // The right half turns blue, as egui sends new letters for the font
        // atlas.
        let mut delta = TexturesDelta::default();
        delta.set.insert(
            TextureId::User(1),
            [egui::epaint::ImageDelta::partial(
                [2, 0],
                ColorImage::filled([4, 4], Color32::BLUE), // too big: clipped
                egui::TextureOptions::NEAREST,
            )]
            .into(),
        );
        raster.apply(&mut delta);
        let picture = draw_texture(&raster, 1, 8);
        assert_eq!(picture.pixels[4 * 8 + 1], Color32::RED, "left half");
        assert_eq!(picture.pixels[4 * 8 + 6], Color32::BLUE, "right half");
    }

    #[test]
    fn a_freed_texture_draws_as_plain_color() {
        let mut raster = Raster::new();
        texture(&mut raster, 2, [2, 2], Color32::RED, false);
        let mut delta = TexturesDelta::default();
        delta.free.insert(TextureId::User(2));
        // A change to a texture that isn't there is ignored.
        delta.set.insert(
            TextureId::User(3),
            [egui::epaint::ImageDelta::partial(
                [0, 0],
                ColorImage::filled([1, 1], Color32::BLUE),
                egui::TextureOptions::LINEAR,
            )]
            .into(),
        );
        raster.apply(&mut delta);
        // With no texture, the mesh's own color (white) is drawn.
        assert_eq!(draw_texture(&raster, 2, 4).pixels[5], Color32::WHITE);
    }

    #[test]
    fn nearest_sampling_keeps_pixels_sharp() {
        let mut raster = Raster::new();
        // A 2 × 1 texture, black then white, stretched over 8 pixels.
        let mut delta = TexturesDelta::default();
        let mut image = ColorImage::filled([2, 1], Color32::BLACK);
        image.pixels[1] = Color32::WHITE;
        delta.set.insert(
            TextureId::User(4),
            [egui::epaint::ImageDelta::full(
                image,
                egui::TextureOptions::NEAREST,
            )]
            .into(),
        );
        raster.apply(&mut delta);
        let picture = draw_texture(&raster, 4, 8);
        // No grey in between: each half is one texture pixel.
        assert_eq!(picture.pixels[3], Color32::BLACK);
        assert_eq!(picture.pixels[4], Color32::WHITE);
    }

    #[test]
    fn a_flat_triangle_draws_nothing() {
        let raster = Raster::new();
        let mut mesh = egui::Mesh::default();
        for x in [0.0, 5.0, 10.0] {
            mesh.colored_vertex(Pos2::new(x, x), Color32::RED);
        }
        mesh.add_triangle(0, 1, 2);
        let primitives = [ClippedPrimitive {
            clip_rect: egui::Rect::EVERYTHING,
            primitive: Primitive::Mesh(mesh),
        }];
        let picture = raster.draw(&primitives, 1.0, [10, 10], Color32::BLACK);
        assert!(picture.pixels.iter().all(|p| *p == Color32::BLACK));
    }
}
