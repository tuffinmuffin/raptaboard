//! Camera Stream: the pictures of a camera robot code streams. Dragging a
//! camera's table (under `/CameraPublisher/`) from the tree makes one.
//!
//! The settings ask the camera for a lower rate, size or quality, so the
//! robot sends less; with **Low rate** turned on there, a tap on the picture
//! switches to a low rate and back. A picture that has stopped is dimmed and says for how long:
//! an old view that looks live is worse than none. [`crate::cameras`] reads
//! the streams, only while they're drawn.
//!
//! It can have several named views ([`views`]), which robot code picks from
//! through a topic and a tap on the picture steps through.
//!
//! A camera may offer an MJPEG stream, a WebRTC one or both. The Stream setting
//! picks; left on Auto, it's the one the camera lists first that this computer
//! can show, and MJPEG while WebRTC doesn't work.
//!
//! The settings are Elastic's, by its names.

use std::time::Duration;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Vec2};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::cameras::{self, Picture};
use crate::types::camera::{self, Ask, Kind, Streams};
use crate::widgets::shared::{card, colors, props};
use crate::widgets::{Live, Server, ValueInfo, WidgetType};

pub mod views;

use views::{Choice, Source, View};

/// Pictures a second to ask for (Elastic's).
pub const FPS: &str = "fps";
/// The size to ask for, `[width, height]` (Elastic's).
pub const RESOLUTION: &str = "resolution";
/// The JPEG quality to ask for, 1 to 100 (Elastic's).
pub const COMPRESSION: &str = "compression";
/// Quarter turns clockwise (Elastic's).
pub const ROTATION: &str = "rotation_turns";
/// Which kind of stream, `mjpeg` or `whep` (Elastic's); not set is Auto.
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
/// How long the view before is still shown, dimmed, while a new one has no
/// picture yet.
const SWITCH: Duration = Duration::from_secs(1);
/// The rate tag's text size and the space around it, points: large enough to
/// hit on a touchscreen.
const TAG_FONT: f32 = 16.0;
const TAG_SPACE: Vec2 = egui::vec2(10.0, 7.0);
/// How far around the rate tag a tap still counts as on it, points.
const TAG_REACH: f32 = 10.0;
/// How long WebRTC may show nothing new, with something wrong, before MJPEG
/// is shown in its place.
const FALL_BACK: Duration = Duration::from_secs(2);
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

/// What a view's settings `p` ask the camera for, at the low rate of its
/// `widget`'s settings if `low`.
fn ask(p: &Map<String, Json>, low: bool, widget: &Map<String, Json>) -> Ask {
    let fps = set_number(p, FPS);
    let low_fps = set_number(widget, LOW_FPS).unwrap_or(DEFAULT_LOW_FPS as u32);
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

/// Whether the camera `source` is at its low rate, in this window until it
/// closes, in the widgets that can switch it.
fn low_rate_id(source: &str) -> egui::Id {
    egui::Id::unique(("camera low rate", source))
}

/// Which view the widgets with these views and this topic show, in this
/// window until it closes. The Stream Deck's copy of one shows the same.
fn choice_id(views: &[View<'_>], topic: &str) -> egui::Id {
    let names: Vec<(&str, String)> = views
        .iter()
        .map(|v| (v.name.as_str(), format!("{:?}", v.source)))
        .collect();
    egui::Id::unique(("camera view", topic, names))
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
    /// How it was turned.
    turns: i64,
}

fn uploaded_id(ui: &egui::Ui) -> egui::Id {
    ui.scope_id().with("camera picture")
}

/// Draw `picture` as big as fits in `rect`, in `tint`.
fn draw_picture(ui: &egui::Ui, rect: Rect, picture: &Picture, turns: i64, tint: Color32) {
    let id = uploaded_id(ui);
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
            turns,
        });
    uploaded.turns = turns;
    if uploaded.number != picture.number {
        uploaded.number = picture.number;
        uploaded
            .texture
            .set(picture.image.clone(), egui::TextureOptions::LINEAR);
    }
    draw_uploaded(ui, rect, &uploaded, tint);
    ctx.data_mut(|d| d.insert_temp(id, uploaded));
}

fn draw_uploaded(ui: &egui::Ui, rect: Rect, uploaded: &Uploaded, tint: Color32) {
    let turns = uploaded.turns;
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
}

