//! Command, Subsystem and Scheduler: WPILib's command-based tables. Each is bound to its table, which dragging it from the
//! tree makes one for, and reads it with [`crate::types::commands`], in
//! WPILib 2027's format (`telemetry.log`) or 2026's (SmartDashboard).
//!
//! - **Command**: the command's name in a pill, green while it's scheduled;
//!   or a name for the driver (`command_label`), with an `icon` or only it.
//! - **Subsystem**: the command using the subsystem now (green unless it's
//!   the default command) and its default command.
//! - **Scheduler**: the commands the scheduler is running, one a line.
//!
//! They only show, unless a Command's or Subsystem's `allow_control` is
//! turned on. Then a click on a Command starts or cancels it, and a click on
//! a Subsystem cancels the command using it, so its default command takes
//! over. Robot code must read the writes ([`commands::is_controllable`]):
//! what `telemetry.log` publishes is read-only, and the widget's hover text
//! says so.

use std::collections::HashMap;

use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke};
use nt4::{NtType, Value};
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::types::commands::{self, Command, Subsystem};
use crate::widgets::builtin::label::{self, ICON, ICON_TINT};
use crate::widgets::shared::{card, colors, image_pick, props};
use crate::widgets::{Effect, Live, Server, ValueInfo, WidgetType};

/// The color of something running.
const RUNNING: Color32 = colors::GREEN;
/// Whether a click starts or cancels commands (off unless turned on).
pub const ALLOW_CONTROL: &str = "allow_control";
/// The name a Command shows in place of robot code's ("Aligning" for
/// `alignToDetectedTag`); robot code's if empty.
pub const COMMAND_LABEL: &str = "command_label";
/// Whether a Command with an icon shows its name too (on unless turned off).
pub const SHOW_NAME: &str = "show_name";
/// The tallest a line of text gets, points.
const MAX_LINE: f32 = 28.0;

/// One line of text, with a colored dot before it if it has one.
struct Line {
    dot: Option<Color32>,
    text: String,
}

impl Line {
    fn plain(text: impl Into<String>) -> Line {
        Line {
            dot: None,
            text: text.into(),
        }
    }
}

/// Draw `lines` from the top of `rect`, each as tall as fits (up to
/// [`MAX_LINE`]); the last says how many more if they don't all fit.
fn draw_lines(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, lines: &[Line]) {
    let line_h = (rect.height() / lines.len().max(1) as f32).clamp(14.0, MAX_LINE);
    let fit = ((rect.height() / line_h).floor() as usize).max(1);
    let (shown, more) = if lines.len() > fit {
        (&lines[..fit - 1], lines.len() - (fit - 1))
    } else {
        (lines, 0)
    };
    let font = egui::FontId::proportional(line_h * 0.7);
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let mut y = rect.top();
    let mut row = |dot: Option<Color32>, text: &str, ink: Color32| {
        let mid = y + line_h / 2.0;
        let mut x = rect.left() + 4.0;
        if let Some(color) = dot {
            let r = line_h * 0.2;
            painter.circle_filled(egui::pos2(x + r, mid), r, color);
            x += 2.0 * r + 6.0;
        }
        painter.text(
            egui::pos2(x, mid),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            ink,
        );
        y += line_h;
    };
    for line in shown {
        row(line.dot, &line.text, visuals.text_color());
    }
    if more > 0 {
        row(None, &format!("+{more} more"), visuals.weak_text_color());
    }
}

/// Name the widget for screen readers (and the tests): `summary`.
fn describe(ui: &mut egui::Ui, rect: Rect, salt: &str, summary: &str) {
    ui.interact(rect, ui.scope_id().with(salt), Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Status, true, summary));
}

/// What a click does on a widget with [`ALLOW_CONTROL`] on.
#[derive(Debug, PartialEq)]
struct Click {
    /// What it does, or why it does nothing: the hover text.
    hint: String,
    /// The write it sends, if it does something.
    write: Option<Effect>,
}

