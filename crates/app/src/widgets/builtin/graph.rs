//! Graph: numbers over time, drawn with `egui_plot`. One graph can show
//! several lines, so values to compare sit on one plot; Elastic's graphs
//! show one.
//!
//! All lines are equal: the first is the **main** line, saved in the
//! widget's own `topic` (or struct field) and `color` as Elastic saves a
//! graph, so Elastic layouts open unchanged; the rest go in raptaboard's
//! `series` setting. Drop a topic from the tree onto a graph to add a line;
//! reorder lines in the settings to change which is main. A legend shows
//! when there's more than one.
//!
//! A graph can be paused (the ⏸ button): the picture freezes while values
//! keep being recorded. While paused, clicking the plot places measuring
//! cursors, A then B (with only A, clicking A takes it away; with both,
//! any click clears them), and a readout gives the
//! time between them and each line's values there, like a scope's cursors.
//! Paused, the plot can also look back through everything recorded (the
//! `history_kept` setting, a minute unless set): the mouse wheel or a drag
//! along it moves through time, and Ctrl (⌘ on a Mac) with the wheel zooms.
//! Lines are thinned to about two points per pixel column before drawing,
//! so minutes of values draw quickly; the cursors and hover read every
//! value.
//!
//! With `show_stats`, each line's min, max and average show bottom left, in
//! its color: over the time shown, or between the A and B cursors once both
//! are placed. They come from every value recorded in that time, not the
//! thinned lines.
//!
//! Each line has a unit: its topic's own, or one typed in, and like other
//! number widgets it can show in another ([`convert`]). What's recorded stays
//! in the robot's unit, and is converted as it's drawn, so a change of unit
//! goes for what's already on the graph, paused too. Units are in the legend
//! and after each value, unless `show_unit` is off for the graph.
//!
//! Elastic's settings: `time_displayed` (seconds shown, 5; older files say
//! `visibleTime`), `min_value` and `max_value` (a fixed range; both unset
//! fits the values), `color` (the main line, cyan) and `line_width` (2).
//! raptaboard's: `series`, `show_legend`, `show_pause`, `show_hover`,
//! `history_kept`, `show_stats`, `show_unit`, and the main line's `unit` and
//! `convert` (the others' are in `series`).

use crate::widgets::shared::colors;
use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Sense};
use egui_plot::{Corner, Legend, Line, Plot, PlotPoints, Points, VLine};
use nt4::Value;
use raptaboard_layout::{StructMeta, WidgetContainer};
use serde_json::{Map, Value as Json};

use crate::traces::{SeriesKey, Stats};
use crate::tree::DraggedTopic;
use crate::widgets::shared::border;
use crate::widgets::shared::card;
use crate::widgets::shared::convert::{self, CONVERT, ShowAs};
use crate::widgets::shared::format::number_of;
use crate::widgets::shared::pointer;
use crate::widgets::shared::props::{self, DATA_TYPE, set_property};
use crate::widgets::shared::scale::{self, SHOW_UNIT, UNIT};
use crate::widgets::{Live, Server, ValueInfo, WidgetType, source_title};

/// Seconds of history shown (Elastic).
pub const TIME_DISPLAYED: &str = "time_displayed";
/// Elastic's older name for [`TIME_DISPLAYED`]; read, never written.
const VISIBLE_TIME: &str = "visibleTime";
/// The bottom of a fixed range (Elastic). Unset: fit the values.
pub const MIN_VALUE: &str = "min_value";
/// The top of a fixed range (Elastic). Unset: fit the values.
pub const MAX_VALUE: &str = "max_value";
/// The main line's color, as ARGB (Elastic).
pub const COLOR: &str = "color";
/// Line width in points (Elastic).
pub const LINE_WIDTH: &str = "line_width";
/// The lines after the main one: a list of `{"topic", "data_type",
/// "struct_meta"?, "color"?, "name"?}` (raptaboard).
pub const SERIES: &str = "series";
/// Show the legend; unset shows it when there's more than one line
/// (raptaboard).
pub const SHOW_LEGEND: &str = "show_legend";
/// Show the pause button; on unless turned off (raptaboard).
pub const SHOW_PAUSE: &str = "show_pause";
/// Show values where the pointer is; on unless turned off (raptaboard).
pub const SHOW_HOVER: &str = "show_hover";
/// How many seconds of values are kept, to look back through while paused
/// (raptaboard). Never less than `time_displayed`.
pub const HISTORY_KEPT: &str = "history_kept";

/// Show each line's min, max and average over the time shown, or between
/// the cursors (raptaboard; off unless set).
pub const SHOW_STATS: &str = crate::widgets::shared::stats::SHOW_STATS;

const KEYS: [&str; 10] = [
    SHOW_UNIT,
    SHOW_STATS,
    HISTORY_KEPT,
    TIME_DISPLAYED,
    MIN_VALUE,
    MAX_VALUE,
    LINE_WIDTH,
    SHOW_LEGEND,
    SHOW_PAUSE,
    SHOW_HOVER,
];

/// How often a graph wants new values when its `period` isn't set, in
/// seconds: about 60 a second, the most the window redraws. (Elastic's
/// widgets default to 0.06, 0.033 for its graphs.) Values are recorded as
/// they arrive; NetworkTables batches them, so graphs aren't for signals
/// much faster than this anyway.
pub const DEFAULT_PERIOD_S: f64 = 0.016;
/// Elastic's default: 5 seconds shown.
pub const DEFAULT_TIME: f64 = 5.0;
/// Seconds of values kept when `history_kept` isn't set: a minute.
pub const DEFAULT_HISTORY: f64 = 60.0;
/// The most seconds of values a graph keeps: 10 minutes.
pub const MAX_HISTORY: f64 = 600.0;
/// The fewest seconds a paused graph zooms in to.
const MIN_SPAN: f64 = 0.05;
/// Elastic's default line color (Material cyan 500).
pub const DEFAULT_COLOR: Color32 = colors::CYAN;
const DEFAULT_WIDTH: f64 = 2.0;
/// Colors for the lines after the main one, in order, until they repeat.
pub(crate) const PALETTE: [Color32; 8] = [
    colors::ORANGE,
    Color32::from_rgb(0x8B, 0xC3, 0x4A),
    Color32::from_rgb(0xE9, 0x1E, 0x63),
    colors::YELLOW,
    colors::PURPLE,
    Color32::from_rgb(0x03, 0xA9, 0xF4),
    Color32::from_rgb(0xFF, 0x57, 0x22),
    colors::GREY,
];
/// The measuring cursors' color.
const CURSOR_COLOR: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// The hover guide line's color: faint grey.
const HOVER_COLOR: Color32 = Color32::from_rgba_premultiplied(0x60, 0x60, 0x60, 0x80);
/// Radius of the dots marking each line's value under the pointer, points.
const HOVER_DOT: f32 = 3.5;
/// How close a click must be to a cursor line to take it away, in points.
const CURSOR_GRAB: f32 = 6.0;
/// The pause button's size, in points.
const BUTTON_SIZE: egui::Vec2 = egui::vec2(22.0, 18.0);

/// The Graph widget (Elastic's `"Graph"`).
pub struct Graph;

/// One line on a graph, as saved: what it shows and how it's drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The topic.
    pub topic: String,
    /// The value's NT type, if known.
    pub data_type: Option<String>,
    /// For one field of a struct topic: Elastic's `struct_meta` object.
    pub struct_meta: Option<Json>,
    /// Its color.
    pub color: Color32,
    /// A name for the legend, if set; else from the topic.
    pub name: Option<String>,
    /// Its unit, if set; else the topic's own.
    pub unit: Option<String>,
    /// The unit it's shown in, if not that one (a `convert` setting).
    pub convert: Option<Json>,
}

impl Entry {
    /// The struct field this line shows, if any.
    pub fn field(&self) -> Option<StructMeta> {
        self.struct_meta.as_ref().and_then(struct_meta_of)
    }

    /// Its name in the legend.
    pub fn label(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| source_title(&self.topic, self.field().as_ref()))
    }

    /// Its `unit` and `convert`, as a widget's settings have them.
    fn unit_settings(&self) -> Map<String, Json> {
        let mut p = Map::new();
        set_property(&mut p, UNIT, self.unit.clone().map(Json::from));
        set_property(&mut p, CONVERT, self.convert.clone());
        p
    }

    /// What it shows, for recording its values.
    pub fn key(&self) -> SeriesKey {
        SeriesKey {
            topic: self.topic.clone(),
            field: self.field().map(|m| m.path),
        }
    }
}

/// One line as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    /// What it shows.
    pub key: SeriesKey,
    /// Its name in the legend.
    pub name: String,
    /// Its color.
    pub color: Color32,
}

/// Seconds of history `props` asks for, between 0.1 s and an hour.
pub fn time_displayed(props: &Map<String, Json>) -> f64 {
    let older = props::number(props, VISIBLE_TIME, DEFAULT_TIME);
    props::number(props, TIME_DISPLAYED, older).clamp(0.1, 3600.0)
}

/// Seconds of values `props` keeps to look back through while paused:
/// `history_kept` (a minute if not set, at most 10 minutes), and never less
/// than the time shown.
///
/// ```
/// use raptaboard::widgets::builtin::graph::history_kept;
/// assert_eq!(history_kept(&serde_json::Map::new()), 60.0);
/// let long = serde_json::json!({"history_kept": 300, "time_displayed": 5});
/// assert_eq!(history_kept(long.as_object().unwrap()), 300.0);
/// let wide = serde_json::json!({"history_kept": 10, "time_displayed": 30});
/// assert_eq!(history_kept(wide.as_object().unwrap()), 30.0);
/// ```
pub fn history_kept(props: &Map<String, Json>) -> f64 {
    props::number(props, HISTORY_KEPT, DEFAULT_HISTORY)
        .clamp(1.0, MAX_HISTORY)
        .max(time_displayed(props))
}

