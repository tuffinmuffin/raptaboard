//! The checklist screen: shows a checklist one step at a time
//! ([`Board`]), and asks for what the operator taps (`docs/checklists.md`).
//! It's in a window of its own (`ui/checklist_window.rs`) or in place of the
//! grid.
//!
//! The main window keeps the run ([`crate::checklist_desk`]), so this works
//! the same in both: a tap makes a request, and the screen moves on only when
//! the board does. Everything works by tapping: the
//! Driver Station uses Space and Enter even while this window is in front
//! (Space is the e-stop), so those two never press a button here, and words
//! are typed on keys on the screen.
//!
//! Written by Claude.

mod past;
mod popups;
mod step;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Local;
use eframe::egui::{self, Color32, Event, Key, Rect, RichText};
use nt4::{NtType, Topic, Value};
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json, json};

pub(super) use self::step::button_picture_sized;
use super::DashboardApp;
use crate::binding::WidgetValues;
use crate::checklist_desk::Desk;
use crate::checklist_runs::{Runs, SavedRun};
use crate::types::checklist_report;
use crate::types::from_robot::{
    self, About as RunAbout, Board, FORMAT_TOPIC, FormatFit, FromRobot, List, OFFER_TOPIC, Outcome,
    Phase, RUN_TOPIC, STEP_TOPIC, When,
};
use crate::types::structs;
use crate::widgets;
use crate::widgets::group::{self, Mapping};
use crate::widgets::shared::colors;
use crate::window_link::FromWindow;

/// How often the robot's checklist topics are asked for (seconds).
pub(super) const PERIOD_S: f64 = 0.05;
/// How often the screen is drawn while it's open, for the robot's messages.
const REDRAW: Duration = Duration::from_millis(50);
/// How long after the step changes a tap counts: the second tap of a
/// double-tap must not answer the next step, which the reader hasn't seen.
const SETTLE: Duration = Duration::from_millis(400);
/// How long the main window has to answer a tap in the checklists' own before
/// that says it didn't.
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// The most letters in a note or an entered text.
const TEXT_LENGTH: usize = 200;
/// Room for the buttons in the screen's top right corner (points).
const CORNER: f32 = 168.0;

/// A window over the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Popup {
    /// Pick a reason to skip: this step, or (`list`) the whole list that
    /// many lists in.
    Skip { list: Option<usize> },
    /// "Other…": type the reason.
    Reason { list: Option<usize> },
    /// Pick or type who is doing it. `back` is the skip pop-up to return to.
    Name { back: Option<Option<usize>> },
    /// Write a note about the step.
    Note,
    /// Type something about the next run.
    About(About),
    /// Really end the run?
    End,
}

/// What can be said about a run before it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    Event,
    Match,
    Notes,
}

/// A request waiting for its answer.
struct Sent {
    id: String,
    at: Instant,
}

/// Where a run is: what a tap on the screen was meant for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    run: Option<u64>,
    path: Vec<String>,
    step: String,
    tries: u64,
    phase: Phase,
}

/// What came from the real keyboard.
enum Typing {
    Text(String),
    Backspace,
}

/// Words or a number being typed on the screen's keys.
#[derive(Default)]
struct Entry {
    text: String,
    /// The next letter is a capital, whatever is there already.
    shift: bool,
}

/// The runs saved on this computer, being looked at.
#[derive(Default)]
struct Past {
    /// Read when they're opened: the newest first.
    runs: Vec<SavedRun>,
    /// How many older ones aren't among them.
    older: usize,
    /// The place in `runs` of the one shown.
    open: Option<usize>,
    /// The files of those ticked.
    ticked: Vec<PathBuf>,
    /// "Delete…" was tapped: it asks first.
    deleting: bool,
}

/// Where the screen's corner buttons say to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Home {
    /// In the main window, in place of the tab.
    Main,
    /// In a window of its own.
    Window,
}

