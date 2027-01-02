//! `raptaboard-cli check`: finds mistakes in checklists, pages and
//! bar items (`docs/checklists.md`), in files or on a running robot or sim.
//!
//! Three kinds of check:
//!
//! - each one's JSON against its schema in `schemas/robot/`, which is
//!   built in ([`crate::json_schema`]);
//! - what a schema can't say: ids used twice, lists and pages that don't
//!   exist, lists that contain themselves, widgets and settings raptaboard
//!   doesn't have, widgets on top of each other;
//! - with a robot or sim, topics that nothing publishes.
//!
//! A [`Finding`] is a mistake, or only worth a look: a topic may come later,
//! such as in Utility mode.
//!
//! Written by Claude.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use nt4::{Topic, Value};
use raptaboard_layout::overlap::{Piece, Problem, problems};
use raptaboard_layout::{ElasticLayout, GridLayout, Tab, WidgetContainer};
use serde_json::{Map, Value as Json};

use crate::connection::{AddressMode, resolve};
use crate::deck::action::{DECK_ACTION, DECK_LONG_ACTION, KeyAction};
use crate::deck::model::DeckModel;
use crate::json_schema;
use crate::nt::{ConnectionStatus, NtConnection};
use crate::types::from_robot::{
    BAR, BAR_MOST, CONTROLS_TOPIC, FORMAT, FORMAT_TOPIC, FormatFit, FromRobot, LIBRARY_TOPIC,
    LISTS, OFFER_TOPIC, PAGES, STEP_TOPIC,
};
use crate::widgets::setting_kinds::kind_of;
use crate::widgets::{self, builtin::field::target::TARGET_TOPIC, catalog, group, list_layout};

/// Where the library puts a step's own light or number: there only while
/// the step is open, so never missed.
const READINGS: &str = "/raptaboard/Checklists/Readings/";
/// The most time a server gets to answer, and then to send everything.
const PATIENCE: Duration = Duration::from_secs(10);
/// With no new topics for this long, they're all there.
const QUIET: Duration = Duration::from_secs(1);

/// What one piece of JSON is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A checklist (`/raptaboard/Checklists/Lists/<id>`).
    List,
    /// A page (`/raptaboard/Pages/<id>`).
    Page,
    /// A menu, checkbox or label (`/raptaboard/Menus/<id>`).
    Bar,
    /// The open step (`/raptaboard/Checklists/Step`).
    Step,
    /// The open page's controls (`/raptaboard/PageControls`).
    Controls,
    /// A raptaboard layout file, such as one from **Copy as page**.
    Layout,
}

impl Kind {
    /// What `json` is by its keys, or `None` if it's none of them. A step
    /// and controls are never in a file of their own.
    fn of(json: &Json) -> Option<Kind> {
        let has = |key: &str| json.get(key).is_some();
        if has("steps") {
            Some(Kind::List)
        } else if has("tabs") {
            Some(Kind::Layout)
        } else if has("tab") {
            Some(Kind::Page)
        } else if has("kind") && has("topic") {
            Some(Kind::Bar)
        } else {
            None
        }
    }

    /// Its schema, or `None` for a layout file.
    fn schema(self) -> Option<&'static Json> {
        macro_rules! schema {
            ($name:literal) => {{
                static SCHEMA: LazyLock<Json> = LazyLock::new(|| {
                    let text =
                        include_str!(concat!("../../../schemas/robot/", $name, ".schema.json"));
                    serde_json::from_str(text).expect("a built-in schema")
                });
                Some(&*SCHEMA)
            }};
        }
        match self {
            Kind::List => schema!("list"),
            Kind::Page => schema!("page"),
            Kind::Bar => schema!("bar"),
            Kind::Step => schema!("step"),
            Kind::Controls => schema!("controls"),
            Kind::Layout => None,
        }
    }
}

/// One checklist, page or other piece of JSON to check.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Its file or topic, for messages.
    pub from: String,
    /// What it is.
    pub kind: Kind,
    /// The last part of its topic, which has to be its id.
    pub topic_id: Option<String>,
    /// What it says.
    pub json: Json,
}

/// Something wrong, or worth a look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file or topic it's in.
    pub from: String,
    /// What's wrong and where in it: `step 3 "beam": "limit_s" has to …`.
    pub says: String,
    /// Certainly wrong. Otherwise it may be meant that way.
    pub mistake: bool,
    /// The widgets on a page or tab it's about, to point them out there.
    pub widgets: Vec<OnPage>,
}

/// One widget, Group or List Layout on a page, or on a layout's tab.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OnPage {
    /// The layout's tab it's on, counted from 0; `None` on a robot's page.
    pub tab: Option<usize>,
    /// The deck model, if it's on the page's Stream Deck keys.
    pub deck: Option<String>,
    /// Its place in [`GridLayout::pieces`]: widgets, then lists.
    pub piece: usize,
}

/// Where in a file or topic something is.
#[derive(Debug, Clone, Default)]
struct Place {
    /// From the outside in: `["deck \"mk2\"", "Label \"Off\""]`.
    names: Vec<String>,
    /// The layout's tab, inside a layout.
    tab: Option<usize>,
    /// The deck model, inside a page's keys.
    deck: Option<String>,
    /// The widget on a page this is in.
    widget: Option<OnPage>,
}

impl Place {
    /// `name`, inside this.
    fn inside(&self, name: impl Into<String>) -> Place {
        let mut place = self.clone();
        place.names.push(name.into());
        place
    }

    /// The `piece`th thing on this tab, to point it out.
    fn piece(&self, piece: usize) -> OnPage {
        OnPage {
            tab: self.tab,
            deck: self.deck.clone(),
            piece,
        }
    }

    /// The `piece`th thing on this tab, called `name`.
    fn on_tab(&self, piece: usize, name: impl Into<String>) -> Place {
        Place {
            widget: Some(self.piece(piece)),
            ..self.inside(name)
        }
    }
}

/// Everything found.
#[derive(Debug, Default)]
struct Report {
    findings: Vec<Finding>,
    /// Topics nothing publishes, by the file or topic naming them, with
    /// each place that does.
    missing: BTreeMap<(String, String), Vec<Place>>,
}

impl Report {
    fn add(&mut self, mistake: bool, from: &str, place: &Place, says: String) {
        let names: String = place.names.iter().map(|p| format!("{p}: ")).collect();
        let finding = Finding {
            from: from.to_owned(),
            says: names + &says,
            mistake,
            widgets: place.widget.iter().cloned().collect(),
        };
        // Two alike, such as two keys with one name, are one to read.
        let same = |f: &&mut Finding| f.from == finding.from && f.says == finding.says;
        if let Some(same) = self.findings.iter_mut().find(same) {
            same.widgets.extend(finding.widgets);
        } else {
            self.findings.push(finding);
        }
    }

    fn mistake(&mut self, from: &str, place: &Place, says: impl Into<String>) {
        self.add(true, from, place, says.into());
    }

    fn look(&mut self, from: &str, place: &Place, says: impl Into<String>) {
        self.add(false, from, place, says.into());
    }