/// `points` (time, value; oldest first) between `from` and `to`, thinned
/// for drawing `columns` wide: where there are more than two points per
/// column, each column keeps only its lowest and highest (in the order they
/// came), so peaks still show. The points just outside the range are kept
/// too, so lines reach the edges.
///
/// ```
/// use raptaboard::widgets::builtin::graph::thin;
/// let points: Vec<[f64; 2]> = (0..1000).map(|i| [i as f64, (i % 10) as f64]).collect();
/// let drawn = thin(&points, 0.0, 999.0, 100);
/// assert!(drawn.len() <= 2 * 100 + 2);
/// // Every column still reaches 0 and 9.
/// assert!(drawn.iter().any(|p| p[1] == 9.0) && drawn.iter().any(|p| p[1] == 0.0));
/// // Few points: all of them, between the edges.
/// assert_eq!(thin(&points[..5], 1.0, 3.0, 100), &points[..5]);
/// ```
pub fn thin(points: &[[f64; 2]], from: f64, to: f64, columns: usize) -> Vec<[f64; 2]> {
    let start = points.partition_point(|p| p[0] < from).saturating_sub(1);
    let end = (points.partition_point(|p| p[0] <= to) + 1).min(points.len());
    let shown = &points[start..end.max(start)];
    let columns = columns.max(1);
    if shown.len() <= 2 * columns + 2 || to <= from {
        return shown.to_vec();
    }
    let per = columns as f64 / (to - from);
    let column = |x: f64| ((x - from) * per).floor().clamp(-1.0, columns as f64) as i64;
    let mut out = Vec::with_capacity(2 * columns + 4);
    let mut i = 0;
    while i < shown.len() {
        let c = column(shown[i][0]);
        let mut j = i;
        let (mut low, mut high) = (i, i);
        while j < shown.len() && column(shown[j][0]) == c {
            if shown[j][1] < shown[low][1] {
                low = j;
            }
            if shown[j][1] > shown[high][1] {
                high = j;
            }
            j += 1;
        }
        let (a, b) = (low.min(high), low.max(high));
        out.push(shown[a]);
        if b != a {
            out.push(shown[b]);
        }
        i = j;
    }
    out
}

/// The longest time between two values that's drawn as a slope, in seconds.
/// Robot code sends a value only when it changes, so after a longer one the
/// value stayed the same and then jumped.
pub const LONGEST_SLOPE_S: f64 = 0.25;

/// `points` (time, value; oldest first) between `from` and `to`, ready to
/// draw `columns` wide: a value that stayed the same for a while and then
/// jumped is a step, not a slope ([`LONGEST_SLOPE_S`]), and the points are
/// thinned as [`thin`] does.
///
/// ```
/// use raptaboard::widgets::builtin::graph::to_draw;
/// // Still at 1 for 5 seconds, then 3 and 4 close together.
/// let points = [[0.0, 1.0], [5.0, 3.0], [5.1, 4.0]];
/// let drawn = to_draw(&points, 0.0, 6.0, 100);
/// assert_eq!(drawn, [[0.0, 1.0], [5.0, 1.0], [5.0, 3.0], [5.1, 4.0]]);
/// ```
pub fn to_draw(points: &[[f64; 2]], from: f64, to: f64, columns: usize) -> Vec<[f64; 2]> {
    // Only what's near the part shown, as `thin` picks it.
    let start = points.partition_point(|p| p[0] < from).saturating_sub(1);
    let end = (points.partition_point(|p| p[0] <= to) + 1).min(points.len());
    let mut steps: Vec<[f64; 2]> = Vec::with_capacity(end.saturating_sub(start));
    for &[x, y] in &points[start..end.max(start)] {
        if let Some(&[before, held]) = steps.last()
            && x - before > LONGEST_SLOPE_S
            && y != held
        {
            steps.push([x, held]);
        }
        steps.push([x, y]);
    }
    thin(&steps, from, to, columns)
}

/// The min, max and average of the values in `points` (time, value; oldest
/// first) from time `from` to `to`, ends included; `None` if there are
/// none.
///
/// ```
/// use raptaboard::widgets::builtin::graph::stats_between;
/// let points = [[-4.0, 9.0], [-3.0, 1.0], [-2.0, 3.0], [-1.0, 5.0], [0.0, 0.0]];
/// let s = stats_between(&points, -3.0, -1.0).unwrap();
/// assert_eq!((s.min, s.mean(), s.max), (1.0, 3.0, 5.0));
/// assert!(stats_between(&points, -10.0, -5.0).is_none());
/// ```
pub fn stats_between(points: &[[f64; 2]], from: f64, to: f64) -> Option<Stats> {
    let first = points.partition_point(|p| p[0] < from);
    let end = points.partition_point(|p| p[0] <= to);
    Stats::from_values(points[first..end.max(first)].iter().map(|p| p[1]))
}

/// The fixed range, if both ends are set and the bottom is below the top.
pub fn fixed_range(props: &Map<String, Json>) -> Option<(f64, f64)> {
    let low = props.get(MIN_VALUE)?.as_f64()?;
    let high = props.get(MAX_VALUE)?.as_f64()?;
    (low < high).then_some((low, high))
}

/// Every line in a graph's settings, main first.
pub fn entries(props: &Map<String, Json>) -> Vec<Entry> {
    let mut all = Vec::new();
    if let Some(topic) = props.get("topic").and_then(Json::as_str) {
        all.push(Entry {
            topic: topic.to_owned(),
            data_type: props
                .get(DATA_TYPE)
                .and_then(Json::as_str)
                .map(str::to_owned),
            struct_meta: props.get("struct_meta").cloned(),
            color: props::color_property(props, COLOR).unwrap_or(DEFAULT_COLOR),
            name: None,
            unit: props.get(UNIT).and_then(Json::as_str).map(str::to_owned),
            convert: props.get(CONVERT).cloned(),
        });
    }
    let extra = props
        .get(SERIES)
        .and_then(Json::as_array)
        .into_iter()
        .flatten();
    for (i, item) in extra.enumerate() {
        let Some(topic) = item.get("topic").and_then(Json::as_str) else {
            continue;
        };
        all.push(Entry {
            topic: topic.to_owned(),
            data_type: item
                .get("data_type")
                .and_then(Json::as_str)
                .map(str::to_owned),
            struct_meta: item.get("struct_meta").cloned(),
            color: item
                .as_object()
                .and_then(|o| props::color_property(o, "color"))
                .unwrap_or(PALETTE[i % PALETTE.len()]),
            name: item.get("name").and_then(Json::as_str).map(str::to_owned),
            unit: item.get(UNIT).and_then(Json::as_str).map(str::to_owned),
            convert: item.get(CONVERT).cloned(),
        });
    }
    all
}

/// Save `lines` into a graph's settings: the first as the main line (the
/// widget's own `topic`, `data_type`, `struct_meta`, `color`, `unit` and
/// `convert`), the rest as `series`. Colors are saved with each line, so a line keeps its color
/// when the order changes. Does nothing with no lines: a graph always has
/// one.
pub fn write_entries(props: &mut Map<String, Json>, lines: &[Entry]) {
    let Some((main, rest)) = lines.split_first() else {
        return;
    };
    set_property(props, "topic", Some(main.topic.clone().into()));
    set_property(props, DATA_TYPE, main.data_type.clone().map(Json::from));
    set_property(props, "struct_meta", main.struct_meta.clone());
    set_property(props, COLOR, Some(props::color_json(main.color)));
    set_property(props, UNIT, main.unit.clone().map(Json::from));
    set_property(props, CONVERT, main.convert.clone());
    let extra: Vec<Json> = rest
        .iter()
        .map(|line| {
            let mut item = Map::new();
            item.insert("topic".into(), line.topic.clone().into());
            if let Some(ty) = &line.data_type {
                item.insert("data_type".into(), ty.clone().into());
            }
            if let Some(meta) = &line.struct_meta {
                item.insert("struct_meta".into(), meta.clone());
            }
            item.insert("color".into(), props::color_json(line.color));
            if let Some(name) = &line.name {
                item.insert("name".into(), name.clone().into());
            }
            item.extend(line.unit_settings());
            Json::Object(item)
        })
        .collect();
    set_property(props, SERIES, (!extra.is_empty()).then(|| extra.into()));
}

/// The lines a graph widget shows, main first.
///
/// ```
/// use raptaboard::widgets::builtin::graph::series;
/// use raptaboard::widgets::for_topic;
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 0.0, y: 0.0, width: 256.0, height: 256.0 };
/// let mut w = for_topic("/Drive/speed", "double", None, at).unwrap();
/// w.properties.insert("series".into(), serde_json::json!([{"topic": "/Drive/target"}]));
/// let names: Vec<_> = series(&w).into_iter().map(|s| s.name).collect();
/// assert_eq!(names, ["speed", "target"]);
/// ```
pub fn series(widget: &WidgetContainer) -> Vec<Series> {
    entries(&widget.properties)
        .into_iter()
        .map(|e| Series {
            key: e.key(),
            name: e.label(),
            color: e.color,
        })
        .collect()
}

/// A `struct_meta` object (Elastic's form), as a [`StructMeta`].
fn struct_meta_of(json: &Json) -> Option<StructMeta> {
    let path = json
        .get("path")?
        .as_array()?
        .iter()
        .map(|p| p.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    let schema_name = json.get("schema_name")?.as_str()?.to_owned();
    Some(StructMeta { path, schema_name })
}

/// Add a line to a graph: topic `topic` of NT type `nt_type`, or one of its
/// struct `field`s. Returns `false` (adding nothing) if the graph already
/// shows it.
///
/// ```
/// use raptaboard::widgets::builtin::graph::{add_series, series};
/// use raptaboard::widgets::for_topic;
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 0.0, y: 0.0, width: 256.0, height: 256.0 };
/// let mut w = for_topic("/Drive/speed", "double", None, at).unwrap();
/// assert!(add_series(&mut w, "/Drive/target", "double", None));
/// assert!(!add_series(&mut w, "/Drive/speed", "double", None));
/// assert_eq!(series(&w).len(), 2);
/// ```
pub fn add_series(
    widget: &mut WidgetContainer,
    topic: &str,
    nt_type: &str,
    field: Option<&StructMeta>,
) -> bool {
    let mut lines = entries(&widget.properties);
    let key = SeriesKey {
        topic: topic.to_owned(),
        field: field.map(|f| f.path.clone()),
    };
    if lines.iter().any(|l| l.key() == key) {
        return false;
    }
    lines.push(Entry {
        topic: topic.to_owned(),
        data_type: Some(nt_type.to_owned()),
        struct_meta: field.map(|f| f.to_json(nt_type)),
        color: PALETTE[lines.len().saturating_sub(1) % PALETTE.len()],
        name: None,
        unit: None,
        convert: None,
    });
    write_entries(&mut widget.properties, &lines);
    true
}

