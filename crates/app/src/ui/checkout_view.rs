//! The checklist screen: shows a checkout checklist one step at a time
//! ([`Board`]), and asks for what the operator taps (`docs/checklists.md`).
//! It's in a window of its own (`ui/checkout_window.rs`) or in place of the
//! grid.
//!
//! The main window keeps the run ([`crate::checkout_desk`]), so this works
//! the same in both: a tap makes a request, and the screen moves on only when
//! the board does. Everything works by tapping: the
//! Driver Station uses Space and Enter even while this window is in front
//! (Space is the e-stop), so those two never press a button here, and words
//! are typed on keys on the screen.
//!
//! Written by Claude.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Local;
use eframe::egui::{self, Color32, Event, Key, Rect, RichText, Vec2};
use nt4::{NtType, Topic, Value};
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json, json};

use super::DashboardApp;
use crate::binding::WidgetValues;
use crate::checkout_desk::Desk;
use crate::checkout_runs::{Runs, SavedRun};
use crate::types::checkout::{
    self, About as RunAbout, Board, Checkout, ControllerButton, FORMAT, FORMAT_TOPIC, Kind, List,
    OFFER_TOPIC, Outcome, Phase, RUN_TOPIC, STEP_TOPIC, Step, When,
};
use crate::types::checkout_report::{self, Report};
use crate::types::hid::Input;
use crate::types::structs;
use crate::widgets;
use crate::widgets::builtin::controller;
use crate::widgets::group::{self, Mapping};
use crate::widgets::shared::colors;
use crate::window_link::FromWindow;