impl Click {
    fn nothing(why: impl Into<String>) -> Click {
        Click {
            hint: why.into(),
            write: None,
        }
    }
}

/// Whether `p` lets a click start and cancel commands.
fn allows_control(p: &Map<String, Json>) -> bool {
    props::flag(p, ALLOW_CONTROL, false)
}

/// Draw the card in `rect`: its body, and where a click counts (the whole
/// card when locked; when not, the body, as the title bar moves the widget).
fn card_areas(
    ui: &egui::Ui,
    rect: Rect,
    widget: &WidgetContainer,
    live: &Live<'_>,
) -> (Rect, Rect) {
    let body = card::draw_card(
        ui.painter(),
        ui.visuals(),
        rect,
        &widget.title,
        &widget.properties,
    );
    let area = if live.place.locked { rect } else { body };
    (body.shrink(card::BODY_MARGIN), area)
}

/// Name the widget `summary` as [`describe`] does, and with a `click`, take
/// clicks in `area` and send what it writes.
fn control(
    ui: &mut egui::Ui,
    area: Rect,
    salt: &str,
    summary: &str,
    click: Option<Click>,
    live: &Live<'_>,
) {
    let Some(Click { hint, write }) = click else {
        return describe(ui, area, salt, summary);
    };
    let response = ui.interact(area, ui.scope_id().with(salt), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, write.is_some(), summary)
    });
    let response = response.on_hover_text(hint);
    let Some(write) = write else { return };
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.clicked() {
        live.frame.effects.borrow_mut().push(write);
    }
}

/// The settings row that turns clicks on, saying what one does.
fn control_row(ui: &mut egui::Ui, p: &mut Map<String, Json>, what: &str) {
    props::flag_row(ui, p, "Allow control", what, ALLOW_CONTROL, false);
}

/// The table a widget is bound to (its `topic`).
fn table(p: &Map<String, Json>) -> Option<&str> {
    p.get("topic")
        .and_then(Json::as_str)
        .filter(|t| !t.is_empty())
}

/// How many times wider than tall a pill is for its icon to go left of the
/// name, not above it.
const WIDE: f32 = 1.5;
/// The share of the pill's height an icon above the name takes.
const ICON_SHARE: f32 = 0.68;

/// The Command widget.
pub struct CommandWidget;

/// The name a Command with settings `p` shows for `command`: its own label,
/// else robot code's name.
///
/// ```
/// use raptaboard::types::commands::Command;
/// use raptaboard::widgets::builtin::commands::shown_name;
/// let align = Command { name: "alignToDetectedTag".into(), ..Command::default() };
/// let p = serde_json::json!({"command_label": "Aligning"});
/// assert_eq!(shown_name(p.as_object().unwrap(), &align), "Aligning");
/// assert_eq!(shown_name(&serde_json::Map::new(), &align), "alignToDetectedTag");
/// ```
pub fn shown_name<'a>(p: &'a Map<String, Json>, command: &'a Command) -> &'a str {
    let label = props::text(p, COMMAND_LABEL, "").trim();
    match (label.is_empty(), command.name.is_empty()) {
        (false, _) => label,
        (true, false) => &command.name,
        (true, true) => "(unnamed)",
    }
}

/// What a Command widget says: "Intake: IntakeRun, running", by the name it
/// shows ([`shown_name`]) even when only its icon is drawn.
fn command_summary(title: &str, p: &Map<String, Json>, command: Option<&Command>) -> String {
    match command {
        Some(c) if c.running => format!("{title}: {}, running", shown_name(p, c)),
        Some(c) => format!("{title}: {}, not running", shown_name(p, c)),
        None => format!("{title}: no value"),
    }
}