/// What the app keeps for the checklist screen.
#[derive(Default)]
pub(super) struct Checklists {
    /// Whether the screen is shown in place of the grid.
    pub(super) open: bool,
    /// What robot code publishes.
    pub(super) robot: FromRobot,
    /// What to show.
    pub(super) board: Board,
    /// The main window's: the run, and the robot's lists.
    pub(super) desk: Desk,
    /// The run as the robot has it: what it was sent last.
    told: Option<String>,
    /// The list picked in the menu, on its start page.
    chosen: Option<String>,
    /// A run seen while it was going on, so its end is shown.
    watched: Option<u64>,
    /// The finished run whose results are shown.
    showing: Option<u64>,
    popup: Option<Popup>,
    /// What's typed in a pop-up, and in an `enter` step.
    typed: Entry,
    value: Entry,
    /// The name picked for the next run; `None` for the last one used.
    name: Option<String>,
    /// What's entered about the next run. `None` until its start page is
    /// open, which fills in the last event.
    about: Option<RunAbout>,
    /// The name picked for the run going on, if it was picked here.
    by: Option<(u64, String)>,
    sent: Option<Sent>,
    /// Why the last tap didn't count.
    problem: Option<String>,
    /// The step and phase shown, and since when.
    place: Option<Place>,
    since: Option<Instant>,
    /// The steps' column has to scroll to the step.
    scroll: bool,
    /// An offer answered with "Not now", and the run it was for.
    declined: Option<(String, Option<u64>)>,
    /// Requests sent, to number them.
    count: u32,
    /// Requests to send at the end of the frame.
    outbox: Vec<Map<String, Json>>,
    keys: Vec<Typing>,
    /// This is the checklists' own window.
    own_window: bool,
    /// How much room the step took last frame below its widgets (points).
    below: f32,
    /// The corner button to show it elsewhere was tapped.
    pub(super) move_to: Option<Home>,
    /// The step's page to open in the main window: its button was tapped.
    pub(super) open_page: Option<String>,
    /// The runs saved on this computer.
    pub(super) runs: Runs,
    /// Those runs are shown in place of the robot's lists.
    past: Option<Past>,
    /// Where the last web page was saved, or why it wasn't.
    web_page: Option<Result<String, String>>,
}

/// Draws a step's widgets in an area of the screen, at a scale that fills it.
type DrawWidgets<'a> = dyn Fn(&egui::Ui, Rect, f32, &[WidgetContainer]) + 'a;

/// What the screen needs to know about the rest of the window this frame.
struct Surroundings<'a> {
    connected: bool,
    /// Where the robot is.
    address: &'a str,
    enabled: bool,
    /// The step's live topics: a short name and the value.
    live: Vec<(String, String)>,
    draw: &'a DrawWidgets<'a>,
}