/// How often the robot's checklist topics are asked for (seconds).
pub(super) const PERIOD_S: f64 = 0.05;
/// How often the screen is drawn while it's open, for the robot's messages.
/// The size of a `run` step's picture of the controller, points.
const BUTTON_PICTURE: Vec2 = egui::vec2(224.0, 140.0);
const REDRAW: Duration = Duration::from_millis(50);
/// How long after the step changes a tap counts: the second tap of a
/// double-tap must not answer the next step, which the reader hasn't seen.
const SETTLE: Duration = Duration::from_millis(400);
/// How long the main window has to answer a tap in the checklists' own before
/// that says it didn't.
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// The most letters in a name, as in the format's schema.
const NAME_LENGTH: usize = 64;
/// The most letters in a reason to skip.
const REASON_LENGTH: usize = 80;
/// The most letters in a note or an entered text.
const TEXT_LENGTH: usize = 200;
/// The steps' column, and the narrowest window it's shown in (points).
const COLUMN: f32 = 320.0;
const COLUMN_FROM: f32 = 760.0;
/// Room for the buttons in the screen's top right corner (points).
const CORNER: f32 = 168.0;
/// The most lines under a past run about what didn't pass.
const MOST_REASONS: usize = 4;
/// How small a step's widgets are drawn to keep its buttons on the screen,
/// of their full size (a cell is 128 points). Past that the step scrolls.
const LEAST_SCALE: f32 = 0.4;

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
    pub(super) robot: Checkout,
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
        let other = self.robot.format.filter(|f| *f != FORMAT);
        if let Some(theirs) = other {
            let which = match theirs > FORMAT {
                true => "This robot's checklists need a newer raptaboard.",
                false => {
                    "The robot's code has an older raptaboard_robot library than this raptaboard needs. Update it to use its checklists."
                }
            };
            notice(ui, colors::ORANGE, which);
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
                let steps = checkout::rows(&self.board.lists.all, &list.id);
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
        egui::Grid::new("checkout_source")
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
                        let uncommitted = code.contains(checkout::UNCOMMITTED);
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
        let steps = checkout::rows(&self.board.lists.all, &list.id);
        let steps = steps.iter().filter(|r| !r.is_heading()).count();
        ui.weak(format!("{steps} step{}", if steps == 1 { "" } else { "s" }));
        if !list.text.is_empty() {
            ui.label(RichText::new(&list.text).size(18.0).strong());
        }
        ui.add_space(8.0);
        let code = Some(&*list.code).filter(|c| !c.is_empty());
        let version = checkout_report::versions(&self.board.lists.all, &list.id);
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

    /// Type the event, the match or the notes. Saving nothing clears it.
    fn about_popup(&mut self, ui: &mut egui::Ui, around: &Surroundings, which: About) {
        let (heading, hint, most) = match which {
            About::Event => (
                "Which event?",
                "Kept for the next runs, until you change it.",
                NAME_LENGTH,
            ),
            About::Match => (
                "Which match?",
                "Such as Q42. Kept for the next runs, until you change it.",
                NAME_LENGTH,
            ),
            About::Notes => (
                "Notes about this run",
                "Such as why it's done. Only for this run.",
                TEXT_LENGTH,
            ),
        };
        ui.heading(heading);
        ui.weak(hint);
        self.typing(ui, around, most);
        ui.horizontal(|ui| {
            if ui.add(colored("Save", colors::GREEN)).clicked() {
                *self.about(which) = self.typed.text.trim().to_owned();
                self.popup = None;
            }
            if ui.add(big("Cancel")).clicked() {
                self.popup = None;
            }
        });
    }

    /// The run going on: its steps at the side, and the one to do.
    fn run_page(&mut self, ui: &mut egui::Ui, around: &Surroundings, now: Instant) {
        let top = self
            .board
            .now
            .state
            .path
            .first()
            .cloned()
            .unwrap_or_default();
        ui.horizontal(|ui| {
            let names: Vec<String> = self
                .board
                .now
                .state
                .path
                .iter()
                .map(|id| self.board.title(id))
                .collect();
            ui.label(RichText::new(names.join(" > ")).size(20.0).strong());
            if let Some((at, of)) = self.board.progress() {
                ui.label(RichText::new(format!("Step {at} of {of}")).size(16.0));
            }
            let doer = self.doer();
            if !doer.is_empty() {
                ui.weak(format!("by {doer}"));
            }
            self.corner_buttons(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(CORNER);
                if ui.button(RichText::new("End run…").size(16.0)).clicked() {
                    self.popup = Some(Popup::End);
                }
            });
        });
        ui.separator();
        if ui.available_width() >= COLUMN_FROM {
            let scroll = std::mem::take(&mut self.scroll);
            egui::Panel::left("checkout_steps")
                .resizable(false)
                .exact_size(COLUMN)
                .show(ui, |ui| self.steps_column(ui, &top, scroll));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.step_card(ui, around, now));
        });
    }

    /// Every step of the run, with how each went.
    fn steps_column(&self, ui: &mut egui::Ui, top: &str, scroll: bool) {
        let state = &self.board.now.state;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for row in checkout::rows(&self.board.lists.run, top) {
                    let current = row.path == state.path && row.step.id == state.step;
                    let last = state.last(&row.path, &row.step.id).map(|r| r.result);
                    let line = ui
                        .horizontal(|ui| {
                            ui.add_space(16.0 * (row.path.len() - 1) as f32);
                            mark(ui, last, current);
                            let mut text = RichText::new(&row.step.title).size(15.0);
                            if current || row.is_heading() {
                                text = text.strong();
                            } else if last.is_some() {
                                text = text.weak();
                            }
                            ui.add(egui::Label::new(text).wrap().selectable(false));
                        })
                        .response;
                    if current && scroll {
                        line.scroll_to_me(Some(egui::Align::Center));
                    }
                }
            });
    }

    /// The step to do now: what to do, what the robot says, and the answers.
    fn step_card(&mut self, ui: &mut egui::Ui, around: &Surroundings, now: Instant) {
        let phase = self.board.now.state.phase;
        let message = self.board.now.state.message.clone();
        let step = match self.board.step() {
            Some((_, step)) => step.clone(),
            // The robot is at a step it didn't publish: show what's known.
            None => Step {
                title: self.board.now.state.step.clone(),
                ..Step::default()
            },
        };
        ui.add(egui::Label::new(RichText::new(&step.title).size(30.0).strong()).wrap());
        // In front of a list: what it's for, and what's in it.
        let list = self.board.next_list().cloned();
        let text = match &list {
            Some(list) if step.text.is_empty() => &list.text,
            _ => &step.text,
        };
        if !text.is_empty() {
            ui.add(egui::Label::new(RichText::new(text).size(18.0).strong()).wrap());
        }
        if let Some(list) = &list {
            ui.add_space(8.0);
            for inside in &list.steps {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("• {}", inside.title)).size(16.0));
                });
            }
        }
        if self.board.now.state.tries > 1 {
            ui.weak(format!("Try {}", self.board.now.state.tries));
        }
        if !around.live.is_empty() {
            ui.add_space(8.0);
            egui::Grid::new("checkout_live")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for (name, value) in &around.live {
                        ui.label(RichText::new(name).size(16.0));
                        ui.label(RichText::new(value).size(20.0).strong());
                        ui.end_row();
                    }
                });
        }
        // Asks the robot nothing, so it can always be tapped.
        if let Some(page) = self.board.page(&self.robot.pages) {
            ui.add_space(8.0);
            let button = ui
                .add(big(&format!("Open page: {}", page.title)))
                .on_hover_text("Shows the robot's page for this step in the main window");
            if button.clicked() {
                self.open_page = Some(page.id.clone());
            }
        }
        let widgets_end = self.widget_area(ui, &step, around);
        ui.add_space(12.0);
        match (phase, step.kind) {
            (Phase::Failed, _) => {
                let why = if message.is_empty() {
                    "Failed".to_owned()
                } else {
                    format!("Failed: {message}")
                };
                notice(ui, colors::RED, &why);
            }
            // It passed, and waits for the operator to have looked.
            (Phase::Judging, _) if self.passed(&step) => {
                let what = if message.is_empty() {
                    "Passed".to_owned()
                } else {
                    format!("Passed: {message}")
                };
                notice(ui, colors::GREEN, &what);
            }
            (Phase::Judging, _) => {
                if !message.is_empty() {
                    notice(ui, colors::BLUE, &message);
                }
                ui.add(egui::Label::new(RichText::new(&step.ask).size(24.0).strong()).wrap());
            }
            (Phase::Waiting, Kind::Watch) => {
                let text = if message.is_empty() {
                    "The robot is watching for it."
                } else {
                    &message
                };
                notice(ui, colors::BLUE, text);
            }
            // The robot is off, or not connected.
            (Phase::Blocked, Kind::Watch) => notice(ui, colors::ORANGE, &message),
            (Phase::Blocked | Phase::Ready | Phase::Running, Kind::Run)
                if step.controller.is_some() =>
            {
                let color = match phase {
                    Phase::Blocked => colors::ORANGE,
                    Phase::Running => colors::GREEN,
                    _ => colors::BLUE,
                };
                notice(ui, color, &message);
                // Once it runs, the step's widgets are what to look at, and
                // they get the picture's room.
                let running = phase == Phase::Running;
                if let Some(button) = &step.controller
                    && !(running && !step.widgets.is_empty())
                {
                    button_picture(ui, button, running);
                }
            }
            (_, Kind::Other | Kind::Run) | (Phase::Other, _) => notice(
                ui,
                colors::ORANGE,
                "This raptaboard can't do this kind of step yet. Skip it, or update raptaboard.",
            ),
            _ if !message.is_empty() => notice(ui, colors::BLUE, &message),
            _ => {}
        }
        self.show_problem(ui);
        ui.add_space(8.0);
        let ready = self.ready(now);
        if phase == Phase::Waiting && step.kind == Kind::Enter {
            self.enter_box(ui, &step, around, ready);
        }
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal_wrapped(|ui| self.answers(ui, phase, &step));
            ui.add_space(24.0);
            ui.horizontal_wrapped(|ui| self.side_actions(ui, phase));
        });
        if let Some(end) = widgets_end {
            let below = ui.min_rect().bottom() - end;
            if (below - self.below).abs() > 1.0 {
                self.below = below;
                ui.ctx().request_repaint();
            }
        }
    }

    /// The step's widgets, as large as fits with the buttons still on the
    /// screen. Returns where they end, if it has any.
    fn widget_area(&self, ui: &mut egui::Ui, step: &Step, around: &Surroundings) -> Option<f32> {
        let size = step.widgets.iter().fold(Vec2::ZERO, |size, w| {
            let end = Vec2::new(
                (w.rect.x + w.rect.width) as f32,
                (w.rect.y + w.rect.height) as f32,
            );
            size.max(end)
        });
        if size == Vec2::ZERO {
            return None;
        }
        ui.add_space(8.0);
        // What the step takes above them, and took below them last frame.
        let above = ui.cursor().top() - ui.min_rect().top();
        let room = ui.clip_rect().height() - above - self.below - 16.0;
        let scale = (room / size.y)
            .clamp(LEAST_SCALE, 1.0)
            .min(ui.available_width() / size.x);
        let (area, _) = ui.allocate_exact_size(size * scale, egui::Sense::hover());
        (around.draw)(ui, area, scale, &step.widgets);
        Some(area.bottom())
    }

    /// Whether what's being judged only waits for Next: it never had a
    /// question, or that's answered.
    fn passed(&self, step: &Step) -> bool {
        step.ask.is_empty() || self.board.now.state.passed
    }

    /// The step's main buttons.
    fn answers(&mut self, ui: &mut egui::Ui, phase: Phase, step: &Step) {
        let passed = self.passed(step);
        let mut button = |ui: &mut egui::Ui, text: &str, color: Color32, action: &str| {
            if ui.add(colored(text, color)).clicked() {
                self.act(action);
            }
        };
        match (phase, step.kind) {
            (Phase::Judging, _) if passed => {
                button(ui, "Next", colors::GREEN, "pass");
                button(ui, "It doesn't work", colors::RED, "fail");
                button(ui, "Start over", colors::GREY, "retry");
            }
            (Phase::Judging, _) => {
                button(ui, "Yes", colors::GREEN, "pass");
                button(ui, "No", colors::RED, "fail");
            }
            (Phase::Failed, _) => {
                button(ui, "Try again", colors::BLUE, "retry");
                button(ui, "Go on", colors::GREY, "next");
            }
            (Phase::Waiting, Kind::Confirm) => {
                button(ui, "Pass", colors::GREEN, "pass");
                button(ui, "Fail", colors::RED, "fail");
            }
            (Phase::Waiting, Kind::Watch) => {
                button(ui, "It doesn't work", colors::RED, "fail");
                button(ui, "Start over", colors::GREY, "retry");
            }
            (Phase::Blocked | Phase::Ready | Phase::Running, Kind::Run) => {
                button(ui, "It doesn't work", colors::RED, "fail");
            }
            (Phase::Waiting, Kind::List) => {
                button(ui, "Start", colors::GREEN, "start");
                if ui.add(colored("Skip all of it…", colors::GREY)).clicked() {
                    self.popup = Some(Popup::Skip { list: None });
                }
            }
            _ => {}
        }
    }

    /// The smaller buttons under them: back, skip, a note.
    fn side_actions(&mut self, ui: &mut egui::Ui, phase: Phase) {
        let first = self.board.at_start();
        if ui.add_enabled(!first, big("Back")).clicked() {
            self.act("back");
        }
        let state = &self.board.now.state;
        let done = state.last(&state.path, &state.step).is_some();
        if done && phase != Phase::Failed && phase != Phase::Judging {
            let keep = ui.add(big("Keep the last result"));
            if keep
                .on_hover_text("Go on without doing this step again")
                .clicked()
            {
                self.act("next");
                return;
            }
        }
        // In front of a list: it's skipped above, and has nothing to note.
        if self.board.next_list().is_some() {
            return;
        }
        // A failed step is done, but the rest of its list can be skipped.
        let inside = self.board.now.state.path.len() > 1;
        if (phase != Phase::Failed || inside) && ui.add(big("Skip…")).clicked() {
            let list = (phase == Phase::Failed).then(|| self.board.now.state.path.len() - 1);
            self.popup = Some(Popup::Skip { list });
        }
        if ui.add(big("Add a note…")).clicked() {
            self.typed = Entry::default();
            self.popup = Some(Popup::Note);
        }
    }

    /// What an `enter` step takes: choices, a number or words.
    fn enter_box(&mut self, ui: &mut egui::Ui, step: &Step, around: &Surroundings, ready: bool) {
        let mut entered = None;
        if step.value == "choice" {
            ui.add_enabled_ui(ready, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for choice in &step.choices {
                        if ui.add(big(choice)).clicked() {
                            entered = Some(json!(choice));
                        }
                    }
                });
            });
        } else {
            let number = step.value == "number";
            if number && let Some(range) = range_text(step) {
                ui.label(RichText::new(range).size(16.0));
            }
            let keys = if self.popup.is_none() {
                std::mem::take(&mut self.keys)
            } else {
                Vec::new()
            };
            type_box(ui, &mut self.value, keys, around, number, TEXT_LENGTH);
            let text = self.value.text.trim();
            let value = if number {
                text.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .map(|n| json!(n))
            } else {
                (!text.is_empty()).then(|| json!(text))
            };
            let label = match &value {
                Some(_) if number => format!("Save {text} {}", step.unit),
                _ => "Save".to_owned(),
            };
            let button = colored(label.trim_end(), colors::GREEN);
            ui.horizontal(|ui| {
                if ui.add_enabled(ready && value.is_some(), button).clicked() {
                    entered = value;
                }
            });
        }
        if let Some(value) = entered {
            let mut request = self.board.now.state.request("enter");
            request.insert("value".into(), value);
            self.send(request);
        }
    }

    /// How the run went, with what didn't pass first.
    fn results_page(&mut self, ui: &mut egui::Ui) {
        let report = checkout_report::report(&self.board.lists.run, &self.board.now.state);
        self.report_heading(ui, &report);
        if !report.message.is_empty() {
            ui.label(RichText::new(&report.message).size(18.0));
        }
        let (mut again, mut web) = (false, false);
        ui.horizontal_wrapped(|ui| {
            if ui.add(colored("Done", colors::GREEN)).clicked() {
                self.showing = None;
            }
            again = ui.add(big("Do it again")).clicked();
            web = self.runs.dir().is_some() && ui.add(web_button()).clicked();
        });
        if web {
            let run = self.runs.with_id(&self.board.now.state.id);
            self.open_web_page(ui.ctx(), run.as_ref());
        }
        self.show_web_page(ui);
        if let Some(problem) = &self.board.now.problem {
            notice(ui, colors::ORANGE, problem);
        }
        report_lines(ui, &report);
        if again {
            self.showing = None;
            self.chosen = self.board.now.state.path.first().cloned();
        }
    }

    /// The top of a run's results: its title and how it ended.
    fn report_heading(&mut self, ui: &mut egui::Ui, report: &Report) {
        ui.horizontal(|ui| {
            mark(ui, report.result, false);
            let mut title = RichText::new(format!("{}: {}", report.name, report.ended()))
                .size(28.0)
                .strong();
            if let Some(result) = report.result {
                title = title.color(outcome_color(result));
            }
            ui.label(title);
            self.corner_buttons(ui);
        });
    }

    /// The runs saved on this computer, or the one picked.
    fn past_page(&mut self, ui: &mut egui::Ui) {
        let Some(mut past) = self.past.take() else {
            return;
        };
        let mut back = false;
        if let Some(run) = past.open.and_then(|i| past.runs.get(i)) {
            self.report_heading(ui, &run.report);
            let mut about = with_match(&run.about);
            about += &run.when();
            if !run.report.people.is_empty() {
                about += &format!(", by {}", run.report.people.join(", "));
            }
            about += &format!(", run {}", run.run);
            if !run.robot.is_empty() {
                about += &format!(" at {}", run.robot);
            }
            ui.label(RichText::new(about).size(16.0));
            for (name, value) in run.made_of() {
                ui.label(RichText::new(format!("{name}: {value}")).size(16.0));
            }
            if !run.about.notes.is_empty() {
                ui.label(RichText::new(format!("Notes: {}", run.about.notes)).size(16.0));
            }
            if !run.report.message.is_empty() {
                ui.label(RichText::new(&run.report.message).size(18.0));
            }
            ui.horizontal_wrapped(|ui| {
                back = ui.add(big("Back")).clicked();
                if ui.add(web_button()).clicked() {
                    self.open_web_page(ui.ctx(), Some(run));
                }
            });
            self.show_web_page(ui);
            report_lines(ui, &run.report);
            if back {
                past.open = None;
                self.web_page = None;
            }
            self.past = Some(past);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Past runs").size(28.0).strong());
            self.corner_buttons(ui);
        });
        if past.deleting {
            self.ask_to_delete(ui, &mut past);
        } else {
            ui.horizontal_wrapped(|ui| {
                back = ui.add(big("Back")).clicked();
                if past.runs.is_empty() {
                    return;
                }
                let some = past.ticked.len();
                let which = |all: &str| match some {
                    0 => all.to_owned(),
                    n => format!("{n} ticked"),
                };
                let export = format!("Export {}", which("all"));
                let hint = "One web page with these runs, to sort, filter, print or send";
                if ui.add(big(&export)).on_hover_text(hint).clicked() {
                    self.web_page = Some(open_in_browser(ui.ctx(), self.runs.export(&past.ticked)));
                }
                if ui.add(big(&format!("Delete {}…", which("all")))).clicked() {
                    past.deleting = true;
                    self.web_page = None;
                }
                if some > 0 && ui.add(big("Untick all")).clicked() {
                    past.ticked.clear();
                }
            });
        }
        self.show_web_page(ui);
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if past.runs.is_empty() {
                    ui.label(RichText::new("No runs are saved on this computer yet.").size(18.0));
                }
                for (i, run) in past.runs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        tick_box(ui, &mut past.ticked, run);
                        mark(ui, run.report.result, false);
                        let title = RichText::new(format!("{}, {}", run.report.name, run.when()));
                        let button = egui::Button::new(title.size(18.0));
                        if ui.add(button.min_size(egui::vec2(300.0, 40.0))).clicked() {
                            past.open = Some(i);
                        }
                        let ended = RichText::new(run.report.ended()).size(16.0);
                        ui.label(match run.report.result {
                            Some(result) => ended.color(outcome_color(result)),
                            None => ended,
                        });
                    });
                    let about = with_match(&run.about) + &run.about.notes;
                    let about = about.trim_end_matches(", ");
                    if !about.is_empty() {
                        ui.indent(("about", i), |ui| {
                            ui.label(RichText::new(about).size(15.0));
                        });
                    }
                    // What failed, stopped or was skipped, and why: not all
                    // of it may fit, so the failed ones first.
                    let wrong = run.report.wrong.iter();
                    let mut found: Vec<_> = wrong.filter(|l| l.result.is_some()).collect();
                    found.sort_by_key(|l| match l.result {
                        Some(Outcome::Fail) => 0,
                        Some(Outcome::Stopped) => 1,
                        _ => 2,
                    });
                    ui.indent(("why", i), |ui| {
                        for line in found.iter().take(MOST_REASONS) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&line.place).size(15.0));
                                ui.label(RichText::new(line.text()).size(15.0).weak());
                            });
                        }
                        let more = found.len().saturating_sub(MOST_REASONS);
                        if more > 0 {
                            ui.label(RichText::new(format!("and {more} more")).size(15.0).weak());
                        }
                    });
                    ui.add_space(8.0);
                }
                if past.older > 0 {
                    ui.label(format!("{} older ones are in the folder.", past.older));
                }
                ui.weak("They're files in .raptaboard/checkouts, in your home folder.");
            });
        if !back {
            self.past = Some(past);
        }
    }

    /// In place of the buttons over the past runs: really delete them?
    fn ask_to_delete(&mut self, ui: &mut egui::Ui, past: &mut Past) {
        let what = match past.ticked.len() {
            0 => match past.runs.len() + past.older {
                1 => "the only run".to_owned(),
                n => format!("all {n} runs"),
            },
            1 => "1 run".to_owned(),
            n => format!("{n} runs"),
        };
        ui.label(
            RichText::new(format!("Delete {what} from this computer?"))
                .size(20.0)
                .strong(),
        );
        ui.label(
            "It can't be undone. Their web pages here go too. The robot's own log isn't changed.",
        );
        ui.horizontal(|ui| {
            if ui.add(colored("Delete", colors::RED)).clicked() {
                let done = self.runs.delete(&past.ticked);
                // What's left, also if it stopped halfway.
                let (runs, older) = self.runs.saved();
                *past = Past {
                    runs,
                    older,
                    ..Past::default()
                };
                if let Err(why) = done {
                    self.web_page = Some(Err(format!("Not all of them could be deleted: {why}")));
                }
            }
            if ui.add(big("Keep them")).clicked() {
                past.deleting = false;
            }
        });
    }

    /// Write `run`'s web page and open it in the browser.
    fn open_web_page(&mut self, ctx: &egui::Context, run: Option<&SavedRun>) {
        self.web_page = Some(match run {
            Some(run) => open_in_browser(ctx, run.save_web_page()),
            None => Err("The run isn't saved on this computer yet. Try again in a moment.".into()),
        });
    }

    /// Where the web page is, to find it again or send it.
    fn show_web_page(&self, ui: &mut egui::Ui) {
        match &self.web_page {
            Some(Ok(path)) => {
                ui.label(format!("Opened in your browser. The file is {path}"));
            }
            Some(Err(why)) => notice(ui, colors::ORANGE, why),
            None => {}
        }
    }

    // Pop-ups

    fn popups(&mut self, ctx: &egui::Context, around: &Surroundings, now: Instant) {
        let Some(popup) = self.popup.clone() else {
            return;
        };
        let ready = self.ready(now);
        let modal = egui::Modal::new(egui::Id::unique("checkout_popup")).show(ctx, |ui| {
            ui.set_width(640.0_f32.min(ctx.content_rect().width() - 48.0));
            match popup {
                Popup::Skip { list } => self.skip_popup(ui, list, ready),
                Popup::Reason { list } => {
                    ui.heading("Why is it skipped?");
                    self.typing(ui, around, REASON_LENGTH);
                    self.save_or_back(ui, "Skip", ready, |me, text| me.skip(list, text));
                }
                Popup::Name { back } => {
                    ui.heading("Who is doing it?");
                    if back.is_some() {
                        let names = self.board.now.names.clone();
                        ui.horizontal_wrapped(|ui| {
                            for name in names.iter().take(8) {
                                if ui.add(big(name)).clicked() {
                                    self.set_name(name.clone(), back);
                                }
                            }
                        });
                    }
                    if self.popup == Some(Popup::Name { back }) {
                        self.typing(ui, around, NAME_LENGTH);
                        self.save_or_back(ui, "Use this name", true, |me, text| {
                            me.set_name(text, back);
                        });
                    }
                }
                Popup::Note => {
                    ui.heading("A note about this step");
                    ui.weak("It's kept with the step's result.");
                    self.typing(ui, around, TEXT_LENGTH);
                    self.save_or_back(ui, "Save the note", ready, |me, text| {
                        let mut request = me.board.now.state.request("note");
                        request.insert("note".into(), json!(text));
                        me.send(request);
                    });
                }
                Popup::About(which) => self.about_popup(ui, around, which),
                Popup::End => {
                    ui.heading("End this run?");
                    ui.label("What's done so far stays in the log. The rest isn't checked.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let end = colored("End the run", colors::RED);
                        if ui.add_enabled(ready, end).clicked() {
                            self.act("end");
                        }
                        if ui.add(big("Keep going")).clicked() {
                            self.popup = None;
                        }
                    });
                }
            }
        });
        if modal.should_close() {
            self.popup = None;
        }
    }

    /// Pick a reason to skip the step, or a list the run is in.
    fn skip_popup(&mut self, ui: &mut egui::Ui, list: Option<usize>, ready: bool) {
        ui.heading("Skip");
        let step = self.board.step().map(|(_, s)| s.title.clone());
        let failed = self.board.now.state.phase == Phase::Failed;
        let path = self.board.now.state.path.clone();
        if path.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                if !failed {
                    let which = if self.board.next_list().is_some() {
                        "All of"
                    } else {
                        "Only"
                    };
                    let this = format!("{which} \"{}\"", step.unwrap_or_default());
                    if ui.add(big(&this).selected(list.is_none())).clicked() {
                        self.popup = Some(Popup::Skip { list: None });
                    }
                }
                for depth in (1..path.len()).rev() {
                    let all = format!("The rest of \"{}\"", self.board.title(&path[depth]));
                    if ui.add(big(&all).selected(list == Some(depth))).clicked() {
                        self.popup = Some(Popup::Skip { list: Some(depth) });
                    }
                }
            });
        } else {
            ui.label(RichText::new(step.unwrap_or_default()).size(18.0));
        }
        ui.horizontal(|ui| {
            let doer = self.doer();
            ui.label(if doer.is_empty() {
                "No name".to_owned()
            } else {
                format!("By {doer}")
            });
            if ui.button("Change").clicked() {
                self.typed = Entry::default();
                self.popup = Some(Popup::Name { back: Some(list) });
            }
        });
        ui.separator();
        ui.label(RichText::new("Pick a reason to skip it:").size(18.0));
        let reasons = self.board.skip_reasons().to_vec();
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal_wrapped(|ui| {
                for reason in &reasons {
                    if ui.add(big(reason)).clicked() {
                        self.skip(list, reason.clone());
                    }
                }
                if ui.add(big("Other…")).clicked() {
                    self.typed = Entry::default();
                    self.popup = Some(Popup::Reason { list });
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.add(big("Cancel")).clicked() {
                self.popup = None;
            }
        });
    }

    fn skip(&mut self, list: Option<usize>, reason: String) {
        let request = match list {
            None => Some(self.board.now.state.request("skip")),
            Some(depth) => self.board.now.state.skip_list(&self.board.lists.run, depth),
        };
        match request {
            Some(mut request) => {
                request.insert("reason".into(), json!(reason));
                self.send(request);
            }
            None => {
                self.popup = None;
                self.problem = Some("That list isn't known, so it can't be skipped".into());
            }
        }
    }

    /// Use `name` for the next run, or for the one going on (`back` is the
    /// skip pop-up it was asked from).
    fn set_name(&mut self, name: String, back: Option<Option<usize>>) {
        match (back, self.board.now.state.run) {
            (Some(list), Some(run)) => {
                self.by = Some((run, name));
                self.popup = Some(Popup::Skip { list });
            }
            _ => {
                self.name = Some(name);
                self.popup = None;
            }
        }
    }

    /// The pop-up's box and keys.
    fn typing(&mut self, ui: &mut egui::Ui, around: &Surroundings, most: usize) {
        let keys = std::mem::take(&mut self.keys);
        type_box(ui, &mut self.typed, keys, around, false, most);
    }

    /// Under them: do it with the text (not while it's empty), or go back.
    fn save_or_back(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        ready: bool,
        done: impl FnOnce(&mut Self, String),
    ) {
        ui.horizontal(|ui| {
            let text = self.typed.text.trim().to_owned();
            let can = ready && !text.is_empty();
            if ui.add_enabled(can, colored(label, colors::GREEN)).clicked() {
                done(self, text);
            }
            if ui.add(big("Cancel")).clicked() {
                self.popup = match self.popup {
                    Some(Popup::Reason { list }) | Some(Popup::Name { back: Some(list) }) => {
                        Some(Popup::Skip { list })
                    }
                    _ => None,
                };
            }
        });
    }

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

