//! Checklists: what robot code publishes under `/raptaboard/`
//! ([`FromRobot`]), and what the screen shows ([`Board`]). The format is in
//! `docs/checklists.md`, with schemas in `schemas/robot/`.
//!
//! The robot has the lists, and says how the step that's open is going.
//! raptaboard keeps the run ([`super::checklist_run`], in
//! [`crate::checklist_desk`]). No egui here; `ui/checklist_view/` draws it,
//! and asks for changes with requests ([`State::request`]).
//!
//! Written by Claude.

use std::collections::{BTreeMap, HashMap};

use nt4::Value;
use raptaboard_layout::{GROUP_CELL, GROUP_MAX_CELLS, Tab, WidgetContainer};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value as Json, json};

use super::checklist_run::StepNow;
use crate::content::sha256_hex;

/// The newest version of the format this raptaboard knows. It goes up only for a change that
/// would break a robot or a raptaboard without it: see `docs/checklists.md` "The format's version".
pub const FORMAT: i64 = 2;
/// The oldest version of the format this raptaboard still runs checklists with. 2 is the first
/// one under `/raptaboard/`, in raptaboard 0.8.1.
pub const OLDEST_FORMAT: i64 = 2;
/// The robot's topic for the format's version (int).
pub const FORMAT_TOPIC: &str = "/raptaboard/Format";
/// The robot's topic for the library that publishes all this, such as `raptaboardlib 0.1.0 (Java)`.
/// Plain text for people to read: what fits goes by [`FORMAT_TOPIC`].
pub const LIBRARY_TOPIC: &str = "/raptaboard/Library";
/// The robot's topic for how the open step is going ([`StepNow`], as JSON).
pub const STEP_TOPIC: &str = "/raptaboard/Checklists/Step";
/// The robot's topic for the id of a list it suggests, empty for none.
pub const OFFER_TOPIC: &str = "/raptaboard/Checklists/Offer";
/// raptaboard's topic for the run it keeps, as JSON: the robot reads which
/// step is open, and has every result so far.
pub const RUN_TOPIC: &str = "/raptaboard/Checklists/Run";
/// Before each checklist's id, the robot's topics for the lists ([`List`]).
pub const LISTS: &str = "/raptaboard/Checklists/Lists/";
/// Before each page's id, the robot's topics for its pages ([`Page`]).
pub const PAGES: &str = "/raptaboard/Pages/";
/// The dashboard's topic for the id of the page it shows, empty for none.
/// Robot code can use it to have buttons work only while their page is shown.
pub const OPEN_PAGE_TOPIC: &str = "/raptaboard/OpenPage";
/// The robot's topic for what the shown page's controls do
/// ([`ControlsState`], as JSON).
pub const CONTROLS_TOPIC: &str = "/raptaboard/PageControls";
/// Before each item's id, the robot's topics for what it puts in the bars
/// ([`BarItem`]).
pub const BAR: &str = "/raptaboard/Menus/";
/// The most items shown in the robot's own row, and in each of the others.
pub const BAR_MOST: [usize; 2] = [6, 2];

/// How deep lists inside lists are followed: past this, robot code has a
/// mistake (a list that contains itself).
const DEEPEST: usize = 16;
/// The most rows made of one list, for the same reason.
const MOST_ROWS: usize = 2000;

/// What robot code puts after its commit when it has changes that weren't
/// committed: `main @ 4a40603 (uncommitted code 3f2a1b)`, where the last part
/// is different for different changes.
pub const UNCOMMITTED: &str = "(uncommitted code";

/// Whether this raptaboard can run the checklists of a robot, going by its format's version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatFit {
    /// It can.
    Fits,
    /// The robot's library is too old for this raptaboard.
    RobotTooOld,
    /// The robot's library needs a newer raptaboard.
    RobotTooNew,
}

impl FormatFit {
    /// How the robot's version, `theirs`, fits this raptaboard ([`OLDEST_FORMAT`] to [`FORMAT`]).
    ///
    /// ```
    /// use raptaboard::types::from_robot::{FORMAT, FormatFit, OLDEST_FORMAT};
    /// assert_eq!(FormatFit::of(FORMAT), FormatFit::Fits);
    /// assert_eq!(FormatFit::of(OLDEST_FORMAT - 1), FormatFit::RobotTooOld);
    /// assert_eq!(FormatFit::of(FORMAT + 1), FormatFit::RobotTooNew);
    /// ```
    pub fn of(theirs: i64) -> FormatFit {
        FormatFit::within(theirs, OLDEST_FORMAT, FORMAT)
    }

    fn within(theirs: i64, oldest: i64, newest: i64) -> FormatFit {
        if theirs < oldest {
            FormatFit::RobotTooOld
        } else if theirs > newest {
            FormatFit::RobotTooNew
        } else {
            FormatFit::Fits
        }
    }
}

/// One checklist, as robot code publishes it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct List {
    /// Its short name, the last part of its topic.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// Shown before it starts.
    pub text: String,
    /// When it's for.
    pub when: When,
    /// The team's own name for this version of it, if they gave one.
    pub version: String,
    /// Which robot code it came from, such as a git branch and commit.
    pub code: String,
    /// What to do, in order.
    pub steps: Vec<Step>,
    /// Reasons to offer when a step is skipped.
    pub skip_reasons: Vec<String>,
    /// The id of the page for steps that name none.
    pub page: String,
    /// What else robot code says of it, such as a time limit that only the
    /// robot uses: part of the fingerprint, and saved with a run.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Json>,
}

impl List {
    /// Its title with its version, if it has one: `Intake (v2)`.
    pub fn name(&self) -> String {
        match self.version.trim() {
            "" => self.title.clone(),
            v if v.starts_with(['v', 'V']) => format!("{} ({v})", self.title),
            v => format!("{} (v{v})", self.title),
        }
    }