impl Checklists {
    /// Before anything is drawn: while the screen is open, take what's typed
    /// for its own boxes, and Space and Enter so they can't press a button.
    fn take_keys(&mut self, ctx: &egui::Context) {
        self.keys.clear();
        // A text box elsewhere (the Settings window's, the tree's filter)
        // still gets its keys.
        if !self.open || ctx.text_edit_focused() {
            return;
        }
        let keys = &mut self.keys;
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::Text(text) => {
                    keys.push(Typing::Text(text.clone()));
                    false
                }
                Event::Key { key, pressed, .. } => {
                    if *key == Key::Backspace && *pressed {
                        keys.push(Typing::Backspace);
                    }
                    !matches!(key, Key::Space | Key::Enter)
                }
                _ => true,
            });
        });
    }

    /// Take in what changed on the board since the last frame.
    fn update(&mut self, now: Instant) {
        let state = &self.board.now.state;
        state.going_id().clone_into(&mut self.runs.going);
        let place = Place {
            run: state.run,
            path: state.path.clone(),
            step: state.step.clone(),
            tries: state.tries,
            phase: state.phase,
        };
        if self.place.as_ref() != Some(&place) {
            let same_step = self.place.as_ref().is_some_and(|p| {
                (p.run, &p.path, &p.step) == (place.run, &place.path, &place.step)
            });
            if !same_step {
                self.value = Entry::default();
                self.scroll = true;
            }
            // A pop-up about a step goes with it, but not while the robot's
            // check of the same try is only moving along.
            let open = |p: &Place| matches!(p.phase, Phase::Waiting | Phase::Judging);
            let same_try = same_step
                && self
                    .place
                    .as_ref()
                    .is_some_and(|p| p.tries == place.tries && open(p) && open(&place));
            let ending = self.popup == Some(Popup::End) && state.going();
            if !same_try && !ending {
                self.popup = None;
            }
            self.problem = None;
            // Old runs make way for a step to do.
            if state.going() {
                self.past = None;
                self.about = None;
            }
            self.web_page = None;
            self.place = Some(place);
            self.since = Some(now);
        }
        if state.going() {
            self.watched = state.run;
            self.showing = None;
            self.chosen = None;
        } else if state.run.is_some() && self.watched == state.run {
            self.showing = self.watched.take();
        } else if self.showing != state.run {
            self.showing = None;
        }
        if let Some(sent) = &self.sent {
            let answer = self.board.now.answered.as_ref().filter(|a| a.id == sent.id);
            if let Some(answer) = answer {
                self.problem = answer.refused.clone();
                self.sent = None;
            } else if now.duration_since(sent.at) >= ANSWER_WAIT {
                self.problem = Some("raptaboard's main window didn't answer. Try again.".into());
                self.sent = None;
            }
        }
    }

    /// Whether a tap counts at `now`: the last one answered, and the step on
    /// the screen long enough to have been read.
    fn ready(&self, now: Instant) -> bool {
        self.sent.is_none() && self.since.is_none_or(|t| now.duration_since(t) >= SETTLE)
    }

    fn send(&mut self, request: Map<String, Json>) {
        self.popup = None;
        self.problem = None;
        self.typed = Entry::default();
        self.outbox.push(request);
    }

    /// Send `action` for the step the run is at.
    fn act(&mut self, action: &str) {
        self.send(self.board.now.state.request(action));
    }

    /// The step to do has changed hands, if someone was picked here. Left
    /// out otherwise: the run knows who began.
    fn signed(&self, mut request: Map<String, Json>) -> Map<String, Json> {
        if let Some((run, by)) = &self.by
            && Some(*run) == self.board.now.state.run
            && request["action"] != "begin"
            && !by.is_empty()
        {
            request.insert("by".into(), json!(by));
        }
        request
    }

    /// Who starts the next run: the name picked, or the last one used.
    fn starter(&self) -> String {
        let last = || self.board.now.names.first().cloned();
        self.name.clone().or_else(last).unwrap_or_default()
    }

    /// Who is doing the run that's going on.
    fn doer(&self) -> String {
        let state = &self.board.now.state;
        match &self.by {
            Some((run, by)) if Some(*run) == state.run => by.clone(),
            _ => state.by.clone(),
        }
    }

    /// Show the runs saved on this computer.
    pub(super) fn open_past(&mut self) {
        let (runs, older) = self.runs.saved();
        self.web_page = None;
        self.past = Some(Past {
            runs,
            older,
            ..Past::default()
        });
    }

    /// Show the start page of the list `id`, unless a run is going on.
    pub(super) fn open_list(&mut self, id: String) {
        self.past = None;
        self.showing = None;
        self.chosen = Some(id);
    }

    /// Whether a tap is on its way, for tests.
    #[cfg(test)]
    pub(super) fn waits_for_answer(&self) -> bool {
        self.sent.is_some()
    }

    // The screen

    fn show(&mut self, ui: &mut egui::Ui, around: &Surroundings, now: Instant) {
        if self.past.is_some() {
            self.past_page(ui);
            return;
        }
        if let Some(topic) = self.robot.unreadable.first() {
            let more = self.robot.unreadable.len() - 1;
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            notice(
                ui,
                colors::RED,
                &format!("Robot code sent something that can't be read: {topic}{more}"),
            );
        }
        let update = match self.robot.format_fit() {
            Some(FormatFit::RobotTooNew) => Some(
                "This robot's checklists need a newer raptaboard. Update raptaboard to use them.",
            ),
            Some(FormatFit::RobotTooOld) => Some(
                "The robot's code has a raptaboard library too old for this raptaboard. Update the library in the robot's code to use its checklists.",
            ),
            Some(FormatFit::Fits) | None => None,
        };
        if let Some(update) = update {
            notice(ui, colors::ORANGE, update);
        }
        if self.board.now.state.going() {
            self.run_page(ui, around, now);
        } else if self.showing.is_some() {
            self.results_page(ui);
        } else if let Some(list) = self
            .chosen
            .as_ref()
            .and_then(|id| self.board.lists.all.get(id))
            .cloned()
        {
            self.start_page(ui, &list, around, now);
        } else {
            self.menu_page(ui, around);
        }
        self.popups(ui.ctx(), around, now);
    }

    /// Every list the robot has.
    fn menu_page(&mut self, ui: &mut egui::Ui, around: &Surroundings) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Checklists").size(28.0).strong());
            if self.runs.dir().is_some()
                && ui
                    .add(egui::Button::new("Past runs").min_size(egui::vec2(96.0, 36.0)))
                    .on_hover_text("The runs saved on this computer, and how they went")
                    .clicked()
            {
                self.open_past();
            }
            self.corner_buttons(ui);
        });
        if self.board.lists.all.is_empty() {
            ui.label(RichText::new("The robot has no checklists.").size(18.0));
            return;
        }
        self.source(ui, around, &self.board.code(), "");
        let (whole, parts) = self.board.menu();
        let offered = self.board.offered().map(|l| l.id.clone());
        let (mut picked, mut see) = (None, None);
        let mut group = |ui: &mut egui::Ui, heading: &str, lists: &[&List]| {
            ui.add_space(12.0);
            ui.label(RichText::new(heading).size(18.0).strong());
            for list in lists {
                let steps = from_robot::rows(&self.board.lists.all, &list.id);
                let steps = steps.iter().filter(|r| !r.is_heading()).count();
                ui.horizontal_wrapped(|ui| {
                    let title = RichText::new(list.name()).size(20.0);
                    let button = egui::Button::new(title).min_size(egui::vec2(300.0, 48.0));
                    if ui.add(button).clicked() {
                        picked = Some(list.id.clone());
                    }
                    ui.weak(format!("{steps} step{}", if steps == 1 { "" } else { "s" }));
                    if offered.as_ref() == Some(&list.id) {
                        ui.label(RichText::new("Suggested now").color(colors::ORANGE));
                    }
                });
            }
        };
        let last = self.board.now.state.run.zip(self.board.now.state.result);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for when in [When::Match, When::Day, When::Repair, When::Any] {
                    let lists: Vec<&List> =
                        whole.iter().filter(|l| l.when == when).copied().collect();
                    if !lists.is_empty() {
                        group(ui, when.label(), &lists);
                    }
                }
                if !parts.is_empty() {
                    group(ui, "One part alone", &parts);
                }
                if let Some((run, result)) = last {
                    ui.add_space(20.0);
                    let list = self.board.now.state.path.first();
                    let list = list.and_then(|id| self.board.lists.run.get(id));
                    let list = list.map(List::name).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(format!("Last run: {list},"));
                        ui.label(RichText::new(result.run_label()).color(outcome_color(result)));
                        if ui.button("See the results").clicked() {
                            see = Some(run);
                        }
                    });
                }
            });
        if see.is_some() {
            self.showing = see;
        }
        if picked.is_some() {
            self.chosen = picked;
            self.problem = None;
        }
    }

    /// Where the lists came from: which robot code, and for those kept from
    /// before, when and from which address. `version` is that of the one
    /// picked, if one is.
    fn source(&self, ui: &mut egui::Ui, around: &Surroundings, code: &[&str], version: &str) {
        let kept = self.board.lists.kept.as_ref();
        let (color, status) = match (kept, around.connected) {
            (None, _) => (colors::GREEN, "From the robot now"),
            (Some(_), false) => (colors::ORANGE, "Robot not connected: saved lists"),
            (Some(_), true) => (colors::ORANGE, "No lists from this robot: saved lists"),
        };
        ui.label(RichText::new(status).size(18.0).strong().color(color));
        let small = |text: &str| RichText::new(text).size(16.0);
        egui::Grid::new("checklist_source")
            .num_columns(2)
            .spacing([16.0, 4.0])
            .show(ui, |ui| {
                if !version.is_empty() {
                    ui.label(small("Version").weak());
                    ui.label(small(version));
                    ui.end_row();
                }
                ui.label(small("Code").weak());
                ui.vertical(|ui| {
                    if code.is_empty() {
                        ui.label(small("not known"));
                    }
                    for code in code {
                        let uncommitted = code.contains(from_robot::UNCOMMITTED);
                        let code = small(code);
                        ui.label(if uncommitted {
                            code.color(colors::ORANGE)
                        } else {
                            code
                        });
                    }
                });
                ui.end_row();
                if let Some(kept) = kept {
                    ui.label(small("Saved").weak());
                    ui.label(small(&kept.when));
                    ui.end_row();
                }
                let address = kept.map_or(around.address, |k| &k.address);
                if !address.is_empty() {
                    ui.label(small("Address").weak());
                    let here = matches!(address, "127.0.0.1" | "localhost");
                    let note = if here { " (this computer)" } else { "" };
                    ui.label(small(&format!("{address}{note}")));
                    ui.end_row();
                }
            });
    }

    /// A list before it starts: what it's for, and who is doing it.
    fn start_page(&mut self, ui: &mut egui::Ui, list: &List, around: &Surroundings, now: Instant) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(list.name()).size(28.0).strong());
            self.corner_buttons(ui);
        });
        let steps = from_robot::rows(&self.board.lists.all, &list.id);
        let steps = steps.iter().filter(|r| !r.is_heading()).count();
        ui.weak(format!("{steps} step{}", if steps == 1 { "" } else { "s" }));
        if !list.text.is_empty() {
            ui.label(RichText::new(&list.text).size(18.0).strong());
        }
        ui.add_space(8.0);
        let code = Some(&*list.code).filter(|c| !c.is_empty());
        let version = checklist_report::versions(&self.board.lists.all, &list.id);
        self.source(ui, around, code.as_slice(), &version);
        ui.add_space(16.0);
        ui.label(RichText::new("Who is doing it?").size(18.0));
        let who = self.starter();
        ui.horizontal_wrapped(|ui| {
            let mut names = self.board.now.names.clone();
            if !who.is_empty() && !names.contains(&who) {
                names.insert(0, who.clone());
            }
            for name in names.iter().take(8) {
                if ui.add(big(name).selected(*name == who)).clicked() {
                    self.name = Some(name.clone());
                }
            }
            if ui.add(big("Someone else…")).clicked() {
                self.typed = Entry::default();
                self.popup = Some(Popup::Name { back: None });
            }
            if ui.add(big("No name").selected(who.is_empty())).clicked() {
                self.name = Some(String::new());
            }
        });
        ui.add_space(16.0);
        ui.label(RichText::new("What is it for?").size(18.0));
        ui.horizontal_wrapped(|ui| {
            for (which, label) in [
                (About::Event, "Event"),
                (About::Match, "Match"),
                (About::Notes, "Notes"),
            ] {
                let now = self.about(which).to_owned();
                let text = match now.is_empty() {
                    true => format!("{label}…"),
                    false => format!("{label}: {now}"),
                };
                if ui.add(big(&text).selected(!now.is_empty())).clicked() {
                    self.typed = Entry {
                        text: now,
                        shift: false,
                    };
                    self.popup = Some(Popup::About(which));
                }
            }
        });
        ui.add_space(20.0);
        if around.enabled {
            notice(
                ui,
                colors::ORANGE,
                "The robot is enabled. Disable it to start a checklist.",
            );
        }
        self.show_problem(ui);
        ui.horizontal(|ui| {
            let can = self.ready(now) && !around.enabled;
            if ui
                .add_enabled(can, colored("Start", colors::GREEN))
                .clicked()
            {
                let about = self.about.clone();
                let about = about.unwrap_or_else(|| self.board.now.about.clone());
                let mut request = Map::new();
                request.insert("action".into(), json!("begin"));
                request.insert("list".into(), json!(list.id));
                request.insert("by".into(), json!(who));
                request.insert("about".into(), json!(about));
                self.by = None;
                self.send(request);
            }
            if ui.add(big("Other lists")).clicked() {
                self.chosen = None;
                self.problem = None;
            }
        });
    }

    /// What's said about the next run.
    fn about(&mut self, which: About) -> &mut String {
        let about = self
            .about
            .get_or_insert_with(|| self.board.now.about.clone());
        match which {
            About::Event => &mut about.event,
            About::Match => &mut about.match_name,
            About::Notes => &mut about.notes,
        }
    }

    // Pop-ups

    fn show_problem(&self, ui: &mut egui::Ui) {
        if let Some(problem) = &self.problem {
            notice(ui, colors::ORANGE, problem);
        }
    }
    /// Top right: close the screen, and show it in the other window.
    fn corner_buttons(&mut self, ui: &mut egui::Ui) {
        let corner = ui.max_rect().right_top();
        let at = |from: f32, width: f32| {
            egui::Rect::from_min_size(corner - egui::vec2(from, 0.0), egui::vec2(width, 32.0))
        };
        let close = ui.put(
            at(40.0, 40.0),
            egui::Button::new(RichText::new("×").size(22.0)),
        );
        let (hint, home, label, what) = if self.own_window {
            (
                "Close this window. A run going on stays, as long as raptaboard is open.",
                Home::Main,
                "Main window",
                "Show the checklists in the main window, in place of the tab",
            )
        } else {
            (
                "Back to the tab. A run going on stays, as long as raptaboard is open.",
                Home::Window,
                "Own window",
                "Show the checklists in a window of their own, beside the dashboard",
            )
        };
        if close.on_hover_text(hint).clicked() {
            self.open = false;
            self.past = None;
        }
        let other = ui.put(at(CORNER - 8.0, CORNER - 56.0), egui::Button::new(label));
        if other.on_hover_text(what).clicked() {
            self.move_to = Some(home);
        }
    }
}