    /// Says each missing topic once, however many widgets and keys want it.
    fn say_missing(&mut self) {
        for ((from, topic), places) in std::mem::take(&mut self.missing) {
            let mut says = format!("nothing publishes {topic:?}");
            let mut names: Vec<String> = places.iter().map(|p| p.names.join(", ")).collect();
            let mut seen = BTreeSet::new();
            names.retain(|n| seen.insert(n.clone()));
            if let Some(first) = names.first().filter(|n| !n.is_empty()) {
                says += &format!(", for {first}");
            }
            if names.len() > 1 {
                says += &format!(" and {} more", names.len() - 1);
            }
            self.findings.push(Finding {
                from,
                says,
                mistake: false,
                widgets: places.into_iter().filter_map(|p| p.widget).collect(),
            });
        }
    }
}

/// Checks `items` together, as lists name other lists and pages. `topics`
/// are the server's, to find those nothing publishes; `None` for files.
///
/// ```
/// use raptaboard::robot_check::{Item, Kind, check};
/// let list = serde_json::json!({"id": "pit", "title": "Pit",
///     "steps": [{"id": "feeder", "kind": "list", "title": "Feeder", "list": "feeder"}]});
/// let pit = Item { from: "pit.json".into(), kind: Kind::List, topic_id: None, json: list };
/// let found = check(&[pit], None);
/// assert_eq!(found[0].says, r#"step 1 "feeder": there's no list "feeder" in these files"#);
/// assert!(found[0].mistake);
/// ```
pub fn check(items: &[Item], topics: Option<&[Topic]>) -> Vec<Finding> {
    let mut report = Report::default();
    let known = Known::new(items, topics);
    for item in items {
        if let Some(schema) = item.kind.schema() {
            for wrong in json_schema::check(schema, &item.json) {
                let mut says = wrong.says;
                if says == r#""ask" isn't used here"# {
                    says += r#": set "verdict" to "operator" or "both""#;
                }
                let place = Place {
                    names: wrong.place,
                    ..Place::default()
                };
                report.mistake(&item.from, &place, says);
            }
        }
        let id = text(&item.json, "id");
        if let (Some(topic_id), Some(id)) = (&item.topic_id, id)
            && topic_id != id
        {
            let says = format!("its id is {id:?}, and has to be {topic_id:?} as in its topic");
            report.mistake(&item.from, &Place::default(), says);
        }
        match item.kind {
            Kind::List => check_list(&mut report, item, &known),
            Kind::Page => check_page(&mut report, item, &known),
            Kind::Bar => {
                if let Some(topic) = text(&item.json, "topic") {
                    known.look_for(&mut report, &item.from, &Place::default(), topic);
                }
            }
            Kind::Layout => check_layout(&mut report, item, &known),
            Kind::Step | Kind::Controls => {}
        }
    }
    check_ids(&mut report, items);
    check_loops(&mut report, items);
    check_rows(&mut report, items);
    report.say_missing();
    report.findings
}

/// The text at `key` in the object `json`.
fn text<'a>(json: &'a Json, key: &str) -> Option<&'a str> {
    json.get(key)?.as_str()
}

/// The list at `key`, or an empty one.
fn list<'a>(json: &'a Json, key: &str) -> &'a [Json] {
    let list = json.get(key).and_then(Json::as_array);
    list.map_or(&[], Vec::as_slice)
}

/// What there is to refer to.
struct Known<'a> {
    lists: BTreeSet<&'a str>,
    pages: BTreeSet<&'a str>,
    /// The server's topics and their types, if there's a server.
    topics: Option<BTreeMap<&'a str, String>>,
    /// Each widget's and container's settings, by every name it has.
    settings: &'static HashMap<String, BTreeSet<String>>,
}

/// Each widget's and container's settings from the catalog, made once: the
/// window checks every second.
static SETTINGS: LazyLock<HashMap<String, BTreeSet<String>>> = LazyLock::new(|| {
    let catalog = catalog::catalog();
    let strings = |list: &Json| -> Vec<String> {
        let list = list.as_array().into_iter().flatten();
        list.filter_map(Json::as_str).map(str::to_owned).collect()
    };
    let mut settings = HashMap::new();
    for each in ["widgets", "containers"]
        .iter()
        .flat_map(|k| list(&catalog, k))
    {
        let mut keys: BTreeSet<String> = strings(&each["settings"]).into_iter().collect();
        keys.extend(strings(&catalog["common_settings"]));
        keys.extend(strings(&catalog["deck"]["settings"]));
        let name = text(each, "name").unwrap_or_default().to_owned();
        for name in std::iter::once(name).chain(strings(&each["also"])) {
            settings.insert(name, keys.clone());
        }
    }
    settings
});

impl<'a> Known<'a> {
    fn new(items: &'a [Item], topics: Option<&'a [Topic]>) -> Known<'a> {
        let ids = |kind| {
            let of_kind = items.iter().filter(move |i| i.kind == kind);
            of_kind
                .filter_map(|i| i.topic_id.as_deref().or_else(|| text(&i.json, "id")))
                .collect()
        };
        Known {
            lists: ids(Kind::List),
            pages: ids(Kind::Page),
            topics: topics.map(|t| t.iter().map(|t| (&*t.name, t.ty.to_string())).collect()),
            settings: &SETTINGS,
        }
    }

    /// "in these files", or "on the robot".
    fn here(&self) -> &'static str {
        match self.topics {
            Some(_) => "on this server",
            None => "in these files",
        }
    }

    /// Says so if nothing publishes `topic`, a topic or a table.
    fn look_for(&self, report: &mut Report, from: &str, place: &Place, topic: &str) {
        let Some(topics) = &self.topics else { return };
        let table = format!("{}/", topic.trim_end_matches('/'));
        let in_it = topics.range(&*table..).next();
        let there =
            topics.contains_key(topic) || in_it.is_some_and(|(name, _)| name.starts_with(&table));
        if !there && !topic.trim().is_empty() && !topic.starts_with(READINGS) {
            let key = (from.to_owned(), topic.to_owned());
            report.missing.entry(key).or_default().push(place.clone());
        }
    }
}

fn check_list(report: &mut Report, item: &Item, known: &Known) {
    let from = &item.from;
    let page = |report: &mut Report, place: &Place, json: &Json| {
        if let Some(id) = text(json, "page").filter(|id| !known.pages.contains(id)) {
            report.mistake(
                from,
                place,
                format!("there's no page {id:?} {}", known.here()),
            );
        }
    };
    page(report, &Place::default(), &item.json);
    let mut seen = BTreeSet::new();
    for (i, step) in list(&item.json, "steps").iter().enumerate() {
        let id = text(step, "id");
        let called = id.or_else(|| text(step, "title"));
        let called = called.map(|name| format!(" {name:?}")).unwrap_or_default();
        let place = Place::default().inside(format!("step {}{called}", i + 1));
        if let Some(id) = id.filter(|id| !seen.insert(*id)) {
            let says = format!("an earlier step has the id {id:?} too");
            report.mistake(from, &place, says);
        }
        page(report, &place, step);
        if let Some(id) = text(step, "list").filter(|id| !known.lists.contains(id)) {
            report.mistake(
                from,
                &place,
                format!("there's no list {id:?} {}", known.here()),
            );
        }
        let limit = |key: &str| step.get(key).and_then(Json::as_f64);
        if let (Some(min), Some(max)) = (limit("min"), limit("max"))
            && min > max
        {
            let says = format!("\"min\" ({min}) is more than \"max\" ({max})");
            report.mistake(from, &place, says);
        }
        for topic in list(step, "live").iter().filter_map(Json::as_str) {
            known.look_for(report, from, &place, topic);
        }
        // Any the schema refused are left out.
        let widgets: Vec<WidgetContainer> = list(step, "widgets")
            .iter()
            .filter_map(|w| serde_json::from_value(w.clone()).ok())
            .collect();
        check_widgets(report, from, &place, &widgets, known);
    }
}