/// What a click on the Command at `table` does: cancel it if it's running,
/// else start it. The hover text gives robot code's name too, if the widget
/// shows another.
fn command_click(
    p: &Map<String, Json>,
    table: &str,
    command: Option<&Command>,
    connected: bool,
) -> Click {
    let Some(command) = command.filter(|_| connected) else {
        return Click::nothing("No command to control now");
    };
    if !commands::is_controllable(table) {
        return Click::nothing(
            "Read-only: robot code logs it with telemetry.log. Publish it with \
             tunables.publish to control it",
        );
    }
    let verb = if command.running { "cancel" } else { "start" };
    let shown = shown_name(p, command);
    let robots = if shown == command.name || command.name.is_empty() {
        String::new()
    } else {
        format!(" ({})", command.name)
    };
    Click {
        hint: format!("Click to {verb} {shown}{robots}"),
        write: Some(Effect::Write {
            topic: format!("{table}/{}", commands::RUNNING),
            value: Value::Boolean(!command.running),
            ty: NtType::Boolean,
        }),
    }
}

/// Draw `command` as a pill filling `rect`: green with white text while
/// it's running, an outline while not. In it, the icon and name its settings
/// `p` ask for: the icon left of the name in a wide pill, else above it.
fn draw_command(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    p: &Map<String, Json>,
    command: &Command,
) {
    let pill = rect.shrink(2.0);
    let round = CornerRadius::same((pill.height() / 2.0).min(24.0) as u8);
    let ink = if command.running {
        painter.rect_filled(pill, round, RUNNING);
        Color32::WHITE
    } else {
        painter.rect_stroke(
            pill,
            round,
            Stroke::new(2.0, visuals.weak_text_color()),
            egui::StrokeKind::Inside,
        );
        visuals.text_color()
    };
    let name = shown_name(p, command);
    let Some(icon) = label::icon(p) else {
        let text = pill.shrink2(egui::vec2(
            (pill.height() * 0.3).min(pill.width() * 0.08),
            pill.height() * 0.15,
        ));
        return card::draw_fitted(painter, text, name, ink);
    };
    // Tabler's icons are white: drawn as the text is, unless given a color.
    let tint = props::color_property(p, ICON_TINT).unwrap_or(if icon.starts_with("tabler/") {
        ink
    } else {
        Color32::WHITE
    });
    let inside = pill.shrink(pill.height().min(pill.width()) * 0.1);
    let draw_icon = |at| image_pick::draw_tinted(painter, visuals, at, icon, tint);
    if !props::flag(p, SHOW_NAME, true) {
        return draw_icon(inside);
    }
    let text = if inside.width() > inside.height() * WIDE {
        let (left, right) = inside.split_left_right_at_x(inside.left() + inside.height());
        draw_icon(left);
        right.shrink2(egui::vec2(inside.height() * 0.1, 0.0))
    } else {
        let (top, bottom) = inside.split_top_bottom_at_fraction(ICON_SHARE);
        draw_icon(top);
        bottom
    };
    card::draw_fitted(painter, text, name, ink);
}

/// Show a Command in `rect`, taking clicks in `area` if it allows them.
fn show_command(
    ui: &mut egui::Ui,
    rect: Rect,
    area: Rect,
    widget: &WidgetContainer,
    live: &Live<'_>,
) {
    let p = &widget.properties;
    let command = table(p).and_then(|t| commands::read_command(t, live.frame.others));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    match &command {
        Some(c) => draw_command(&painter, ui.visuals(), rect, p, c),
        None => card::draw_message(&painter, ui.visuals(), rect, "no value"),
    }
    let click = allows_control(p).then(|| {
        command_click(
            p,
            table(p).unwrap_or_default(),
            command.as_ref(),
            live.frame.connected,
        )
    });
    let summary = command_summary(&widget.title, p, command.as_ref());
    control(ui, area, "command", &summary, click, live);
}

