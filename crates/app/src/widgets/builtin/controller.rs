//! Controller: what a driver is doing with a game controller, on a picture
//! of one. Buttons light up while they're pressed, the sticks move, and the
//! triggers fill as they're pulled. Dragging the table of a controller robot
//! code logs (`telemetry.log("Driver", controller)`, 2027) from the tree
//! makes one; it's read with [`crate::types::hid`].
//!
//! Every type of controller is shown on the same picture, an Xbox one from
//! our robot code's controller map, with its own names on the buttons.
//! Buttons the picture doesn't have (paddles, touchpads) are named below it
//! while they're pressed. It only shows: robot code doesn't take a
//! controller's input from a dashboard.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2, epaint};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use super::graph;
use crate::images::{self, Source};
use crate::types::hid::{self, Button, Input, Pad};
use crate::widgets::shared::{card, colors, props};
use crate::widgets::{Live, Server, ValueInfo, WidgetType};

/// The picture, without its sticks' caps or any names (`media/controller/`).
const PICTURE: Source = Source::Drawing(
    "gamepad.svg",
    include_bytes!("../../../../../media/controller/gamepad.svg"),
);
/// The size the places below are measured in: the picture's, 1920 wide.
const SIZE: Vec2 = egui::vec2(1920.0, 1291.0);
/// The part of the picture with the controller in it.
const SHOWN: Rect = Rect {
    min: egui::pos2(80.0, 92.0),
    max: egui::pos2(1832.0, 1184.0),
};
/// What's pressed or pulled.
const LIT: Color32 = colors::CYAN;
/// The middles of the sticks' caps at rest.
const LEFT_CAP: Pos2 = egui::pos2(430.0, 658.0);
const RIGHT_CAP: Pos2 = egui::pos2(1203.0, 910.0);
/// How far a stick's cap moves at full throw.
const TRAVEL: Vec2 = egui::vec2(52.0, 46.0);
/// How far a stick is pushed before its cap is outlined: past the little a
/// stick reads at rest.
const PUSHED: f64 = 0.1;
/// The share of the widget's height for the names of buttons that aren't on
/// the picture, on a controller that has any.
const OTHERS_SHARE: f32 = 0.1;

/// The Controller widget.
pub struct Controller;

/// The picture on the screen: its places, moved and scaled.
#[derive(Clone, Copy)]
struct Placed {
    /// Where the picture's top left corner is, points.
    corner: Pos2,
    /// Points for each of the picture's pixels.
    scale: f32,
}

impl Placed {
    /// The controller as big as fits in the middle of `rect`.
    fn fitted(rect: Rect) -> Placed {
        let scale = (rect.width() / SHOWN.width()).min(rect.height() / SHOWN.height());
        Placed {
            corner: rect.center() - SHOWN.center().to_vec2() * scale,
            scale,
        }
    }

    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.corner + egui::vec2(x, y) * self.scale
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.at(r.min.x, r.min.y), self.at(r.max.x, r.max.y))
    }
}

/// Where a button is and its shape, on the picture.
enum Place {
    /// An ellipse: its middle and radii.
    Round(Pos2, Vec2),
    /// A rectangle with round corners.
    Square(Rect),
    /// A bumper: the line along its middle.
    Bumper([Pos2; 5]),
}

const fn round(x: f32, y: f32, rx: f32, ry: f32) -> Place {
    Place::Round(egui::pos2(x, y), egui::vec2(rx, ry))
}

const fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Place {
    Place::Square(Rect {
        min: egui::pos2(x0, y0),
        max: egui::pos2(x1, y1),
    })
}

/// Where `button` is; the sticks' presses are drawn on their caps.
fn place(button: Button) -> Option<Place> {
    const LEFT_BUMPER: [Pos2; 5] = [
        egui::pos2(278.0, 330.0),
        egui::pos2(312.0, 312.0),
        egui::pos2(385.0, 286.0),
        egui::pos2(470.0, 271.0),
        egui::pos2(540.0, 272.0),
    ];
    Some(match button {
        Button::FaceDown => round(1482.0, 757.0, 58.0, 48.0),
        Button::FaceRight => round(1633.0, 634.0, 56.0, 49.0),
        Button::FaceLeft => round(1346.0, 646.0, 57.0, 46.0),
        Button::FaceUp => round(1496.0, 528.0, 60.0, 54.0),
        Button::Back => round(767.0, 643.0, 48.0, 34.0),
        Button::Guide => round(958.0, 637.0, 88.0, 71.0),
        Button::Start => round(1151.0, 644.0, 48.0, 34.0),
        Button::LeftStick | Button::RightStick => return None,
        Button::LeftBumper => Place::Bumper(LEFT_BUMPER),
        Button::RightBumper => Place::Bumper(LEFT_BUMPER.map(|p| egui::pos2(1911.0 - p.x, p.y))),
        Button::DpadUp => square(645.0, 818.0, 733.0, 888.0),
        Button::DpadDown => square(652.0, 958.0, 742.0, 1028.0),
        Button::DpadLeft => square(560.0, 890.0, 648.0, 960.0),
        Button::DpadRight => square(738.0, 886.0, 822.0, 954.0),
    })
}