    /// Short text that's the same for the same checklist, and different once
    /// anything robot code sends of it has changed: its steps, wording or
    /// limits. The team's `version` and the commit aren't part of it, so it
    /// also shows a list that changed while its version didn't. Nor are the
    /// steps' widgets: they're how it looks, and saved runs don't have them.
    ///
    /// ```
    /// use raptaboard::types::from_robot::List;
    /// let read = |text: &str| serde_json::from_str::<List>(text).unwrap().fingerprint();
    /// let one = read(r#"{"id": "pit", "title": "Pit", "version": "1"}"#);
    /// assert_eq!(one.len(), 6);
    /// assert_eq!(one, read(r#"{"id": "pit", "title": "Pit", "version": "2"}"#));
    /// assert_ne!(one, read(r#"{"id": "pit", "title": "In the pit", "version": "1"}"#));
    /// ```
    pub fn fingerprint(&self) -> String {
        let bare = List {
            version: String::new(),
            code: String::new(),
            steps: Vec::new(),
            ..self.clone()
        };
        let steps = self.steps.iter().map(|step| {
            what_is_set(&Step {
                widgets: Vec::new(),
                ..step.clone()
            })
        });
        let steps: Vec<Json> = steps.collect();
        let all = json!([what_is_set(&bare), steps]);
        let mut hash = sha256_hex(all.to_string().as_bytes());
        hash.truncate(6);
        hash
    }
}

/// What in `of` isn't as it is when robot code leaves it out, in the order of
/// the names. So a setting that a later raptaboard adds doesn't change the
/// fingerprints of lists without it.
fn what_is_set<T: Default + Serialize>(of: &T) -> Json {
    let json = |v: &T| serde_json::to_value(v).unwrap_or_default();
    let (mut all, usual) = (json(of), json(&T::default()));
    if let Some(map) = all.as_object_mut() {
        map.retain(|key, value| usual.get(key) != Some(&*value));
    }
    all.sort_all_objects();
    all
}

/// A page, as robot code publishes it: a tab to show while it's wanted.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Page {
    /// Its short name, the last part of its topic.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// The tab, as in a layout file.
    pub tab: Tab,
    /// Its Stream Deck keys: a Deck tab for each model it has keys for.
    #[serde(default)]
    pub decks: Vec<Tab>,
    /// What a controller's buttons do, to show with it.
    #[serde(default)]
    pub controls: Vec<PageControl>,
}

/// What one controller button does, as robot code describes it, for the
/// person testing. The dashboard only shows it: what the button does, and
/// when it works, is the robot's business.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PageControl {
    /// What it does, in a few words.
    pub title: String,
    /// How it's used: `hold`, `press`, `move`, or `toggle` for one press on
    /// and the next off.
    pub control: String,
    /// Only a hint, about a button the robot has anyway. All that
    /// [`ControlsState`] says about it is whether it's pressed.
    pub hint: bool,
    /// The button.
    pub controller: ControllerButton,
    /// The most seconds it runs at a time, if robot code says so.
    pub limit_s: Option<f64>,
}

/// What the shown page's controls do now, as robot code publishes it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ControlsState {
    /// The page's id. Empty with no such page shown.
    pub page: String,
    /// Whether its motors may run, or do.
    pub phase: Phase,
    /// What to do first, or why it stopped.
    pub message: String,
    /// The place in [`Page::controls`] of the one that runs.
    pub running: Option<usize>,
    /// The places of the hints whose button is down, or stick is moved.
    pub pressed: Vec<usize>,
}

/// What an item in the bars is. Only things that are safe to click by
/// accident: nothing here is for moving the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarKind {
    /// A chooser's options, to pick one.
    Choices,
    /// A boolean, to turn on or off.
    Checkbox,
    /// A value to read.
    Info,
    /// A kind this raptaboard doesn't know: it isn't shown.
    #[serde(other)]
    Other,
}

/// Something robot code puts in the bars at the top of the window.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BarItem {
    /// Its short name, the last part of its topic.
    #[serde(default)]
    pub id: String,
    /// What people call it.
    pub title: String,
    /// What it is.
    pub kind: BarKind,
    /// The value's topic, or for `choices` the chooser's table.
    pub topic: String,
    /// More about it, on hover.
    #[serde(default)]
    pub hint: String,
    /// Which bar it's in ([`BarItem::row`]).
    #[serde(default)]
    row: Option<i64>,
    /// Its place among the others: the lowest first.
    #[serde(default)]
    pub order: i64,
    /// Drawn in orange, as something to look at.
    #[serde(default)]
    pub warn: bool,
}

impl BarItem {
    /// The row of the robot's own items, under the two that are raptaboard's.
    pub const OWN_ROW: usize = 3;

    /// Which row it's in: 1, 2 or, unless it asks for one of those,
    /// [`BarItem::OWN_ROW`].
    pub fn row(&self) -> usize {
        match self.row {
            Some(1) => 1,
            Some(2) => 2,
            _ => BarItem::OWN_ROW,
        }
    }
}

/// When a checklist is for, to group the menu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    /// After a match.
    Match,
    /// Once a day.
    Day,
    /// After a repair.
    Repair,
    /// Any time, or a word this raptaboard doesn't know.
    #[default]
    #[serde(other)]
    Any,
}

impl When {
    /// The menu's heading.
    pub fn label(self) -> &'static str {
        match self {
            When::Match => "After a match",
            When::Day => "Once a day",
            When::Repair => "After a repair",
            When::Any => "Any time",
        }
    }
}

/// What kind of step it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The operator says whether it's right.
    Confirm,
    /// The robot sees it happen.
    Watch,
    /// The robot moves something while a person holds a controller button.
    Run,
    /// The operator enters a value.
    Enter,
    /// Another list.
    List,
    /// A kind this raptaboard doesn't know.
    #[default]
    #[serde(other)]
    Other,
}

/// A button, stick or trigger on a controller, such as the one that lets a
/// `run` step's motors run. It goes from
/// the Driver Station to the robot: the dashboard only shows which it is.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ControllerButton {
    /// The controller's number in the Driver Station, if robot code gave it.
    pub port: Option<i64>,
    /// What people call the controller, such as `driver`.
    pub name: String,
    /// Its place, as [`Input::named`](crate::types::hid::Input::named) takes it.
    pub button: String,
    /// What's printed on it.
    pub label: String,
}