/// Move line `from` to place `to` (0 is main). Out of range does nothing.
pub fn move_line(props: &mut Map<String, Json>, from: usize, to: usize) {
    let mut lines = entries(props);
    if from < lines.len() && to < lines.len() {
        let line = lines.remove(from);
        lines.insert(to, line);
        write_entries(props, &lines);
    }
}

/// Remove line `index`, unless it's the last one left.
pub fn remove_line(props: &mut Map<String, Json>, index: usize) {
    let mut lines = entries(props);
    if lines.len() > 1 && index < lines.len() {
        lines.remove(index);
        write_entries(props, &lines);
    }
}

/// Whether the legend shows: as set, or when there's more than one line.
fn show_legend(props: &Map<String, Json>, lines: usize) -> bool {
    props::flag(props, SHOW_LEGEND, lines > 1)
}

/// `points` (sorted by time) read at time `x`, as the line is drawn: between
/// two points, the straight line between them, or the first's value if they're
/// more than [`LONGEST_SLOPE_S`] apart. `None` outside the points.
///
/// ```
/// use raptaboard::widgets::builtin::graph::value_at;
/// let points = [[0.0, 0.0], [0.2, 10.0], [2.0, 0.0]];
/// assert_eq!(value_at(&points, 0.1), Some(5.0));
/// assert_eq!(value_at(&points, 1.9), Some(10.0));
/// assert_eq!(value_at(&points, 2.0), Some(0.0));
/// assert_eq!(value_at(&points, 3.0), None);
/// ```
pub fn value_at(points: &[[f64; 2]], x: f64) -> Option<f64> {
    let after = points.partition_point(|p| p[0] < x);
    if after == points.len() {
        return None;
    }
    let [x1, y1] = points[after];
    if after == 0 {
        return (x1 == x).then_some(y1);
    }
    let [x0, y0] = points[after - 1];
    if x1 == x0 || x == x1 {
        return Some(y1);
    }
    if x1 - x0 > LONGEST_SLOPE_S {
        return Some(y0);
    }
    Some(y0 + (y1 - y0) * (x - x0) / (x1 - x0))
}

/// The cursor readout: the cursors' times, the time between them, and each
/// line's values there in the unit it's shown in, one line of text each.
/// `lines` are each line's name, points in the robot's unit, and how it shows.
///
/// ```
/// use raptaboard::widgets::builtin::graph::readout;
/// use raptaboard::types::units::Conversion;
/// use raptaboard::widgets::shared::convert::ShowAs;
/// let points = [[-2.0, 0.0], [-1.0, 2.0], [0.0, 4.0]];
/// let as_sent = ShowAs { conversion: Conversion::NONE, label: "m/s" };
/// let text = readout(&[-2.0, -1.0], &[("speed", &points[..], as_sent)]);
/// assert_eq!(text[0], "A -2.000 s   B -1.000 s   Δt 1.000 s   (click again to clear)");
/// assert_eq!(text[1], "speed   0.000 → 2.000 m/s   Δ 2.000 m/s");
/// ```
pub fn readout(cursors: &[f64], lines: &[(&str, &[[f64; 2]], ShowAs<'_>)]) -> Vec<String> {
    let value = |points: &[[f64; 2]], x: f64, by: &ShowAs<'_>| {
        value_at(points, x).map(|v| by.conversion.apply(v))
    };
    let mut text = Vec::new();
    match cursors {
        [a] => {
            text.push(format!("A {a:.3} s   (click again for B)"));
            for (name, points, by) in lines {
                let at = with_unit(show(value(points, *a, by)), by.label);
                text.push(format!("{name}   {at}"));
            }
        }
        [a, b, ..] => {
            text.push(format!(
                "A {a:.3} s   B {b:.3} s   Δt {:.3} s   (click again to clear)",
                (b - a).abs()
            ));
            for (name, points, by) in lines {
                let (va, vb) = (value(points, *a, by), value(points, *b, by));
                let delta = va.zip(vb).map(|(va, vb)| vb - va);
                text.push(format!(
                    "{name}   {} → {}   Δ {}",
                    show(va),
                    with_unit(show(vb), by.label),
                    with_unit(show(delta), by.label)
                ));
            }
        }
        [] => {}
    }
    text
}

/// A readout number, or a dash where there's no value.
fn show(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_owned(), |v| format!("{v:.3}"))
}

/// `text` (a value, or several) with `unit` after it, if there is one.
fn with_unit(text: String, unit: &str) -> String {
    if unit.is_empty() {
        text
    } else {
        format!("{text} {unit}")
    }
}

/// A line's name in the legend: with its unit, if it has one.
fn legend_name(name: &str, unit: &str) -> String {
    if unit.is_empty() {
        name.to_owned()
    } else {
        format!("{name} ({unit})")
    }
}

/// One line as recorded: what to draw, before converting.
#[derive(Debug, Clone)]
struct Drawn {
    line: Series,
    /// Seconds before now, and the value in the robot's unit.
    points: Vec<[f64; 2]>,
}

/// What a graph on screen is doing: frozen or live, where the measuring
/// cursors are, and (paused) which stretch of time shows. Kept in egui's
/// memory for the widget, not in the layout.
#[derive(Debug, Clone, Default)]
struct View {
    /// While paused: each line and every point kept (time in seconds before
    /// the pause). Shared, so keeping the view each frame
    /// doesn't copy them.
    frozen: Option<Arc<Vec<Drawn>>>,
    /// Measuring cursors' times, in the same seconds: A, then B.
    cursors: Vec<f64>,
    /// While paused, what shows.
    window: Window,
}

/// The stretch of time a paused graph shows, in seconds before the pause.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Window {
    /// The time at the right edge: 0 is the pause, -10 ten seconds before.
    pub end: f64,
    /// How many seconds show.
    pub span: f64,
}

impl Window {
    /// Kept to what's recorded: no later than the pause, no earlier than
    /// `oldest` (the first point's time) where there's enough to fill it,
    /// and no wider than all of it (or `shown`, the time the graph shows
    /// live, if that's wider).
    ///
    /// ```
    /// use raptaboard::widgets::builtin::graph::Window;
    /// let w = Window { end: -100.0, span: 5.0 }.kept(-60.0, 5.0);
    /// assert_eq!(w, Window { end: -55.0, span: 5.0 });
    /// let w = Window { end: 3.0, span: 500.0 }.kept(-60.0, 5.0);
    /// assert_eq!(w, Window { end: 0.0, span: 60.0 });
    /// ```
    pub fn kept(self, oldest: f64, shown: f64) -> Window {
        let span = self.span.clamp(MIN_SPAN, (-oldest).max(shown));
        let end = self.end.clamp((oldest + span).min(0.0), 0.0);
        Window { end, span }
    }

    /// Moved `seconds` later (negative: earlier).
    pub fn moved(self, seconds: f64) -> Window {
        Window {
            end: self.end + seconds,
            ..self
        }
    }

    /// Zoomed by `factor` (above 1 shows more time) about time `at`, which
    /// stays where it is on screen.
    ///
    /// ```
    /// use raptaboard::widgets::builtin::graph::Window;
    /// let w = Window { end: 0.0, span: 10.0 }.zoomed(2.0, -5.0);
    /// assert_eq!(w, Window { end: 5.0, span: 20.0 });
    /// ```
    pub fn zoomed(self, factor: f64, at: f64) -> Window {
        Window {
            end: at + (self.end - at) * factor,
            span: self.span * factor,
        }
    }
}

/// The time of the oldest point in `lines`, or 0 if there are none.
fn oldest(lines: &[Drawn]) -> f64 {
    lines
        .iter()
        .filter_map(|d| d.points.first().map(|p| p[0]))
        .fold(0.0, f64::min)
}

/// Each line's points from the traces, in seconds before now: those from
/// `from` seconds back (and the one before, so the line reaches the edge),
/// or every one kept if `from` is `None`. The last value holds until a new
/// one arrives, so a line reaches "now" even for a topic that rarely
/// changes.
fn lines(widget: &WidgetContainer, live: &Live<'_>, from: Option<f64>) -> Vec<Drawn> {
    series(widget)
        .into_iter()
        .map(|line| {
            let traces = live.frame.traces;
            let now = live.frame.now_us;
            let to_point = |(t, v): (i64, f64)| [(t - now) as f64 / 1e6, v];
            let mut points: Vec<[f64; 2]> = match from {
                Some(from) => traces
                    .points_since(&line.key, now + (from * 1e6) as i64)
                    .map(to_point)
                    .collect(),
                None => traces.points(&line.key).map(to_point).collect(),
            };
            if let Some(&[x, y]) = points.last()
                && x < 0.0
            {
                points.push([0.0, y]);
            }
            Drawn { line, points }
        })
        .collect()
}

/// Each line as recorded, and how it shows (its unit).
type Shown<'a> = [(&'a Drawn, ShowAs<'a>)];

/// How the plot is drawn this frame.
struct Picture {
    size: egui::Vec2,
    /// The stretch of time shown, in seconds before now (or the pause).
    from: f64,
    to: f64,
    /// The fixed range of values, if one is set.
    range: Option<(f64, f64)>,
    /// The lines' width, points.
    width: f32,
    legend: bool,
    /// Show the lines' values where the pointer is.
    hover: bool,
    paused: bool,
}

/// What the pointer did on the plot this frame.
struct Touched {
    click: Option<CursorClick>,
    /// The time hovered, when values are shown there.
    hover_x: Option<f64>,
    /// How far to move through time, in points.
    moved: f32,
    /// How much to zoom, and about which time.
    zoom: Option<(f64, f64)>,
    /// Where the plot is.
    plot: Rect,
}

