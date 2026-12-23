//! Camera Stream: the pictures of a camera robot code streams. Dragging a
//! camera's table (under `/CameraPublisher/`) from the tree makes one.
//!
//! The settings ask the camera for a lower rate, size or quality, so the
//! robot sends less; with **Low rate** turned on there, a tap on the picture
//! switches to a low rate and back. A picture that has stopped is dimmed and says for how long:
//! an old view that looks live is worse than none. [`crate::cameras`] reads
//! the streams, only while they're drawn.
//!
//! The settings are Elastic's, by its names. WebRTC (`whep:`) streams aren't
//! read yet.

use std::time::Duration;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Vec2};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::cameras::{self, Picture};
use crate::types::camera::{self, Address, Ask};
use crate::widgets::shared::{card, colors, props};
use crate::widgets::{Live, Server, ValueInfo, WidgetType};

/// Pictures a second to ask for (Elastic's).
pub const FPS: &str = "fps";
/// The size to ask for, `[width, height]` (Elastic's).
pub const RESOLUTION: &str = "resolution";
/// The JPEG quality to ask for, 1 to 100 (Elastic's).
pub const COMPRESSION: &str = "compression";
/// Quarter turns clockwise (Elastic's).
pub const ROTATION: &str = "rotation_turns";
/// Which kind of stream (Elastic's); kept, not used yet.
pub const STREAM_TYPE: &str = "stream_type";
/// Whether the rate and traffic are shown.
pub const SHOW_RATE: &str = "show_rate";
/// Whether a tap on the picture switches to the low rate and back.
pub const TAP_LOW_RATE: &str = "tap_low_rate";
/// Pictures a second at the low rate.
pub const LOW_FPS: &str = "low_fps";

const DEFAULT_LOW_FPS: i64 = 5;
/// A picture this old has stopped, unless fewer were asked for.
const OLD: Duration = Duration::from_secs(1);
/// Sizes to offer when the camera doesn't say its own.
const COMMON_SIZES: [(u32, u32); 5] = [(1280, 720), (640, 480), (320, 240), (160, 120), (80, 60)];

/// The Camera Stream widget.
pub struct CameraStream;

/// A whole number setting over 0, as Elastic saves them: -1 or 0 is not set.
fn set_number(p: &Map<String, Json>, key: &str) -> Option<u32> {
    let n = props::number(p, key, 0.0).round();
    (1.0..=100_000.0).contains(&n).then_some(n as u32)
}

/// The size in settings `p`, if both its numbers are.
fn size(p: &Map<String, Json>) -> Option<(u32, u32)> {
    let sides = p.get(RESOLUTION)?.as_array()?;
    let side = |i: usize| {
        let n = sides.get(i)?.as_f64()?.round();
        (1.0..=100_000.0).contains(&n).then_some(n as u32)
    };
    Some((side(0)?, side(1)?))
}

/// What settings `p` ask the camera for, at the low rate if `low`.
fn ask(p: &Map<String, Json>, low: bool) -> Ask {
    let fps = set_number(p, FPS);
    let low_fps = set_number(p, LOW_FPS).unwrap_or(DEFAULT_LOW_FPS as u32);
    Ask {
        fps: if low {
            Some(fps.map_or(low_fps, |fps| fps.min(low_fps)))
        } else {
            fps
        },
        size: size(p),
        quality: set_number(p, COMPRESSION).map(|q| q.min(100)),
    }
}

/// How old a picture may be before it's called stopped: three pictures at
/// the rate asked for, at least [`OLD`].
fn old_after(ask: Ask) -> Duration {
    ask.fps
        .map_or(OLD, |fps| OLD.max(Duration::from_secs(3) / fps))
}

fn strings(value: Option<&&Value>) -> Option<Vec<String>> {
    match value {
        Some(Value::StringArray(all)) => Some(all.to_vec()),
        _ => None,
    }
}