fn outcome_color(result: Outcome) -> Color32 {
    match result {
        Outcome::Pass => colors::GREEN,
        Outcome::Fail => colors::RED,
        Outcome::Skip => colors::AMBER,
        Outcome::Stopped => colors::ORANGE,
    }
}

/// A step's mark, drawn rather than written so every computer shows it: a
/// tick, a cross, a bar for skipped, a square for stopped, or an empty ring.
/// The step to do has a blue dot.
fn mark(ui: &mut egui::Ui, result: Option<Outcome>, current: bool) {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
    let c = rect.center();
    let painter = ui.painter();
    let line = |a: [f32; 2], b: [f32; 2]| {
        let at = |[x, y]: [f32; 2]| c + egui::vec2(x, y);
        painter.line_segment([at(a), at(b)], egui::Stroke::new(2.5, Color32::BLACK));
    };
    if current {
        painter.circle_filled(c, 8.0, colors::BLUE);
        painter.circle_filled(c, 3.0, Color32::WHITE);
    } else if let Some(result) = result {
        painter.circle_filled(c, 8.0, outcome_color(result));
        match result {
            Outcome::Pass => {
                line([-4.0, 0.0], [-1.0, 3.5]);
                line([-1.0, 3.5], [4.5, -3.0]);
            }
            Outcome::Fail => {
                line([-3.5, -3.5], [3.5, 3.5]);
                line([-3.5, 3.5], [3.5, -3.5]);
            }
            Outcome::Skip => line([-4.0, 0.0], [4.0, 0.0]),
            Outcome::Stopped => {
                let square = egui::Rect::from_center_size(c, egui::Vec2::splat(6.0));
                painter.rect_filled(square, 0.0, Color32::BLACK);
            }
        }
    } else {
        painter.circle_stroke(c, 7.0, egui::Stroke::new(1.5, colors::GREY));
    }
    response.on_hover_text(match (current, result) {
        (true, _) => "The step to do now",
        (_, Some(result)) => result.label(),
        _ => "Not done yet",
    });
}