/// Open the web page just written. Gives where it is, or why it isn't.
fn open_in_browser(ctx: &egui::Context, page: std::io::Result<PathBuf>) -> Result<String, String> {
    let path = page.map_err(|why| format!("The web page couldn't be saved: {why}"))?;
    let path = path.display().to_string();
    ctx.open_url(egui::OpenUrl::new_tab(&path));
    Ok(path)
}

/// "Utah Regional, Q42, ", as much of it as was entered.
fn with_match(about: &RunAbout) -> String {
    let parts = [&about.event, &about.match_name];
    let entered = parts.into_iter().filter(|p| !p.is_empty());
    entered.map(|p| format!("{p}, ")).collect()
}

/// A box to pick `run`, large enough for a thumb.
fn tick_box(ui: &mut egui::Ui, ticked: &mut Vec<PathBuf>, run: &SavedRun) {
    let was = ticked.contains(&run.path);
    let mut on = was;
    ui.scope(|ui| {
        ui.spacing_mut().icon_width = 28.0;
        ui.spacing_mut().interact_size.y = 40.0;
        let name = format!("Pick {}, {}", run.report.name, run.when());
        ui.checkbox(&mut on, ()).widget_info(|| {
            egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, true, on, name.as_str())
        });
    });
    if on && !was {
        ticked.push(run.path.clone());
    } else if was && !on {
        ticked.retain(|p| *p != run.path);
    }
}