impl ControllerButton {
    /// Which it is, for people: by the controller's name if it has one, else
    /// its number.
    ///
    /// ```
    /// use raptaboard::types::from_robot::ControllerButton;
    /// let mut a = ControllerButton { port: Some(1), label: "A".into(), ..Default::default() };
    /// assert_eq!(a.says(), "A on controller 1");
    /// a.name = "driver".into();
    /// assert_eq!(a.says(), "A on the driver controller");
    /// ```
    pub fn says(&self) -> String {
        match (self.name.trim(), self.port) {
            ("", Some(port)) => format!("{} on controller {port}", self.label),
            ("", None) => self.label.clone(),
            (name, _) => format!("{} on the {name} controller", self.label),
        }
    }
}

/// One step of a checklist.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Step {
    /// Its short name, used once in its list.
    pub id: String,
    /// What kind of step it is.
    pub kind: Kind,
    /// What to do, in a few words.
    pub title: String,
    /// The instructions.
    pub text: String,
    /// Topics to show beside it.
    pub live: Vec<String>,
    /// Widgets to show with it, placed as on a tab with a grid of
    /// [`GROUP_CELL`] pixels.
    #[serde(deserialize_with = "step_widgets")]
    pub widgets: Vec<WidgetContainer>,
    /// What the operator is asked, once the robot's check has passed. Empty
    /// for a step that only waits for them to go on.
    pub ask: String,
    /// Who decides a `watch` or `run` step.
    pub verdict: Verdict,
    /// Once it has passed, it waits for the operator to have looked.
    pub acknowledge: bool,
    /// The button that lets a `run` step's motors run.
    pub controller: Option<ControllerButton>,
    /// What an `enter` step takes: `number`, `text` or `choice`.
    pub value: String,
    /// The number's unit.
    pub unit: String,
    /// The smallest number taken.
    pub min: Option<f64>,
    /// The largest number taken.
    pub max: Option<f64>,
    /// What to pick from.
    pub choices: Vec<String>,
    /// The id of the list a `list` step runs.
    pub list: String,
    /// Reasons to offer when it's skipped, instead of its list's.
    pub skip_reasons: Vec<String>,
    /// The id of a page that goes with it, instead of its list's.
    pub page: String,
    /// What else robot code says of it, such as a time limit that only the
    /// robot uses: part of the fingerprint, and saved with a run.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Json>,
}

/// Who decides whether a step passed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The robot's check.
    #[default]
    Robot,
    /// The operator, asked the step's question.
    Operator,
    /// The robot's check first, and then the operator.
    Both,
}

/// A step's widgets. One that can't be read or placed is left out: a mistake
/// in a picture must not lose the whole checklist.
fn step_widgets<'de, D: Deserializer<'de>>(json: D) -> Result<Vec<WidgetContainer>, D::Error> {
    let most = GROUP_CELL * f64::from(GROUP_MAX_CELLS);
    let fits = |start: f64, size: f64| start >= 0.0 && size >= 1.0 && start + size <= most;
    let Json::Array(all) = Json::deserialize(json)? else {
        return Ok(Vec::new());
    };
    Ok(all
        .into_iter()
        .filter_map(|w| serde_json::from_value::<WidgetContainer>(w).ok())
        .filter(|w| fits(w.rect.x, w.rect.width) && fits(w.rect.y, w.rect.height))
        .collect())
}

/// What the run is waiting for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// The operator, or the robot's check.
    Waiting,
    /// The operator's answer to the step's question, or, with no question,
    /// for them to have looked and go on.
    Judging,
    /// The step failed: try again, or go on.
    Failed,
    /// The run is over.
    Finished,
    /// A `run` step's motors can't run now; the message says why.
    Blocked,
    /// A `run` step waits for its button.
    Ready,
    /// A `run` step's motors are running.
    Running,
    /// A phase this raptaboard doesn't know.
    #[default]
    #[serde(other)]
    Other,
}

/// How a step, a list or a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Right.
    Pass,
    /// Wrong.
    Fail,
    /// Not done, with a reason.
    Skip,
    /// Interrupted, or ended early.
    #[serde(other)]
    Stopped,
}

impl Outcome {
    /// How it's written.
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Pass => "Passed",
            Outcome::Fail => "Failed",
            Outcome::Skip => "Skipped",
            Outcome::Stopped => "Stopped",
        }
    }

    /// How it's written for a whole run.
    pub fn run_label(self) -> &'static str {
        match self {
            Outcome::Skip => "Some steps skipped",
            Outcome::Stopped => "Aborted",
            _ => self.label(),
        }
    }
}

/// How one try of a step ended.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StepResult {
    /// The lists it's in, the outermost first.
    pub path: Vec<String>,
    /// The step's id.
    pub step: String,
    /// Which try of the step it was, from 1.
    #[serde(default, rename = "try")]
    pub tries: u64,
    /// How it ended.
    pub result: Outcome,
    /// Why, if it didn't pass.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// What the robot measured.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub measured: String,
    /// What was entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Json>,
    /// What the operator wrote.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Who did it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// What the robot found, on a step with two checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robot: Option<Outcome>,
    /// What the operator answered, on a step with two checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<Outcome>,
    /// How long it took. `None` for a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
}

/// The answer to a request.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Answered {
    /// The request's id.
    pub id: String,
    /// Why it didn't count, if it didn't.
    pub refused: Option<String>,
}

/// What a run is for, as entered before it starts. It's for the reports: the
/// robot isn't told.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    /// Where it is, such as "Utah Regional".
    pub event: String,
    /// The match it goes with, such as "Q42".
    #[serde(rename = "match")]
    pub match_name: String,
    /// Anything to know about the whole run.
    pub notes: String,
}

impl About {
    /// What the next run starts with: the same event, but another match, and
    /// nothing to note yet.
    pub fn for_next_run(&self) -> About {
        About {
            event: self.event.clone(),
            ..About::default()
        }
    }
}