/// How long the widget has shown `source`.
fn shown_for(ui: &egui::Ui, source: &str) -> Duration {
    let id = ui.scope_id().with("camera since");
    let now = std::time::Instant::now();
    let since = ui.data_mut(|d| {
        let (was, since) = d.get_temp_mut_or_insert_with(id, || (source.to_owned(), now));
        if was != source {
            (*was, *since) = (source.to_owned(), now);
        }
        *since
    });
    now - since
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
/// traffic readout where there's no room beside it (`above`). With `works`
/// it's a button, a little larger than it looks. Whether it was clicked.
fn rate_tag(ui: &mut egui::Ui, rect: Rect, works: bool, on: bool, fps: u32, above: bool) -> bool {
    let font = egui::FontId::proportional(TAG_FONT);
    let text = if on { "Low rate" } else { "Full rate" };
    let (fill, color) = if on {
        (colors::AMBER, Color32::BLACK)
    } else {
        (Color32::from_black_alpha(170), Color32::WHITE)
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let up = if above { 22.0 } else { 4.0 };
    let at = rect.right_bottom() - egui::vec2(4.0, up);
    let place = Align2::RIGHT_BOTTOM.anchor_size(at, galley.size() + TAG_SPACE * 2.0);
    let sense = if works {
        Sense::click()
    } else {
        Sense::hover()
    };
    let reach = place.expand(TAG_REACH).intersect(rect);
    let tag = ui.interact(reach, ui.scope_id().with("rate tag"), sense);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(place, 3.0, fill);
    if works && tag.hovered() {
        let line = egui::Stroke::new(1.0, Color32::WHITE);
        painter.rect_stroke(place, 3.0, line, egui::StrokeKind::Outside);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    painter.galley(place.min + TAG_SPACE, galley, color);
    tag.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Switch, works, on, "Low rate")
    });
    let clicked = tag.clicked();
    tag.on_hover_text(format!(
        "Switch between the full rate and {fps} pictures a second, which saves network traffic"
    ));
    clicked
}

/// What a widget shows in place of a live picture, or over an old one.
struct Drawn {
    /// Why there's no live picture.
    message: Option<String>,
    /// The picture's size, if one is drawn.
    size: Option<[usize; 2]>,
    /// More on `message`, for hovering.
    more: String,
}

impl Drawn {
    fn nothing(why: impl Into<String>) -> Drawn {
        Drawn {
            message: Some(why.into()),
            size: None,
            more: String::new(),
        }
    }
}

/// Draw `view`'s newest picture in `rect`, asking its camera, called
/// `source`, for `ask`: the first of `kinds` of its `streams`, and the next
/// while that one doesn't work.
fn draw_view(
    ui: &egui::Ui,
    rect: Rect,
    view: &View<'_>,
    source: &str,
    (streams, kinds): (&Streams, &[Kind]),
    ask: Ask,
    show_rate: bool,
) -> Drawn {
    let new = shown_for(ui, source) < SWITCH;
    let watch = |kind: Kind| cameras::watch(ui.ctx(), source, kind, streams.at(kind), ask);
    let mut now = cameras::View::default();
    for kind in kinds {
        now = watch(*kind);
        let stuck = |p: &Picture| p.at.elapsed() > FALL_BACK;
        if now.problem.is_none() || !now.picture.as_ref().is_none_or(stuck) {
            break;
        }
    }
    let Some(picture) = now.picture else {
        let before = ui.data(|d| d.get_temp::<Uploaded>(uploaded_id(ui)));
        if let Some(before) = before.filter(|_| new) {
            draw_uploaded(ui, rect, &before, Color32::from_gray(150));
            return Drawn::nothing("");
        }
        return Drawn::nothing(now.problem.unwrap_or_else(|| "connecting…".to_owned()));
    };
    let age = picture.at.elapsed();
    let stopped = age > old_after(ask);
    let turns = props::number(view.settings, ROTATION, 0.0) as i64;
    let tint = if stopped {
        Color32::from_gray(90)
    } else {
        Color32::WHITE
    };
    draw_picture(ui, rect, &picture, turns, tint);
    if show_rate {
        let text = format!("{:.0} fps  {:.1} Mbit/s", now.fps, now.mbps);
        let at = rect.left_bottom() + egui::vec2(4.0, -4.0);
        write_over(ui.painter(), at, Align2::LEFT_BOTTOM, &text, 11.0);
    }
    Drawn {
        message: stopped.then(|| format!("No new picture for {} s", age.as_secs().max(1))),
        size: Some(picture.image.size),
        more: if stopped {
            now.problem.unwrap_or_default()
        } else {
            String::new()
        },
    }
}