impl Picture {
    /// Draw the lines, the measuring `cursors` and what's hovered.
    fn show(&self, ui: &mut egui::Ui, shown: &Shown<'_>, cursors: &[f64]) -> Touched {
        // Live, it only senses hover, so it never takes the drags that move
        // the widget; paused, it takes clicks for the cursors and drags to
        // move through time.
        let mut plot = Plot::new("graph")
            .sense(if self.paused {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            })
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .allow_double_click_reset(false)
            .allow_axis_zoom_drag(false)
            .show_background(false)
            .width(self.size.x)
            .height(self.size.y);
        // egui_plot's own hover shows the pointer's coordinates, not the
        // lines'; ours below snaps to the lines instead.
        plot = plot.show_x(false).show_y(false);
        if self.legend {
            plot = plot.legend(Legend::default().position(Corner::LeftTop));
        }
        let columns = self.size.x.max(1.0) as usize;
        plot.show(ui, |plot_ui| {
            plot_ui.set_plot_bounds_x(self.from..=self.to);
            match self.range {
                Some((low, high)) => plot_ui.set_plot_bounds_y(low..=high),
                None => plot_ui.set_auto_bounds([false, true]),
            }
            for (d, by) in shown {
                let mut points = to_draw(&d.points, self.from, self.to, columns);
                for point in &mut points {
                    point[1] = by.conversion.apply(point[1]);
                }
                plot_ui.line(
                    Line::new(legend_name(&d.line.name, by.label), PlotPoints::new(points))
                        .color(d.line.color)
                        .width(self.width)
                        // It draws a wedge where a still value starts to
                        // change, and `thin` has thinned the line already.
                        .allow_band(false),
                );
            }
            for x in cursors {
                // No name: cursors stay out of the legend.
                plot_ui.vline(VLine::new("", *x).color(CURSOR_COLOR).width(1.0));
            }
            // Hovering: a faint line at the pointer's time and a dot on each
            // line where it crosses, at the line's value there.
            let hovered = plot_ui.response().hovered();
            let pointer_x = pointer::on_plot(plot_ui).map(|p| p.x);
            let hover_x = pointer_x.filter(|_| self.hover && hovered);
            if let Some(x) = hover_x {
                plot_ui.vline(VLine::new("", x).color(HOVER_COLOR).width(1.0));
                for (d, by) in shown {
                    if let Some(y) = value_at(&d.points, x) {
                        plot_ui.points(
                            Points::new("", vec![[x, by.conversion.apply(y)]])
                                .color(d.line.color)
                                .radius(HOVER_DOT)
                                .filled(true),
                        );
                    }
                }
            }
            // Near a cursor (in pixels, so the same at any zoom), a click
            // takes that cursor away; the hand pointer says so.
            let near = plot_ui.response().hover_pos().and_then(|pointer| {
                cursors.iter().position(|&x| {
                    let line = plot_ui.screen_from_plot(egui_plot::PlotPoint::new(x, 0.0));
                    (line.x - pointer.x).abs() <= CURSOR_GRAB
                })
            });
            if near.is_some() {
                plot_ui
                    .ctx()
                    .set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let click = if plot_ui.response().clicked() {
                match near {
                    Some(i) => Some(CursorClick::Remove(i)),
                    None => pointer_x.map(CursorClick::Place),
                }
            } else {
                None
            };
            // Paused: dragging along the plot or the wheel moves through
            // time (in points; seconds below), Ctrl or ⌘ with the wheel
            // zooms about the pointer.
            let response = plot_ui.response();
            let mut moved = 0.0;
            let mut zoom = None;
            if self.paused {
                if response.dragged() {
                    moved -= response.drag_delta().x;
                }
                if response.hovered() {
                    let (scroll, factor) = plot_ui
                        .ctx()
                        .input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
                    moved -= scroll.x + scroll.y;
                    if factor != 1.0
                        && let Some(x) = pointer_x
                    {
                        zoom = Some((1.0 / f64::from(factor), x));
                    }
                }
            }
            Touched {
                click,
                hover_x,
                moved,
                zoom,
                plot: response.rect,
            }
        })
        .inner
    }
}

impl View {
    /// Paused: move and zoom through time as `touched`.
    fn look_around(&mut self, ui: &egui::Ui, touched: &Touched) {
        if touched.moved != 0.0 {
            let per_point = self.window.span / f64::from(touched.plot.width().max(1.0));
            self.window = self.window.moved(f64::from(touched.moved) * per_point);
        }
        if let Some((factor, at)) = touched.zoom {
            self.window = self.window.zoomed(factor, at);
        }
        if touched.moved != 0.0 || touched.zoom.is_some() {
            // The wheel moved the graph, not the grid behind it.
            // (The window is kept to what's recorded next frame, before
            // it's drawn.)
            ui.ctx()
                .input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        }
        if touched.zoom.is_some() {
            pointer::use_zoom(ui.ctx());
        }
    }