/// A button large enough for a thumb.
fn big(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).size(18.0)).min_size(egui::vec2(96.0, 44.0))
}

/// One of the main answers: larger, and filled.
fn colored(text: &str, color: Color32) -> egui::Button<'static> {
    let text = RichText::new(text)
        .size(22.0)
        .strong()
        .color(Color32::BLACK);
    egui::Button::new(text)
        .fill(color)
        .min_size(egui::vec2(150.0, 60.0))
}

/// A line of text in a box with a colored edge.
fn notice(ui: &mut egui::Ui, color: Color32, text: &str) {
    egui::Frame::group(ui.style())
        .stroke(egui::Stroke::new(2.0, color))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(20.0).strong()).wrap());
        });
    ui.add_space(4.0);
}

impl DashboardApp {
    /// At the start of a frame, before anything reads the keyboard.
    pub(super) fn checklist_keys(&mut self, ctx: &egui::Context) {
        self.checklists.take_keys(ctx);
    }

    /// Take in what robot code published, and draw soon enough to follow it.
    pub(super) fn follow_checklists(
        &mut self,
        ctx: &egui::Context,
        values: &HashMap<&str, &Value>,
        now: Instant,
    ) {
        let own_window = self.is_checklist_window();
        let connected = self.nt_connected();
        let address = self.server_host.clone().unwrap_or_default();
        let screen = &mut self.checklists;
        screen.robot.update(values);
        if !own_window {
            let (board, runs) = (&mut screen.board, &mut screen.runs);
            let robot = &screen.robot;
            screen
                .desk
                .follow(board, runs, robot, connected, &address, Local::now());
        }
        screen.update(now);
        if screen.open || screen.desk.waits_for_robot() {
            ctx.request_repaint_after(REDRAW);
        }
        if !own_window {
            self.tell_robot(connected);
            let past = self.checklists.past.is_some();
            self.checklists.open &= past || self.has_checklists();
        }
    }