impl WidgetType for CommandWidget {
    fn names(&self) -> &'static [&'static str] {
        &["Command"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn table_types(&self) -> &'static [&'static str] {
        &[commands::COMMAND_TYPE]
    }

    fn extra_topics(&self, p: &Map<String, Json>, _: Server<'_>) -> Vec<String> {
        table(p).map_or_else(Vec::new, commands::command_topics)
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let (body, area) = card_areas(ui, rect, widget, live);
        show_command(ui, body, area, widget, live);
        None
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        show_command(ui, rect, live.place.input.unwrap_or(rect), widget, live);
        None
    }

    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        p: &Map<String, Json>,
        _: Option<&Value>,
    ) {
        let idle = Command {
            name: "Command".into(),
            ..Command::default()
        };
        draw_command(painter, visuals, rect, p, &idle);
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, _: ValueInfo<'_>) {
        let row_name = ui.label("Name shown").id;
        let mut text = props::text(p, COMMAND_LABEL, "").to_owned();
        let edit = egui::TextEdit::singleline(&mut text)
            .hint_text("automatic")
            .desired_width(180.0);
        if ui
            .add(edit)
            .labelled_by(row_name)
            .on_hover_text("A name for the driver. Left empty, the command's name in robot code")
            .changed()
        {
            props::set_property(p, COMMAND_LABEL, (!text.is_empty()).then(|| text.into()));
        }
        ui.end_row();
        image_pick::image_row(ui, p, "Icon", ICON);
        if label::icon(p).is_some() {
            props::color_row(ui, p, "Icon tint", ICON_TINT, Color32::WHITE);
            props::flag_row(
                ui,
                p,
                "Show name",
                "The name with the icon",
                SHOW_NAME,
                true,
            );
        }
        control_row(ui, p, "click starts or cancels it");
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &[COMMAND_LABEL, ICON, ICON_TINT, SHOW_NAME, ALLOW_CONTROL]
    }

    fn tints_pictures(&self) -> bool {
        true
    }
}

/// The Subsystem widget.
pub struct SubsystemWidget;

/// A Subsystem widget's two lines: the command running and the default.
fn subsystem_lines(subsystem: &Subsystem) -> Vec<Line> {
    let running = match &subsystem.command {
        Some(name) if subsystem.running_default() => Line {
            dot: Some(colors::GREY),
            text: format!("Running: {name} (default)"),
        },
        Some(name) => Line {
            dot: Some(RUNNING),
            text: format!("Running: {name}"),
        },
        None => Line::plain("Running: nothing"),
    };
    let default = Line::plain(format!(
        "Default: {}",
        subsystem.default.as_deref().unwrap_or("none")
    ));
    vec![running, default]
}

/// What a click on a Subsystem does: cancel the command using it, unless
/// that's its default command, through a scheduler in the server's `values`.
fn subsystem_click(
    subsystem: Option<&Subsystem>,
    values: &HashMap<&str, &Value>,
    connected: bool,
) -> Click {
    let Some(subsystem) = subsystem.filter(|_| connected) else {
        return Click::nothing("No subsystem to control now");
    };
    let Some(command) = &subsystem.command else {
        return Click::nothing("Nothing to cancel");
    };
    if subsystem.running_default() {
        return Click::nothing("Running its default command: nothing to cancel");
    }
    let Some((topic, id)) = commands::cancel_target(command, values) else {
        return Click::nothing(format!(
            "Can't cancel {command}: no scheduler published with tunables.publish is running \
             just one command of that name"
        ));
    };
    let back = match &subsystem.default {
        Some(default) => format!(" (back to {default})"),
        None => String::new(),
    };
    Click {
        hint: format!("Click to cancel {command}{back}"),
        write: Some(Effect::Write {
            topic,
            value: Value::IntArray(vec![id]),
            ty: NtType::IntArray,
        }),
    }
}

/// Show a Subsystem in `rect`, taking clicks in `area` if it allows them.
fn show_subsystem(
    ui: &mut egui::Ui,
    rect: Rect,
    area: Rect,
    widget: &WidgetContainer,
    live: &Live<'_>,
) {
    let p = &widget.properties;
    let subsystem = table(p).and_then(|t| commands::read_subsystem(t, live.frame.others));
    let summary = match &subsystem {
        Some(s) => {
            let lines = subsystem_lines(s);
            draw_lines(ui.painter(), ui.visuals(), rect, &lines);
            let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
            format!("{}: {}", widget.title, texts.join("; "))
        }
        None => {
            card::draw_message(ui.painter(), ui.visuals(), rect, "no value");
            format!("{}: no value", widget.title)
        }
    };
    let click = allows_control(p)
        .then(|| subsystem_click(subsystem.as_ref(), live.frame.others, live.frame.connected));
    control(ui, area, "subsystem", &summary, click, live);
}