/// The short form of a button's `name` that fits on it: `LB` for
/// `LeftBumper`, and names already short as they are.
fn short(name: &str) -> &str {
    match name {
        "LeftBumper" => "LB",
        "RightBumper" => "RB",
        "LeftTrigger" => "LT",
        "RightTrigger" => "RT",
        "LTrigger" => "L",
        "RTrigger" => "R",
        "ZAxis" => "Z",
        "CLeft" | "CUp" => "C",
        "Logitech" => "F310",
        // A plain Gamepad's: places, not what's printed on it.
        "FaceDown" | "FaceRight" | "FaceLeft" | "FaceUp" | "Guide" | "Xbox" => "",
        _ => name,
    }
}

/// Write `text` in the middle of `at`, `size` of the picture's pixels tall.
fn write(painter: &egui::Painter, placed: Placed, at: Pos2, text: &str, size: f32, ink: Color32) {
    let size = size * placed.scale;
    // Too small to read is only clutter.
    if text.is_empty() || size < 5.0 {
        return;
    }
    painter.text(
        placed.at(at.x, at.y),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(size),
        ink,
    );
}

/// The color of what's on a face button: PlayStation's shapes have their own,
/// letters are white. White too while it's `pressed`, to read on the light.
fn face_ink(name: &str, pressed: bool) -> Color32 {
    match name {
        _ if pressed => Color32::WHITE,
        "Triangle" => Color32::from_rgb(0x40, 0xE2, 0xA0),
        "Circle" => Color32::from_rgb(0xFF, 0x66, 0x66),
        "Cross" => Color32::from_rgb(0x7C, 0xB2, 0xFF),
        "Square" => Color32::from_rgb(0xFF, 0x7A, 0xE0),
        _ => Color32::WHITE,
    }
}

/// Draw what's on one of the four face buttons in `ink`: a letter, or
/// PlayStation's shape.
fn draw_face(painter: &egui::Painter, placed: Placed, at: Pos2, name: &str, ink: Color32) {
    let middle = placed.at(at.x, at.y);
    let r = 24.0 * placed.scale;
    let line = Stroke::new((8.0 * placed.scale).max(1.0), ink);
    let corner = |x: f32, y: f32| middle + egui::vec2(x, y) * r;
    match name {
        "Cross" => {
            painter.line_segment([corner(-0.8, -0.8), corner(0.8, 0.8)], line);
            painter.line_segment([corner(-0.8, 0.8), corner(0.8, -0.8)], line);
        }
        "Circle" => {
            painter.circle_stroke(middle, r, line);
        }
        "Square" => {
            let square = Rect::from_center_size(middle, Vec2::splat(r * 1.7));
            painter.rect_stroke(square, 0.0, line, egui::StrokeKind::Middle);
        }
        "Triangle" => {
            let points = vec![corner(0.0, -1.0), corner(1.0, 0.8), corner(-1.0, 0.8)];
            painter.add(egui::Shape::closed_line(points, line));
        }
        _ => write(painter, placed, at, short(name), 72.0, ink),
    }
}

/// Light the button at `place`.
fn light(painter: &egui::Painter, placed: Placed, place: &Place) {
    let line = Stroke::new((14.0 * placed.scale).max(2.0), LIT);
    let glow = LIT.gamma_multiply(0.45);
    match place {
        Place::Round(at, radii) => {
            let mut shape =
                epaint::EllipseShape::filled(placed.at(at.x, at.y), *radii * placed.scale, glow);
            shape.stroke = line;
            painter.add(shape);
        }
        Place::Square(r) => {
            let r = placed.rect(*r);
            painter.rect(r, 8.0 * placed.scale, glow, line, egui::StrokeKind::Middle);
        }
        Place::Bumper(points) => {
            let points = points.iter().map(|p| placed.at(p.x, p.y)).collect();
            painter.line(points, Stroke::new((34.0 * placed.scale).max(3.0), LIT));
        }
    }
}