fn web_button() -> egui::Button<'static> {
    big("Open as web page")
}

/// A run's lines: what to look at, then what passed.
fn report_lines(ui: &mut egui::Ui, report: &Report) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for (heading, lines) in [("Look at these", &report.wrong), ("Passed", &report.right)] {
                if lines.is_empty() {
                    continue;
                }
                ui.add_space(12.0);
                ui.label(RichText::new(heading).size(18.0).strong());
                for line in lines {
                    ui.horizontal_wrapped(|ui| {
                        mark(ui, line.result, false);
                        ui.label(RichText::new(&line.place).size(16.0));
                        ui.label(RichText::new(line.text()).size(16.0).weak());
                    });
                }
            }
        });
}

/// The numbers an `enter` step takes, in words.
fn range_text(step: &Step) -> Option<String> {
    let number = crate::types::format_number;
    let text = match (step.min, step.max) {
        (Some(low), Some(high)) => format!("From {} to {}", number(low), number(high)),
        (Some(low), None) => format!("At least {}", number(low)),
        (None, Some(high)) => format!("At most {}", number(high)),
        (None, None) if step.unit.is_empty() => return None,
        (None, None) => "In".to_owned(),
    };
    Some(format!("{text} {}", step.unit).trim_end().to_owned())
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

/// Where the controller's button for a `run` step is, lit while the robot runs
/// the motors, or a hint's button is down. Nothing for a button that isn't on the picture: the message
/// names it too.
fn button_picture(ui: &mut egui::Ui, which: &ControllerButton, running: bool) {
    button_picture_sized(ui, which, running, BUTTON_PICTURE);
}

/// The same, as large as asked for.
pub(super) fn button_picture_sized(
    ui: &mut egui::Ui,
    which: &ControllerButton,
    running: bool,
    size: Vec2,
) {
    let Some(input) = Input::named(&which.button) else {
        return;
    };
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let lit = if running { ", lit" } else { "" };
    let says = format!("{}{lit}", which.says());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, says.as_str())
    });
    controller::draw_button(
        ui.painter(),
        ui.visuals(),
        rect,
        input,
        &which.label,
        running,
    );
}