impl WidgetType for SubsystemWidget {
    fn names(&self) -> &'static [&'static str] {
        &["Subsystem"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn table_types(&self) -> &'static [&'static str] {
        &[commands::SUBSYSTEM_TYPE]
    }

    fn extra_topics(&self, p: &Map<String, Json>, server: Server<'_>) -> Vec<String> {
        let mut topics = table(p).map_or_else(Vec::new, commands::subsystem_topics);
        if allows_control(p) {
            topics.extend(commands::cancel_topics(
                server.topics.iter().map(|t| &*t.name),
            ));
        }
        topics
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let (body, area) = card_areas(ui, rect, widget, live);
        show_subsystem(ui, body, area, widget, live);
        None
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        show_subsystem(ui, rect, live.place.input.unwrap_or(rect), widget, live);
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
        draw_lines(
            painter,
            visuals,
            rect,
            &subsystem_lines(&Subsystem::default()),
        );
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, _: ValueInfo<'_>) {
        control_row(ui, p, "click cancels its command");
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &[ALLOW_CONTROL]
    }
}

/// The Scheduler widget.
pub struct SchedulerWidget;

/// A Scheduler widget's lines: each command running, or a note that none is.
fn scheduler_lines(names: &[String]) -> Vec<Line> {
    if names.is_empty() {
        return vec![Line::plain("Nothing running")];
    }
    names
        .iter()
        .map(|name| Line {
            dot: Some(RUNNING),
            text: name.clone(),
        })
        .collect()
}