/// Whether the camera `table` is at its low rate, in this window until it
/// closes, in the widgets that can switch it.
fn low_rate_id(table: &str) -> egui::Id {
    egui::Id::unique(("camera low rate", table))
}

fn sizes_id(table: &str) -> egui::Id {
    egui::Id::unique(("camera sizes", table))
}

/// The largest rectangle in the middle of `rect` shaped as `size`.
fn fitted(rect: Rect, size: Vec2) -> Rect {
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    Rect::from_center_size(rect.center(), size * scale)
}

/// The picture's size on the screen's shape after `turns` quarter turns.
fn turned(size: Vec2, turns: i64) -> Vec2 {
    if turns % 2 == 0 { size } else { size.yx() }
}

/// Which corner of the picture (0 to 1 each way) is at each corner of the
/// screen, clockwise from the top left, after `turns` quarter turns
/// clockwise.
fn corners(turns: i64) -> [Pos2; 4] {
    let mut corners = [
        egui::pos2(0.0, 0.0),
        egui::pos2(1.0, 0.0),
        egui::pos2(1.0, 1.0),
        egui::pos2(0.0, 1.0),
    ];
    corners.rotate_right(turns.rem_euclid(4) as usize);
    corners
}

/// The newest picture on the graphics card, for one widget.
#[derive(Clone)]
struct Uploaded {
    number: u64,
    texture: egui::TextureHandle,
}

/// Draw `picture` as big as fits in `rect`, in `tint`.
fn draw_picture(ui: &egui::Ui, rect: Rect, picture: &Picture, turns: i64, tint: Color32) {
    let id = ui.scope_id().with("camera picture");
    let ctx = ui.ctx();
    let mut uploaded = ctx
        .data(|d| d.get_temp::<Uploaded>(id))
        .unwrap_or_else(|| Uploaded {
            number: picture.number,
            texture: ctx.load_texture(
                "camera",
                picture.image.clone(),
                egui::TextureOptions::LINEAR,
            ),
        });
    if uploaded.number != picture.number {
        uploaded.number = picture.number;
        uploaded
            .texture
            .set(picture.image.clone(), egui::TextureOptions::LINEAR);
    }
    let shape = turned(uploaded.texture.size_vec2(), turns);
    let at = fitted(rect, shape);
    let mut mesh = egui::Mesh::with_texture(uploaded.texture.id());
    let places = [
        at.left_top(),
        at.right_top(),
        at.right_bottom(),
        at.left_bottom(),
    ];
    for (pos, uv) in places.into_iter().zip(corners(turns)) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
    ctx.data_mut(|d| d.insert_temp(id, uploaded));
}

/// Write `text` over the picture, on a dark strip so it reads on anything.
fn write_over(painter: &egui::Painter, at: Pos2, align: Align2, text: &str, size: f32) {
    let font = egui::FontId::proportional(size);
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let place = align.anchor_size(at, galley.size() + egui::vec2(8.0, 4.0));
    painter.rect_filled(place, 3.0, Color32::from_black_alpha(170));
    painter.galley(place.min + egui::vec2(4.0, 2.0), galley, Color32::WHITE);
}

