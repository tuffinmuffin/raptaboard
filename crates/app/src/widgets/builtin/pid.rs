//! PIDController: a WPILib PID controller's gains, setpoint, measurement and
//! error, with a graph of the measurement following the setpoint. Dragging a
//! `PIDController` or `ProfiledPIDController` table from the tree makes one;
//! it's read with [`crate::types::pid`], which joins 2027's logged and
//! tunable tables of the same name.
//!
//! It only shows, unless `allow_control` is turned on. Then a click on a
//! gain, the setpoint or a profiled controller's goal opens a box to type a
//! new one in, sent to robot code with the ✓ or Enter. Robot code must read them
//! (`tunables.publish`); the hover text says so if it doesn't. A gain sent
//! that the robot isn't using is drawn in amber.

use eframe::egui::{self, Color32, CursorIcon, Rect, Sense, Stroke};
use nt4::{NtType, Value};
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use super::commands::ALLOW_CONTROL;
use super::graph::{self, TIME_DISPLAYED};
use crate::traces::SeriesKey;
use crate::types::format_number;
use crate::types::pid::{self, Part, Pid};
use crate::widgets::shared::format::short_number;
use crate::widgets::shared::{card, colors, entry, props};
use crate::widgets::{Effect, Live, Server, ValueInfo, WidgetType};

/// Whether the graph is drawn, where there's room (on unless turned off).
pub const SHOW_GRAPH: &str = "show_graph";

/// The setpoint's color, on its row and the graph.
const SETPOINT_COLOR: Color32 = colors::ORANGE;
/// The measurement's color, on its row and the graph.
const MEASUREMENT_COLOR: Color32 = colors::BLUE;
/// A gain the robot isn't using yet.
const ASKED_COLOR: Color32 = colors::AMBER;
/// The shortest and tallest a row gets, points.
const ROW: std::ops::RangeInclusive<f32> = 14.0..=26.0;
/// The widest the rows get beside the graph, points.
const ROWS_WIDTH: f32 = 220.0;
/// The smallest graph worth drawing, points.
const MIN_GRAPH: egui::Vec2 = egui::vec2(90.0, 50.0);
/// The room left of the lines for the highest and lowest values, points.
const LABELS_WIDTH: f32 = 28.0;
/// The room below the lines for the times, points.
const TIMES_HEIGHT: f32 = 14.0;
/// The room right of the lines, for half of "now", points.
const NOW_WIDTH: f32 = 10.0;
/// The closest two time marks get, points: room for "-0.5 s".
const MARK_SPACING: f32 = 44.0;
/// The size of the graph's labels, points.
const LABEL_SIZE: f32 = 10.0;
/// How wide a body must be, for its height, for the graph to go beside the
/// rows, not below them.
const WIDE: f32 = 1.2;

/// The PIDController widget.
pub struct PidWidget;

/// What a row calls `part`.
fn part_name(part: Part) -> &'static str {
    match part {
        Part::P => "P",
        Part::I => "I",
        Part::D => "D",
        Part::IZone => "IZone",
        Part::Goal => "Goal",
        Part::Setpoint => "Setpoint",
        Part::Measurement => "Measured",
        Part::Error => "Error",
    }
}

/// The color of `part`'s line on the graph, if it has one.
fn line_color(part: Part) -> Option<Color32> {
    match part {
        Part::Setpoint => Some(SETPOINT_COLOR),
        Part::Measurement => Some(MEASUREMENT_COLOR),
        _ => None,
    }
}

/// The parts of `pid` listed: P, I and D always, the rest if there are any,
/// and `izone` only while it does something (I isn't 0).
fn rows(pid: &Pid<'_>) -> Vec<Part> {
    Part::ALL
        .into_iter()
        .filter(|&part| match part {
            Part::P | Part::I | Part::D => true,
            Part::IZone => pid.get(part).is_some() && pid.get(Part::I).is_some_and(|i| i != 0.0),
            _ => pid.get(part).is_some(),
        })
        .collect()
}

/// What the widget says to a screen reader: "Lift: P 4, I 0, D 0.2, …".
fn summary(title: &str, pid: &Pid<'_>) -> String {
    let parts: Vec<String> = rows(pid)
        .into_iter()
        .map(|part| format!("{} {}", part_name(part), shown(pid.get(part))))
        .collect();
    format!("{title}: {}", parts.join(", "))
}

fn shown(value: Option<f64>) -> String {
    value.map_or_else(|| "none".into(), format_number)
}