fn check_page(report: &mut Report, item: &Item, known: &Known) {
    if let Some(tab) = item.json.get("tab").filter(|t| t.is_object()) {
        check_tab(report, &item.from, &Place::default(), tab, known);
    }
    for deck in list(&item.json, "decks") {
        let model = deck
            .pointer("/deck/model")
            .and_then(Json::as_str)
            .unwrap_or("?");
        let place = Place {
            deck: Some(model.to_owned()),
            ..Place::default().inside(format!("deck {model:?}"))
        };
        check_tab(report, &item.from, &place, deck, known);
    }
}

fn check_layout(report: &mut Report, item: &Item, known: &Known) {
    // raptaboard opens no other version, whatever else is right in it.
    let says = match item.json.get("version") {
        None => Some("it has no \"version\": it has to be 1.0".to_owned()),
        Some(version) => {
            let opens = version.as_f64().is_some_and(|v| (1.0..2.0).contains(&v));
            (!opens).then(|| format!("raptaboard can't open version {version}, only 1.0"))
        }
    };
    if let Some(says) = says {
        report.mistake(&item.from, &Place::default(), says);
    }
    for (i, tab) in list(&item.json, "tabs").iter().enumerate() {
        let name = text(tab, "name").unwrap_or("?");
        let place = Place {
            tab: Some(i),
            ..Place::default().inside(format!("tab {name:?}"))
        };
        check_tab(report, &item.from, &place, tab, known);
    }
}

fn check_tab(report: &mut Report, from: &str, place: &Place, tab: &Json, known: &Known) {
    let tab: Tab = match serde_json::from_value(tab.clone()) {
        Ok(tab) => tab,
        Err(e) => return report.mistake(from, place, format!("its tab can't be read: {e}")),
    };
    let grid = &tab.grid_layout;
    if place.names.is_empty() && grid.containers.is_empty() && grid.layouts.is_empty() {
        report.mistake(from, place, "the page has no widgets");
    }
    for (i, w) in grid.containers.iter().enumerate() {
        let place = place.on_tab(i, widget_name(w));
        check_widget(report, from, &place, w, known);
    }
    for (i, l) in grid.layouts.iter().enumerate() {
        let name = format!("{} {:?}", l.layout_type, l.title);
        let place = place.on_tab(grid.containers.len() + i, name);
        if l.layout_type == group::TYPE_NAME || l.layout_type == list_layout::TYPE_NAME {
            check_settings(report, from, &place, &l.layout_type, &l.properties, known);
        } else {
            let says = format!("raptaboard has no container {:?}", l.layout_type);
            report.mistake(from, &place, says);
        }
        if l.layout_type == group::TYPE_NAME {
            check_widgets(report, from, &place, &l.children, known);
        } else {
            for w in &l.children {
                check_widget(report, from, &place.inside(widget_name(w)), w, known);
            }
        }
    }
    let names: Vec<String> = grid
        .containers
        .iter()
        .map(widget_name)
        .chain(
            grid.layouts
                .iter()
                .map(|l| format!("{} {:?}", l.layout_type, l.title)),
        )
        .collect();
    check_overlaps(report, from, place, &grid.pieces(), &names, true);
    if let Some(model) = DeckModel::of_tab(&tab) {
        check_keys(report, from, place, grid, model, &names);
    }
}

/// Widgets on a Deck tab that aren't on the deck's keys: they don't show.
fn check_keys(
    report: &mut Report,
    from: &str,
    place: &Place,
    grid: &GridLayout,
    model: DeckModel,
    names: &[String],
) {
    let (width, height) = model.size(raptaboard_layout::DEFAULT_GRID_SIZE.into());
    for (i, (piece, name)) in grid.pieces().iter().zip(names).enumerate() {
        let r = piece.rect;
        if r.x + r.width > width + 0.5 || r.y + r.height > height + 0.5 {
            let says = format!("it isn't on the keys of a {}", model.name);
            report.look(from, &place.on_tab(i, name), says);
        }
    }
}

/// Widgets side by side: on a step, or in a Group.
fn check_widgets(
    report: &mut Report,
    from: &str,
    place: &Place,
    all: &[WidgetContainer],
    known: &Known,
) {
    for w in all {
        check_widget(report, from, &place.inside(widget_name(w)), w, known);
    }
    let pieces: Vec<Piece> = all
        .iter()
        .map(|w| Piece::of(w.rect, &w.properties))
        .collect();
    let names: Vec<String> = all.iter().map(widget_name).collect();
    check_overlaps(report, from, place, &pieces, &names, false);
}

fn check_overlaps(
    report: &mut Report,
    from: &str,
    place: &Place,
    pieces: &[Piece],
    names: &[String],
    on_tab: bool,
) {
    let found = problems(pieces);
    for problem in &found {
        let (which, says) = match problem {
            Problem::Overlap(a, b) => {
                let says = format!("{} and {} overlap", names[*a], names[*b]);
                (vec![*a, *b], says)
            }
            // Said once: those that overlap and shouldn't are enough.
            Problem::Hidden(i) => {
                let said = |p: &Problem| matches!(p, Problem::Overlap(a, b) if a == i || b == i);
                if found.iter().any(said) {
                    continue;
                }
                let says = format!("{} is hidden by those in front of it", names[*i]);
                (vec![*i], says)
            }
        };
        // In a Group, or on a step, `place` says where already.
        for piece in which {
            let widget = (place.widget.clone()).or_else(|| on_tab.then(|| place.piece(piece)));
            let place = Place {
                widget,
                ..place.clone()
            };
            report.mistake(from, &place, &*says);
        }
    }
}

/// `Radial Gauge "Speed"`.
fn widget_name(w: &WidgetContainer) -> String {
    format!("{} {:?}", w.widget_type, w.title)
}

fn check_widget(
    report: &mut Report,
    from: &str,
    place: &Place,
    w: &WidgetContainer,
    known: &Known,
) {
    if w.widget_type.starts_with("plugin:") {
        // This program loads no plugins, so it can't know its settings.
    } else if known.settings.contains_key(&w.widget_type) {
        check_settings(report, from, place, &w.widget_type, &w.properties, known);
    } else {
        let says = format!("raptaboard has no widget {:?}", w.widget_type);
        report.mistake(from, place, says);
    }
    let Some(topics) = &known.topics else { return };
    let mut wanted = Vec::new();
    topics_in(&w.properties, &mut wanted);
    for topic in wanted {
        known.look_for(report, from, place, topic);
    }
    if let (Some(ty), Some(topic), None) =
        (widgets::find(&w.widget_type), w.topic(), w.struct_meta())
        && let Some(nt_type) = topics.get(topic)
        && ty.bound()
        && !ty.shows(nt_type)
    {
        let says = format!("it can't show {topic:?}, which is a {nt_type}");
        report.mistake(from, place, says);
    }
}