/// The row for which kind of stream to show, where a camera has both.
fn stream_row(ui: &mut egui::Ui, p: &mut Map<String, Json>) {
    let name = ui.label("Stream").id;
    let now = Kind::from_name(props::text(p, STREAM_TYPE, ""));
    let mut picked = now;
    let text = |kind: Option<Kind>| kind.map_or("Auto", Kind::label);
    egui::ComboBox::from_id_salt(STREAM_TYPE)
        .selected_text(text(now))
        .show_ui(ui, |ui| {
            for kind in [None, Some(Kind::Mjpeg), Some(Kind::Whep)] {
                ui.selectable_value(&mut picked, kind, text(kind));
            }
        })
        .response
        .labelled_by(name)
        .on_hover_text(
            "Auto shows the stream the camera lists first. WebRTC uses less network traffic, \
             needs a content pack, and can't be asked for a rate, quality or size",
        );
    if picked != now {
        let kind = picked.map(|kind| kind.name().into());
        props::set_property(p, STREAM_TYPE, kind);
    }
    ui.end_row();
}

/// The rows for what one view's settings `p` ask its camera, at `table`, for.
/// `id` tells the views apart.
fn view_rows(ui: &mut egui::Ui, p: &mut Map<String, Json>, table: &str, id: usize) {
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
    let mut offered: Vec<(u32, u32)> = ui.data(|d| d.get_temp(sizes_id(table))).unwrap_or_default();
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
        egui::ComboBox::from_id_salt((RESOLUTION, id))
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
    egui::ComboBox::from_id_salt((ROTATION, id))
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
}

/// What a view after the first shows, as a choice in its settings: the
/// widget's own camera, one of `cameras` (their tables), an address, or
/// nothing.
fn source_row(
    ui: &mut egui::Ui,
    label: egui::Id,
    view: &mut Map<String, Json>,
    cameras: &[String],
    id: usize,
) {
    let short = |table: &str| table.rsplit('/').next().unwrap_or(table).to_owned();
    let off = props::flag(view, views::OFF, false);
    let typed = !off && view.contains_key(views::ADDRESS);
    let camera = props::text(view, views::CAMERA, "").to_owned();
    let same = "The same camera";
    let text = if off {
        "Off".to_owned()
    } else if typed {
        "An address".to_owned()
    } else if camera.is_empty() {
        same.to_owned()
    } else {
        short(&camera)
    };
    let mut pick: Option<(&str, Json)> = None;
    egui::ComboBox::from_id_salt(("view source", id))
        .selected_text(text)
        .show_ui(ui, |ui| {
            let plain = !off && !typed;
            if ui
                .selectable_label(plain && camera.is_empty(), same)
                .clicked()
            {
                pick = Some((views::CAMERA, "".into()));
            }
            for table in cameras {
                let on = plain && *table == camera;
                if ui.selectable_label(on, short(table)).clicked() {
                    pick = Some((views::CAMERA, table.as_str().into()));
                }
            }
            if ui.selectable_label(typed, "An address").clicked() && !typed {
                pick = Some((views::ADDRESS, "http://".into()));
            }
            if ui.selectable_label(off, "Off").clicked() {
                pick = Some((views::OFF, true.into()));
            }
        })
        .response
        .labelled_by(label);
    if let Some((key, value)) = pick {
        for key in [views::CAMERA, views::ADDRESS, views::OFF] {
            view.remove(key);
        }
        if value != "" {
            view.insert(key.into(), value);
        }
    }
}