/// `value` as `part`'s row shows it: a gain as it is, and what moves with a
/// steady number of decimals, so its digits don't jump about.
fn row_text(part: Part, value: f64) -> String {
    match part {
        Part::Setpoint | Part::Measurement | Part::Error if value.is_finite() => {
            let text = format!("{value:.3}");
            if text == "-0.000" {
                "0.000".into()
            } else {
                text
            }
        }
        _ => format_number(value),
    }
}

/// The number typed for `part`, if it's one WPILib takes.
fn parse(part: Part, text: &str) -> Option<f64> {
    let n = text.trim().parse().ok()?;
    part.accepts(n).then_some(n)
}

/// The rows' part of `body` and the graph's, if it's wanted and fits: beside
/// `count` rows in a wide body, else below them.
fn split(body: Rect, count: usize, wants_graph: bool) -> (Rect, Option<Rect>) {
    let gap = card::BODY_MARGIN;
    let (rows, graph) = if body.width() > body.height() * WIDE {
        let x = body.left() + (body.width() * 0.45).min(ROWS_WIDTH);
        (body.with_max_x(x - gap), body.with_min_x(x + gap))
    } else {
        let tall = count as f32 * 20.0;
        let y = body.top() + tall.min(body.height() * 0.6);
        (body.with_max_y(y), body.with_min_y(y + gap))
    };
    let fits = graph.width() >= MIN_GRAPH.x && graph.height() >= MIN_GRAPH.y;
    if wants_graph && fits {
        (rows, Some(graph))
    } else {
        (body, None)
    }
}

/// Where each of `count` rows goes in `rect`: from the top, in two columns
/// if one would make them too short to read.
fn row_rects(rect: Rect, count: usize) -> Vec<Rect> {
    let columns = if rect.height() < count as f32 * ROW.start() {
        2
    } else {
        1
    };
    let down = count.div_ceil(columns).max(1);
    let height = (rect.height() / down as f32).min(*ROW.end());
    let width = rect.width() / columns as f32;
    (0..count)
        .map(|i| {
            let at = egui::vec2((i / down) as f32 * width, (i % down) as f32 * height);
            Rect::from_min_size(rect.min + at, egui::vec2(width, height))
        })
        .collect()
}

/// The size of a row's text, points.
fn font_size(row: Rect) -> f32 {
    (row.height() * 0.68).min(row.width() * 0.11).max(8.0)
}

/// The half of a row its value is written in.
fn value_rect(row: Rect) -> Rect {
    row.with_min_x(row.left() + row.width() * 0.5)
}

/// Draw `part`'s name and `value` in `row`.
fn draw_row(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    row: Rect,
    part: Part,
    value: Option<f64>,
    ink: Color32,
) {
    let size = font_size(row);
    let mut x = row.left() + 2.0;
    if let Some(color) = line_color(part) {
        let r = size * 0.25;
        painter.circle_filled(egui::pos2(x + r, row.center().y), r, color);
        x += 2.0 * r + 4.0;
    }
    painter.text(
        egui::pos2(x, row.center().y),
        egui::Align2::LEFT_CENTER,
        part_name(part),
        egui::FontId::proportional(size),
        visuals.weak_text_color(),
    );
    painter.text(
        egui::pos2(row.right() - 4.0, row.center().y),
        egui::Align2::RIGHT_CENTER,
        value.map_or_else(|| "–".into(), |v| row_text(part, v)),
        egui::FontId::monospace(size),
        ink,
    );
}

/// The lowest and highest of `values`, spread apart a little so a flat line
/// is drawn in the middle; `None` without any.
fn spread(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let (lo, hi) = values
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    if lo > hi {
        return None;
    }
    let pad = ((hi - lo) * 0.05)
        .max(hi.abs().max(lo.abs()) * 1e-3)
        .max(1e-6);
    Some((lo - pad, hi + pad))
}

/// `part` over the last `seconds`, as (seconds before now, value), held at
/// its newest value until now.
fn recorded(table: &str, part: Part, live: &Live<'_>, seconds: f64) -> Vec<[f64; 2]> {
    let now = live.frame.now_us;
    let from = now - (seconds * 1e6) as i64;
    let series = pid::logged_topics(table, part).map(|topic| SeriesKey { topic, field: None });
    let mut points: Vec<[f64; 2]> = series
        .iter()
        .map(|key| live.frame.traces.points_since(key, from))
        .map(|points| points.map(|(t, v)| [(t - now) as f64 / 1e6, v]).collect())
        .find(|points: &Vec<_>| !points.is_empty())
        .unwrap_or_default();
    if let Some(&[t, v]) = points.last()
        && t < 0.0
    {
        points.push([0.0, v]);
    }
    points
}