/// `value` as JSON, cut off if it's long.
fn short(value: &Json) -> String {
    const MOST: usize = 40;
    let text = value.to_string();
    match text.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

fn check_settings(
    report: &mut Report,
    from: &str,
    place: &Place,
    name: &str,
    properties: &Map<String, Json>,
    known: &Known,
) {
    let Some(settings) = known.settings.get(name) else {
        return;
    };
    for (key, value) in properties {
        if !settings.contains(key) {
            report.mistake(from, place, format!("a {name} has no setting {key:?}"));
        } else if let Some(kind) = kind_of(key).filter(|k| !k.fits(value)) {
            let says = format!(
                "{key:?} has to be {}, and is {}",
                kind.words(),
                short(value)
            );
            report.mistake(from, place, says);
        }
    }
}

/// The topics a widget's settings name, wherever they are: its own, a rule's,
/// a graph line's. Not those raptaboard publishes itself.
fn topics_in<'a>(settings: &'a Map<String, Json>, wanted: &mut Vec<&'a str>) {
    for (key, value) in settings {
        let action = key == DECK_ACTION || key == DECK_LONG_ACTION;
        if key == TARGET_TOPIC
            || (action && KeyAction::from_json(value).is_some_and(|a| a.publish_as().is_some()))
        {
            continue;
        }
        match value {
            Json::String(topic) if key == "topic" || key.ends_with("_topic") => {
                wanted.push(topic);
            }
            Json::Object(inside) => topics_in(inside, wanted),
            Json::Array(all) => {
                let objects = all.iter().filter_map(Json::as_object);
                objects.for_each(|inside| topics_in(inside, wanted));
            }
            _ => {}
        }
    }
}

/// Two of a kind with one id. On a server each has a topic of its own, so
/// only files can.
fn check_ids(report: &mut Report, items: &[Item]) {
    let mut first: BTreeMap<(Kind, &str), &str> = BTreeMap::new();
    for item in items.iter().filter(|i| i.topic_id.is_none()) {
        let Some(id) = text(&item.json, "id") else {
            continue;
        };
        if let Some(other) = first.get(&(item.kind, id)) {
            let says = format!("{other} has the id {id:?} too");
            report.mistake(&item.from, &Place::default(), says);
        } else {
            first.insert((item.kind, id), &item.from);
        }
    }
}

/// Lists that contain themselves, through others or not: each loop once.
fn check_loops(report: &mut Report, items: &[Item]) {
    let mut inside: BTreeMap<&str, (&str, Vec<&str>)> = BTreeMap::new();
    for item in items.iter().filter(|i| i.kind == Kind::List) {
        let id = item.topic_id.as_deref().or_else(|| text(&item.json, "id"));
        let Some(id) = id else { continue };
        let steps = list(&item.json, "steps").iter();
        let lists = steps.filter_map(|s| text(s, "list")).collect();
        inside.insert(id, (&item.from, lists));
    }
    let mut told: BTreeSet<&str> = BTreeSet::new();
    for (&start, &(from, _)) in &inside {
        if told.contains(start) {
            continue;
        }
        // Every list reachable from here, with the way there.
        let mut ways: Vec<Vec<&str>> = vec![vec![start]];
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let Some(way) = ways.pop() {
            let here = way.last().and_then(|id| inside.get(id));
            for &next in here.map_or(&[][..], |(_, lists)| lists) {
                let way = [&*way, &[next]].concat();
                if next == start {
                    let says = format!("the list contains itself: {}", way.join(" → "));
                    report.mistake(from, &Place::default(), says);
                    told.extend(way);
                    ways.clear();
                    break;
                }
                if seen.insert(next) {
                    ways.push(way);
                }
            }
        }
    }
}

/// Rows of the bars with more than fit: the rest aren't shown.
fn check_rows(report: &mut Report, items: &[Item]) {
    let mut rows: BTreeMap<u64, Vec<&Item>> = BTreeMap::new();
    for item in items.iter().filter(|i| i.kind == Kind::Bar) {
        let row = item.json.get("row").and_then(Json::as_u64).unwrap_or(3);
        rows.entry(row).or_default().push(item);
    }
    let [own, others] = BAR_MOST;
    for (row, items) in rows {
        let most = if row == 3 { own } else { others };
        if items.len() > most {
            let says = format!("row {row} has {} items, and only {most} fit", items.len());
            report.mistake(BAR.trim_end_matches('/'), &Place::default(), says);
        }
    }
}

/// The items in `paths`: files, or folders' `.json` files. With what's wrong
/// with those that can't be read, or aren't any [`Kind`]. In a folder, others
/// are only worth a look.
pub fn from_files(paths: &[PathBuf]) -> (Vec<Item>, Vec<Finding>) {
    let mut report = Report::default();
    let mut items = Vec::new();
    let mut read = |report: &mut Report, path: &Path, named: bool| {
        let from = path.display().to_string();
        let json = std::fs::read_to_string(path)
            .map_err(|e| format!("can't be read: {e}"))
            .and_then(|text| {
                // Windows' Notepad may start a file with this mark.
                let text = text.trim_start_matches('\u{feff}');
                serde_json::from_str::<Json>(text).map_err(|e| format!("isn't JSON: {e}"))
            });
        match json {
            Err(says) => report.mistake(&from, &Place::default(), says),
            Ok(json) => match Kind::of(&json) {
                Some(kind) => items.push(Item {
                    from,
                    kind,
                    topic_id: None,
                    json,
                }),
                None => {
                    let says = "isn't a checklist, a page, an item for the bars or a layout";
                    report.add(named, &from, &Place::default(), says.to_owned());
                }
            },
        }
    };
    for path in paths {
        if !path.is_dir() {
            read(&mut report, path, true);
            continue;
        }
        let files = std::fs::read_dir(path).into_iter().flatten().flatten();
        let mut files: Vec<PathBuf> = files
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        if files.is_empty() {
            report.mistake(
                &path.display().to_string(),
                &Place::default(),
                "there are no .json files in it",
            );
        }
        for file in files {
            read(&mut report, &file, false);
        }
    }
    (items, report.findings)
}