/// The run going on, or the last one.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct State {
    /// The run's id, different for every run.
    pub id: String,
    /// The run's number, or `None` if there hasn't been one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<u64>,
    /// Who is doing it now.
    pub by: String,
    /// The lists the operator is in, the outermost first.
    pub path: Vec<String>,
    /// The step's id.
    pub step: String,
    /// Which try of the step it is, from 1.
    #[serde(rename = "try")]
    pub tries: u64,
    /// What it's waiting for.
    pub phase: Phase,
    /// While judging: the step has passed, with nothing left to ask, and only
    /// waits for the operator to go on.
    pub passed: bool,
    /// What the operator should do now, as the robot says it.
    pub message: String,
    /// How the whole run ended, once it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Outcome>,
    /// Every result so far, oldest first.
    pub results: Vec<StepResult>,
}

/// Where the lists are from, while the robot isn't connected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct KeptFrom {
    /// The address the robot (or simulator) had.
    pub address: String,
    /// When it was last connected, for people.
    pub when: String,
}

/// The lists the screen shows.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Lists {
    /// Those to start, by id: the robot's, or the ones it had the last time
    /// it was connected.
    pub all: BTreeMap<String, List>,
    /// Those of the run, as they were when it started.
    pub run: BTreeMap<String, List>,
    /// Set while the robot isn't connected.
    pub kept: Option<KeptFrom>,
}

/// What the screen shows besides the lists: this part changes often.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Now {
    /// The run.
    pub state: State,
    /// Names to pick from, the last one used first.
    pub names: Vec<String>,
    /// The last event, for the next run to start with.
    pub about: About,
    /// The id of a list the robot suggests, empty for none.
    pub offer: String,
    /// The last request that was answered.
    pub answered: Option<Answered>,
    /// Why something couldn't be saved on this computer.
    pub problem: Option<String>,
}

/// Everything the checklist screen shows. The main window works it out
/// ([`crate::checklist_desk`]), and sends it to the checklists' own window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    /// The lists.
    pub lists: Lists,
    /// The run, and what goes with it.
    pub now: Now,
}

impl State {
    /// Whether a run is going on.
    pub fn going(&self) -> bool {
        self.run.is_some() && self.phase != Phase::Finished
    }

    /// The id of the run while it's going on, else empty.
    pub fn going_id(&self) -> &str {
        if self.going() { &self.id } else { "" }
    }

    /// The last result of `step` in the lists `path`, if it has one.
    pub fn last(&self, path: &[String], step: &str) -> Option<&StepResult> {
        let mut found = self.results.iter().rev();
        found.find(|r| r.path == path && r.step == step)
    }

    /// A request to do `action` to the step the run is at.
    ///
    /// ```
    /// use raptaboard::types::from_robot::State;
    /// let state: State = serde_json::from_str(
    ///     r#"{"run": 3, "path": ["daily"], "step": "bolts", "try": 1, "phase": "waiting"}"#,
    /// ).unwrap();
    /// let request = state.request("pass");
    /// assert_eq!(request["run"], 3);
    /// assert_eq!(request["step"], "bolts");
    /// ```
    pub fn request(&self, action: &str) -> Map<String, Json> {
        let mut request = Map::new();
        request.insert("action".into(), json!(action));
        if let Some(run) = self.run {
            request.insert("run".into(), json!(run));
        }
        request.insert("path".into(), json!(self.path));
        request.insert("step".into(), json!(self.step));
        request.insert("try".into(), json!(self.tries));
        request
    }

    /// A request to skip the whole list `depth` lists in from the outermost
    /// (1 for a list in it), named by the step that holds it. `None` if the
    /// run isn't in that many lists, or the robot doesn't have them.
    pub fn skip_list(
        &self,
        lists: &BTreeMap<String, List>,
        depth: usize,
    ) -> Option<Map<String, Json>> {
        let inner = self.path.get(depth)?;
        let outer = self.path.get(..depth).filter(|p| !p.is_empty())?;
        let holder = holder(lists.get(outer.last()?)?, inner)?;
        let tries = self
            .results
            .iter()
            .filter(|r| r.path == outer && r.step == holder.id)
            .count();
        let mut request = self.request("skip");
        request.insert("path".into(), json!(outer));
        request.insert("step".into(), json!(holder.id));
        request.insert("try".into(), json!(tries + 1));
        Some(request)
    }
}

/// The step of `list` that runs the list called `inner`.
fn holder<'a>(list: &'a List, inner: &str) -> Option<&'a Step> {
    let mut steps = list.steps.iter();
    steps.find(|s| s.kind == Kind::List && s.list == inner)
}

/// One line of the list on the screen: a step, or the heading of a list
/// inside.
#[derive(Debug, Clone, PartialEq)]
pub struct Row<'a> {
    /// The lists it's in, the outermost first.
    pub path: Vec<String>,
    /// The step.
    pub step: &'a Step,
}

impl Row<'_> {
    /// Whether it's a list's heading, not something to do itself.
    pub fn is_heading(&self) -> bool {
        self.step.kind == Kind::List
    }
}

/// Every line of the checklist `id`, in order, each list inside following
/// its heading. Lists the robot doesn't have are only a heading.
pub fn rows<'a>(lists: &'a BTreeMap<String, List>, id: &str) -> Vec<Row<'a>> {
    fn add<'a>(lists: &'a BTreeMap<String, List>, path: &[String], rows: &mut Vec<Row<'a>>) {
        let Some(list) = path.last().and_then(|id| lists.get(id)) else {
            return;
        };
        for step in &list.steps {
            if rows.len() >= MOST_ROWS {
                return;
            }
            rows.push(Row {
                path: path.to_vec(),
                step,
            });
            let loops = path.contains(&step.list) || path.len() >= DEEPEST;
            if step.kind == Kind::List && !loops {
                let inner: Vec<String> = path.iter().chain([&step.list]).cloned().collect();
                add(lists, &inner, rows);
            }
        }
    }
    let mut rows = Vec::new();
    add(lists, &[id.to_owned()], &mut rows);
    rows
}