/// Fill the trigger whose bottom left corner is at `x` (mirrored for the
/// right one) from the bottom, `pull` of the way (0 to 1).
fn fill_trigger(painter: &egui::Painter, placed: Placed, right: bool, pull: f64) {
    if pull <= 0.0 {
        return;
    }
    let outline = [
        (416.0, 257.0),
        (427.0, 180.0),
        (434.0, 127.0),
        (455.0, 109.0),
        (505.0, 109.0),
        (533.0, 130.0),
        (535.0, 180.0),
        (529.0, 249.0),
    ];
    let points: Vec<Pos2> = outline
        .iter()
        .map(|&(x, y)| placed.at(if right { 1919.0 - x } else { x }, y))
        .collect();
    let mut level = Rect::from_points(&points);
    level.min.y = level.max.y - level.height() * pull as f32;
    let clip = level.intersect(painter.clip_rect());
    painter
        .with_clip_rect(clip)
        .add(egui::Shape::convex_polygon(points, LIT, Stroke::NONE));
}

/// Draw a stick's cap, at rest at `rest` and pushed by `stick` (x, then y
/// with down positive), lit if it's `pressed` in.
fn draw_stick(painter: &egui::Painter, placed: Placed, rest: Pos2, stick: [f64; 2], pressed: bool) {
    let push = egui::vec2(stick[0] as f32, stick[1] as f32);
    let at = rest + push * TRAVEL;
    let edge = Stroke::new((4.0 * placed.scale).max(1.0), Color32::BLACK);
    let cap = |dy: f32, fill: Color32, stroke: Stroke| {
        let mut shape = epaint::EllipseShape::filled(
            placed.at(at.x, at.y + dy),
            egui::vec2(100.0, 83.0) * placed.scale,
            fill,
        );
        shape.stroke = stroke;
        painter.add(shape);
    };
    cap(-10.0, Color32::from_gray(0x86), edge);
    let pushed = stick[0].hypot(stick[1]) > PUSHED;
    let ring = Stroke::new((14.0 * placed.scale).max(2.0), LIT);
    let fill = Color32::from_gray(0x99);
    cap(
        0.0,
        if pressed {
            colors::mix(fill, LIT, 0.6)
        } else {
            fill
        },
        if pressed || pushed { ring } else { edge },
    );
}

/// Draw `pad` in `rect`.
fn draw_pad(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, pad: &Pad) {
    let (body, below) = if pad.others.is_empty() {
        (rect, None)
    } else {
        let (body, below) = rect.split_top_bottom_at_fraction(1.0 - OTHERS_SHARE);
        (body, Some(below))
    };
    // Nothing for the moment it takes to draw the picture the first time.
    let Some(texture) = images::texture(painter.ctx(), &PICTURE) else {
        return;
    };
    let placed = Placed::fitted(body);
    let part = Rect::from_min_max(
        (SHOWN.min.to_vec2() / SIZE).to_pos2(),
        (SHOWN.max.to_vec2() / SIZE).to_pos2(),
    );
    painter.image(texture.id(), placed.rect(SHOWN), part, Color32::WHITE);

    for (right, pull) in [false, true].into_iter().zip(pad.triggers) {
        fill_trigger(painter, placed, right, pull);
    }
    // The other colors are an Xbox's; other controllers' are plain.
    let plain = matches!(pad.name(Button::FaceDown), "Cross" | "FaceDown" | "B")
        || pad.name(Button::FaceRight) == "X";
    for button in Button::ALL {
        let Some(place) = place(button) else { continue };
        let name = pad.name(button);
        let face = matches!(
            button,
            Button::FaceDown | Button::FaceRight | Button::FaceLeft | Button::FaceUp
        );
        if face
            && plain
            && let Place::Round(at, radii) = &place
        {
            // Over the whole button: its side, above it, then its top.
            let edge = Stroke::new((3.0 * placed.scale).max(1.0), Color32::BLACK);
            for (dy, grow, gray) in [(-9.0, egui::vec2(9.0, 16.0), 0x33), (0.0, Vec2::ZERO, 0x55)] {
                let mut disc = epaint::EllipseShape::filled(
                    placed.at(at.x, at.y + dy),
                    (*radii + grow) * placed.scale,
                    Color32::from_gray(gray),
                );
                disc.stroke = edge;
                painter.add(disc);
            }
        }
        if pad.pressed.contains(&button) {
            light(painter, placed, &place);
        }
        if face && let Place::Round(at, _) = place {
            let ink = face_ink(name, pad.pressed.contains(&button));
            draw_face(painter, placed, at, name, ink);
        }
    }
    let words = Color32::from_gray(0x40);
    let label = |button, x, y, size| {
        write(
            painter,
            placed,
            egui::pos2(x, y),
            short(pad.name(button)),
            size,
            words,
        );
    };
    label(Button::LeftBumper, 458.0, 275.0, 36.0);
    label(Button::RightBumper, 1453.0, 275.0, 36.0);
    label(Button::Back, 767.0, 583.0, 36.0);
    label(Button::Start, 1151.0, 583.0, 36.0);
    label(Button::Guide, 958.0, 637.0, 46.0);
    for (x, name) in [480.0, 1439.0].into_iter().zip(pad.trigger_names()) {
        write(
            painter,
            placed,
            egui::pos2(x, 185.0),
            short(name),
            46.0,
            words,
        );
    }

    let pressed = |button| pad.pressed.contains(&button);
    draw_stick(
        painter,
        placed,
        LEFT_CAP,
        pad.left,
        pressed(Button::LeftStick),
    );
    if let Some(stick) = pad.right {
        draw_stick(
            painter,
            placed,
            RIGHT_CAP,
            stick,
            pressed(Button::RightStick),
        );
    }

    if let Some(below) = below {
        let on: Vec<&str> = pad
            .others
            .iter()
            .filter(|(_, on)| *on)
            .map(|(name, _)| name.as_str())
            .collect();
        if !on.is_empty() {
            card::draw_fitted(painter, below, &on.join("  "), visuals.strong_text_color());
        }
    }
}