/// The keys on the screen, row by row.
const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
const DIGITS: [&str; 4] = ["789", "456", "123", "-0."];

/// A box with what's typed so far, and keys under it. The real keyboard
/// (`keys`) works too, but only while the robot is disabled: the Driver
/// Station listens to it as well, and Space is its e-stop.
fn type_box(
    ui: &mut egui::Ui,
    entry: &mut Entry,
    keys: Vec<Typing>,
    around: &Surroundings,
    number: bool,
    most: usize,
) {
    if !around.enabled {
        for key in keys {
            match key {
                Typing::Text(text) => text.chars().for_each(|c| entry.add(c, number, most)),
                Typing::Backspace => {
                    entry.text.pop();
                }
            }
        }
    }
    egui::Frame::canvas(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(560.0));
            let shown = format!("{}|", entry.text);
            ui.add(
                egui::Label::new(RichText::new(shown).size(22.0))
                    .wrap()
                    .selectable(false),
            );
        });
    ui.weak(if around.enabled {
        "Robot enabled: use the keys on the screen"
    } else {
        "Tap the keys, or type"
    });
    let key = |ui: &mut egui::Ui, text: &str, width: f32| {
        let button = egui::Button::new(RichText::new(text).size(20.0));
        ui.add(button.min_size(egui::vec2(width, 44.0))).clicked()
    };
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
    let capital = !number && (entry.shift || entry.text.is_empty());
    let rows = if number { DIGITS } else { LETTERS };
    for (i, row) in rows.iter().enumerate() {
        ui.horizontal(|ui| {
            for c in row.chars() {
                let c = if capital { c.to_ascii_uppercase() } else { c };
                if key(ui, &c.to_string(), if number { 72.0 } else { 48.0 }) {
                    entry.add(c, number, most);
                }
            }
            // Beside the digits: a row less, so the step's buttons fit too.
            if number && i == 0 && key(ui, "Delete", 96.0) {
                entry.text.pop();
            }
            if number && i == 1 && key(ui, "Clear", 96.0) {
                *entry = Entry::default();
            }
        });
    }
    if number {
        ui.add_space(8.0);
        return;
    }
    ui.horizontal(|ui| {
        let shift = egui::Button::new(RichText::new("Shift").size(18.0))
            .selected(capital)
            .min_size(egui::vec2(96.0, 44.0));
        if ui.add(shift).clicked() {
            entry.shift = !entry.shift;
        }
        if key(ui, "Space", 240.0) {
            entry.add(' ', number, most);
        }
        if key(ui, "Delete", 96.0) {
            entry.text.pop();
        }
        if key(ui, "Clear", 96.0) {
            *entry = Entry::default();
        }
    });
    ui.add_space(8.0);
}