/// The tag in the bottom right corner saying which rate is on, above the
/// traffic readout where there's no room beside it (`above`). With
/// `area`, a click or tap anywhere in it switches; `None` while it can't.
fn rate_tag(
    ui: &mut egui::Ui,
    rect: Rect,
    area: Option<Rect>,
    on: bool,
    fps: u32,
    above: bool,
) -> bool {
    // Under the tag, so the tag's own name and hover text still work.
    let picture = area.map(|area| {
        ui.interact(area, ui.scope_id().with("switch rate"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    });
    let font = egui::FontId::proportional(11.0);
    let text = if on { "Low rate" } else { "Full rate" };
    let (fill, color) = if on {
        (colors::AMBER, Color32::BLACK)
    } else {
        (Color32::from_black_alpha(170), Color32::WHITE)
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let up = if above { 22.0 } else { 4.0 };
    let at = rect.right_bottom() - egui::vec2(4.0, up);
    let place = Align2::RIGHT_BOTTOM.anchor_size(at, galley.size() + egui::vec2(8.0, 4.0));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(place, 3.0, fill);
    painter.galley(place.min + egui::vec2(4.0, 2.0), galley, color);
    let sense = if area.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let tag = ui.interact(place, ui.scope_id().with("rate tag"), sense);
    tag.widget_info(|| {
        let kind = egui::accesskit::Role::Switch;
        egui::WidgetInfo::selected(kind, area.is_some(), on, "Low rate")
    });
    let clicked = tag.clicked() || picture.is_some_and(|p| p.clicked());
    tag.on_hover_text(format!(
        "Tap the picture to switch between the full rate and {fps} pictures a second, \
         which saves network traffic"
    ));
    clicked
}

impl WidgetType for CameraStream {
    fn names(&self) -> &'static [&'static str] {
        &[camera::TYPE]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn table_types(&self) -> &'static [&'static str] {
        &[camera::TYPE]
    }

    /// Only for where the camera is: each picture asks for a redraw itself.
    fn default_period(&self) -> f64 {
        0.25
    }

    fn extra_topics(&self, p: &Map<String, Json>, _: Server<'_>) -> Vec<String> {
        let table = props::text(p, "topic", "");
        if table.is_empty() {
            return Vec::new();
        }
        ["streams", "modes"]
            .map(|t| format!("{table}/{t}"))
            .to_vec()
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let body = card::draw_card(
            ui.painter(),
            ui.visuals(),
            rect,
            &widget.title,
            &widget.properties,
        );
        // Up to the card's edge: a picture needs no margin.
        self.show_body(ui, body.shrink(card::BORDER_WIDTH), widget, live)
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        // Scrolled out of sight: not drawn, so its stream stops.
        if !ui.is_rect_visible(rect) {
            return None;
        }
        let p = &widget.properties;
        let table = props::text(p, "topic", "").trim_end_matches('/');
        let topic = |name: &str| live.frame.others.get(format!("{table}/{name}").as_str());
        if let Some(modes) = strings(topic("modes")) {
            ui.ctx()
                .data_mut(|d| d.insert_temp(sizes_id(table), camera::sizes(&modes)));
        }
        let ctx = ui.ctx().clone();
        let window = crate::plugins::window_of(&ctx);
        let can_switch = props::flag(p, TAP_LOW_RATE, false);
        let low = can_switch
            && window
                .data(|d| d.get_temp(low_rate_id(table)))
                .unwrap_or(false);
        let (ask_low, ask) = (ask(p, true), ask(p, low));
        let streams = cameras::known_addresses(&ctx, table, strings(topic("streams")));
        let addresses: Vec<Address> = camera::mjpeg_addresses(&streams)
            .iter()
            .filter_map(|a| Address::parse(a))
            .collect();

        let mut size = None;
        let mut shown = String::new();
        let message = if streams.is_empty() {
            Some("no camera".to_owned())
        } else if addresses.is_empty() {
            Some("no MJPEG stream (WebRTC isn't supported yet)".to_owned())
        } else {
            let view = cameras::watch(&ctx, table, &addresses, ask);
            match view.picture {
                None => Some(view.problem.unwrap_or_else(|| "connecting…".to_owned())),
                Some(picture) => {
                    let age = picture.at.elapsed();
                    let stopped = age > old_after(ask);
                    let turns = props::number(p, ROTATION, 0.0) as i64;
                    let tint = if stopped {
                        Color32::from_gray(90)
                    } else {
                        Color32::WHITE
                    };
                    draw_picture(ui, rect, &picture, turns, tint);
                    size = Some(picture.image.size);
                    if props::flag(p, SHOW_RATE, false) {
                        let text = format!("{:.0} fps  {:.1} Mbit/s", view.fps, view.mbps);
                        let at = rect.left_bottom() + egui::vec2(4.0, -4.0);
                        write_over(ui.painter(), at, Align2::LEFT_BOTTOM, &text, 11.0);
                    }
                    stopped.then(|| {
                        shown = view.problem.unwrap_or_default();
                        format!("No new picture for {} s", age.as_secs().max(1))
                    })
                }
            }
        };
        let says = match (&message, size) {
            (None, Some([w, h])) => format!("{}: live, {w} by {h}", widget.title),
            (Some(why), _) => format!("{}: {why}", widget.title),
            (None, None) => widget.title.clone(),
        };
        if let Some(message) = &message {
            if size.is_some() {
                let line = egui::Stroke::new(3.0, colors::RED);
                ui.painter()
                    .rect_stroke(rect, 0.0, line, egui::StrokeKind::Inside);
                write_over(
                    ui.painter(),
                    rect.center(),
                    Align2::CENTER_CENTER,
                    message,
                    16.0,
                );
            } else {
                card::draw_message(ui.painter(), ui.visuals(), rect, message);
            }
        }
        let response = ui.interact(rect, ui.scope_id().with("camera"), Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Status, true, says.as_str())
        });
        if !shown.is_empty() {
            response.on_hover_text(shown);
        }
        if can_switch && !addresses.is_empty() {
            // Unlocked, a click selects or drags the widget.
            let area = (live.place.locked).then(|| live.place.input.unwrap_or(rect));
            let fps = ask_low.fps.unwrap_or_default();
            let above = props::flag(p, SHOW_RATE, false) && rect.width() < 200.0;
            if rate_tag(ui, rect, area, low, fps, above) {
                window.data_mut(|d| d.insert_temp(low_rate_id(table), !low));
                ctx.request_repaint();
            }
        }
        None
    }

    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        _: &Map<String, Json>,
        _: Option<&Value>,
    ) {
        card::draw_message(painter, visuals, rect, "camera");
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, _: ValueInfo<'_>) {
        let own = "Camera's own";
        // 0 is not set, and shown as the camera's own.
        let or_own = |n: f64, _: std::ops::RangeInclusive<usize>| {
            if n < 1.0 {
                own.to_owned()
            } else {
                format!("{n:.0}")
            }
        };
        let mut number_row = |ui: &mut egui::Ui, label: &str, key: &str, max: u32, hover: &str| {
            let name = ui.label(label).id;
            let mut value = set_number(p, key).unwrap_or(0).min(max);
            let drag = egui::DragValue::new(&mut value)
                .range(0..=max)
                .custom_formatter(or_own)
                .custom_parser(|text| text.trim().parse().ok().or(Some(0.0)));
            if ui
                .add(drag)
                .labelled_by(name)
                .on_hover_text(hover)
                .changed()
            {
                props::set_property(p, key, (value > 0).then(|| value.into()));
            }
            ui.end_row();
        };
        number_row(
            ui,
            "Frame rate",
            FPS,
            120,
            "Pictures a second to ask the camera for. Half the pictures is half the network traffic",
        );
        number_row(
            ui,
            "Quality",
            COMPRESSION,
            100,
            "1 is the smallest and blurriest, 100 the best. Changing it can be work for the robot",
        );

        let name = ui.label("Resolution").id;
        let table = props::text(p, "topic", "").trim_end_matches('/').to_owned();
        let mut offered: Vec<(u32, u32)> = ui
            .data(|d| d.get_temp(sizes_id(&table)))
            .unwrap_or_default();
        for size in COMMON_SIZES {
            if !offered.contains(&size) {
                offered.push(size);
            }
        }
        let now = size(p);
        let mut picked = now;
        let text =
            |size: Option<(u32, u32)>| size.map_or(own.to_owned(), |(w, h)| format!("{w} × {h}"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(RESOLUTION)
                .selected_text(text(now))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked, None, own);
                    for size in offered {
                        ui.selectable_value(&mut picked, Some(size), text(Some(size)));
                    }
                })
                .response
                .labelled_by(name)
                .on_hover_text("Changing it can be work for the robot");
            if let Some((w, h)) = &mut picked {
                for (side, what) in [(w, "Width"), (h, "Height")] {
                    let drag = ui.add(egui::DragValue::new(side).range(16..=4096));
                    props::name_control(&drag, egui::accesskit::Role::SpinButton, what);
                    drag.on_hover_text(what);
                }
            }
        });
        if picked != now {
            let sides = picked.map(|(w, h)| serde_json::json!([w, h]));
            props::set_property(p, RESOLUTION, sides);
        }
        ui.end_row();

        let name = ui.label("Rotation").id;
        let now = (props::number(p, ROTATION, 0.0) as i64).rem_euclid(4);
        let mut turns = now;
        egui::ComboBox::from_id_salt(ROTATION)
            .selected_text(format!("{}°", now * 90))
            .show_ui(ui, |ui| {
                for turn in 0..4 {
                    ui.selectable_value(&mut turns, turn, format!("{}°", turn * 90));
                }
            })
            .response
            .labelled_by(name)
            .on_hover_text("Clockwise");
        if turns != now {
            props::set_property(p, ROTATION, (turns != 0).then(|| turns.into()));
        }
        ui.end_row();

        let tap = "Tap the picture to switch";
        props::flag_row(ui, p, "Low rate", tap, TAP_LOW_RATE, false);
        if props::flag(p, TAP_LOW_RATE, false) {
            props::whole_row(ui, p, "Low rate (fps)", LOW_FPS, DEFAULT_LOW_FPS, 1..=120);
        }
        props::flag_row(ui, p, "Show", "Frame rate and traffic", SHOW_RATE, false);
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &[
            FPS,
            RESOLUTION,
            COMPRESSION,
            ROTATION,
            STREAM_TYPE,
            SHOW_RATE,
            TAP_LOW_RATE,
            LOW_FPS,
        ]
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn props(json: Json) -> Map<String, Json> {
        json.as_object().unwrap().clone()
    }

    #[test]
    fn elastics_settings_are_read() {
        let p = props(serde_json::json!({
            "fps": 15, "resolution": [320.0, 240.0], "compression": 40, "rotation_turns": 1
        }));
        let want = Ask {
            fps: Some(15),
            size: Some((320, 240)),
            quality: Some(40),
        };
        assert_eq!(ask(&p, false), want);
        // Not set, in the ways Elastic writes it.
        let p = props(serde_json::json!({"fps": -1, "resolution": [0, 240], "compression": null}));
        assert_eq!(ask(&p, false), Ask::default());
    }

    #[test]
    fn the_low_rate_is_never_a_higher_one() {
        let fps = |json| ask(&props(json), true).fps;
        assert_eq!(fps(serde_json::json!({})), Some(5));
        assert_eq!(fps(serde_json::json!({"fps": 2})), Some(2));
        assert_eq!(fps(serde_json::json!({"fps": 30, "low_fps": 10})), Some(10));
    }

    #[test]
    fn a_slow_stream_gets_longer_before_its_called_stopped() {
        let after = |fps| {
            old_after(Ask {
                fps,
                ..Ask::default()
            })
        };
        assert_eq!(after(None), Duration::from_secs(1));
        assert_eq!(after(Some(30)), Duration::from_secs(1));
        assert_eq!(after(Some(1)), Duration::from_secs(3));
    }

    #[test]
    fn turning_clockwise_puts_the_bottom_left_on_top() {
        assert_eq!(corners(0)[0], egui::pos2(0.0, 0.0));
        assert_eq!(corners(1)[0], egui::pos2(0.0, 1.0));
        assert_eq!(corners(2)[0], egui::pos2(1.0, 1.0));
        assert_eq!(corners(-1), corners(3));
        assert_eq!(turned(egui::vec2(4.0, 3.0), 1), egui::vec2(3.0, 4.0));
    }
}