    /// Give the robot the run, when it changed or the robot is back.
    fn tell_robot(&mut self, connected: bool) {
        if !connected {
            self.checklists.told = None;
            // Or the next robot code would get it before its lists are checked.
            self.nt.unpublish(RUN_TOPIC);
        }
        let run = self.checklists.desk.for_robot();
        if run.is_none() || run == self.checklists.told {
            return;
        }
        let value = Value::String(run.clone().unwrap_or_default());
        if self
            .nt
            .write_or_publish(RUN_TOPIC, value, NtType::Json)
            .is_ok()
        {
            self.checklists.told = run;
        }
    }

    /// Whether there are checklists: the robot's, or those kept from it.
    pub(super) fn has_checklists(&self) -> bool {
        let screen = &self.checklists;
        screen.robot.format.is_some()
            || !screen.board.lists.all.is_empty()
            || screen.board.now.state.run.is_some()
    }

    /// The top bar's button, there only if robot code has checklists. While a
    /// run is going on it says how far it is.
    pub(super) fn checklist_button(&mut self, ui: &mut egui::Ui) {
        // A robot with only pages or menus has no checklists to open.
        let robot = &self.checklists.robot;
        if !self.has_checklists()
            || (self.checklists.board.lists.all.is_empty()
                && !(robot.pages.is_empty() && robot.bar.is_empty()))
        {
            return;
        }
        let screen = &self.checklists;
        let text = match screen.board.progress() {
            Some((at, of)) if screen.board.now.state.going() => {
                RichText::new(format!("Checklist {at}/{of}")).strong()
            }
            _ => RichText::new("Checklists"),
        };
        let shown = screen.open || self.checklist_window.is_open();
        let button = ui
            .add(egui::Button::new(text).selected(shown))
            .on_hover_text("The robot's checklists. Right-click for where they open");
        let mut own = self.checklist_window.own;
        button.context_menu(|ui| {
            if ui.checkbox(&mut own, "In a window of their own").changed() {
                ui.close();
            }
        });
        let ctx = ui.ctx().clone();
        if own != self.checklist_window.own {
            self.move_checklists(&ctx, if own { Home::Window } else { Home::Main });
        } else if button.clicked() {
            if self.checklists.open {
                self.checklists.open = false;
            } else {
                self.open_checklists(&ctx, None);
            }
        }
    }