impl Entry {
    /// Add `c`, if it belongs there and there's room.
    fn add(&mut self, c: char, number: bool, most: usize) {
        let c = if number && c == ',' { '.' } else { c };
        let fits = if number {
            match c {
                '-' => self.text.is_empty(),
                '.' => !self.text.contains('.'),
                _ => c.is_ascii_digit(),
            }
        } else {
            !c.is_control()
        };
        if fits && self.text.chars().count() < most {
            self.text.push(c);
            self.shift = false;
        }
    }
}

impl DashboardApp {
    /// At the start of a frame, before anything reads the keyboard.
    pub(super) fn checkout_keys(&mut self, ctx: &egui::Context) {
        self.checklists.take_keys(ctx);
    }

    /// Take in what robot code published, and draw soon enough to follow it.
    pub(super) fn follow_checkout(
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
    pub(super) fn checkout_button(&mut self, ui: &mut egui::Ui) {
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
            .on_hover_text("The robot's checkout checklists. Right-click for where they open");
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
    pub(super) fn checkout_topics(&self, topics: &[Topic]) -> Vec<String> {
        let ours = topics.iter().filter(|t| Checkout::wants(&t.name));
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
    pub(super) fn checkout_screen(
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
        let key = egui::Id::unique(("checkout_widgets", &state.path, &state.step, try_));
        let draw = |ui: &egui::Ui, area: Rect, scale: f32, step: &[WidgetContainer]| {
            let mapping = Mapping {
                origin: area.min,
                scale,
            };
            let place = widgets::Place {
                locked: true,
                ..Default::default()
            };
            let takes_input = |w: &WidgetContainer| {
                widgets::find(&w.widget_type).is_some_and(|t| t.input_only_changes_view())
            };
            for interactive in [false, true] {
                let these = step.iter().filter(|w| takes_input(w) == interactive);
                group::show_scaled(
                    ui,
                    area.intersect(ui.clip_rect()),
                    &mapping,
                    these.map(Cow::Borrowed),
                    egui::Id::unique(("checkout_widget_layer", interactive)),
                    ui.layer_id(),
                    key.with(interactive),
                    interactive,
                    false,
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
    pub(super) fn checkout_offer(&mut self, ctx: &egui::Context) {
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
        egui::Area::new(egui::Id::unique("checkout_offer"))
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