/// Draw a controller in `rect` with one `input` pointed out: a ring around a
/// button, lit up while it's `pressed`, a ring and arrows for a stick to move, a filled trigger. `label` is what's printed on it, which
/// says whether it's a PlayStation controller.
pub fn draw_button(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    input: Input,
    label: &str,
    pressed: bool,
) {
    let button = match input {
        Input::Button(button) => button,
        Input::Stick { right } => return draw_move(painter, visuals, rect, right),
        Input::Trigger { right } => {
            let sony = matches!(label.trim(), "L2" | "R2");
            let mut pad = Pad {
                ty: if sony { "HID:DualSense" } else { "HID:Xbox" }.into(),
                right: Some([0.0; 2]),
                ..Pad::default()
            };
            pad.triggers[usize::from(right)] = 1.0;
            return draw_pad(painter, visuals, rect, &pad);
        }
    };
    let mut pad = Pad {
        ty: "HID:DualSense".into(),
        right: Some([0.0; 2]),
        ..Pad::default()
    };
    if pad.name(button) != label {
        pad.ty = "HID:Xbox".into();
    }
    if pressed {
        pad.pressed.push(button);
    }
    draw_pad(painter, visuals, rect, &pad);
    if pressed {
        return;
    }
    let placed = Placed::fitted(rect);
    let line = Stroke::new((22.0 * placed.scale).max(3.0), LIT);
    let ring = |at: Pos2, radii: Vec2| {
        let mut shape = epaint::EllipseShape::filled(
            placed.at(at.x, at.y),
            radii * placed.scale,
            Color32::TRANSPARENT,
        );
        shape.stroke = line;
        painter.add(shape);
    };
    match place(button) {
        Some(Place::Round(at, radii)) => ring(at, radii + Vec2::splat(18.0)),
        Some(Place::Square(r)) => {
            let r = placed.rect(r.expand(10.0));
            painter.rect_stroke(r, 8.0 * placed.scale, line, egui::StrokeKind::Middle);
        }
        Some(bumper @ Place::Bumper(_)) => light(painter, placed, &bumper),
        None if button == Button::LeftStick => ring(LEFT_CAP, egui::vec2(120.0, 103.0)),
        None => ring(RIGHT_CAP, egui::vec2(120.0, 103.0)),
    }
}

/// Draw a controller in `rect` with a stick ringed, and an arrow each way.
fn draw_move(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, right: bool) {
    let pad = Pad {
        ty: "HID:Xbox".into(),
        right: Some([0.0; 2]),
        ..Pad::default()
    };
    draw_pad(painter, visuals, rect, &pad);
    let placed = Placed::fitted(rect);
    let cap = if right { RIGHT_CAP } else { LEFT_CAP };
    let mut ring = epaint::EllipseShape::filled(
        placed.at(cap.x, cap.y),
        egui::vec2(100.0, 83.0) * placed.scale,
        Color32::TRANSPARENT,
    );
    ring.stroke = Stroke::new((22.0 * placed.scale).max(2.0), LIT);
    painter.add(ring);
    for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let out = egui::vec2(x, y);
        let side = egui::vec2(-y, x) * 48.0;
        let foot = cap + egui::vec2(x * 125.0, y * 108.0);
        let corners = [foot + side, foot + out * 62.0, foot - side];
        let points = corners.map(|p| placed.at(p.x, p.y)).to_vec();
        painter.add(egui::Shape::convex_polygon(points, LIT, Stroke::NONE));
    }
}