/// What robot code publishes, read again only when it changes.
#[derive(Debug, Default)]
pub struct FromRobot {
    /// The format's version, if robot code has checklists at all.
    pub format: Option<i64>,
    /// Which library publishes it and its version, empty for one that doesn't say.
    pub library: String,
    /// Every list, by id.
    pub lists: BTreeMap<String, List>,
    /// Every page, by id.
    pub pages: BTreeMap<String, Page>,
    /// What the shown page's controls do.
    pub controls: ControlsState,
    /// Every item for the bars, by id.
    pub bar: BTreeMap<String, BarItem>,
    /// How the open step is going.
    pub step: StepNow,
    /// The id of a list it suggests, empty for none.
    pub offer: String,
    /// Topics whose JSON can't be read, for a message.
    pub unreadable: Vec<String>,
    /// The texts these were read from, by topic.
    texts: HashMap<String, String>,
    /// How many times anything changed.
    changes: u64,
}

impl FromRobot {
    /// Whether `topic` is one of the robot's, to ask for its values.
    pub fn wants(topic: &str) -> bool {
        topic == FORMAT_TOPIC
            || topic == LIBRARY_TOPIC
            || topic == STEP_TOPIC
            || topic == OFFER_TOPIC
            || topic == CONTROLS_TOPIC
            || topic.starts_with(LISTS)
            || topic.starts_with(PAGES)
            || topic.starts_with(BAR)
    }

    /// How the robot's version of the format fits this raptaboard. `None` before it says one.
    pub fn format_fit(&self) -> Option<FormatFit> {
        self.format.map(FormatFit::of)
    }

    /// The robot's library in a line, for a problem report. `None` for a robot that publishes nothing for raptaboard.
    ///
    /// ```
    /// use raptaboard::types::from_robot::FromRobot;
    /// let mut robot = FromRobot::default();
    /// assert_eq!(robot.about_library(), None);
    /// robot.format = Some(2);
    /// assert_eq!(robot.about_library().unwrap(), "doesn't say which (format 2)");
    /// robot.library = "raptaboardlib 0.1.0 (Java)".into();
    /// assert_eq!(robot.about_library().unwrap(), "raptaboardlib 0.1.0 (Java) (format 2)");
    /// ```
    pub fn about_library(&self) -> Option<String> {
        // Any robot code can write it, so it's kept to a short line.
        let words: Vec<&str> = self.library.split_whitespace().collect();
        let name: String = words.join(" ").chars().take(100).collect();
        match (name.is_empty(), self.format) {
            (true, None) => None,
            (true, Some(format)) => Some(format!("doesn't say which (format {format})")),
            (false, None) => Some(name),
            (false, Some(format)) => Some(format!("{name} (format {format})")),
        }
    }

    /// The JSON on `topic`, one of those this reads, as robot code sent it.
    pub fn text(&self, topic: &str) -> Option<&str> {
        self.texts.get(topic).map(String::as_str)
    }

    /// A number that's different after anything changed.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Take in the server's `values`. Cheap while nothing changes.
    pub fn update(&mut self, values: &HashMap<&str, &Value>) {
        self.format = match values.get(FORMAT_TOPIC) {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        let ours: HashMap<&str, &str> = values
            .iter()
            .filter(|(topic, _)| Self::wants(topic))
            .filter_map(|(topic, value)| match value {
                Value::String(text) => Some((*topic, text.as_str())),
                _ => None,
            })
            .collect();
        let same = ours.len() == self.texts.len()
            && ours
                .iter()
                .all(|(topic, text)| self.texts.get(*topic).is_some_and(|t| t == text));
        if same {
            return;
        }
        self.changes += 1;
        self.lists
            .retain(|id, _| ours.contains_key(format!("{LISTS}{id}").as_str()));
        self.pages
            .retain(|id, _| ours.contains_key(format!("{PAGES}{id}").as_str()));
        self.bar
            .retain(|id, _| ours.contains_key(format!("{BAR}{id}").as_str()));
        self.unreadable.retain(|t| ours.contains_key(t.as_str()));
        if !ours.contains_key(STEP_TOPIC) {
            self.step = StepNow::default();
        }
        if !ours.contains_key(LIBRARY_TOPIC) {
            self.library.clear();
        }
        if !ours.contains_key(OFFER_TOPIC) {
            self.offer.clear();
        }
        if !ours.contains_key(CONTROLS_TOPIC) {
            self.controls = ControlsState::default();
        }
        for (topic, text) in &ours {
            if self.texts.get(*topic).is_some_and(|t| t == text) {
                continue;
            }
            self.unreadable.retain(|t| t != topic);
            let read = if let Some(id) = topic.strip_prefix(LISTS) {
                serde_json::from_str(text).map(|list| {
                    self.lists.insert(id.to_owned(), list);
                })
            } else if let Some(id) = topic.strip_prefix(PAGES) {
                serde_json::from_str(text).map(|page: Page| {
                    // Its topic is its name, whatever it says inside.
                    let id = id.to_owned();
                    self.pages.insert(id.clone(), Page { id, ..page });
                })
            } else if let Some(id) = topic.strip_prefix(BAR) {
                serde_json::from_str(text).map(|item: BarItem| {
                    let id = id.to_owned();
                    self.bar.insert(id.clone(), BarItem { id, ..item });
                })
            } else if *topic == CONTROLS_TOPIC {
                serde_json::from_str(text).map(|state| self.controls = state)
            } else if *topic == OFFER_TOPIC {
                // An id, not JSON.
                (*text).clone_into(&mut self.offer);
                Ok(())
            } else if *topic == LIBRARY_TOPIC {
                (*text).clone_into(&mut self.library);
                Ok(())
            } else {
                serde_json::from_str(text).map(|step| self.step = step)
            };
            if read.is_err() {
                self.unreadable.push((*topic).to_owned());
            }
        }
        self.unreadable.sort();
        self.texts = ours
            .into_iter()
            .map(|(topic, text)| (topic.to_owned(), text.to_owned()))
            .collect();
    }

    /// The items in `row`, in order, and those there's no room for: too many
    /// would push the tabs down.
    pub fn bar_row(&self, row: usize) -> (Vec<&BarItem>, Vec<&BarItem>) {
        let known = |i: &&BarItem| i.row() == row && i.kind != BarKind::Other;
        let mut shown: Vec<&BarItem> = self.bar.values().filter(known).collect();
        shown.sort_by_key(|i| (i.order, &i.id));
        let [own, others] = BAR_MOST;
        let most = if row == BarItem::OWN_ROW { own } else { others };
        let rest = shown.split_off(most.min(shown.len()));
        (shown, rest)
    }
}

impl Board {
    /// The robot code the lists came from, such as `main @ 4a40603`.
    /// More than one only if robot code gives its lists different ones.
    pub fn code(&self) -> Vec<&str> {
        let codes = self.lists.all.values().map(|l| &*l.code);
        let mut codes: Vec<&str> = codes.filter(|c| !c.is_empty()).collect();
        codes.sort_unstable();
        codes.dedup();
        codes
    }