/// The items robot code publishes, from the server's `topics` with their
/// values, and what's wrong with the topics themselves.
pub fn from_topics(topics: &[Topic]) -> (Vec<Item>, Vec<Finding>) {
    let mut report = Report::default();
    let mut items = Vec::new();
    let mut offer = None;
    let mut format = None;
    for topic in topics.iter().filter(|t| FromRobot::wants(&t.name)) {
        let from = topic.name.to_string();
        let value = topic.value.as_ref().map(|v| &v.value);
        if from == FORMAT_TOPIC {
            format = value;
            continue;
        }
        let Some(Value::String(text)) = value else {
            let says = match value {
                Some(_) => format!("has to be a string or json topic, and is a {}", topic.ty),
                None => "nothing was sent on it".to_owned(),
            };
            report.mistake(&from, &Place::default(), says);
            continue;
        };
        if from == LIBRARY_TOPIC {
            continue; // Any text will do.
        }
        if from == OFFER_TOPIC {
            offer = Some(text).filter(|id| !id.is_empty());
            continue;
        }
        let (kind, topic_id) = if let Some(id) = from.strip_prefix(LISTS) {
            (Kind::List, Some(id))
        } else if let Some(id) = from.strip_prefix(PAGES) {
            (Kind::Page, Some(id))
        } else if let Some(id) = from.strip_prefix(BAR) {
            (Kind::Bar, Some(id))
        } else if from == STEP_TOPIC {
            (Kind::Step, None)
        } else {
            debug_assert_eq!(from, CONTROLS_TOPIC);
            (Kind::Controls, None)
        };
        let topic_id = topic_id.map(str::to_owned);
        match serde_json::from_str(text) {
            Ok(json) => items.push(Item {
                from,
                kind,
                topic_id,
                json,
            }),
            Err(e) => report.mistake(&from, &Place::default(), format!("isn't JSON: {e}")),
        }
    }
    let format_says = match format {
        Some(Value::Int(theirs)) => match FormatFit::of(*theirs) {
            FormatFit::Fits => None,
            FormatFit::RobotTooOld => Some(format!(
                "is {theirs}, too old for this raptaboard: update the robot's raptaboard library"
            )),
            FormatFit::RobotTooNew => Some(format!("is {theirs}, which needs a newer raptaboard")),
        },
        _ => Some(format!(
            "has to be the integer {FORMAT}: the version of the format"
        )),
    };
    if let Some(says) = format_says.filter(|_| !items.is_empty()) {
        report.mistake(FORMAT_TOPIC, &Place::default(), says);
    }
    if let Some(id) = offer {
        let is_it = |i: &Item| i.kind == Kind::List && i.topic_id.as_ref() == Some(id);
        if !items.iter().any(is_it) {
            report.mistake(
                OFFER_TOPIC,
                &Place::default(),
                format!("there's no list {id:?}"),
            );
        }
    }
    (items, report.findings)
}

/// The open `layout` as an item, called `from`.
pub fn from_layout(from: String, layout: &ElasticLayout) -> Item {
    Item {
        from,
        kind: Kind::Layout,
        topic_id: None,
        json: serde_json::to_value(layout).unwrap_or_default(),
    }
}

/// Every topic of the server at `host`, with the values of robot code's
/// checklists and pages; or why not, such as no server there.
fn read_server(host: &str, port: u16, patience: Duration) -> Result<Vec<Topic>, String> {
    let mut nt = NtConnection::new().map_err(|e| format!("can't start networking: {e}"))?;
    nt.set_target(Some(host), port);
    let pause = || std::thread::sleep(Duration::from_millis(20));
    let begun = Instant::now();
    while !matches!(nt.status(), ConnectionStatus::Connected { .. }) {
        if begun.elapsed() > patience {
            return Err(format!(
                "nothing answered at {host}, port {port}. Is the robot or the sim running?"
            ));
        }
        pause();
    }
    let begun = Instant::now();
    let (mut count, mut since) = (0, Instant::now());
    loop {
        let topics = nt.topics();
        let wanted: Vec<String> = topics
            .iter()
            .filter(|t| FromRobot::wants(&t.name))
            .map(|t| t.name.to_string())
            .collect();
        let waiting = topics
            .iter()
            .any(|t| FromRobot::wants(&t.name) && t.value.is_none());
        nt.watch_values(wanted);
        if topics.len() != count {
            (count, since) = (topics.len(), Instant::now());
        }
        if (since.elapsed() > QUIET && !waiting) || begun.elapsed() > patience {
            return Ok(topics);
        }
        pause();
    }
}

/// What `check` is asked to do.
#[derive(Debug, Clone, PartialEq, Eq, clap::Args)]
pub struct Check {
    /// Files to check, or folders of them: checklists, pages and items for
    /// the bars as JSON, and layout files. Give all that name each other.
    #[arg(
        value_name = "FILE",
        required_unless_present = "address",
        conflicts_with = "address"
    )]
    pub files: Vec<PathBuf>,
    /// Check what a running robot or sim publishes: ds, team, mdns, wifi,
    /// sim, or a host name or IP.
    #[arg(long, value_name = "WHERE")]
    pub address: Option<String>,
    /// The team number, for --address team (else the one in Settings).
    #[arg(long, value_name = "N", conflicts_with = "files", value_parser = clap::value_parser!(u32).range(1..=99999))]
    pub team: Option<u32>,
    /// The NetworkTables server's port (else the one in Settings, or 5810).
    #[arg(long, value_name = "N", conflicts_with = "files", value_parser = clap::value_parser!(u16).range(1..))]
    pub port: Option<u16>,
    /// Fail for things worth a look too, not only for mistakes.
    #[arg(long)]
    pub strict: bool,
}

/// Runs `check`. `team` and `port` are those in the settings. Returns
/// what to print, and the exit code: 0 with no mistakes, 1 with some, 2 if there was nothing
/// to check, such as no robot.
pub fn run(ask: &Check, team: Option<u32>, port: Option<u16>) -> (String, i32) {
    let (items, mut findings, topics) = match &ask.address {
        None => {
            let (items, findings) = from_files(&ask.files);
            (items, findings, None)
        }
        Some(address) => {
            let (mode, custom) = AddressMode::from_keyword(address);
            let team = ask.team.or(team).unwrap_or(0);
            let port = ask.port.or(port).unwrap_or(nt4::proto::ROBOT_CODE_PORT);
            let host = if mode == AddressMode::DriverStation {
                from_driver_station(PATIENCE)
            } else {
                resolve(mode, team, &custom)
            };
            let Some(host) = host else {
                let why = match mode {
                    AddressMode::DriverStation => {
                        "the Driver Station on this computer gave no robot's address"
                    }
                    _ => "which team? Add --team and its number",
                };
                return (format!("{why}\n"), 2);
            };
            let topics = match read_server(&host, port, PATIENCE) {
                Ok(topics) => topics,
                Err(why) => return (format!("{why}\n"), 2),
            };
            let (items, findings) = from_topics(&topics);
            if items.is_empty() && findings.is_empty() {
                let why = format!("Robot code at {host} publishes no checklists or pages.\n");
                return (why, 2);
            }
            (items, findings, Some(topics))
        }
    };
    findings.extend(check(&items, topics.as_deref()));
    let mistakes = findings.iter().filter(|f| f.mistake).count();
    let failed = mistakes > 0 || (ask.strict && !findings.is_empty());
    (told(&items, &findings), i32::from(failed))
}

/// The robot's address from the Driver Station, if it has one in time.
fn from_driver_station(patience: Duration) -> Option<String> {
    let lookup = crate::driver_station::DsLookup::start();
    let begun = Instant::now();
    while lookup.robot_ip().is_none() && begun.elapsed() < patience {
        std::thread::sleep(Duration::from_millis(50));
    }
    lookup.robot_ip()
}