/// The rows for the views after the first, and what picks between them.
fn views_rows(ui: &mut egui::Ui, p: &mut Map<String, Json>, topics: &[(String, String)]) {
    let own = props::text(p, "topic", "").trim_end_matches('/').to_owned();
    let mut list: Vec<Json> = (p.get(views::VIEWS))
        .and_then(Json::as_array)
        .cloned()
        .unwrap_or_default();
    list.retain(Json::is_object);
    let before = list.clone();
    let cameras = camera::tables(topics.iter().map(|(name, _)| name.as_str()));
    let name_edit = |ui: &mut egui::Ui, label: egui::Id, name: &mut String, hint: String| {
        ui.add(
            egui::TextEdit::singleline(name)
                .hint_text(hint)
                .desired_width(140.0),
        )
        .labelled_by(label)
        .changed()
    };
    if !list.is_empty() {
        let label = ui.label("This view's name").id;
        let mut name = props::text(p, views::VIEW_NAME, "").to_owned();
        if name_edit(ui, label, &mut name, "View 1".into()) {
            props::set_property(p, views::VIEW_NAME, (!name.is_empty()).then(|| name.into()));
        }
        ui.end_row();
        let label = ui
            .label("Robot picks by")
            .on_hover_text(
                "A string topic: robot code writes a view's name to it. A tap on the picture \
                 steps to the next view, until the robot asks for another",
            )
            .id;
        let mut topic = props::text(p, views::VIEW_TOPIC, "").to_owned();
        if props::topic_picker(ui, label, views::VIEW_TOPIC, &mut topic, topics, |t| {
            t == "string"
        }) {
            let topic = (!topic.is_empty()).then(|| topic.into());
            props::set_property(p, views::VIEW_TOPIC, topic);
        }
        ui.end_row();
    }
    let mut remove = None;
    for (i, view) in list.iter_mut().filter_map(Json::as_object_mut).enumerate() {
        let number = i + 2;
        ui.separator();
        ui.separator();
        ui.end_row();
        let label = ui.label(format!("View {number}")).id;
        ui.horizontal(|ui| {
            let mut name = props::text(view, views::NAME, "").to_owned();
            if name_edit(ui, label, &mut name, format!("View {number}")) {
                props::set_property(view, views::NAME, (!name.is_empty()).then(|| name.into()));
            }
            if ui.button("×").on_hover_text("Remove this view").clicked() {
                remove = Some(i);
            }
        });
        ui.end_row();
        let label = ui.label("Shows").id;
        source_row(ui, label, view, &cameras, i);
        ui.end_row();
        if props::flag(view, views::OFF, false) {
            continue;
        }
        if view.contains_key(views::ADDRESS) {
            let label = ui.label("Address").id;
            let mut address = props::text(view, views::ADDRESS, "").to_owned();
            let edit = egui::TextEdit::singleline(&mut address)
                .hint_text("http://10.TE.AM.11:1181/?action=stream")
                .desired_width(260.0);
            if ui
                .add(edit)
                .labelled_by(label)
                .on_hover_text(
                    "A stream's address, for a camera the server doesn't list: http://… for MJPEG, \
                     whep:http://… for WebRTC",
                )
                .changed()
            {
                view.insert(views::ADDRESS.into(), address.into());
            }
            ui.end_row();
        }
        let table = match props::text(view, views::CAMERA, "") {
            "" => own.clone(),
            table => table.to_owned(),
        };
        view_rows(ui, view, &table, number);
    }
    if let Some(i) = remove {
        list.remove(i);
    }
    ui.label("");
    if ui
        .button("Add view")
        .on_hover_text("Another camera, rate or size to switch to, by a tap or by robot code")
        .clicked()
    {
        list.push(Json::Object(Map::new()));
    }
    ui.end_row();
    if list != before {
        props::set_property(p, views::VIEWS, (!list.is_empty()).then(|| list.into()));
    }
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
        let mut topics: Vec<String> = views::all(p)
            .iter()
            .filter_map(|view| match view.source {
                Source::Table(table) if !table.is_empty() => Some(table),
                _ => None,
            })
            .flat_map(|table| ["streams", "modes"].map(|t| format!("{table}/{t}")))
            .collect();
        let picks = props::text(p, views::VIEW_TOPIC, "");
        if !picks.is_empty() {
            topics.push(picks.to_owned());
        }
        topics.sort();
        topics.dedup();
        topics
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
        let ctx = ui.ctx().clone();
        let window = crate::plugins::window_of(&ctx);
        let topic = |name: &str| live.frame.others.get(name);

        let views = views::all(p);
        let picks = props::text(p, views::VIEW_TOPIC, "");
        let choice_id = choice_id(&views, picks);
        let mut choice: Choice = window.data(|d| d.get_temp(choice_id)).unwrap_or_default();
        if let Some(Value::String(asked)) = topic(picks) {
            choice.robot_says(Some(asked));
        }
        let view = &views[choice.shown(&views)];

        let decoder = cameras::has_decoder(&ctx);
        let wanted = Kind::from_name(props::text(p, STREAM_TYPE, ""));
        // The camera, its streams, and the kinds to try or why there are none.
        let (source, streams, kinds) = match view.source {
            Source::Off => ("", Streams::default(), Err("off")),
            Source::Address(address) => {
                let streams = Streams::typed(address);
                // The address says which kind it is.
                let kinds = match streams.first {
                    Some(_) => streams.order(None, decoder),
                    None => Err("not an http:// address"),
                };
                (address, streams, kinds)
            }
            Source::Table(table) => {
                if let Some(modes) = strings(topic(&format!("{table}/modes"))) {
                    ctx.data_mut(|d| d.insert_temp(sizes_id(table), camera::sizes(&modes)));
                }
                let now = strings(topic(&format!("{table}/streams")));
                let listed = cameras::known_addresses(&ctx, table, now);
                let streams = Streams::of(&listed);
                let kinds = if listed.is_empty() {
                    Err("no camera")
                } else {
                    streams.order(wanted, decoder)
                };
                (table, streams, kinds)
            }
        };
        // A WebRTC stream can't be asked for less.
        let slows = matches!(kinds.as_deref(), Ok([Kind::Mjpeg, ..]));
        let can_slow = props::flag(p, TAP_LOW_RATE, false) && slows;
        let low = can_slow
            && window
                .data(|d| d.get_temp(low_rate_id(source)))
                .unwrap_or(false);
        let ask_low = ask(view.settings, true, p);
        let ask = ask(view.settings, low, p);
        let show_rate = props::flag(p, SHOW_RATE, false);
        let drawn = match &kinds {
            Err(why) => {
                // Nothing to dim when it's switched back on.
                ctx.data_mut(|d| d.remove::<Uploaded>(uploaded_id(ui)));
                Drawn::nothing(*why)
            }
            Ok(kinds) => draw_view(ui, rect, view, source, (&streams, kinds), ask, show_rate),
        };

        let message = drawn.message.as_deref();
        if let Some(message) = message.filter(|m| !m.is_empty()) {
            if drawn.size.is_some() {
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
        let many = views.len() > 1;
        let called = if many {
            format!("{}, {}", widget.title, view.name)
        } else {
            widget.title.clone()
        };
        let says = match (message, drawn.size) {
            (None, Some([w, h])) => format!("{called}: live, {w} by {h}"),
            (Some(""), _) => format!("{called}: connecting…"),
            (Some(why), _) => format!("{called}: {why}"),
            (None, None) => called,
        };

        // Locked, a tap on the picture steps to the next view, or with only
        // one switches the rate, as its tag does. Unlocked, a click selects
        // or drags the widget.
        let taps = live.place.locked && (many || can_slow);
        let area = live.place.input.filter(|_| taps).unwrap_or(rect);
        let sense = if taps { Sense::click() } else { Sense::hover() };
        let response = ui.interact(area, ui.scope_id().with("camera"), sense);
        if taps && response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Status, true, says.as_str())
        });
        let tapped = taps && response.clicked();
        let mut more = drawn.more;
        if let Some(asked) = choice.unknown(&views) {
            more = format!("Robot code asks for {asked:?}, which isn't one of the views. {more}");
        }
        if !more.is_empty() {
            response.on_hover_text(more);
        }
        if many {
            let at = rect.right_top() + egui::vec2(-4.0, 4.0);
            write_over(ui.painter(), at, Align2::RIGHT_TOP, &view.name, 11.0);
        }
        let mut slower = false;
        if can_slow {
            let fps = ask_low.fps.unwrap_or_default();
            let above = show_rate && rect.width() < 250.0;
            slower = rate_tag(ui, rect, live.place.locked, low, fps, above);
        }
        if slower || (tapped && !many) {
            window.data_mut(|d| d.insert_temp(low_rate_id(source), !low));
            ctx.request_repaint();
        } else if tapped {
            choice.tap(&views);
            ctx.request_repaint();
        }
        window.data_mut(|d| d.insert_temp(choice_id, choice));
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

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, value: ValueInfo<'_>) {
        let table = props::text(p, "topic", "").trim_end_matches('/').to_owned();
        stream_row(ui, p);
        view_rows(ui, p, &table, 1);
        let many = !views::all(p)[1..].is_empty();
        let tap = if many {
            "Show a button to switch"
        } else {
            "Tap the picture to switch"
        };
        props::flag_row(ui, p, "Low rate", tap, TAP_LOW_RATE, false);
        if props::flag(p, TAP_LOW_RATE, false) {
            props::whole_row(ui, p, "Low rate (fps)", LOW_FPS, DEFAULT_LOW_FPS, 1..=120);
        }
        props::flag_row(ui, p, "Show", "Frame rate and traffic", SHOW_RATE, false);
        views_rows(ui, p, value.topics);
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
            views::VIEW_NAME,
            views::VIEW_TOPIC,
            views::VIEWS,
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
        assert_eq!(ask(&p, false, &p), want);
        // Not set, in the ways Elastic writes it.
        let p = props(serde_json::json!({"fps": -1, "resolution": [0, 240], "compression": null}));
        assert_eq!(ask(&p, false, &p), Ask::default());
    }

    #[test]
    fn the_low_rate_is_never_a_higher_one() {
        let fps = |json| {
            let p = props(json);
            ask(&p, true, &p).fps
        };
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