    /// The list the robot suggests, if it's there to start and no run is
    /// going on.
    pub fn offered(&self) -> Option<&List> {
        let offer = (!self.now.state.going()).then_some(&self.now.offer)?;
        self.lists.all.get(offer)
    }

    /// The title of the run's list `id`, or the id if it isn't known.
    pub fn title(&self, id: &str) -> String {
        let list = self.lists.run.get(id).filter(|l| !l.title.is_empty());
        list.map_or_else(|| id.to_owned(), |l| l.title.clone())
    }

    /// The lists for the menu, by title: those to start from, grouped by
    /// when they're for, and those that are part of another.
    pub fn menu(&self) -> (Vec<&List>, Vec<&List>) {
        let inside = |id: &str| {
            let mut others = self.lists.all.iter().filter(|(other, _)| *other != id);
            others.any(|(_, l)| holder(l, id).is_some())
        };
        let mut sorted: Vec<(&String, &List)> = self.lists.all.iter().collect();
        sorted.sort_by_key(|(_, l)| (l.when, l.title.to_lowercase()));
        let (mut whole, mut parts) = (Vec::new(), Vec::new());
        for (id, list) in sorted {
            if inside(id) {
                parts.push(list);
            } else {
                whole.push(list);
            }
        }
        // Two lists that contain each other: a mistake, but don't hide both.
        if whole.is_empty() {
            std::mem::swap(&mut whole, &mut parts);
        }
        (whole, parts)
    }

    /// The step the run is at, and the list it's in.
    pub fn step(&self) -> Option<(&List, &Step)> {
        let list = self.lists.run.get(self.now.state.path.last()?)?;
        let step = list.steps.iter().find(|s| s.id == self.now.state.step)?;
        Some((list, step))
    }

