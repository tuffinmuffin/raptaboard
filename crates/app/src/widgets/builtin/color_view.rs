//! Single Color View and Multi Color View: colors sent as hex text, or as
//! WPILib 2027's `Color` and `Color8Bit` structs.
//!
//! Single Color View fills with one color from a string such as
//! `"#FF8800"` (`RRGGBB`) or `"#80FF8800"` (`AARRGGBB`). Multi Color View
//! takes a string array and blends the colors left to right. Both read the
//! text as Elastic does; neither has settings.

use eframe::egui::{self, Color32, CornerRadius, Rect};
use nt4::Value;
use serde_json::{Map, Value as Json};

use crate::widgets::shared::{card, colors, props};
use crate::widgets::{ValueInfo, WidgetType};

/// The Single Color View widget (Elastic's `"Single Color View"`).
pub struct SingleColorView;
/// The Multi Color View widget (Elastic's `"Multi Color View"`).
pub struct MultiColorView;

/// WPILib 2027's color structs, as NT types: red, green and blue as doubles
/// from 0 to 1, or as whole bytes.
const COLOR: &str = "struct:Color";
const COLOR_8_BIT: &str = "struct:Color8Bit";

/// The colors in `bytes`, one or more structs of NT type `nt_type` (an array's
/// too). None if it's another type, or the bytes don't fit it.
fn struct_colors(nt_type: &str, bytes: &[u8]) -> Vec<Color32> {
    match nt_type.trim_end_matches("[]") {
        COLOR_8_BIT => match bytes.as_chunks::<3>() {
            (colors, []) => colors
                .iter()
                .map(|&[r, g, b]| Color32::from_rgb(r, g, b))
                .collect(),
            _ => Vec::new(),
        },
        COLOR => match bytes.as_chunks::<8>().0.as_chunks::<3>() {
            (colors, []) if bytes.len().is_multiple_of(8) => {
                // `as` keeps it from 0 to 255, and makes NaN 0.
                let byte = |d: [u8; 8]| (f64::from_le_bytes(d) * 255.0).round() as u8;
                colors
                    .iter()
                    .map(|&[r, g, b]| Color32::from_rgb(byte(r), byte(g), byte(b)))
                    .collect()
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Fill `rect` with `colors` blended evenly from left to right.
fn draw_gradient(painter: &egui::Painter, rect: Rect, colors: &[Color32]) {
    let mut mesh = egui::Mesh::default();
    let steps = colors.len().max(2) - 1;
    for (i, &color) in colors.iter().enumerate() {
        let x = rect.min.x + rect.width() * i as f32 / steps as f32;
        mesh.colored_vertex(egui::pos2(x, rect.min.y), color);
        mesh.colored_vertex(egui::pos2(x, rect.max.y), color);
        if i > 0 {
            let n = (i * 2) as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

impl WidgetType for SingleColorView {
    fn names(&self) -> &'static [&'static str] {
        &["Single Color View"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn shows(&self, nt_type: &str) -> bool {
        matches!(nt_type, "string" | COLOR | COLOR_8_BIT)
    }

    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        p: &Map<String, Json>,
        value: Option<&Value>,
    ) {
        let color = match value {
            Some(Value::String(text)) => colors::parse_hex(text),
            Some(Value::Raw(bytes)) => {
                let all = struct_colors(props::text(p, props::DATA_TYPE, ""), bytes);
                all.first().copied()
            }
            Some(_) => return card::draw_message(painter, visuals, rect, "not text"),
            None => return card::draw_message(painter, visuals, rect, "no value"),
        };
        match color {
            Some(color) => {
                painter.rect_filled(rect, CornerRadius::same(card::BODY_CORNER_RADIUS), color);
            }
            None => card::draw_message(painter, visuals, rect, "not a color"),
        }
    }

    fn settings(&self, _: &mut egui::Ui, _: &mut Map<String, Json>, _: ValueInfo<'_>) {}

    fn setting_keys(&self) -> &'static [&'static str] {
        &[]
    }
}

impl WidgetType for MultiColorView {
    fn names(&self) -> &'static [&'static str] {
        &["Multi Color View"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn shows(&self, nt_type: &str) -> bool {
        matches!(
            nt_type,
            "string[]" | "struct:Color[]" | "struct:Color8Bit[]"
        )
    }

    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        p: &Map<String, Json>,
        value: Option<&Value>,
    ) {
        let colors: Vec<Color32> = match value {
            Some(Value::StringArray(texts)) => {
                texts.iter().filter_map(|t| colors::parse_hex(t)).collect()
            }
            Some(Value::Raw(bytes)) => struct_colors(props::text(p, props::DATA_TYPE, ""), bytes),
            Some(_) => return card::draw_message(painter, visuals, rect, "not a string array"),
            None => return card::draw_message(painter, visuals, rect, "no value"),
        };
        match colors.as_slice() {
            [] => card::draw_message(painter, visuals, rect, "no colors"),
            // One color fills it all, as Elastic does.
            [one] => draw_gradient(painter, rect, &[*one, *one]),
            many => draw_gradient(painter, rect, many),
        }
    }

    fn settings(&self, _: &mut egui::Ui, _: &mut Map<String, Json>, _: ValueInfo<'_>) {}

    fn setting_keys(&self) -> &'static [&'static str] {
        &[]
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn wpilibs_color_structs_are_read() {
        let doubles = |v: &[f64]| -> Vec<u8> { v.iter().flat_map(|d| d.to_le_bytes()).collect() };
        let orange = Color32::from_rgb(255, 128, 0);
        assert_eq!(struct_colors(COLOR, &doubles(&[1.0, 0.5, 0.0])), [orange]);
        assert_eq!(struct_colors(COLOR_8_BIT, &[255, 128, 0]), [orange]);
        // Arrays, and channels past their ends.
        let two = doubles(&[2.0, 0.5, -1.0, f64::NAN, 0.0, 1.0]);
        let both = [orange, Color32::BLUE];
        assert_eq!(struct_colors("struct:Color[]", &two), both);
        let bytes = [255, 128, 0, 0, 0, 255];
        assert_eq!(struct_colors("struct:Color8Bit[]", &bytes), both);
        // Cut short, or something else.
        assert!(struct_colors(COLOR, &two[..20]).is_empty());
        assert!(struct_colors(COLOR_8_BIT, &bytes[..4]).is_empty());
        assert!(struct_colors("struct:Pose2d", &two[..24]).is_empty());
        assert!(SingleColorView.shows(COLOR) && !SingleColorView.shows("struct:Color[]"));
        assert!(MultiColorView.shows("struct:Color8Bit[]") && !MultiColorView.shows(COLOR));
    }

    /// The colors a widget fills with, or none for a message.
    fn filled(ty: &dyn WidgetType, data_type: &str, value: Value) -> Vec<Color32> {
        let ctx = egui::Context::default();
        let p = serde_json::json!({"data_type": data_type});
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(90.0, 50.0));
            let (painter, visuals) = (ui.painter(), ui.visuals());
            ty.draw_body(painter, visuals, rect, p.as_object().unwrap(), Some(&value));
        });
        output.textures_delta.clear();
        let shapes = output.shapes.into_iter();
        shapes
            .flat_map(|s| match s.shape {
                egui::epaint::Shape::Rect(r) => vec![r.fill],
                egui::epaint::Shape::Mesh(m) => {
                    m.vertices.iter().step_by(2).map(|v| v.color).collect()
                }
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn text_and_structs_fill_the_same() {
        let orange = Color32::from_rgb(255, 128, 0);
        let raw = |bytes: &[u8]| Value::Raw(bytes.to_vec());
        let one = &SingleColorView;
        let text = |t: &str| Value::String(t.into());
        assert_eq!(filled(one, "string", text("#FF8000")), [orange]);
        assert_eq!(filled(one, COLOR_8_BIT, raw(&[255, 128, 0])), [orange]);
        assert!(filled(one, "string", text("orange")).is_empty());
        assert!(filled(one, "struct:Pose2d", raw(&[1, 2, 3])).is_empty());
        let many = &MultiColorView;
        let ty = "struct:Color8Bit[]";
        let two = filled(many, ty, raw(&[255, 128, 0, 0, 0, 255]));
        assert_eq!(two, [orange, Color32::BLUE]);
        let same = filled(many, ty, raw(&[255, 128, 0]));
        assert_eq!(same, [orange, orange]);
        assert!(filled(many, ty, raw(&[])).is_empty());
    }

    #[test]
    fn gradients_have_a_quad_between_each_pair() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(90.0, 10.0));
            draw_gradient(
                ui.painter(),
                rect,
                &[Color32::RED, Color32::GREEN, Color32::BLUE],
            );
        });
        output.textures_delta.clear();
        let mesh = output
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                egui::epaint::Shape::Mesh(m) => Some(m),
                _ => None,
            })
            .unwrap();
        // Three colors: six corners, two quads (four triangles).
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.indices.len(), 12);
        assert_eq!(mesh.vertices[4].pos.x, 90.0);
    }
}