impl WidgetType for SchedulerWidget {
    fn names(&self) -> &'static [&'static str] {
        &["Scheduler"]
    }

    fn accepts(&self, _: &str) -> bool {
        false
    }

    fn table_types(&self) -> &'static [&'static str] {
        &[commands::SCHEDULER_TYPE]
    }

    fn extra_topics(&self, p: &Map<String, Json>, _: Server<'_>) -> Vec<String> {
        table(p).map_or_else(Vec::new, commands::scheduler_topics)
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
        let names =
            table(&widget.properties).and_then(|t| commands::read_scheduler(t, live.frame.others));
        let summary = match &names {
            Some(names) => {
                draw_lines(ui.painter(), ui.visuals(), rect, &scheduler_lines(names));
                match names.len() {
                    0 => format!("{}: nothing running", widget.title),
                    n => format!("{}: {n} running: {}", widget.title, names.join(", ")),
                }
            }
            None => {
                card::draw_message(ui.painter(), ui.visuals(), rect, "no value");
                format!("{}: no value", widget.title)
            }
        };
        describe(ui, rect, "scheduler", &summary);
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
        draw_lines(painter, visuals, rect, &scheduler_lines(&[]));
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
    fn a_subsystem_says_what_runs_and_whether_its_the_default() {
        let texts = |s: Subsystem| -> Vec<String> {
            subsystem_lines(&s).into_iter().map(|l| l.text).collect()
        };
        let named = |c: Option<&str>, d: Option<&str>| Subsystem {
            command: c.map(Into::into),
            default: d.map(Into::into),
        };
        assert_eq!(
            texts(named(Some("Run"), Some("Idle"))),
            ["Running: Run", "Default: Idle"]
        );
        assert_eq!(
            texts(named(Some("Idle"), Some("Idle"))),
            ["Running: Idle (default)", "Default: Idle"]
        );
        assert_eq!(
            texts(named(None, None)),
            ["Running: nothing", "Default: none"]
        );
    }

    #[test]
    fn a_command_and_the_scheduler_describe_themselves() {
        let run = Command {
            name: "IntakeRun".into(),
            running: true,
            runs_when_disabled: false,
        };
        assert_eq!(
            command_summary("Intake", &Map::new(), Some(&run)),
            "Intake: IntakeRun, running"
        );
        assert_eq!(
            command_summary("Intake", &Map::new(), None),
            "Intake: no value"
        );
        let lines = scheduler_lines(&[]);
        assert_eq!(lines[0].text, "Nothing running");
        assert_eq!(scheduler_lines(&["A".into(), "B".into()]).len(), 2);
    }

    /// The texts a Command named `alignToDetectedTag` draws with settings
    /// `p`, in a pill `size`. A missing icon says so, which shows that one
    /// is drawn.
    fn command_texts(p: Json, size: egui::Vec2) -> Vec<String> {
        let align = Command {
            name: "alignToDetectedTag".into(),
            ..Command::default()
        };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, size);
            draw_command(
                ui.painter(),
                ui.visuals(),
                rect,
                p.as_object().unwrap(),
                &align,
            );
        });
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_command_shows_the_drivers_name_and_an_icon_with_or_without_it() {
        let (wide, square) = (egui::vec2(300.0, 80.0), egui::vec2(100.0, 100.0));
        let named = serde_json::json!({"command_label": "Aligning"});
        assert_eq!(
            command_texts(serde_json::json!({}), wide),
            ["alignToDetectedTag"]
        );
        assert_eq!(command_texts(named, wide), ["Aligning"]);
        for size in [wide, square] {
            let both = serde_json::json!({"command_label": "Aligning", "icon": "none-such.svg"});
            assert_eq!(
                command_texts(both, size),
                ["no image none-such.svg", "Aligning"]
            );
            let only = serde_json::json!({"icon": "none-such.svg", "show_name": false});
            assert_eq!(command_texts(only, size), ["no image none-such.svg"]);
        }
        // Without an icon the name always shows: never an empty pill.
        let neither = serde_json::json!({"show_name": false});
        assert_eq!(command_texts(neither, wide), ["alignToDetectedTag"]);
    }

    #[test]
    fn a_renamed_command_still_says_robot_codes_name_on_hover() {
        let align = Command {
            name: "alignToDetectedTag".into(),
            ..Command::default()
        };
        let p = serde_json::json!({"command_label": "Aligning"});
        let p = p.as_object().unwrap();
        let click = command_click(p, "/Tunables/Align", Some(&align), true);
        assert_eq!(click.hint, "Click to start Aligning (alignToDetectedTag)");
        assert_eq!(
            command_summary("Align", p, Some(&align)),
            "Align: Aligning, not running"
        );
    }

    #[test]
    fn a_click_says_why_it_does_nothing() {
        let run = Command {
            name: "Run".into(),
            ..Command::default()
        };
        let write =
            |table, connected| command_click(&Map::new(), table, Some(&run), connected).write;
        assert!(write("/Tunables/Run", true).is_some());
        assert!(write("/Tunables/Run", false).is_none());
        assert!(write("/Telemetry/Run", true).is_none());
        assert!(
            command_click(&Map::new(), "/Tunables/Run", None, true)
                .write
                .is_none()
        );

        let using = |command: Option<&str>| Subsystem {
            command: command.map(Into::into),
            default: Some("Idle".into()),
        };
        let hint = |s: Subsystem| {
            let click = subsystem_click(Some(&s), &HashMap::new(), true);
            assert!(click.write.is_none());
            click.hint
        };
        assert_eq!(hint(using(None)), "Nothing to cancel");
        assert!(hint(using(Some("Idle"))).contains("default command"));
        assert!(hint(using(Some("Run"))).starts_with("Can't cancel Run"));
    }

    #[test]
    fn each_opens_from_its_table_and_elastics_name() {
        for (name, ty) in [
            ("Command", commands::COMMAND_TYPE),
            ("Subsystem", commands::SUBSYSTEM_TYPE),
            ("Scheduler", commands::SCHEDULER_TYPE),
        ] {
            let found = crate::widgets::find(name).unwrap();
            assert_eq!(found.table_types(), [ty]);
        }
    }
}