    /// The robot's checklist topics, and the step's own while the screen is
    /// open.
    pub(super) fn checklist_topics(&self, topics: &[Topic]) -> Vec<String> {
        let ours = topics.iter().filter(|t| FromRobot::wants(&t.name));
        let mut wanted: Vec<String> = ours.map(|t| t.name.to_string()).collect();
        // Asked for before the robot has them, so they come at once when it's
        // back, also while this window is hidden and asks for nothing new.
        for name in [FORMAT_TOPIC, STEP_TOPIC, OFFER_TOPIC] {
            if !wanted.iter().any(|w| w == name) {
                wanted.push(name.to_owned());
            }
        }
        wanted.extend(self.robot_bar_topics());
        if self.checklists.open
            && let Some((_, step)) = self.checklists.board.step()
        {
            wanted.extend(step.live.iter().cloned());
        }
        wanted
    }

    /// The widgets of the step on the screen, while it's open.
    pub(super) fn step_widgets(&self) -> &[WidgetContainer] {
        let board = &self.checklists.board;
        match board.step() {
            Some((_, step)) if self.checklists.open && board.now.state.going() => &step.widgets,
            _ => &[],
        }
    }

    /// Draw the screen, and do what was tapped.
    pub(super) fn checklist_screen(
        &mut self,
        ui: &mut egui::Ui,
        topics: &[Topic],
        values: &HashMap<&str, &Value>,
        now: Instant,
    ) {
        let live = match self.checklists.board.step() {
            Some((_, step)) => step
                .live
                .iter()
                .map(|name| (short_name(name).to_owned(), self.live_text(name, topics)))
                .collect(),
            None => Vec::new(),
        };
        let connected = self.nt_connected();
        let address = self.server_host.clone().unwrap_or_default();
        self.checklists.own_window = self.is_checklist_window();
        // The step's widgets are drawn as the grid's are, but only to look
        // at: what they'd send or play is dropped, and only those whose input
        // changes nothing but the view (a graph's pause) take any.
        let sampler = RefCell::new(std::mem::take(&mut self.sampler));
        let shown = WidgetValues::new(&sampler, values, self.nt.structs(), self.nt.units(), now);
        let effects = RefCell::new(Vec::new());
        let frame = widgets::Frame {
            traces: &self.traces,
            now_us: self.nt.client().map_or(0, |c| c.now_us()),
            others: values,
            connected,
            effects: &effects,
            structs: self.nt.structs(),
            units: self.nt.units(),
        };
        let state = &self.checklists.board.now.state;
        // A graph paused on one try is live again on the next.
        let try_ = (state.run, state.tries);
        let key = egui::Id::unique(("checklist_widgets", &state.path, &state.step, try_));
        let draw = |ui: &egui::Ui, area: Rect, scale: f32, step: &[WidgetContainer]| {
            let mapping = Mapping {
                origin: area.min,
                scale,
            };
            let place = widgets::Place {
                locked: true,
                ..Default::default()
            };
            for interactive in [false, true] {
                let these = step.iter().enumerate();
                let these = these.filter(|(_, w)| widgets::only_changes_view(w) == interactive);
                group::show_scaled(
                    ui,
                    area.intersect(ui.clip_rect()),
                    &mapping,
                    these.map(|(i, w)| (i, Cow::Borrowed(w))),
                    egui::Id::unique(("checklist_widget_layer", interactive)),
                    ui.layer_id(),
                    key.with(interactive),
                    interactive,
                    group::Arrange::No,
                    &|w| shown.of(w),
                    &frame,
                    place,
                );
            }
        };
        let around = Surroundings {
            connected,
            address: &address,
            enabled: self.robot.enabled(),
            live,
            draw: &draw,
        };
        self.checklists.show(ui, &around, now);
        self.sampler = sampler.into_inner();
        for request in std::mem::take(&mut self.checklists.outbox) {
            let mut request = self.checklists.signed(request);
            self.checklists.count += 1;
            // Different from every other, also from a window's that was closed.
            let id = format!(
                "{:x}-{}",
                Local::now().timestamp_millis(),
                self.checklists.count
            );
            request.insert("id".into(), json!(id));
            self.checklists.sent = Some(Sent { id, at: now });
            if self.is_checklist_window() {
                self.tell_main(&FromWindow::Checklist { request });
            } else {
                self.checklist_request(&request);
                self.checklists.update(now);
            }
        }
    }