/// The times to mark on a graph of the last `seconds`, `width` points wide,
/// as seconds before now, from 0: every 1, 2 or 5 (or ten times or a tenth
/// of those, and so on), as close as [`MARK_SPACING`] allows.
fn time_marks(seconds: f64, width: f32) -> Vec<f64> {
    let least = seconds * f64::from(MARK_SPACING / width.max(1.0));
    let ten = 10f64.powf(least.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|n| n * ten)
        .find(|step| *step >= least)
        .unwrap_or(10.0 * ten);
    // A hair over, so the oldest edge is marked in spite of rounding.
    let count = (seconds / step + 1e-6).floor() as usize;
    (0..=count).map(|i| i as f64 * step).collect()
}

/// Draw the setpoint and measurement over the last `seconds` in `rect`, with
/// the highest and lowest values at its left and the time along the bottom.
fn draw_graph(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    lines: &[(Color32, Vec<[f64; 2]>)],
    seconds: f64,
) {
    painter.rect_filled(rect, card::BODY_CORNER_RADIUS, visuals.extreme_bg_color);
    let values = lines.iter().flat_map(|(_, p)| p.iter().map(|[_, v]| *v));
    let Some((lo, hi)) = spread(values) else {
        return card::draw_message(painter, visuals, rect, "no measurement yet");
    };
    let plot = rect.shrink(4.0);
    let left = plot.left();
    let plot = Rect::from_min_max(
        plot.min + egui::vec2(LABELS_WIDTH, 0.0),
        plot.max - egui::vec2(NOW_WIDTH, TIMES_HEIGHT),
    );
    let inside = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let label = |at, align, text| {
        let font = egui::FontId::proportional(LABEL_SIZE);
        inside.text(at, align, text, font, visuals.weak_text_color());
    };
    let grid = Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.3));
    for ago in time_marks(seconds, plot.width()) {
        let x = plot.right() - (ago / seconds) as f32 * plot.width();
        inside.vline(x, plot.y_range(), grid);
        let text = if ago == 0.0 {
            "now".to_owned()
        } else {
            format!("-{} s", format_number(ago))
        };
        let at = egui::pos2(x, plot.bottom() + 3.0);
        label(at, egui::Align2::CENTER_TOP, text);
    }
    let lines_only = inside.with_clip_rect(plot.expand(1.0).intersect(inside.clip_rect()));
    for (color, points) in lines {
        let points = graph::to_draw(points, -seconds, 0.0, plot.width() as usize);
        let line = points
            .iter()
            .filter(|[_, v]| v.is_finite())
            .map(|[t, v]| {
                egui::pos2(
                    plot.right() + (t / seconds) as f32 * plot.width(),
                    plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height(),
                )
            })
            .collect();
        lines_only.line(line, Stroke::new(1.5, *color));
    }
    label(
        egui::pos2(left, plot.top()),
        egui::Align2::LEFT_TOP,
        short_number(hi),
    );
    label(
        egui::pos2(left, plot.bottom()),
        egui::Align2::LEFT_BOTTOM,
        short_number(lo),
    );
}

/// The table a widget is bound to (its `topic`).
fn table(p: &Map<String, Json>) -> Option<&str> {
    p.get("topic")
        .and_then(Json::as_str)
        .filter(|t| !t.is_empty())
}

/// Why a click on a controller that allows control does nothing now, if
/// that's so.
fn why_not(pid: &Pid<'_>, connected: bool) -> Option<&'static str> {
    if !connected {
        return Some("No controller to change now");
    }
    let writable = Part::ALL
        .into_iter()
        .any(|part| pid.write_topic(part).is_some());
    (!writable).then_some(
        "Read-only: robot code only logs it with telemetry.log. Publish it with \
         tunables.publish too, by the same name, to change it here",
    )
}

/// Take clicks on `part`'s `row` (where it's in `area`), and what's typed in
/// the box one opens. Whether the box is open, so the value isn't drawn.
fn edit_row(
    ui: &mut egui::Ui,
    row: Rect,
    area: Rect,
    title: &str,
    part: Part,
    pid: &Pid<'_>,
    live: &Live<'_>,
) -> bool {
    let id = ui.scope_id().with(("pid", part));
    let Some(topic) = pid.write_topic(part) else {
        return false;
    };
    let name = part_name(part);
    if !entry::is_open(ui, id) {
        let response = ui.interact(row.intersect(area), id, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("Set {title} {name}"),
            )
        });
        let hint = match pid.asked(part) {
            Some(asked) => format!(
                "Sent {}, but the robot is using {}. Click to type a new {name}",
                format_number(asked),
                shown(pid.get(part))
            ),
            None => format!("Click to type a new {name}"),
        };
        let response = response.on_hover_text(hint);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if !response.clicked() {
            return false;
        }
        let now = pid.get(part).map_or(String::new(), |v| v.to_string());
        entry::open(ui, id, now);
    }
    let font = egui::FontId::monospace(font_size(row));
    let typed = entry::show(ui, id, value_rect(row), font, |text| {
        parse(part, text).is_some()
    });
    if let Some(value) = typed.and_then(|text| parse(part, &text)) {
        live.frame.effects.borrow_mut().push(Effect::Write {
            topic,
            value: Value::Double(value),
            ty: NtType::Double,
        });
    }
    true
}