/// Findings by file or topic, then a [`summary`]: the report to read in a
/// terminal, or to send to someone.
pub fn told(items: &[Item], findings: &[Finding]) -> String {
    let mut out = String::new();
    let froms: BTreeSet<&str> = findings.iter().map(|f| &*f.from).collect();
    for from in froms {
        let _ = writeln!(out, "{from}");
        let here = findings.iter().filter(|f| f.from == from);
        let (wrong, look): (Vec<_>, Vec<_>) = here.partition(|f| f.mistake);
        for f in wrong {
            let _ = writeln!(out, "  mistake: {}", f.says);
        }
        for f in look {
            let _ = writeln!(out, "  look at: {}", f.says);
        }
        out.push('\n');
    }
    let _ = writeln!(out, "{}", summary(items, findings));
    if findings
        .iter()
        .any(|f| f.says.contains("nothing publishes"))
    {
        out += "A topic may come later, such as in Utility mode or once a command has run.\n";
    }
    out
}

/// How it went, in a line: `Checked 3 checklists, 1 page: no mistakes.`
pub fn summary(items: &[Item], findings: &[Finding]) -> String {
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let of = |kind| items.iter().filter(|i| i.kind == kind).count();
    let checked: Vec<String> = [
        count(of(Kind::List), "checklist", "checklists"),
        count(of(Kind::Page), "page", "pages"),
        count(of(Kind::Bar), "item for the bars", "items for the bars"),
        count(of(Kind::Layout), "layout", "layouts"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let checked = match checked.is_empty() {
        true => "nothing".to_owned(),
        false => checked.join(", "),
    };
    let mistakes = findings.iter().filter(|f| f.mistake).count();
    let looks = findings.len() - mistakes;
    let found = [
        Some(count(mistakes, "mistake", "mistakes").unwrap_or_else(|| "no mistakes".into())),
        count(looks, "thing to look at", "things to look at"),
    ];
    let found: Vec<String> = found.into_iter().flatten().collect();
    format!("Checked {checked}: {}.", found.join(", "))
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use serde_json::json;
    use std::net::{IpAddr, Ipv4Addr};

    const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/robot");

    fn item(kind: Kind, json: Json) -> Item {
        let id = text(&json, "id").unwrap_or("x").to_owned();
        Item {
            from: format!("{id}.json"),
            kind,
            topic_id: None,
            json,
        }
    }

    /// What's found: `!` before a mistake, `?` before the rest.
    fn found(items: &[Item], topics: Option<&[Topic]>) -> Vec<String> {
        let mark = |f: Finding| format!("{}{}", if f.mistake { "!" } else { "?" }, f.says);
        check(items, topics).into_iter().map(mark).collect()
    }

    fn with_steps(id: &str, steps: Json) -> Item {
        item(Kind::List, json!({"id": id, "title": id, "steps": steps}))
    }

    fn widget(ty: &str, title: &str, x: i64, properties: Json) -> Json {
        json!({"title": title, "x": x, "y": 0, "width": 128, "height": 128,
            "type": ty, "properties": properties})
    }

    fn page(id: &str, widgets: Json) -> Item {
        let grid = json!({"layouts": [], "containers": widgets});
        item(
            Kind::Page,
            json!({"id": id, "title": id, "tab": {"name": id, "grid_layout": grid}}),
        )
    }

    fn topic(name: &str, ty: &str, value: Option<Value>) -> Topic {
        Topic {
            name: name.into(),
            id: 1,
            ty: ty.into(),
            properties: Default::default(),
            value: value.map(|value| nt4::TopicValue {
                value,
                server_time_us: 0,
                local_time_us: 0,
            }),
        }
    }

    #[test]
    fn the_schemas_use_only_what_the_checker_knows() {
        fn walk(schema: &Json) {
            let Some(rules) = schema.as_object() else {
                assert_eq!(schema, &Json::Bool(false));
                return;
            };
            for (key, value) in rules {
                assert!(json_schema::KEYWORDS.contains(&&**key), "{key}");
                match &**key {
                    "pattern" => {
                        let pattern = value.as_str().unwrap();
                        let known = json_schema::pattern_rule(pattern).is_some();
                        assert!(known, "{pattern}");
                    }
                    "properties" | "$defs" => value.as_object().unwrap().values().for_each(walk),
                    "allOf" | "anyOf" => value.as_array().unwrap().iter().for_each(walk),
                    "items" | "if" | "then" | "else" => walk(value),
                    "additionalProperties" => assert_eq!(value, &Json::Bool(false)),
                    "minItems" | "minLength" => assert_eq!(value, &json!(1)),
                    _ => {}
                }
            }
        }
        use Kind::*;
        for kind in [List, Page, Bar, Step, Controls] {
            walk(kind.schema().unwrap());
        }
    }

    #[test]
    fn the_examples_have_no_mistakes() {
        let mut items = Vec::new();
        for file in std::fs::read_dir(format!("{FOLDER}/examples")).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let kind = match name.split('.').nth(1).unwrap() {
                "list" => Kind::List,
                "page" => Kind::Page,
                "bar" => Kind::Bar,
                "step" => Kind::Step,
                "controls" => Kind::Controls,
                _ => continue,
            };
            let json: Json =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if matches!(kind, Kind::List | Kind::Page | Kind::Bar) {
                assert_eq!(Kind::of(&json), Some(kind), "{name}");
            }
            items.push(Item {
                from: name,
                kind,
                topic_id: None,
                json,
            });
        }
        assert!(items.len() > 10);
        let wrong: Vec<Finding> = check(&items, None)
            .into_iter()
            // Pages the examples only name.
            .filter(|f| !f.says.contains("there's no page"))
            .collect();
        assert_eq!(wrong, []);
    }

    #[test]
    fn mistakes_in_a_list() {
        let steps = json!([
            {"id": "a", "kind": "confirm", "title": "A", "page": "gone"},
            {"id": "a", "kind": "enter", "title": "B", "value": "number", "min": 5, "max": 1},
            {"id": "c", "kind": "watch", "title": "C", "ask": "Well?"},
            {"id": "d", "kind": "run", "title": "D", "limit_s": 5,
             "controller": {"port": 9, "button": "face_down", "label": "A"}},
            {"id": "e", "kind": "wach", "title": "E"},
        ]);
        assert_eq!(
            found(&[with_steps("pit", steps)], None),
            [
                r#"!step 3 "c": "ask" isn't used here: set "verdict" to "operator" or "both""#,
                r#"!step 4 "d": controller: "port" has to be at most 5, and is 9"#,
                r#"!step 5 "e": "kind" has to be one of "confirm", "watch", "run", "enter" or "list", and is "wach""#,
                r#"!step 1 "a": there's no page "gone" in these files"#,
                r#"!step 2 "a": an earlier step has the id "a" too"#,
                r#"!step 2 "a": "min" (5) is more than "max" (1)"#,
            ]
        );
    }

    #[test]
    fn lists_that_contain_themselves_and_ids_used_twice() {
        let holds = |id: &str, other: &str| {
            let step = json!([{"id": "s", "kind": "list", "title": "S", "list": other}]);
            with_steps(id, step)
        };
        let loops = [holds("a", "b"), holds("b", "c"), holds("c", "b")];
        assert_eq!(
            found(&loops, None),
            ["!the list contains itself: b → c → b"]
        );
        assert_eq!(
            found(&[holds("a", "a"), holds("a", "a")], None),
            [
                r#"!a.json has the id "a" too"#,
                "!the list contains itself: a → a"
            ]
        );
    }

    #[test]
    fn mistakes_on_a_page() {
        let page = page(
            "drive",
            json!([
                widget("Radial Gauge", "Speed", 0, json!({"topic": "/S", "max": 5})),
                widget("Gage", "Volts", 64, json!({"topic": "/V"})),
                widget("plugin:Mine", "Own", 256, json!({"anything": 1})),
            ]),
        );
        assert_eq!(
            found(&[page], None),
            [
                r#"!Radial Gauge "Speed": a Radial Gauge has no setting "max""#,
                r#"!Gage "Volts": raptaboard has no widget "Gage""#,
                r#"!Radial Gauge "Speed" and Gage "Volts" overlap"#,
            ]
        );
    }

    #[test]
    fn groups_and_decks_are_checked_too() {
        let text_at = |x| widget("Text Display", "T", x, json!({"topic": "/T"}));
        let group = |ty: &str| {
            json!({"title": "G", "x": 0, "y": 0, "width": 256, "height": 256, "type": ty,
                "properties": {"wide": 1}, "children": [text_at(0), text_at(64)]})
        };
        let mut page = page("p", json!([]));
        page.json["tab"]["grid_layout"]["layouts"] = json!([group("Group")]);
        page.json["decks"] = json!([{"name": "p", "deck": {"model": "mini"},
            "grid_layout": {"layouts": [], "containers": [text_at(256), text_at(384)]}}]);
        assert_eq!(
            found(&[page.clone()], None),
            [
                r#"!Group "G": a Group has no setting "wide""#,
                r#"!Group "G": Text Display "T" and Text Display "T" overlap"#,
                r#"?deck "mini": Text Display "T": it isn't on the keys of a Stream Deck Mini (6 keys)"#,
            ]
        );
        page.json["tab"]["grid_layout"]["layouts"] = json!([]);
        assert!(found(&[page.clone()], None)[0].contains("the page has no widgets"));
        page.json["tab"]["grid_layout"]["containers"] = json!([{"title": "x"}]);
        assert!(found(&[page], None)[0].contains("its tab can't be read"));
    }

    #[test]
    fn values_of_the_wrong_kind_are_mistakes() {
        let page = page(
            "drive",
            json!([
                widget(
                    "Graph",
                    "G",
                    0,
                    json!({"topic": "/S", "period": "fast", "series": {}})
                ),
                widget("Label", "L", 256, json!({"font_color": -1, "topic": null})),
                widget(
                    "Text Display",
                    "T",
                    512,
                    json!({"decimal_places": 1.5, "unit": "V",
                    "editable": "yes, but only once it has been unlocked by hand"})
                ),
            ]),
        );
        assert_eq!(
            found(&[page], None),
            [
                r#"!Graph "G": "period" has to be a number, and is "fast""#,
                r#"!Graph "G": "series" has to be a list, and is {}"#,
                r#"!Label "L": "font_color" has to be a color as a number, such as 4283215696, and is -1"#,
                r#"!Text Display "T": "decimal_places" has to be a whole number, 0 or more, and is 1.5"#,
                r#"!Text Display "T": "editable" has to be true or false, and is "yes, but only once it has been unlocked…"#,
            ]
        );
    }

    #[test]
    fn a_layout_is_checked_tab_by_tab() {
        let tab = |name: &str, w: Json| json!({"name": name, "grid_layout": {"layouts": [], "containers": [w]}});
        let graph = |topic: &str| widget("Graph", "G", 0, json!({"topic": topic}));
        let mut json =
            json!({"version": 1.0, "tabs": [tab("A", graph("/here")), tab("B", graph("/old"))]});
        let topics = [topic("/here", "double", None)];
        let findings = check(&[item(Kind::Layout, json.clone())], Some(&topics));
        assert_eq!(findings.len(), 1);
        assert_eq!(
            findings[0].says,
            r#"nothing publishes "/old", for tab "B", Graph "G""#
        );
        let on_b = OnPage {
            tab: Some(1),
            deck: None,
            piece: 0,
        };
        assert_eq!(findings[0].widgets, [on_b]);

        for (version, says) in [
            (json!(2.0), "raptaboard can't open version 2.0, only 1.0"),
            (json!("1"), r#"raptaboard can't open version "1", only 1.0"#),
        ] {
            json["version"] = version;
            assert_eq!(
                found(&[item(Kind::Layout, json.clone())], None),
                [format!("!{says}")]
            );
        }
        json.as_object_mut().unwrap().remove("version");
        let says = r#"!it has no "version": it has to be 1.0"#;
        assert_eq!(found(&[item(Kind::Layout, json)], None), [says]);
    }

    #[test]
    fn topics_nothing_publishes_are_worth_a_look() {
        let topics = [
            topic("/S", "double", None),
            topic("/Auto/options", "string[]", None),
            topic("/Name", "string", None),
        ];
        let rules = json!([{"when": "true", "topic": "/Gone/rule", "color": 1}]);
        let publishes = json!({"kind": "set", "value": 1, "topic": "/New", "type": "double"});
        let page = page(
            "p",
            json!([
                widget(
                    "Number Bar",
                    "A",
                    0,
                    json!({"topic": "/S", "border_rules": rules})
                ),
                widget("Dropdown Chooser", "B", 128, json!({"topic": "/Auto"})),
                widget("Radial Gauge", "C", 256, json!({"topic": "/Name"})),
                widget("Label", "D", 384, json!({"deck_action": publishes})),
                widget(
                    "Field",
                    "E",
                    512,
                    json!({"topic": "/Pose", "target_topic": "/Target"})
                ),
            ]),
        );
        let step = json!([{"id": "s", "kind": "confirm", "title": "S", "live": ["/S", "/Gone/live"],
            "widgets": [widget("Boolean Box", "L", 0, json!({"topic": "/raptaboard/Checklists/Readings/l/s"})),
                widget("Boolean Box", "M", 128, json!({"topic": "/Gone/live"}))]}]);
        let bar = json!({"id": "auto", "title": "Auto", "kind": "choices", "topic": "/Gone/auto"});
        let all = [page, with_steps("l", step), item(Kind::Bar, bar)];
        assert_eq!(
            found(&all, Some(&topics)),
            [
                r#"!Radial Gauge "C": it can't show "/Name", which is a string"#,
                r#"?nothing publishes "/Gone/auto""#,
                r#"?nothing publishes "/Gone/live", for step 1 "s" and 1 more"#,
                r#"?nothing publishes "/Gone/rule", for Number Bar "A""#,
                r#"?nothing publishes "/Pose", for Field "E""#,
            ]
        );
        assert_eq!(found(&all, None), [""; 0]);
    }

    #[test]
    fn a_row_of_the_bars_has_only_so_much_room() {
        let one = |i: usize| {
            let json = json!({"id": format!("i{i}"), "title": "I", "kind": "info", "topic": "/I", "row": 1});
            item(Kind::Bar, json)
        };
        let all: Vec<Item> = (0..3).map(one).collect();
        assert_eq!(found(&all[..2], None), [""; 0]);
        assert_eq!(found(&all, None), ["!row 1 has 3 items, and only 2 fit"]);
    }

    #[test]
    fn topics_themselves_can_be_wrong() {
        let text = |t: &str| Some(Value::String(t.into()));
        let list =
            r#"{"id": "b", "title": "A", "steps": [{"id": "s", "kind": "confirm", "title": "S"}]}"#;
        let topics = [
            topic("/raptaboard/Format", "int", Some(Value::Int(1))),
            topic("/raptaboard/Checklists/Offer", "string", text("gone")),
            topic("/raptaboard/Checklists/Lists/a", "json", text(list)),
            topic("/raptaboard/Checklists/Lists/bad", "string", text("{")),
            topic("/raptaboard/Pages/p", "double", Some(Value::Double(1.0))),
            topic("/raptaboard/Menus/late", "string", None),
            topic("/raptaboard/Checklists/Step", "json", text("{}")),
            topic("/raptaboard/PageControls", "json", text("{}")),
        ];
        let (items, findings) = from_topics(&topics);
        let says: Vec<String> = findings
            .iter()
            .map(|f| format!("{} {}", f.from, f.says))
            .collect();
        assert!(
            says[0].starts_with("/raptaboard/Checklists/Lists/bad isn't JSON"),
            "{says:?}"
        );
        assert_eq!(
            says[1..],
            [
                "/raptaboard/Pages/p has to be a string or json topic, and is a double",
                "/raptaboard/Menus/late nothing was sent on it",
                "/raptaboard/Format is 1, too old for this raptaboard: update the robot's raptaboard library",
                r#"/raptaboard/Checklists/Offer there's no list "gone""#,
            ]
        );
        assert_eq!(
            found(&items, Some(&topics)),
            [r#"!its id is "b", and has to be "a" as in its topic"#]
        );
    }

    #[test]
    fn the_formats_version_has_to_fit() {
        let list =
            r#"{"id": "a", "title": "A", "steps": [{"id": "s", "kind": "confirm", "title": "S"}]}"#;
        let says = |format: Option<Value>| -> Vec<String> {
            let mut topics = vec![topic(
                "/raptaboard/Checklists/Lists/a",
                "json",
                Some(Value::String(list.into())),
            )];
            topics.extend(format.map(|f| topic("/raptaboard/Format", "int", Some(f))));
            // Not JSON, and nothing to find in it.
            let library = Value::String("raptaboardlib 0.1.0 (Java)".into());
            topics.push(topic("/raptaboard/Library", "string", Some(library)));
            let (_, findings) = from_topics(&topics);
            findings.into_iter().map(|f| f.says).collect()
        };
        assert_eq!(says(Some(Value::Int(FORMAT))), [""; 0]);
        assert_eq!(
            says(Some(Value::Int(FORMAT + 1))),
            [format!("is {}, which needs a newer raptaboard", FORMAT + 1)]
        );
        let missing = "has to be the integer 2: the version of the format";
        assert_eq!(says(None), [missing]);
        assert_eq!(says(Some(Value::Double(2.0))), [missing]);
    }

    fn asked(files: Vec<PathBuf>) -> Check {
        Check {
            files,
            address: None,
            team: None,
            port: None,
            strict: false,
        }
    }

    #[test]
    fn files_and_folders_are_read_and_the_exit_code_says_how_it_went() {
        let dir = std::env::temp_dir().join(format!("raptaboard-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        let good =
            r#"{"id": "a", "title": "A", "steps": [{"id": "s", "kind": "confirm", "title": "S"}]}"#;
        write("a.json", &format!("\u{feff}{good}"));
        write("notes.txt", "not read");
        let (said, code) = run(&asked(vec![dir.clone()]), None, None);
        assert_eq!((&*said, code), ("Checked 1 checklist: no mistakes.\n", 0));

        // Something else in the folder is only worth a look, unless strict.
        write("other.json", "{}");
        let (said, code) = run(&asked(vec![dir.clone()]), None, None);
        assert!(said.contains("look at: isn't a checklist"), "{said}");
        assert!(
            said.ends_with("no mistakes, 1 thing to look at.\n"),
            "{said}"
        );
        assert_eq!(code, 0);
        let strict = Check {
            strict: true,
            ..asked(vec![dir.clone()])
        };
        assert_eq!(run(&strict, None, None).1, 1);
        // Named itself, it's a mistake, as are those that can't be read.
        for (name, says) in [
            ("other.json", "isn't a"),
            ("notes.txt", "isn't JSON"),
            ("no.json", "can't be read"),
        ] {
            let (said, code) = run(&asked(vec![dir.join(name)]), None, None);
            assert!(said.contains(&format!("mistake: {says}")), "{said}");
            assert!(said.contains("Checked nothing: 1 mistake."), "{said}");
            assert_eq!(code, 1);
        }
        // A layout file, as Copy as page makes.
        write(
            "layout.json",
            r#"{"version": 1.0, "grid_size": 128, "tabs": [{"name": "T",
            "grid_layout": {"layouts": [], "containers": [{"title": "W", "x": 0, "y": 0,
            "width": 128, "height": 128, "type": "Gage", "properties": {}}]}}]}"#,
        );
        let (said, _) = run(&asked(vec![dir.join("layout.json")]), None, None);
        assert!(
            said.contains(r#"tab "T": Gage "W": raptaboard has no widget "Gage""#),
            "{said}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_running_server_is_checked() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let config = nt4::ServerConfig {
            listen_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            persist_file: None,
        };
        let server = runtime.block_on(nt4::Server::start(config)).unwrap();
        let ask = Check {
            files: Vec::new(),
            address: Some("sim".into()),
            port: Some(server.local_addr().port()),
            ..asked(Vec::new())
        };
        let (said, code) = run(&ask, None, None);
        assert!(said.contains("publishes no checklists"), "{said}");
        assert_eq!(code, 2);

        let format = server.publish::<i64>("/raptaboard/Format");
        format.set(FORMAT);
        let list = server.publish::<String>("/raptaboard/Checklists/Lists/pit");
        let steps = json!([{"id": "s", "kind": "confirm", "title": "S", "live": ["/Gone"]}]);
        list.set(with_steps("pit", steps).json.to_string());
        let (said, code) = run(&ask, None, None);
        assert_eq!(
            said,
            "/raptaboard/Checklists/Lists/pit\n  look at: nothing publishes \"/Gone\", for step 1 \"s\"\n\n\
             Checked 1 checklist: no mistakes, 1 thing to look at.\n\
             A topic may come later, such as in Utility mode or once a command has run.\n"
        );
        assert_eq!(code, 0);
    }

    #[test]
    fn no_server_and_no_team_say_so() {
        // A port just let go of: nothing listens there.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let why = read_server("127.0.0.1", port, Duration::from_millis(100)).unwrap_err();
        assert!(why.contains("Is the robot or the sim running?"), "{why}");
        let ask = Check {
            address: Some("team".into()),
            ..asked(Vec::new())
        };
        let (said, code) = run(&ask, None, None);
        assert!(said.contains("--team"), "{said}");
        assert_eq!(code, 2);
    }
}