    /// The page that goes with the step the run is at, if it's one of the
    /// robot's `pages`: the step's own, or its list's.
    pub fn page<'a>(&self, pages: &'a BTreeMap<String, Page>) -> Option<&'a Page> {
        let (list, step) = self.step()?;
        let own = Some(&step.page).filter(|id| !id.is_empty());
        pages.get(own.unwrap_or(&list.page))
    }

    /// The list the run has stopped in front of, before its first step.
    pub fn next_list(&self) -> Option<&List> {
        let (_, step) = self.step().filter(|(_, s)| s.kind == Kind::List)?;
        self.lists.run.get(&step.list)
    }

    /// Whether the run is at its very first stop, with nothing to go back to.
    pub fn at_start(&self) -> bool {
        let state = &self.now.state;
        let first = state.path.first().and_then(|id| self.lists.run.get(id));
        state.path.len() == 1
            && first
                .and_then(|l| l.steps.first())
                .is_some_and(|s| s.id == state.step)
    }

    /// Where the run is among its steps, from 1, and how many there are. In
    /// front of a list, it's at that list's first step.
    pub fn progress(&self) -> Option<(usize, usize)> {
        let rows = rows(&self.lists.run, self.now.state.path.first()?);
        let here = rows
            .iter()
            .position(|r| r.path == self.now.state.path && r.step.id == self.now.state.step)?;
        let steps = |rows: &[Row]| rows.iter().filter(|r| !r.is_heading()).count();
        Some((steps(&rows[..here]) + 1, steps(&rows)))
    }

    /// Reasons to offer for skipping the step the run is at: its own, or its
    /// list's.
    pub fn skip_reasons(&self) -> &[String] {
        match self.step() {
            Some((_, step)) if !step.skip_reasons.is_empty() => &step.skip_reasons,
            Some((list, _)) => &list.skip_reasons,
            None => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn read(topics: &[(&str, Value)]) -> FromRobot {
        let mut robot = FromRobot::default();
        let values = topics.iter().map(|(name, value)| (*name, value)).collect();
        robot.update(&values);
        robot
    }

    /// The screen, with the robot's lists and a run of them.
    fn board(topics: &[(&str, Value)], state: Json) -> Board {
        let lists = read(topics).lists;
        Board {
            lists: Lists {
                all: lists.clone(),
                run: lists,
                kept: None,
            },
            now: Now {
                state: serde_json::from_value(state).unwrap(),
                ..Now::default()
            },
        }
    }

    fn text(json: Json) -> Value {
        Value::String(json.to_string())
    }

    fn lists() -> Vec<(&'static str, Value)> {
        let step = |id: &str| json!({"id": id, "kind": "confirm", "title": id});
        let sub = |id: &str| json!({"id": id, "kind": "list", "title": id, "list": id});
        vec![
            (FORMAT_TOPIC, Value::Int(FORMAT)),
            (
                "/raptaboard/Checklists/Lists/after",
                text(
                    json!({"id": "after", "title": "After", "when": "match", "skip_reasons": ["No time"],
                    "steps": [step("look"), sub("arm"), step("end")]}),
                ),
            ),
            (
                "/raptaboard/Checklists/Lists/arm",
                text(json!({"id": "arm", "title": "Arm", "when": "repair",
                    "steps": [step("turn"), sub("hand")]})),
            ),
            (
                "/raptaboard/Checklists/Lists/hand",
                text(json!({"id": "hand", "title": "Hand", "steps": [
                    {"id": "grip", "kind": "watch", "title": "Grip", "skip_reasons": ["No hand"]}]})),
            ),
        ]
    }

    #[test]
    fn a_range_of_formats_fits() {
        let fits: Vec<FormatFit> = (1..=5).map(|n| FormatFit::within(n, 2, 4)).collect();
        let (old, new) = (FormatFit::RobotTooOld, FormatFit::RobotTooNew);
        let yes = FormatFit::Fits;
        assert_eq!(fits, [old, yes, yes, yes, new]);
        assert_eq!(FromRobot::default().format_fit(), None);
    }

    #[test]
    fn bar_items_are_in_order_and_unknown_kinds_are_left_out() {
        let item = |kind: &str, row: i64, order: i64| {
            let json =
                json!({"title": "A", "kind": kind, "topic": "/a", "row": row, "order": order});
            Value::String(json.to_string())
        };
        let sent = [
            ("/raptaboard/Menus/b", item("info", 3, 2)),
            ("/raptaboard/Menus/a", item("checkbox", 9, 1)),
            ("/raptaboard/Menus/button", item("button", 3, 0)),
            ("/raptaboard/Menus/c", item("choices", 1, 0)),
            ("/raptaboard/Menus/bad", Value::String("{}".into())),
        ];
        let values = sent.iter().map(|(t, v)| (*t, v)).collect();
        let mut robot = FromRobot::default();
        robot.update(&values);
        let ids = |row| -> Vec<String> {
            let (shown, _) = robot.bar_row(row);
            shown.iter().map(|i| i.id.clone()).collect()
        };
        assert_eq!(ids(3), ["a", "b"], "a row there isn't is the robot's own");
        assert_eq!(ids(1), ["c"]);
        assert_eq!(robot.unreadable, ["/raptaboard/Menus/bad"]);
        robot.update(&HashMap::new());
        assert!(robot.bar.is_empty(), "taken back");
    }

    #[test]
    fn lists_inside_lists_follow_their_headings() {
        let robot = read(&lists());
        let all = rows(&robot.lists, "after");
        let shown: Vec<String> = all
            .iter()
            .map(|r| format!("{}/{}", r.path.join("/"), r.step.id))
            .collect();
        assert_eq!(
            shown,
            [
                "after/look",
                "after/arm",
                "after/arm/turn",
                "after/arm/hand",
                "after/arm/hand/grip",
                "after/end"
            ]
        );
        assert_eq!(all.iter().filter(|r| r.is_heading()).count(), 2);
        assert!(rows(&robot.lists, "nope").is_empty());
    }

    #[test]
    fn a_list_that_contains_itself_ends() {
        let sub = |id: &str| json!({"id": id, "kind": "list", "title": id, "list": id});
        let robot = read(&[
            (
                "/raptaboard/Checklists/Lists/a",
                text(json!({"title": "A", "steps": [sub("b"), sub("a")]})),
            ),
            (
                "/raptaboard/Checklists/Lists/b",
                text(json!({"title": "B", "steps": [sub("a")]})),
            ),
        ]);
        assert_eq!(rows(&robot.lists, "a").len(), 3);
        let board = Board {
            lists: Lists {
                all: robot.lists,
                ..Lists::default()
            },
            ..Board::default()
        };
        assert_eq!(board.menu().0.len(), 2, "neither is hidden");
    }

    #[test]
    fn the_menu_keeps_parts_apart() {
        let board = board(&lists(), json!({}));
        let (whole, parts) = board.menu();
        let titles = |l: Vec<&List>| l.iter().map(|l| l.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(whole), ["After"]);
        assert_eq!(titles(parts), ["Arm", "Hand"], "by when they're for");
    }

    #[test]
    fn requests_name_the_step_or_the_list_around_it() {
        let board = board(
            &lists(),
            json!({"run": 7, "path": ["after", "arm", "hand"], "step": "grip", "try": 2,
                "phase": "waiting", "results": [
                    {"path": ["after"], "step": "arm", "try": 1, "result": "skip", "reason": "x"},
                    {"path": ["after", "arm", "hand"], "step": "grip", "try": 1, "result": "fail"}]}),
        );
        let (state, all) = (&board.now.state, &board.lists.run);
        assert!(state.going());
        assert_eq!(board.progress(), Some((3, 4)));
        assert_eq!(board.skip_reasons(), ["No hand"]);
        assert_eq!(
            state.last(&state.path, "grip").map(|r| r.result),
            Some(Outcome::Fail)
        );
        let skip = |depth| state.skip_list(all, depth).map(Json::Object);
        assert_eq!(
            skip(2),
            Some(
                json!({"action": "skip", "run": 7, "path": ["after", "arm"], "step": "hand", "try": 1})
            )
        );
        assert_eq!(
            skip(1),
            Some(json!({"action": "skip", "run": 7, "path": ["after"], "step": "arm", "try": 2}))
        );
        assert_eq!((skip(0), skip(3)), (None, None));
    }

    #[test]
    fn the_run_stops_in_front_of_a_list() {
        let at = |path: Json, step: &str| {
            let state = json!({"run": 7, "path": path, "step": step, "try": 1, "phase": "waiting"});
            board(&lists(), state)
        };
        let board = at(json!(["after"]), "arm");
        assert_eq!(board.next_list().unwrap().title, "Arm");
        assert_eq!(board.progress(), Some((2, 4)), "as its first step");
        assert!(!board.at_start());
        let board = at(json!(["after", "arm"]), "turn");
        assert!(board.next_list().is_none());
        assert_eq!(board.progress(), Some((2, 4)));
        assert!(at(json!(["after"]), "look").at_start());
    }

    #[test]
    fn what_a_later_format_adds_is_not_an_error() {
        let state: State = serde_json::from_value(json!({"run": 1, "path": ["a"], "step": "b",
            "try": 1, "phase": "floating", "result": "exploded", "new": 5}))
        .unwrap();
        assert_eq!(
            (state.phase, state.result),
            (Phase::Other, Some(Outcome::Stopped))
        );
        let step: Step = serde_json::from_value(json!({"id": "x", "kind": "dance"})).unwrap();
        assert_eq!(step.kind, Kind::Other);
    }

    #[test]
    fn a_widget_with_a_mistake_is_left_out_and_the_step_stays() {
        let at = |x: f64, width: f64| {
            json!({"title": "Beam", "type": "Boolean Box", "x": x, "y": 0.0, "width": width,
                "height": 128.0, "properties": {"topic": "/Beam"}})
        };
        let step = |widgets: Json| -> Step {
            serde_json::from_value(json!({"id": "beam", "kind": "watch", "widgets": widgets}))
                .unwrap()
        };
        let read = step(json!([
            at(0.0, 256.0),
            at(-5.0, 128.0),
            at(0.0, 1e9),
            at(0.0, 0.0),
            5,
            {}
        ]));
        assert_eq!(read.widgets.len(), 1);
        assert_eq!(read.widgets[0].topic(), Some("/Beam"));
        assert_eq!(step(json!("oops")).widgets, []);
        assert_eq!(step(json!("oops")).id, "beam");
    }

    #[test]
    fn a_list_is_the_same_after_it_was_kept() {
        let mut list: List = serde_json::from_value(json!({"id": "a", "title": "A",
            "when": "match", "steps": [{"id": "x", "kind": "run", "verdict": "both", "min": 0,
            "controller": {"port": 0, "button": "face_down"}, "new": 1, "widgets": [
                {"title": "Beam", "type": "Boolean Box", "x": 0.0, "y": 0.0, "width": 128.0,
                    "height": 128.0, "properties": {"topic": "/Beam"}}]},
            {"id": "y", "kind": "dance"}]}))
        .unwrap();
        list.version = "2".into();
        let kept = serde_json::to_string(&list).unwrap();
        assert_eq!(serde_json::from_str::<List>(&kept).unwrap(), list);
    }

    #[test]
    fn what_the_robot_says_about_the_step_and_what_it_suggests() {
        let step = text(json!({"run": "r", "turn": 3, "phase": "done", "passed": true}));
        let mut topics = lists();
        topics.push((STEP_TOPIC, step));
        topics.push((OFFER_TOPIC, Value::String("after".into())));
        let mut robot = read(&topics);
        assert_eq!((robot.step.turn, robot.step.passed), (3, true));
        assert_eq!(robot.offer, "after");
        topics.truncate(4);
        robot.update(&topics.iter().map(|(n, v)| (*n, v)).collect());
        assert_eq!((robot.step.turn, &*robot.offer), (0, ""));
    }

    #[test]
    fn changes_are_read_and_mistakes_are_named() {
        let mut topics = lists();
        topics.push((
            "/raptaboard/Checklists/Lists/bad",
            Value::String("{oops".into()),
        ));
        let mut robot = read(&topics);
        assert_eq!(robot.unreadable, ["/raptaboard/Checklists/Lists/bad"]);
        assert_eq!(robot.lists.len(), 3);
        // Fixed, another gone, and a list with another title.
        topics.pop();
        topics.pop();
        topics[2].1 = text(json!({"title": "New arm", "steps": []}));
        robot.update(&topics.iter().map(|(n, v)| (*n, v)).collect());
        assert!(robot.unreadable.is_empty());
        assert_eq!(robot.lists.len(), 2);
        assert_eq!(robot.lists["arm"].title, "New arm");
        // Another robot, without checklists.
        robot.update(&HashMap::new());
        assert!(robot.lists.is_empty() && robot.format.is_none());
    }

    /// The plan's example files can be read, whatever else changes.
    #[test]
    fn a_fingerprint_changes_with_what_the_robot_sends_only() {
        let list = json!({"id": "pit", "title": "Pit", "version": "1", "code": "main @ aaa",
            "steps": [{"id": "volts", "kind": "enter", "title": "Volts", "value": "number", "min": 11.8},
                {"id": "beam", "kind": "watch", "title": "Block it", "limit_s": 10.0}]});
        let read = |list: &Json| serde_json::from_value::<List>(list.clone()).unwrap();
        let first = read(&list).fingerprint();
        // Not to change: every saved run would look like another checklist.
        assert_eq!(first, "920538");
        let saved = serde_json::to_value(read(&list)).unwrap();
        assert_eq!(read(&saved), read(&list), "as it was before it was saved");
        let with = |path: &str, value: Json| {
            let mut list = list.clone();
            *list.pointer_mut(path).unwrap() = value;
            read(&list).fingerprint()
        };
        for (path, value) in [("/version", json!("2")), ("/code", json!("main @ bbb"))] {
            assert_eq!(with(path, value), first, "{path}");
        }
        for (path, value) in [
            ("/steps/0/min", json!(12.2)),
            ("/steps/0/title", json!("Battery")),
            // Only the robot uses this one.
            ("/steps/1/limit_s", json!(20.0)),
            ("/steps", json!([])),
        ] {
            assert_ne!(with(path, value), first, "{path}");
        }
    }

    #[test]
    fn the_schemas_examples_are_read() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/robot/examples");
        let (mut lists, mut steps, mut bar) = (0, 0, 0);
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            if name.ends_with(".list.json") {
                let list: List = serde_json::from_str(&text).expect(&name);
                assert!(
                    !list.steps.is_empty() && !list.title.is_empty(),
                    "{name}: {list:?}"
                );
                lists += 1;
            } else if name.ends_with(".step.json") {
                let step: StepNow = serde_json::from_str(&text).expect(&name);
                assert!(!step.run.is_empty() && step.turn > 0, "{name}");
                steps += 1;
            } else if name.ends_with(".bar.json") {
                let item: BarItem = serde_json::from_str(&text).expect(&name);
                assert_ne!(item.kind, BarKind::Other, "{name}");
                bar += 1;
            }
        }
        assert!(lists >= 5 && steps >= 3, "{lists} lists, {steps} steps");
        assert!(bar >= 2, "{bar} for the bars");
    }
}