/// What the widget says to a screen reader: "Driver: left stick 0.50 0.00,
/// right stick …, triggers 0.00 1.00, pressed A, LeftBumper".
fn summary(title: &str, pad: &Pad) -> String {
    let pair = |[a, b]: [f64; 2]| format!("{a:.2} {b:.2}");
    let mut text = format!("{title}: left stick {}", pair(pad.left));
    if let Some(right) = pad.right {
        text += &format!(", right stick {}", pair(right));
    }
    text += &format!(", triggers {}", pair(pad.triggers));
    let pressed = pad.pressed_names();
    if !pressed.is_empty() {
        text += &format!(", pressed {}", pressed.join(", "));
    }
    text
}

impl WidgetType for Controller {
    fn names(&self) -> &'static [&'static str] {
        &["Controller"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn table_types(&self) -> &'static [&'static str] {
        &hid::TYPES
    }

    /// As often as a Graph, for the sticks to move smoothly.
    fn default_period(&self) -> f64 {
        graph::DEFAULT_PERIOD_S
    }

    fn extra_topics(&self, p: &Map<String, Json>, server: Server<'_>) -> Vec<String> {
        let table = props::text(p, "topic", "");
        if table.is_empty() {
            return Vec::new();
        }
        hid::pad_topics(table, server.topics.iter().map(|t| &*t.name))
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        card::show_body_in_card(self, ui, rect, widget, live)
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let table = props::text(&widget.properties, "topic", "");
        let pad = hid::read_pad(table, live.frame.others);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let says = match &pad {
            Some(pad) => {
                draw_pad(&painter, ui.visuals(), rect, pad);
                summary(&widget.title, pad)
            }
            None => {
                card::draw_message(&painter, ui.visuals(), rect, "no value");
                format!("{}: no value", widget.title)
            }
        };
        let response = ui.interact(rect, ui.scope_id().with("controller"), Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Status, true, says.as_str())
        });
        if pad.is_some() {
            response.on_hover_text(says);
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
        let still = Pad {
            ty: hid::TYPES[0].into(),
            right: Some([0.0; 2]),
            ..Pad::default()
        };
        draw_pad(painter, visuals, rect, &still);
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
    fn the_controller_keeps_its_shape_inside_the_widget() {
        for size in [egui::vec2(400.0, 100.0), egui::vec2(100.0, 400.0)] {
            let body = Rect::from_min_size(egui::pos2(30.0, 40.0), size);
            let shown = Placed::fitted(body).rect(SHOWN);
            assert!(body.expand(0.01).contains_rect(shown), "{shown:?}");
            let shape = shown.width() / shown.height();
            assert!((shape - SHOWN.width() / SHOWN.height()).abs() < 1e-3);
        }
    }

    #[test]
    fn every_button_but_the_sticks_has_a_place_on_the_picture() {
        for button in Button::ALL {
            let stick = matches!(button, Button::LeftStick | Button::RightStick);
            assert_eq!(place(button).is_none(), stick, "{button:?}");
            if let Some(Place::Round(at, _)) = place(button) {
                assert!(SHOWN.contains(at));
            }
        }
    }

    #[test]
    fn playstations_shapes_have_their_own_colors_until_pressed() {
        let shapes = ["Triangle", "Circle", "Cross", "Square"];
        for (i, shape) in shapes.iter().enumerate() {
            assert!(
                !shapes[..i]
                    .iter()
                    .any(|s| face_ink(s, false) == face_ink(shape, false))
            );
            assert_ne!(face_ink(shape, false), Color32::WHITE);
            assert_eq!(face_ink(shape, true), Color32::WHITE);
        }
        assert_eq!(face_ink("A", false), Color32::WHITE);
    }

    #[test]
    fn it_says_what_the_driver_is_doing() {
        let pad = Pad {
            ty: "HID:DualSense".into(),
            pressed: vec![Button::FaceDown],
            left: [0.5, -1.0],
            right: Some([0.0; 2]),
            triggers: [0.0, 1.0],
            others: vec![("Microphone".into(), false), ("Touchpad".into(), true)],
        };
        assert_eq!(
            summary("Driver", &pad),
            "Driver: left stick 0.50 -1.00, right stick 0.00 0.00, triggers 0.00 1.00, \
             pressed Cross, Touchpad"
        );
    }
}
