//! The box a value is typed into (Number Slider, PIDController, a Text
//! Display with `editable` on, and the tree with **Edit values** ticked).
//!
//! A widget [`open`]s it when its value is clicked, then calls [`show`]
//! every frame while it [`is_open`]. It opens with the value selected, so
//! typing replaces it. The ✓ at its end or Enter gives back the text if the widget accepts it;
//! text it doesn't accept turns red and the box stays open to be fixed.
//! Escape, or a click anywhere else, closes it with nothing sent. What's in
//! the box is kept in egui's memory under the id the widget gives.
//!
//! The ✓ is there because the Driver Station takes Enter even with another
//! window in front: it disables the robot, in the middle of tuning it.

use crate::widgets::shared::colors;
use eframe::egui::{self, Color32, Id, Rect};

/// The color of the dot that marks a widget whose value can be typed in
/// (and of the slider's fill): Material blue.
pub const EDITABLE_COLOR: Color32 = colors::BLUE;
/// The dot's radius and its distance from the corner, in points.
const DOT_RADIUS: f32 = 3.5;
const DOT_INSET: f32 = 7.0;
/// The ✓'s width, points, and the most of a narrow box it takes.
const SEND_WIDTH: f32 = 28.0;
const SEND_PART: f32 = 0.35;

/// The box's state while it's open.
#[derive(Clone, Debug, Default)]
struct Entry {
    text: String,
    /// The box has been given the keyboard (the frame it opens).
    focused: bool,
    /// It was sent (✓ or Enter) with text the widget didn't accept.
    bad: bool,
}

/// Whether the box with `id` is open.
pub fn is_open(ui: &egui::Ui, id: Id) -> bool {
    ui.data(|d| d.get_temp::<Entry>(id).is_some())
}

/// Open the box with `id`, holding `text` (all selected).
pub fn open(ui: &egui::Ui, id: Id, text: String) {
    ui.data_mut(|d| {
        d.insert_temp(
            id,
            Entry {
                text,
                ..Entry::default()
            },
        );
    });
}

/// Show the box with `id` in `rect` if it's open. Returns the text when
/// the ✓ is clicked or Enter pressed on text `accept` takes (and closes the
/// box); `None` otherwise.
pub fn show(
    ui: &mut egui::Ui,
    id: Id,
    rect: Rect,
    font: egui::FontId,
    accept: impl Fn(&str) -> bool,
) -> Option<String> {
    let mut entry: Entry = ui.data(|d| d.get_temp(id))?;
    let box_id = id.with("box");
    let mut edit = egui::TextEdit::singleline(&mut entry.text)
        .id(box_id)
        .font(font)
        .align(egui::Align2::CENTER_CENTER);
    if entry.bad {
        edit = edit.text_color(ui.visuals().error_fg_color);
    }
    let split = rect.right() - SEND_WIDTH.min(rect.width() * SEND_PART);
    let (typing, button) = rect.split_left_right_at_x(split);
    let r = ui.put(typing, edit);
    let send = send_button(ui, id.with("send"), button, accept(&entry.text));
    let mut done = None;
    let mut close = false;
    if !entry.focused {
        r.request_focus();
        entry.focused = true;
        // The text starts selected, so typing replaces it.
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), box_id) {
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(entry.text.chars().count()),
            );
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), box_id);
        }
    } else if send.clicked() || r.lost_focus() || !r.has_focus() {
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if send.clicked() || enter {
            if accept(&entry.text) {
                done = Some(entry.text.clone());
                close = true;
            } else {
                // Not taken: stay open, in red, to be fixed.
                entry.bad = true;
                r.request_focus();
            }
        } else if send.is_pointer_button_down_on() && !escape {
            // The ✓ is being clicked, which takes the keyboard from the box.
        } else if !r.lost_focus() && !escape {
            // The click on the ✓ was let go elsewhere: carry on typing.
            r.request_focus();
        } else {
            // Escape, or a click somewhere else: nothing sent.
            close = true;
        }
    } else if r.changed() {
        entry.bad = false;
    }
    ui.data_mut(|d| {
        if close {
            d.remove::<Entry>(id);
        } else {
            d.insert_temp(id, entry);
        }
    });
    done
}

/// The ✓ in `rect` that sends what's typed, gray while it can't be (`ready`).
fn send_button(ui: &mut egui::Ui, id: Id, rect: Rect, ready: bool) -> egui::Response {
    let r = ui.interact(rect, id, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "Send"));
    let visuals = ui.style().interact(&r);
    let color = if ready {
        colors::GREEN
    } else {
        ui.visuals().weak_text_color()
    };
    let painter = ui.painter();
    painter.rect_filled(rect.shrink(1.0), visuals.corner_radius, visuals.bg_fill);
    // Drawn: raptaboard's fonts may not have a ✓.
    let size = 0.28 * rect.width().min(rect.height());
    let at = |x: f32, y: f32| rect.center() + size * egui::vec2(x, y);
    let tick = vec![at(-1.0, 0.0), at(-0.3, 0.7), at(1.0, -0.7)];
    painter.add(egui::Shape::line(tick, egui::Stroke::new(2.0, color)));
    r.on_hover_text(
        "Send. Enter does too, but the Driver Station also takes it, to disable the robot.",
    )
}

/// The width the editable dot takes at the right of its corner, points, for
/// what goes beside it.
pub const DOT_ROOM: f32 = 2.0 * DOT_INSET;

/// Draw the dot in the top right corner of `rect` that says the widget's
/// value can be typed in.
pub fn draw_editable_dot(painter: &egui::Painter, rect: Rect) {
    let at = rect.right_top() + egui::vec2(-DOT_INSET, DOT_INSET);
    painter.circle_filled(at, DOT_RADIUS, EDITABLE_COLOR);
}