    /// Place or take away a measuring cursor.
    fn click(&mut self, click: Option<CursorClick>) {
        match click {
            // With A and B placed, any click clears both.
            Some(_) if self.cursors.len() >= 2 => self.cursors.clear(),
            // With only A: a click on it takes it away...
            Some(CursorClick::Remove(i)) => {
                self.cursors.remove(i);
            }
            // ...and anywhere else places the next.
            Some(CursorClick::Place(x)) => self.cursors.push(x),
            None => {}
        }
    }
}

/// The lines' unit in the legend's corner, with no legend to say it.
fn corner_unit(ui: &egui::Ui, plot: Rect, shown: &Shown<'_>) {
    let mut units: Vec<&str> = shown.iter().map(|(_, by)| by.label).collect();
    units.retain(|unit| !unit.is_empty());
    units.dedup();
    ui.painter().text(
        plot.min + egui::vec2(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        units.join(", "),
        egui::FontId::proportional(11.0),
        ui.visuals().weak_text_color(),
    );
}

/// The values at time `x`, where the pointer is: bottom right, each in its
/// line's color. Left out where it would cover `taken`, the measurements on
/// a small graph.
fn hover_box(ui: &egui::Ui, body: Rect, x: f64, shown: &Shown<'_>, taken: Rect) {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::monospace(11.0);
    let mut add = |text: String, color: Color32| {
        job.append(&text, 0.0, egui::TextFormat::simple(font.clone(), color));
    };
    add(format!("{x:.2} s"), ui.visuals().weak_text_color());
    for (d, by) in shown {
        let v = value_at(&d.points, x).map(|v| by.conversion.apply(v));
        let v = with_unit(show(v), by.label);
        add(format!("\n{} {v}", d.line.name), d.line.color);
    }
    let galley = ui.painter().layout_job(job);
    let size = galley.size();
    let at = egui::pos2(body.max.x - size.x - 4.0, body.max.y - size.y - 22.0);
    if !Rect::from_min_size(at, size).intersects(taken) {
        card::draw_backed(ui.painter(), ui.visuals(), at, galley);
    }
}

/// The values at the measuring cursors, bottom left: returns its place.
fn readout_box(ui: &egui::Ui, body: Rect, cursors: &[f64], shown: &Shown<'_>) -> Rect {
    let lines: Vec<(&str, &[[f64; 2]], ShowAs<'_>)> = shown
        .iter()
        .map(|(d, by)| (d.line.name.as_str(), d.points.as_slice(), *by))
        .collect();
    let text = readout(cursors, &lines).join("\n");
    let galley = ui.painter().layout(
        text,
        egui::FontId::monospace(11.0),
        ui.visuals().text_color(),
        body.width(),
    );
    let at = egui::pos2(body.min.x + 4.0, body.max.y - galley.size().y - 22.0);
    card::draw_backed(ui.painter(), ui.visuals(), at, galley)
}

/// Each line's min, average and max, left, with its bottom at `bottom`:
/// `between` two times, and what to call that.
fn stats_box(ui: &egui::Ui, body: Rect, bottom: f32, between: (f64, f64, &str), shown: &Shown<'_>) {
    let (low, high, over) = between;
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::monospace(11.0);
    let mut add = |text: String, color: Color32| {
        job.append(&text, 0.0, egui::TextFormat::simple(font.clone(), color));
    };
    add(
        format!("min / avg / max, {over}"),
        ui.visuals().weak_text_color(),
    );
    for (d, by) in shown {
        let stats = stats_between(&d.points, low, high);
        let text = match stats.map(|s| s.converted(by.conversion)) {
            Some(s) => with_unit(
                format!(
                    "{} / {} / {}",
                    show(Some(s.min)),
                    show(Some(s.mean())),
                    show(Some(s.max))
                ),
                by.label,
            ),
            None => "—".to_owned(),
        };
        add(format!("\n{}   {text}", d.line.name), d.line.color);
    }
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(body.min.x + 4.0, bottom - galley.size().y);
    card::draw_backed(ui.painter(), ui.visuals(), at, galley);
}

/// The pause button, top right: whether it was clicked.
fn pause_button(ui: &mut egui::Ui, body: Rect, paused: bool) -> bool {
    let place = Rect::from_min_size(
        egui::pos2(body.max.x - BUTTON_SIZE.x, body.min.y),
        BUTTON_SIZE,
    );
    let (label, hint) = if paused {
        ("▶", "Back to live (values kept recording while paused)")
    } else {
        (
            "⏸",
            "Pause: freeze the picture; values keep recording. \
                     Then click the plot twice to measure between two times, \
                     and drag it or use the mouse wheel to look back \
                     (Ctrl or ⌘ with the wheel zooms).",
        )
    };
    ui.put(place, egui::Button::new(label).small())
        .on_hover_text(hint)
        .clicked()
}

impl WidgetType for Graph {
    fn input_only_changes_view(&self) -> bool {
        true
    }

    fn names(&self) -> &'static [&'static str] {
        &["Graph"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn shows(&self, nt_type: &str) -> bool {
        matches!(nt_type, "double" | "float" | "int" | "boolean")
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
        )
        .shrink(card::BODY_MARGIN);
        let p = &widget.properties;
        let view_id = ui.scope_id().with("graph_view");
        let mut view: View = ui.ctx().data(|d| d.get_temp(view_id)).unwrap_or_default();
        let seconds = time_displayed(p);
        let range = fixed_range(p);

        // The lines: as frozen while paused, else live from the traces
        // (just the time shown).
        let paused = view.frozen.is_some();
        let shown: Arc<Vec<Drawn>> = match &view.frozen {
            Some(frozen) => Arc::clone(frozen),
            None => Arc::new(lines(widget, live, Some(-seconds))),
        };
        if paused {
            view.window = view.window.kept(oldest(&shown), seconds);
        }
        let (from, to) = if paused {
            (view.window.end - view.window.span, view.window.end)
        } else {
            (-seconds, 0.0)
        };

        // How each line shows now, from its settings and its topic's unit
        // (not as they were when paused).
        let settings: Vec<(SeriesKey, Map<String, Json>)> = entries(p)
            .iter()
            .map(|e| (e.key(), e.unit_settings()))
            .collect();
        let units_on = props::flag(p, SHOW_UNIT, true);
        let none = Map::new();
        let shown: Vec<(&Drawn, ShowAs<'_>)> = shown
            .iter()
            .map(|d| {
                let set = settings.iter().find(|(key, _)| *key == d.line.key);
                let topic_unit = live
                    .frame
                    .units
                    .and_then(|units| units.get(&d.line.key.topic));
                let mut by = convert::shown_as(
                    set.map_or(&none, |(_, p)| p),
                    topic_unit.map(String::as_str),
                );
                if !units_on {
                    by.label = "";
                }
                (d, by)
            })
            .collect();

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        let legend = show_legend(p, shown.len());
        let touched = Picture {
            size: body.size(),
            from,
            to,
            range,
            width: props::number(p, LINE_WIDTH, DEFAULT_WIDTH).clamp(0.5, 20.0) as f32,
            legend,
            hover: props::flag(p, SHOW_HOVER, true),
            paused,
        }
        .show(&mut child, &shown, &view.cursors);
        if !legend {
            corner_unit(ui, touched.plot, &shown);
        }
        if paused {
            view.look_around(ui, &touched);
        }
        view.click(touched.click);

        // The readout, bottom left, while measuring; each line's statistics
        // above it (or there, without it).
        let mut stats_bottom = body.max.y - 22.0;
        let mut taken = Rect::NOTHING;
        if paused && !view.cursors.is_empty() {
            taken = readout_box(ui, body, &view.cursors, &shown);
            stats_bottom = taken.min.y - 4.0;
        }
        if let Some(x) = touched.hover_x {
            hover_box(ui, body, x, &shown, taken);
        }
        if props::flag(p, SHOW_STATS, false) {
            // Between the cursors once both are placed, else what shows.
            let over = match view.cursors[..] {
                [a, b, ..] if paused => (a.min(b), a.max(b), "A→B"),
                _ => (from, to, "shown"),
            };
            stats_box(ui, body, stats_bottom, over, &shown);
        }
        if props::flag(p, SHOW_PAUSE, true) && pause_button(ui, body, paused) {
            view = if paused {
                View::default()
            } else {
                View {
                    // Everything kept, to look back through.
                    frozen: Some(Arc::new(lines(widget, live, None))),
                    cursors: Vec::new(),
                    window: Window {
                        end: 0.0,
                        span: seconds,
                    },
                }
            };
        }
        ui.ctx().data_mut(|d| d.insert_temp(view_id, view));
        None
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let united = scale::with_topic_unit(widget, live);
        let p = &united.as_ref().unwrap_or(widget).properties;
        self.draw_body(ui.painter(), ui.visuals(), rect, p, live.value);
        None
    }

    /// The main line's value on its own, in a List Layout.
    fn converts(&self) -> bool {
        true
    }

    /// Without a full Ui (in a List Layout, or while dragged): the newest
    /// value as text.
    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        p: &Map<String, Json>,
        value: Option<&Value>,
    ) {
        match value.and_then(number_of) {
            Some(v) => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    scale::value_with_unit(v, false, p, ""),
                    egui::FontId::monospace(16.0),
                    visuals.text_color(),
                );
            }
            None => card::draw_message(painter, visuals, rect, "no value"),
        }
    }

    /// About 60 a second: graphs show how values move.
    fn default_period(&self) -> f64 {
        DEFAULT_PERIOD_S
    }

    fn extra_topics(&self, props: &Map<String, Json>, _: Server<'_>) -> Vec<String> {
        entries(props)
            .into_iter()
            .skip(1)
            .map(|e| e.topic)
            .collect()
    }

    fn traced(&self, widget: &WidgetContainer) -> Vec<(SeriesKey, f64)> {
        // Everything kept, not just what shows, to look back through.
        let seconds = history_kept(&widget.properties);
        series(widget)
            .into_iter()
            .map(|s| (s.key, seconds))
            .collect()
    }

    fn takes_topics(&self) -> bool {
        true
    }

    /// Each topic that's a number or boolean, and not already a line,
    /// becomes a line.
    fn add_topics(&self, widget: &mut WidgetContainer, topics: &[DraggedTopic]) -> String {
        let added = topics
            .iter()
            .filter(|t| self.shows(&t.ty))
            .filter(|t| add_series(widget, &t.name, &t.ty, t.field.as_ref()))
            .count();
        match added {
            0 => "Nothing new to add to that graph (numbers and booleans only)".to_owned(),
            1 => format!("Added a line to \"{}\"", widget.title),
            n => format!("Added {n} lines to \"{}\"", widget.title),
        }
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, value: ValueInfo<'_>) {
        props::number_row(
            ui,
            p,
            "Time shown (s)",
            TIME_DISPLAYED,
            DEFAULT_TIME,
            0.1..=3600.0,
        );
        props::number_row(
            ui,
            p,
            "History kept (s)",
            HISTORY_KEPT,
            DEFAULT_HISTORY,
            1.0..=MAX_HISTORY,
        );

        ui.label("Range");
        ui.horizontal(|ui| {
            let mut fixed = fixed_range(p).is_some();
            if ui
                .checkbox(&mut fixed, "Fixed")
                .on_hover_text("Off: fit the values shown")
                .changed()
            {
                let (low, high) = if fixed {
                    (Some(-1.0), Some(1.0))
                } else {
                    (None, None)
                };
                set_property(p, MIN_VALUE, low.map(Json::from));
                set_property(p, MAX_VALUE, high.map(Json::from));
            }
            if let Some((mut low, mut high)) = fixed_range(p) {
                let a = ui.add(egui::DragValue::new(&mut low).speed(0.1).prefix("from "));
                let b = ui.add(egui::DragValue::new(&mut high).speed(0.1).prefix("to "));
                if (a.changed() || b.changed()) && low < high {
                    set_property(p, MIN_VALUE, Some(low.into()));
                    set_property(p, MAX_VALUE, Some(high.into()));
                }
            }
        });
        ui.end_row();

        props::number_row(ui, p, "Line width", LINE_WIDTH, DEFAULT_WIDTH, 0.5..=20.0);
        let count = entries(p).len();
        props::flag_row(ui, p, "Legend", "Show the legend", SHOW_LEGEND, count > 1);
        props::flag_row(
            ui,
            p,
            "Pause",
            "Show the pause button (and measuring)",
            SHOW_PAUSE,
            true,
        );
        props::flag_row(
            ui,
            p,
            "Hover",
            "Show values where the pointer is",
            SHOW_HOVER,
            true,
        );
        props::flag_row(
            ui,
            p,
            "Min / max",
            "Show each line's min, max and average over the time shown \
             (or between the cursors)",
            SHOW_STATS,
            false,
        );

        props::flag_row(ui, p, "Units", "Show each line's unit", SHOW_UNIT, true);

        // Every line, main first: color, name, unit, and buttons to reorder
        // or remove it. Moving a line to the top makes it main.
        ui.label("Lines");
        ui.vertical(|ui| {
            let lines = entries(p);
            let mut change = None;
            for (i, line) in lines.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut color = line.color;
                    if egui::color_picker::color_edit_button_srgba(
                        ui,
                        &mut color,
                        egui::color_picker::Alpha::Opaque,
                    )
                    .changed()
                    {
                        change = Some(LineChange::Color(i, color));
                    }
                    ui.label(line.label()).on_hover_text(&line.topic);
                    if i == 0 {
                        ui.weak("main")
                            .on_hover_text("Saved as the widget's own topic, as Elastic saves it");
                    }
                    let topic_unit = value.units.and_then(|units| units.get(&line.topic));
                    let topic_unit = topic_unit.map(String::as_str);
                    if let Some(set) = unit_button(ui, p, i, line, topic_unit) {
                        change = Some(LineChange::Unit(i, set));
                    }
                    if ui
                        .add_enabled(i > 0, egui::Button::new("↑").small())
                        .clicked()
                    {
                        change = Some(LineChange::Move(i, i - 1));
                    }
                    if ui
                        .add_enabled(i + 1 < lines.len(), egui::Button::new("↓").small())
                        .clicked()
                    {
                        change = Some(LineChange::Move(i, i + 1));
                    }
                    if ui
                        .add_enabled(lines.len() > 1, egui::Button::new("Remove").small())
                        .on_disabled_hover_text("A graph needs one line")
                        .clicked()
                    {
                        change = Some(LineChange::Remove(i));
                    }
                });
            }
            ui.weak("Drop topics from the tree onto the graph to add lines.");
            match change {
                Some(LineChange::Color(i, color)) => {
                    let mut lines = lines;
                    lines[i].color = color;
                    write_entries(p, &lines);
                }
                Some(LineChange::Unit(i, mut set)) => {
                    let mut lines = lines;
                    lines[i].convert = set.remove(CONVERT);
                    lines[i].unit = set
                        .remove(UNIT)
                        .and_then(|unit| unit.as_str().map(str::to_owned));
                    write_entries(p, &lines);
                    // The rest are the graph's rules on the main line.
                    p.extend(set);
                }
                Some(LineChange::Move(from, to)) => move_line(p, from, to),
                Some(LineChange::Remove(i)) => remove_line(p, i),
                None => {}
            }
        });
        ui.end_row();
    }

    fn kept_keys(&self) -> &'static [&'static str] {
        &[SERIES, COLOR, UNIT, CONVERT]
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        // Not the lines, their colors or units: Reset settings keeps what's shown.
        &KEYS
    }
}

