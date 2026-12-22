//! Command, Subsystem and Scheduler: WPILib's command-based tables, shown
//! (not changed). Each is bound to its table, which dragging it from the
//! tree makes one for, and reads it with [`crate::types::commands`], in
//! WPILib 2027's format (`telemetry.log`) or 2026's (SmartDashboard).
//!
//! - **Command**: the command's name in a pill, green while it's scheduled.
//! - **Subsystem**: the command using the subsystem now (green unless it's
//!   the default command) and its default command.
//! - **Scheduler**: the commands the scheduler is running, one a line.
//!
//! None has settings of its own. 2026's tables could start and cancel
//! commands from a dashboard; raptaboard leaves that to robot code.

use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::types::commands::{self, Command, Subsystem};
use crate::widgets::shared::{card, colors};
use crate::widgets::{Live, Server, ValueInfo, WidgetType};

/// The color of something running.
const RUNNING: Color32 = colors::GREEN;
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

/// The table a widget is bound to (its `topic`).
fn table(p: &Map<String, Json>) -> Option<&str> {
    p.get("topic")
        .and_then(Json::as_str)
        .filter(|t| !t.is_empty())
}

/// The Command widget.
pub struct CommandWidget;

/// What a Command widget says: "IntakeRun: running".
fn command_summary(title: &str, command: Option<&Command>) -> String {
    match command {
        Some(c) if c.running => format!("{title}: {}, running", c.name),
        Some(c) => format!("{title}: {}, not running", c.name),
        None => format!("{title}: no value"),
    }
}

/// Draw `command` as a pill filling `rect`: green with white text while
/// it's running, an outline while not.
fn draw_command(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, command: &Command) {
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
    let name = if command.name.is_empty() {
        "(unnamed)"
    } else {
        &command.name
    };
    let text = pill.shrink2(egui::vec2(pill.height() * 0.3, pill.height() * 0.15));
    card::draw_fitted(painter, text, name, ink);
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
        card::show_body_in_card(self, ui, rect, widget, live)
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let command =
            table(&widget.properties).and_then(|t| commands::read_command(t, live.frame.others));
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        match &command {
            Some(c) => draw_command(&painter, ui.visuals(), rect, c),
            None => card::draw_message(&painter, ui.visuals(), rect, "no value"),
        }
        describe(
            ui,
            rect,
            "command",
            &command_summary(&widget.title, command.as_ref()),
        );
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
        let idle = Command {
            name: "Command".into(),
            ..Command::default()
        };
        draw_command(painter, visuals, rect, &idle);
    }

    fn settings(&self, _: &mut egui::Ui, _: &mut Map<String, Json>, _: ValueInfo<'_>) {}

    fn setting_keys(&self) -> &'static [&'static str] {
        &[]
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

    fn extra_topics(&self, p: &Map<String, Json>, _: Server<'_>) -> Vec<String> {
        table(p).map_or_else(Vec::new, commands::subsystem_topics)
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
        let subsystem =
            table(&widget.properties).and_then(|t| commands::read_subsystem(t, live.frame.others));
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
        describe(ui, rect, "subsystem", &summary);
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

    fn settings(&self, _: &mut egui::Ui, _: &mut Map<String, Json>, _: ValueInfo<'_>) {}

    fn setting_keys(&self) -> &'static [&'static str] {
        &[]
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
            command_summary("Intake", Some(&run)),
            "Intake: IntakeRun, running"
        );
        assert_eq!(command_summary("Intake", None), "Intake: no value");
        let lines = scheduler_lines(&[]);
        assert_eq!(lines[0].text, "Nothing running");
        assert_eq!(scheduler_lines(&["A".into(), "B".into()]).len(), 2);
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