    /// The main window's: do what was tapped here or in the checklists' own
    /// window.
    pub(super) fn checklist_request(&mut self, request: &Map<String, Json>) {
        let screen = &mut self.checklists;
        let (board, runs) = (&mut screen.board, &mut screen.runs);
        screen.desk.act(board, runs, request, Local::now());
        self.tell_robot(self.nt_connected());
    }

    /// A live topic's value in words, with its unit.
    fn live_text(&self, name: &str, topics: &[Topic]) -> String {
        let Some(topic) = topics.iter().find(|t| *t.name == *name) else {
            return "not published".into();
        };
        let Some(value) = &topic.value else {
            return "…".into();
        };
        let text = match (&value.value, self.nt.structs()) {
            (Value::Raw(bytes), Some(db)) => {
                match structs::decode(db, &topic.ty.to_string(), bytes) {
                    Some(structs::Shown::Leaf(text)) => text,
                    Some(structs::Shown::Node { summary, children }) => {
                        let leaf = |(name, shown): &(String, structs::Shown)| match shown {
                            structs::Shown::Leaf(text) => Some(format!("{name} {text}")),
                            structs::Shown::Node { .. } => None,
                        };
                        let parts: Vec<String> = children.iter().filter_map(leaf).collect();
                        if parts.is_empty() {
                            summary
                        } else {
                            parts.join(", ")
                        }
                    }
                    None => crate::tree::format_value(&value.value),
                }
            }
            (Value::String(text), _) => text.clone(),
            (other, _) => crate::tree::format_value(other),
        };
        match self.nt.units().and_then(|units| units.get(name)) {
            Some(unit) => format!("{text} {unit}"),
            None => text,
        }
    }

    /// The notice for a list robot code suggests: only while the robot is
    /// disabled, and gone once it's answered. It never opens the list alone.
    pub(super) fn checklist_offer(&mut self, ctx: &egui::Context) {
        if self.checklists.open || self.robot.enabled() || !self.nt_connected() {
            return;
        }
        let last = self.checklists.board.now.state.run;
        let Some(list) = self.checklists.board.offered() else {
            return;
        };
        let (id, title) = (list.id.clone(), list.title.clone());
        if self.checklists.declined == Some((id.clone(), last)) {
            return;
        }
        egui::Area::new(egui::Id::unique("checklist_offer"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -16.0])
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .stroke(egui::Stroke::new(2.0, colors::BLUE))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format!("Checklist: {title}?")).size(20.0));
                        ui.horizontal(|ui| {
                            if ui.add(big("Open it")).clicked() {
                                // Answered: its window has it now.
                                if self.checklist_window.own {
                                    self.checklists.declined = Some((id.clone(), last));
                                }
                                self.open_checklists(ctx, Some(id.clone()));
                            }
                            if ui.add(big("Not now")).clicked() {
                                self.checklists.declined = Some((id.clone(), last));
                            }
                        });
                    });
            });
    }
}

/// A topic's last two parts, enough to tell what it is.
fn short_name(topic: &str) -> &str {
    let mut slashes = topic.rmatch_indices('/').skip(1);
    slashes.next().map_or(topic, |(at, _)| &topic[at + 1..])
}