/// The button in a line's settings row with its unit (`rad → deg` when it's
/// shown in another), opening a small window to set it, as the color button
/// does. `p` is the graph's settings, `line` its line `i`, whose topic says
/// it's in `topic_unit`. The line's new `unit` and `convert` if they changed.
fn unit_button(
    ui: &mut egui::Ui,
    p: &Map<String, Json>,
    i: usize,
    line: &Entry,
    topic_unit: Option<&str>,
) -> Option<Map<String, Json>> {
    let mut set = line.unit_settings();
    let own = line
        .unit
        .as_deref()
        .or(topic_unit)
        .unwrap_or_default()
        .trim();
    let text = match convert::show_as(&set, topic_unit) {
        Some(_) => {
            // As saved, so a unit with nothing to write ("0 to 1") says so.
            let to = set.get(CONVERT).and_then(|c| c.get("to"));
            let to = to.and_then(Json::as_str).unwrap_or_default().trim();
            format!("{own} → {}", if to.is_empty() { "custom" } else { to })
        }
        None if own.is_empty() => "unit".to_owned(),
        None => own.to_owned(),
    };
    let button = ui
        .add(egui::Button::new(text.trim()).small())
        .on_hover_text("This line's unit, and showing it in another");
    props::name_control(
        &button,
        egui::accesskit::Role::Button,
        &format!("Unit of {}", line.label()),
    );
    // Kept here rather than with egui's own popups, of which one shows at a
    // time: the "Show as" list opens over this one.
    let id = ui.scope_id().with(("line unit", i));
    // Open as of which pass: once the dialog closes, it's closed too.
    let pass = ui.ctx().cumulative_pass_nr();
    let mut open = ui
        .data(|d| d.get_temp::<u64>(id))
        .is_some_and(|drawn| pass.saturating_sub(drawn) <= 1);
    let list_open = egui::Popup::is_any_open(ui.ctx());
    if button.clicked() {
        open = !open;
    }
    // The main line's value is what the graph's own color rules read, so
    // they move with it. The y range doesn't: it's every line's.
    if i == 0 {
        for rules in border::SETS.iter().map(|s| s.rules) {
            if let Some(saved) = p.get(rules) {
                set.insert(rules.into(), saved.clone());
            }
        }
    }
    let before = set.clone();
    let window = egui::Popup::from_response(&button)
        .id(id.with("window"))
        .open(open)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .show(|ui| {
            egui::Grid::new("line unit").num_columns(2).show(ui, |ui| {
                let name = ui.label("Unit").id;
                scale::unit_box(ui, &mut set, name);
                ui.end_row();
                convert::rows(ui, &mut set, topic_unit, "");
            });
        });
    // A click anywhere else closes it, but not one in its list.
    if let Some(window) = window
        && window.response.clicked_elsewhere()
        && !button.clicked()
        && !list_open
    {
        open = false;
    }
    if open {
        ui.data_mut(|d| d.insert_temp(id, pass));
    } else {
        ui.data_mut(|d| d.remove::<u64>(id));
    }
    (set != before).then_some(set)
}

/// A click on a paused plot.
enum CursorClick {
    /// Place a cursor at this time.
    Place(f64),
    /// Take away the cursor at this place in the list.
    Remove(usize),
}

/// A change to a graph's lines, made after drawing the list.
enum LineChange {
    Color(usize, Color32),
    /// Its `unit` and `convert`, and for the main line the color rules on its
    /// value, moved to the new unit.
    Unit(usize, Map<String, Json>),
    Move(usize, usize),
    Remove(usize),
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use crate::widgets::{Frame, Place};
    use raptaboard_layout::Rect as LayoutRect;