impl WidgetType for PidWidget {
    fn names(&self) -> &'static [&'static str] {
        &["PIDController", "PID Controller", "ProfiledPIDController"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn table_types(&self) -> &'static [&'static str] {
        &[pid::PID_TYPE, pid::PROFILED_TYPE]
    }

    /// As often as a Graph, for its graph to move smoothly.
    fn default_period(&self) -> f64 {
        graph::DEFAULT_PERIOD_S
    }

    fn extra_topics(&self, p: &Map<String, Json>, _: Server<'_>) -> Vec<String> {
        table(p).map_or_else(Vec::new, pid::pid_topics)
    }

    fn traced(&self, widget: &WidgetContainer) -> Vec<(SeriesKey, f64)> {
        let p = &widget.properties;
        let Some(table) = table(p).filter(|_| props::flag(p, SHOW_GRAPH, true)) else {
            return Vec::new();
        };
        let seconds = graph::time_displayed(p);
        [Part::Setpoint, Part::Measurement]
            .into_iter()
            .flat_map(|part| pid::logged_topics(table, part))
            .map(|topic| (SeriesKey { topic, field: None }, seconds))
            .collect()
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
        let p = &widget.properties;
        let table = table(p).unwrap_or_default();
        let pid = Pid::new(table, live.frame.others);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let visuals = ui.visuals().clone();
        let exists = pid.exists();
        let says = if exists {
            summary(&widget.title, &pid)
        } else {
            format!("{}: no value", widget.title)
        };
        let whole = ui.interact(rect, ui.scope_id().with("pid"), Sense::hover());
        whole.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Status, true, says.as_str())
        });
        if !exists {
            card::draw_message(&painter, &visuals, rect, "no value");
            return None;
        }
        let control = props::flag(p, ALLOW_CONTROL, false);
        let refused = control
            .then(|| why_not(&pid, live.frame.connected))
            .flatten();
        if let Some(why) = refused {
            whole.on_hover_text(why);
        }
        let editable = control && refused.is_none();

        let parts = rows(&pid);
        // Without a measurement there's nothing to follow the setpoint.
        let wants_graph = props::flag(p, SHOW_GRAPH, true) && pid.get(Part::Measurement).is_some();
        let (list, graph) = split(rect, parts.len(), wants_graph);
        let area = live.place.input.unwrap_or(rect);
        for (part, row) in parts.iter().copied().zip(row_rects(list, parts.len())) {
            let typing = editable && edit_row(ui, row, area, &widget.title, part, &pid, live);
            let ink = match pid.asked(part) {
                Some(_) => ASKED_COLOR,
                None if editable && pid.write_topic(part).is_some() => visuals.strong_text_color(),
                None => visuals.text_color(),
            };
            if typing {
                let name_only = painter.with_clip_rect(
                    row.with_max_x(value_rect(row).left())
                        .intersect(painter.clip_rect()),
                );
                draw_row(&name_only, &visuals, row, part, None, ink);
            } else {
                draw_row(&painter, &visuals, row, part, pid.get(part), ink);
            }
        }
        if let Some(at) = graph {
            let seconds = graph::time_displayed(p);
            let lines = [Part::Setpoint, Part::Measurement].map(|part| {
                (
                    line_color(part).unwrap_or(Color32::WHITE),
                    recorded(table, part, live, seconds),
                )
            });
            draw_graph(&painter, &visuals, at, &lines, seconds);
        }
        if editable {
            entry::draw_editable_dot(&painter, rect);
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
        let parts = [Part::P, Part::I, Part::D, Part::Setpoint];
        for (part, row) in parts.into_iter().zip(row_rects(rect, parts.len())) {
            draw_row(painter, visuals, row, part, None, visuals.text_color());
        }
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, _: ValueInfo<'_>) {
        props::flag_row(
            ui,
            p,
            "Show graph",
            "the measurement following the setpoint",
            SHOW_GRAPH,
            true,
        );
        if props::flag(p, SHOW_GRAPH, true) {
            props::number_row(
                ui,
                p,
                "Time shown (s)",
                TIME_DISPLAYED,
                graph::DEFAULT_TIME,
                0.1..=3600.0,
            );
        }
        props::flag_row(
            ui,
            p,
            "Allow control",
            "click a gain or the setpoint to type a new one",
            ALLOW_CONTROL,
            false,
        );
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &[SHOW_GRAPH, TIME_DISPLAYED, ALLOW_CONTROL]
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn typed_values_are_only_ones_wpilib_takes() {
        assert_eq!(parse(Part::P, " 4.5 "), Some(4.5));
        assert_eq!(parse(Part::P, "-1"), None);
        assert_eq!(parse(Part::P, "inf"), None);
        assert_eq!(parse(Part::P, "four"), None);
        assert_eq!(parse(Part::IZone, "inf"), Some(f64::INFINITY));
        assert_eq!(parse(Part::Setpoint, "-1"), Some(-1.0));
    }

    #[test]
    fn izone_is_listed_only_while_i_is_used() {
        let zone = Value::Double(0.5);
        for (i, listed) in [(0.0, false), (0.1, true)] {
            let i = Value::Double(i);
            let values = HashMap::from([("/L/i", &i), ("/L/izone", &zone)]);
            let parts = rows(&Pid::new("/L", &values));
            assert_eq!(parts.contains(&Part::IZone), listed);
            assert!(!parts.contains(&Part::Measurement), "none published");
        }
    }

    #[test]
    fn the_graph_goes_where_theres_room() {
        let body = |w, h| Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
        let (rows, graph) = split(body(400.0, 200.0), 6, true);
        assert!(graph.unwrap().left() > rows.right(), "beside");
        let (rows, graph) = split(body(200.0, 300.0), 6, true);
        assert!(graph.unwrap().top() > rows.bottom(), "below");
        assert_eq!(split(body(100.0, 80.0), 6, true).1, None);
        assert_eq!(split(body(400.0, 200.0), 6, false).1, None);
    }

    #[test]
    fn rows_stay_inside_and_go_in_two_columns_when_short() {
        for size in [egui::vec2(200.0, 150.0), egui::vec2(200.0, 50.0)] {
            let body = Rect::from_min_size(egui::Pos2::ZERO, size);
            let rects = row_rects(body, 6);
            assert_eq!(rects.len(), 6);
            assert!(rects.iter().all(|r| body.expand(0.01).contains_rect(*r)));
            assert_eq!(rects[5].left() > 0.0, size.y < 100.0);
        }
    }

    #[test]
    fn times_are_marked_at_round_steps_with_room_for_their_labels() {
        assert_eq!(time_marks(5.0, 250.0), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(time_marks(10.0, 250.0), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(time_marks(5.0, 100.0), [0.0, 5.0]);
        for seconds in [0.1, 0.7, 5.0, 60.0, 3600.0] {
            for width in [50.0, 90.0, 333.0, 1200.0] {
                let marks = time_marks(seconds, width);
                assert!(marks.iter().all(|t| *t <= seconds * 1.001));
                let apart = marks.get(1).map_or(f64::INFINITY, |t| t / seconds);
                assert!(apart * f64::from(width) >= f64::from(MARK_SPACING) * 0.999);
            }
        }
    }

    #[test]
    fn moving_numbers_keep_their_decimals_and_gains_dont_gain_any() {
        assert_eq!(row_text(Part::Setpoint, 1.5), "1.500");
        assert_eq!(row_text(Part::Error, -0.0001), "0.000");
        assert_eq!(row_text(Part::P, 0.0025), "0.0025");
        assert_eq!(row_text(Part::IZone, f64::INFINITY), "inf");
    }

    #[test]
    fn a_flat_line_still_has_a_range() {
        let (lo, hi) = spread([2.0, 2.0].into_iter()).unwrap();
        assert!(lo < 2.0 && 2.0 < hi);
        assert!(spread([0.0].into_iter()).unwrap().0 < 0.0);
        assert_eq!(spread([f64::NAN].into_iter()), None);
    }
}