    const AS_SENT: ShowAs<'static> = ShowAs {
        conversion: crate::types::units::Conversion::NONE,
        label: "",
    };

    fn graph() -> WidgetContainer {
        let at = LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 256.0,
            height: 256.0,
        };
        let mut w = crate::widgets::for_topic("/Drive/speed", "double", None, at).unwrap();
        w.widget_type = "Graph".into();
        w
    }

    fn names(w: &WidgetContainer) -> Vec<String> {
        series(w).into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn graphs_default_to_about_60_a_second() {
        let mut w = graph();
        w.properties.remove("period");
        assert_eq!(props::period_s(&w), DEFAULT_PERIOD_S);
        // Other widgets keep Elastic's 0.06.
        w.widget_type = "Text Display".into();
        assert_eq!(props::period_s(&w), 0.06);
        // A saved period wins.
        w.widget_type = "Graph".into();
        w.properties.insert("period".into(), 0.1.into());
        assert_eq!(props::period_s(&w), 0.1);
    }

    #[test]
    fn elastic_graph_settings_read_back() {
        let mut w = graph();
        assert_eq!(time_displayed(&w.properties), DEFAULT_TIME);
        assert_eq!(fixed_range(&w.properties), None);
        // Elastic's older name for the time window.
        w.properties.insert(VISIBLE_TIME.into(), 10.0.into());
        assert_eq!(time_displayed(&w.properties), 10.0);
        w.properties.insert(TIME_DISPLAYED.into(), 3.0.into());
        assert_eq!(time_displayed(&w.properties), 3.0);
        // A range needs both ends, the right way round.
        w.properties.insert(MIN_VALUE.into(), 0.0.into());
        assert_eq!(fixed_range(&w.properties), None);
        w.properties.insert(MAX_VALUE.into(), 12.0.into());
        assert_eq!(fixed_range(&w.properties), Some((0.0, 12.0)));
        w.properties.insert(MAX_VALUE.into(), (-1.0).into());
        assert_eq!(fixed_range(&w.properties), None);
    }

    #[test]
    fn lines_are_added_once_reordered_and_removed() {
        let mut w = graph();
        let x = StructMeta {
            path: vec!["translation".into(), "x".into()],
            schema_name: "Pose2d".into(),
        };
        assert!(add_series(&mut w, "/Drive/pose", "double", Some(&x)));
        assert!(add_series(&mut w, "/Drive/target", "double", None));
        assert!(!add_series(&mut w, "/Drive/pose", "double", Some(&x)));
        assert_eq!(names(&w), ["speed", "pose.translation.x", "target"]);
        let colors: Vec<Color32> = series(&w).iter().map(|s| s.color).collect();
        assert_eq!(colors, [DEFAULT_COLOR, PALETTE[0], PALETTE[1]]);
        assert_eq!(
            Graph.extra_topics(&w.properties, Server::default()),
            ["/Drive/pose", "/Drive/target"]
        );
        assert!(show_legend(&w.properties, 3));

        // Moving the struct field to the top makes it the main line: the
        // widget's own topic and struct_meta, as Elastic saves it. Each
        // line keeps its color.
        move_line(&mut w.properties, 1, 0);
        assert_eq!(names(&w), ["pose.translation.x", "speed", "target"]);
        assert_eq!(w.topic(), Some("/Drive/pose"));
        assert_eq!(w.struct_meta(), Some(x));
        let moved: Vec<Color32> = series(&w).iter().map(|s| s.color).collect();
        assert_eq!(moved, [PALETTE[0], DEFAULT_COLOR, PALETTE[1]]);

        // Removing the main line promotes the next; the last can't go.
        remove_line(&mut w.properties, 0);
        assert_eq!(names(&w), ["speed", "target"]);
        assert_eq!(w.topic(), Some("/Drive/speed"));
        assert!(w.struct_meta().is_none());
        remove_line(&mut w.properties, 1);
        assert!(!w.properties.contains_key(SERIES));
        remove_line(&mut w.properties, 0);
        assert_eq!(names(&w), ["speed"]);
        assert!(!show_legend(&w.properties, 1));
    }

    #[test]
    fn cursors_read_values_between_points() {
        // Still for 2 s at a time, so it steps.
        let points = vec![[-4.0, 1.0], [-2.0, 3.0], [0.0, 3.0]];
        assert_eq!(value_at(&points, -3.0), Some(1.0));
        assert_eq!(value_at(&points, -2.0), Some(3.0));
        // Values close together are joined.
        assert_eq!(value_at(&[[-0.2, 1.0], [0.0, 3.0]], -0.1), Some(2.0));
        assert_eq!(value_at(&points, -4.0), Some(1.0));
        assert_eq!(value_at(&points, -5.0), None);
        let lines = [("speed", &points[..], AS_SENT)];
        let one = readout(&[-3.0], &lines);
        assert_eq!(one, ["A -3.000 s   (click again for B)", "speed   1.000"]);
        let two = readout(&[-1.0, -4.0], &lines);
        assert_eq!(
            two[0],
            "A -1.000 s   B -4.000 s   Δt 3.000 s   (click again to clear)"
        );
        assert_eq!(two[1], "speed   3.000 → 1.000   Δ -2.000");
        // Outside the recorded points: a dash.
        let gap = readout(&[-9.0, -1.0], &lines);
        assert_eq!(gap[1], "speed   — → 3.000   Δ —");
    }

    #[test]
    fn a_graph_draws_its_lines_and_legend() {
        let mut w = graph();
        add_series(&mut w, "/Drive/target", "double", None);
        let mut traces = crate::traces::Traces::default();
        for line in series(&w) {
            traces.want(&line.key, 5.0);
            for i in 0..20 {
                traces.record(&line.key, i * 100_000, (i as f64).sin());
            }
        }
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
            let (others, effects) = (Default::default(), Default::default());
            let frame = Frame {
                traces: &traces,
                now_us: 2_000_000,
                others: &others,
                connected: true,
                effects: &effects,
                structs: None,
                units: None,
            };
            let live = frame.live(None, Place::default());
            Graph.show(ui, rect, &w, &live);
        });
        output.textures_delta.clear();
        let mut texts = Vec::new();
        let mut paths = 0;
        fn walk(shape: &egui::Shape, texts: &mut Vec<String>, paths: &mut usize) {
            match shape {
                egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
                egui::Shape::Path(p) if p.points.len() > 2 => *paths += 1,
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts, paths)),
                _ => {}
            }
        }
        for s in &output.shapes {
            walk(&s.shape, &mut texts, &mut paths);
        }
        // Both names in the legend, a line for each, and the pause button.
        for name in ["speed", "target", "⏸"] {
            assert!(texts.iter().any(|t| t == name), "{name} in {texts:?}");
        }
        assert!(paths >= 2, "{paths} lines drawn");
    }

    #[test]
    fn pausing_then_clicking_twice_measures() {
        use egui::{Event, PointerButton, Pos2, RawInput};
        let w = graph();
        let mut traces = crate::traces::Traces::default();
        let key = series(&w)[0].key.clone();
        traces.want(&key, 5.0);
        for i in 0..50 {
            traces.record(&key, i * 100_000, i as f64);
        }
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0));
        let frame = |events: Vec<Event>| -> Vec<String> {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                let (others, effects) = (Default::default(), Default::default());
                let frame = Frame {
                    traces: &traces,
                    now_us: 5_000_000,
                    others: &others,
                    connected: true,
                    effects: &effects,
                    structs: None,
                    units: None,
                };
                let live = frame.live(None, Place::default());
                Graph.show(ui, rect, &w, &live);
            });
            output.textures_delta.clear();
            let mut texts = Vec::new();
            fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
                    _ => {}
                }
            }
            for s in &output.shapes {
                walk(&s.shape, &mut texts);
            }
            texts
        };
        let click = |at: Pos2| {
            vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        };
        // Where the card's body is: below the title, inside the margin.
        let body = rect
            .with_min_y(rect.min.y + card::TITLE_HEIGHT)
            .shrink(card::BODY_MARGIN);
        let button = egui::pos2(
            body.max.x - BUTTON_SIZE.x / 2.0,
            body.min.y + BUTTON_SIZE.y / 2.0,
        );
        frame(vec![]);
        // Pause: the button turns to ▶.
        frame(click(button));
        assert!(frame(vec![]).iter().any(|t| t == "▶"));
        // Two clicks on the plot: cursors A and B, and the readout.
        frame(click(body.center() - egui::vec2(80.0, 0.0)));
        frame(vec![]);
        frame(click(body.center() + egui::vec2(60.0, 0.0)));
        let texts = frame(vec![]);
        assert!(
            texts
                .iter()
                .any(|t| t.contains("Δt") && t.contains("speed")),
            "{texts:?}"
        );
        // With both placed, a click on one of them clears both.
        frame(click(body.center() + egui::vec2(61.0, 0.0)));
        let after = frame(vec![]);
        assert!(
            !after
                .iter()
                .any(|t| t.contains("Δt") || t.starts_with("A ")),
            "{after:?}"
        );
        // With only A, clicking on A takes it away.
        frame(click(body.center()));
        assert!(frame(vec![]).iter().any(|t| t.starts_with("A ")));
        frame(click(body.center() + egui::vec2(1.0, 0.0)));
        assert!(!frame(vec![]).iter().any(|t| t.starts_with("A ")));
        // Place both again; a click elsewhere clears them too.
        frame(click(body.center() - egui::vec2(80.0, 0.0)));
        frame(vec![]);
        frame(click(body.center() + egui::vec2(60.0, 0.0)));
        assert!(frame(vec![]).iter().any(|t| t.contains("Δt")));
        frame(click(body.center()));
        assert!(
            !frame(vec![])
                .iter()
                .any(|t| t.contains("Δt") || t.starts_with("A "))
        );
        frame(click(body.center()));
        assert!(frame(vec![]).iter().any(|t| t.starts_with("A ")));
        // Back to live: no readout, the button is ⏸ again.
        frame(click(button));
        let texts = frame(vec![]);
        assert!(texts.iter().any(|t| t == "⏸"));
        assert!(!texts.iter().any(|t| t.contains("Δt")));
    }

    #[test]
    fn hovering_reads_the_lines_where_the_pointer_is() {
        use egui::{Event, Pos2, RawInput};
        let w = graph();
        let mut traces = crate::traces::Traces::default();
        let key = series(&w)[0].key.clone();
        traces.want(&key, 5.0);
        // A flat line at 7.5, so the value read is the same anywhere on it.
        for i in 0..=50 {
            traces.record(&key, i * 100_000, 7.5);
        }
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0));
        let frame = |events: Vec<Event>| -> String {
            let raw = RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                let (others, effects) = (Default::default(), Default::default());
                let frame = Frame {
                    traces: &traces,
                    now_us: 5_000_000,
                    others: &others,
                    connected: true,
                    effects: &effects,
                    structs: None,
                    units: None,
                };
                let live = frame.live(None, Place::default());
                Graph.show(ui, rect, &w, &live);
            });
            output.textures_delta.clear();
            let mut texts = String::new();
            fn walk(shape: &egui::Shape, texts: &mut String) {
                match shape {
                    egui::Shape::Text(t) => {
                        texts.push_str(t.galley.text());
                        texts.push('|');
                    }
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
                    _ => {}
                }
            }
            for s in &output.shapes {
                walk(&s.shape, &mut texts);
            }
            texts
        };
        frame(vec![]);
        assert!(!frame(vec![]).contains("speed 7.500"));
        // Over the plot: the line's value there, not the pointer's height.
        frame(vec![Event::PointerMoved(
            rect.center() + egui::vec2(0.0, 40.0),
        )]);
        let texts = frame(vec![]);
        assert!(texts.contains("speed 7.500"), "{texts}");
    }

    #[test]
    fn a_still_value_that_jumps_is_drawn_as_a_line() {
        // Still for 2 s, then up steeply, many points to a pixel.
        let mut w = graph();
        w.properties.insert(TIME_DISPLAYED.into(), 45.0.into());
        let mut traces = crate::traces::Traces::default();
        let key = series(&w)[0].key.clone();
        traces.want(&key, 60.0);
        traces.record(&key, 0, 0.0);
        for i in 0..100 {
            traces.record(&key, 2_200_000 + i * 20_000, i as f64 / 80.0);
        }
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(512.0, 256.0));
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            let (others, effects) = (Default::default(), Default::default());
            let frame = Frame {
                traces: &traces,
                now_us: 5_800_000,
                others: &others,
                connected: true,
                effects: &effects,
                structs: None,
                units: None,
            };
            Graph.show(ui, rect, &w, &frame.live(None, Place::default()));
        });
        output.textures_delta.clear();
        fn walk(shape: &egui::Shape, line: &mut usize) {
            match shape {
                egui::Shape::Path(path) => *line = path.points.len().max(*line),
                egui::Shape::Band(_) => panic!("a band has a wedge before the jump"),
                egui::Shape::Vec(all) => all.iter().for_each(|s| walk(s, line)),
                _ => {}
            }
        }
        let mut line = 0;
        output.shapes.iter().for_each(|s| walk(&s.shape, &mut line));
        assert!(line > 50, "the line has {line} points");
    }

    #[test]
    fn paused_it_looks_back_through_everything_kept() {
        use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
        let w = graph();
        let mut traces = crate::traces::Traces::default();
        let key = series(&w)[0].key.clone();
        // It asks for a minute of values recorded, not just the 5 s shown.
        assert_eq!(Graph.traced(&w), [(key.clone(), 60.0)]);
        traces.want(&key, history_kept(&w.properties));
        // A minute at 10 a second; each value is its time in seconds.
        for i in 0..=600 {
            traces.record(&key, i * 100_000, i as f64 / 10.0);
        }
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0));
        let frame = |events: Vec<Event>| -> Vec<String> {
            let raw = RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                let (others, effects) = (Default::default(), Default::default());
                let frame = Frame {
                    traces: &traces,
                    now_us: 60_000_000,
                    others: &others,
                    connected: true,
                    effects: &effects,
                    structs: None,
                    units: None,
                };
                let live = frame.live(None, Place::default());
                Graph.show(ui, rect, &w, &live);
            });
            output.textures_delta.clear();
            let mut texts = Vec::new();
            fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
                    _ => {}
                }
            }
            for s in &output.shapes {
                walk(&s.shape, &mut texts);
            }
            texts
        };
        let press = |at: Pos2, pressed: bool| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let click = |at: Pos2| vec![Event::PointerMoved(at), press(at, true), press(at, false)];
        let wheel = |dy: f32, modifiers: Modifiers| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        };
        let body = rect
            .with_min_y(rect.min.y + card::TITLE_HEIGHT)
            .shrink(card::BODY_MARGIN);
        let button = egui::pos2(
            body.max.x - BUTTON_SIZE.x / 2.0,
            body.min.y + BUTTON_SIZE.y / 2.0,
        );
        let middle = body.center();
        // Where cursor A is, in seconds before the pause, and the line's
        // value there: place it at `at` and read the readout, then take it
        // away.
        let measure = |at: Pos2| -> (f64, f64) {
            frame(click(at));
            let texts = frame(vec![]);
            let found = texts
                .iter()
                .find(|t| t.starts_with("A "))
                .unwrap_or_else(|| panic!("a readout in {texts:?}"))
                .clone();
            frame(click(at));
            frame(vec![]);
            let mut lines = found.lines();
            let time: f64 = lines.next().unwrap()[2..]
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let value: f64 = lines
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap();
            (time, value)
        };
        frame(vec![]);
        frame(click(button));
        frame(vec![]);
        // At first, the last 5 s: the middle is about 2.5 s back.
        let (t, v) = measure(middle);
        assert!((-3.5..-1.5).contains(&t), "{t}");
        assert!((v - (60.0 + t)).abs() < 0.11, "{t} {v}");

        // The wheel moves back in time, past what shows live.
        frame(vec![
            Event::PointerMoved(middle),
            wheel(300.0, Modifiers::NONE),
        ]);
        for _ in 0..30 {
            frame(vec![]);
        }
        let (back, v) = measure(middle);
        assert!(back < -6.0, "moved back: {back}");
        assert!((v - (60.0 + back)).abs() < 0.11, "{back} {v}");

        // Dragging to the left moves later again.
        let from = middle;
        let to = middle - egui::vec2(100.0, 0.0);
        frame(vec![Event::PointerMoved(from), press(from, true)]);
        for step in 1..=10 {
            let at = from + (to - from) * (step as f32 / 10.0);
            frame(vec![Event::PointerMoved(at)]);
        }
        frame(vec![press(to, false)]);
        frame(vec![]);
        let (dragged, _) = measure(middle);
        assert!(dragged > back + 0.5, "dragged later: {back} → {dragged}");

        // Zoomed out with Ctrl and the wheel: the left edge reaches further.
        let left = egui::pos2(body.min.x + 30.0, middle.y);
        let (before, _) = measure(left);
        frame(vec![
            Event::PointerMoved(middle),
            wheel(-400.0, Modifiers::CTRL),
        ]);
        for _ in 0..30 {
            frame(vec![]);
        }
        let (after, _) = measure(left);
        assert!(after < before - 1.0, "zoomed out: {before} → {after}");

        // Never before the oldest value kept, however far back it goes.
        for _ in 0..20 {
            frame(vec![
                Event::PointerMoved(middle),
                wheel(2000.0, Modifiers::NONE),
            ]);
        }
        for _ in 0..30 {
            frame(vec![]);
        }
        let (oldest, v) = measure(left);
        assert!(oldest >= -60.01, "{oldest}");
        assert!(oldest < -50.0, "{oldest}");
        assert!((v - (60.0 + oldest)).abs() < 0.11, "{oldest} {v}");
    }

    #[test]
    fn line_statistics_cover_the_time_shown_or_between_the_cursors() {
        use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
        let mut w = graph();
        w.properties.insert(SHOW_STATS.into(), true.into());
        let mut traces = crate::traces::Traces::default();
        let key = series(&w)[0].key.clone();
        traces.want(&key, 60.0);
        // A minute at 10 a second; each value is its time in seconds.
        for i in 0..=600 {
            traces.record(&key, i * 100_000, i as f64 / 10.0);
        }
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0));
        let frame = |events: Vec<Event>| -> Vec<String> {
            let raw = RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                let (others, effects) = (Default::default(), Default::default());
                let frame = Frame {
                    traces: &traces,
                    now_us: 60_000_000,
                    others: &others,
                    connected: true,
                    effects: &effects,
                    structs: None,
                    units: None,
                };
                let live = frame.live(None, Place::default());
                Graph.show(ui, rect, &w, &live);
            });
            output.textures_delta.clear();
            let mut texts = Vec::new();
            fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
                    _ => {}
                }
            }
            for s in &output.shapes {
                walk(&s.shape, &mut texts);
            }
            texts
        };
        // The statistics panel's text.
        let stats = |texts: &[String]| -> String {
            texts
                .iter()
                .find(|t| t.starts_with("min / avg / max"))
                .unwrap_or_else(|| panic!("statistics in {texts:?}"))
                .clone()
        };
        let press = |at: Pos2, pressed: bool| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let click = |at: Pos2| vec![Event::PointerMoved(at), press(at, true), press(at, false)];
        let body = rect
            .with_min_y(rect.min.y + card::TITLE_HEIGHT)
            .shrink(card::BODY_MARGIN);
        let button = egui::pos2(
            body.max.x - BUTTON_SIZE.x / 2.0,
            body.min.y + BUTTON_SIZE.y / 2.0,
        );
        frame(vec![]);
        // Live: the last 5 s, 55 to 60.
        assert_eq!(
            stats(&frame(vec![])),
            "min / avg / max, shown\nspeed   55.000 / 57.500 / 60.000"
        );
        // Paused with A and B placed: just between them.
        frame(click(button));
        frame(vec![]);
        frame(click(body.center() - egui::vec2(100.0, 0.0)));
        frame(vec![]);
        frame(click(body.center() + egui::vec2(50.0, 0.0)));
        let texts = frame(vec![]);
        let text = stats(&texts);
        assert!(text.starts_with("min / avg / max, A→B\nspeed   "), "{text}");
        let numbers: Vec<f64> = text
            .lines()
            .nth(1)
            .unwrap()
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        let readout = texts.iter().find(|t| t.starts_with("A ")).unwrap();
        let times: Vec<f64> = readout
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        // A, B, Δt: the values between A and B run from 60 + A to 60 + B.
        let (a, b) = (times[0], times[1]);
        assert!(a < b && b < 0.0, "{times:?}");
        assert!(
            (numbers[0] - (60.0 + a)).abs() <= 0.1,
            "{numbers:?} {times:?}"
        );
        assert!(
            (numbers[2] - (60.0 + b)).abs() <= 0.1,
            "{numbers:?} {times:?}"
        );
        assert!((numbers[1] - (120.0 + a + b) / 2.0).abs() <= 0.1);
        // A click clears the cursors: back to what shows.
        frame(click(body.center()));
        assert!(stats(&frame(vec![])).starts_with("min / avg / max, shown\nspeed   55.000"));
    }

    /// Every text in a frame of `w`, 400 by 300 points, with `events`, 2 s in.
    /// The topics' units are `/Drive/speed` in m/s and `/Arm/angle` in rad.
    fn texts(
        ctx: &egui::Context,
        w: &WidgetContainer,
        traces: &crate::traces::Traces,
        events: Vec<egui::Event>,
    ) -> Vec<String> {
        let units = [("/Drive/speed", "m/s"), ("/Arm/angle", "rad")]
            .map(|(t, u)| (t.to_owned(), u.to_owned()))
            .into();
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            let (others, effects) = (Default::default(), Default::default());
            let frame = Frame {
                traces,
                now_us: 2_000_000,
                others: &others,
                connected: true,
                effects: &effects,
                structs: None,
                units: Some(&units),
            };
            Graph.show(ui, rect, w, &frame.live(None, Place::default()));
        });
        output.textures_delta.clear();
        fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for s in &output.shapes {
            walk(&s.shape, &mut texts);
        }
        texts
    }

    /// `w`'s lines recorded: a constant 2 m/s, and half a turn.
    fn recorded(w: &WidgetContainer) -> crate::traces::Traces {
        let mut traces = crate::traces::Traces::default();
        for line in series(w) {
            traces.want(&line.key, 5.0);
            let value = if line.name == "angle" {
                std::f64::consts::PI
            } else {
                2.0
            };
            for i in 0..20 {
                traces.record(&line.key, i * 100_000, value);
            }
        }
        traces
    }

    #[test]
    fn lines_show_their_units_and_convert_as_theyre_drawn() {
        let mut w = graph();
        w.properties.insert(SHOW_STATS.into(), true.into());
        add_series(&mut w, "/Arm/angle", "double", None);
        let traces = recorded(&w);
        let ctx = egui::Context::default();
        let has = |texts: &[String], want: &str| {
            assert!(
                texts.iter().any(|t| t.contains(want)),
                "{want} in {texts:?}"
            );
        };
        texts(&ctx, &w, &traces, vec![]);
        let t = texts(&ctx, &w, &traces, vec![]);
        has(&t, "speed (m/s)");
        has(&t, "angle (rad)");
        has(&t, "angle   3.142 / 3.142 / 3.142 rad");
        // Paused, a line given another unit follows at once: what's kept is in
        // the robot's.
        let button = egui::pos2(400.0 - card::BODY_MARGIN - 11.0, card::TITLE_HEIGHT + 13.0);
        let press = |pressed| egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let click = vec![egui::Event::PointerMoved(button), press(true), press(false)];
        texts(&ctx, &w, &traces, click);
        has(&texts(&ctx, &w, &traces, vec![]), "▶");
        let mut lines = entries(&w.properties);
        lines[1].convert = Some(serde_json::json!({"from": "rad", "to": "deg"}));
        write_entries(&mut w.properties, &lines);
        let t = texts(&ctx, &w, &traces, vec![]);
        has(&t, "angle (deg)");
        has(&t, "angle   180.000 / 180.000 / 180.000 deg");
        has(&t, "speed   2.000 / 2.000 / 2.000 m/s");
        // Off: no units for the whole graph, still converted.
        w.properties.insert(SHOW_UNIT.into(), false.into());
        let t = texts(&ctx, &w, &traces, vec![]);
        assert!(t.iter().any(|t| t == "speed") && t.iter().any(|t| t == "angle"));
        assert!(
            t.iter()
                .any(|t| t.ends_with("angle   180.000 / 180.000 / 180.000"))
        );
    }

    #[test]
    fn without_a_legend_the_unit_is_in_the_corner() {
        let mut w = graph();
        let traces = recorded(&w);
        let ctx = egui::Context::default();
        texts(&ctx, &w, &traces, vec![]);
        assert!(texts(&ctx, &w, &traces, vec![]).iter().any(|t| t == "m/s"));
        w.properties.insert(SHOW_UNIT.into(), false.into());
        assert!(!texts(&ctx, &w, &traces, vec![]).iter().any(|t| t == "m/s"));
    }

    #[test]
    fn a_line_keeps_its_unit_when_the_order_changes() {
        let mut w = graph();
        add_series(&mut w, "/Arm/angle", "double", None);
        let to_deg = serde_json::json!({"from": "rad", "to": "deg"});
        let mut lines = entries(&w.properties);
        lines[1].unit = Some("rad".into());
        lines[1].convert = Some(to_deg.clone());
        write_entries(&mut w.properties, &lines);
        assert_eq!(w.properties[SERIES][0][CONVERT], to_deg);
        assert!(!w.properties.contains_key(CONVERT));
        move_line(&mut w.properties, 1, 0);
        // Main now: in the widget's own settings.
        assert_eq!(w.properties[CONVERT], to_deg);
        assert_eq!(w.properties[UNIT], "rad");
        assert!(w.properties[SERIES][0].get(CONVERT).is_none());
        move_line(&mut w.properties, 0, 1);
        assert_eq!(entries(&w.properties), lines);
    }
}
