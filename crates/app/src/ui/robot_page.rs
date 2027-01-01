//! Pages from the robot: tabs that robot code builds and publishes
//! (`docs/checklists.md` "Pages"), and the "Robot pages" checkbox that shows
//! them all.
//!
//! While it's ticked, each page is a tab beside the layout's own. It's
//! the robot's, so it's locked and is never saved: `with_page` puts it
//! at the end of the layout's tabs only while something draws it or asks what
//! it needs. Saving, undo and popped-out tabs run outside that, and never see
//! it.
//!
//! A page can have Stream Deck keys of its own, a Deck tab for each model. The
//! window shows them in a second tab beside the page's, and they go on the deck
//! when they're picked in the `Deck:` dropdown.
//!
//! Written by Claude.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use raptaboard_layout::{ElasticLayout, SCALE_KEY, Tab, TabScale};

use super::DashboardApp;
use super::checklist_view::button_picture_sized;
use super::panels::{deck_tab_label, together};
use crate::deck::model::{self, DeckModel};
use crate::types::from_robot::{OPEN_PAGE_TOPIC, PAGES, Page, PageControl, Phase};
use crate::widgets::shared::colors;

/// The robot's pages in the tab bar.
#[derive(Default)]
pub(super) struct RobotPages {
    /// "Robot pages" is ticked: every page has a tab
    /// ([`crate::settings::Settings::robot_pages`]).
    pub on: bool,
    /// The pages with a tab, by id. While it's not ticked, only those
    /// `asked` for.
    pub(super) open: BTreeMap<String, OpenPage>,
    /// The one the window shows, instead of the layout's tab.
    shown: Option<Shown>,
    /// Since when the robot is connected with the pages on, to tell a page it
    /// adds later from those it starts with.
    since: Option<Instant>,
    /// The page whose keys are on the Stream Deck, by id: until another Deck
    /// tab is picked.
    deck: Option<String>,
    /// Where the page's Deck tab is in the layout's tabs, only inside
    /// [`DashboardApp::with_page_keys`].
    deck_at: Option<usize>,
    /// The page on the deck last frame and the one in the window, each with its
    /// version and whether it's the keys, to forget their keys' state when that changes.
    keys_were: [Option<(String, u64, bool)>; 2],
    /// The pages a checklist's step or robot code opened, which have a tab
    /// also with "Robot pages" off, until it's unticked or the robot takes
    /// them back.
    asked: BTreeSet<String>,
    /// The pages the window showed before robot code opened the shown one,
    /// the newest last, to go back to. Empty once the operator picks a tab.
    before: Vec<Shown>,
    /// The page robot code was last told is shown, empty for none. `None`
    /// until it has been told since connecting.
    told: Option<String>,
    /// Whether the layout is locked, while [`DashboardApp::with_page`] locks
    /// the page itself.
    layout_locked: bool,
    /// Keep a copy was picked in the page's own right-click menu.
    keep: bool,
}

/// The size of the controller beside each of a page's controls, points.
const CONTROL_PICTURE: egui::Vec2 = egui::vec2(77.0, 48.0);

/// One of a page's two tabs.
#[derive(Clone, PartialEq, Eq)]
struct Shown {
    /// The page's id.
    id: String,
    /// Its Stream Deck keys, not the page itself.
    keys: bool,
}

/// How long robot code has to publish a page again after a restart before its
/// tab goes. One taken back while connected goes at once.
const BACK_WITHIN: Duration = Duration::from_secs(10);
/// A page added this long after the robot connected is new: its tab is marked
/// until it's opened. The window never opens one by itself.
pub(super) const STARTS_WITHIN: Duration = Duration::from_secs(3);

pub(super) struct OpenPage {
    /// As the robot published it, to notice a new version.
    source: Page,
    /// Its tab, ready to draw.
    tab: Tab,
    /// Its Stream Deck keys, a Deck tab for each model, ready to draw.
    decks: Vec<Tab>,
    /// The layout's cell size the keys were placed for, pixels.
    cell: f64,
    /// Goes up each time the page changes.
    version: u64,
    /// The robot has had it since it last connected.
    seen: bool,
    /// Added while the robot was running, and not opened yet.
    pub(super) new: bool,
    /// Since when the robot, connected, hasn't had it.
    missing: Option<Instant>,
}

impl OpenPage {
    fn new(source: &Page, cell: f64, version: u64) -> Self {
        OpenPage {
            source: source.clone(),
            tab: ready(source),
            decks: source.decks.iter().filter_map(|t| keys(t, cell)).collect(),
            cell,
            version,
            seen: true,
            new: false,
            missing: None,
        }
    }

    /// Its tab's name in the window: only the title, as the line before the
    /// robot's tabs and their hover text say whose they are.
    fn name(&self) -> String {
        self.source.title.clone()
    }

    /// Its Deck tab for a deck with these keys.
    fn keys_for(&self, keys: raptaboard_deck::Grid) -> Option<&Tab> {
        let fits = |t: &&Tab| DeckModel::of_tab(t).is_some_and(|m| m.grid() == keys);
        self.decks.iter().find(fits)
    }

    /// Its Deck tab to show in the window: the keys for the deck plugged in,
    /// else the usual model's, else the first it has.
    fn keys_tab(&self, plugged_in: Option<raptaboard_deck::Grid>) -> Option<&Tab> {
        plugged_in
            .and_then(|keys| self.keys_for(keys))
            .or_else(|| self.keys_for(model::MODELS[0].grid()))
            .or(self.decks.first())
    }
}

impl RobotPages {
    pub(super) fn new(on: bool) -> Self {
        RobotPages {
            on,
            ..RobotPages::default()
        }
    }

    /// The id of the page picked to show, for tests.
    #[cfg(test)]
    pub(super) fn shown_id(&self) -> Option<&str> {
        self.shown.as_ref().map(|s| s.id.as_str())
    }

    /// The page the window shows, if it's one.
    fn shown(&self) -> Option<&OpenPage> {
        self.open.get(&self.shown.as_ref()?.id)
    }
}

/// A page's tab with everything done to it that's done to a layout file's:
/// old names, and values raptaboard can't show. Only its widgets and scale are
/// taken, not a window or a Stream Deck of its own.
fn ready(page: &Page) -> Tab {
    let mut tab = Tab::new(&*page.title);
    tab.grid_layout = page.tab.grid_layout.clone();
    if page.tab.extra.contains_key(SCALE_KEY) {
        tab.set_scale(page.tab.scale());
    }
    let mut layout = ElasticLayout {
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    crate::widgets::upgrade(&mut layout);
    layout.sanitize();
    layout.tabs.pop().unwrap_or_else(|| Tab::new(&*page.title))
}

/// A page's Deck tab with the same done to it, its keys `cell` pixels wide as
/// the layout's Deck tabs' are. `None` if it doesn't say which model it's for.
fn keys(from: &Tab, cell: f64) -> Option<Tab> {
    let model = DeckModel::of_tab(from)?;
    let mut tab = Tab::new_deck(&*from.name, model.id);
    tab.grid_layout = from.grid_layout.clone();
    // Pages are always made with the usual cell.
    let scale = cell / f64::from(ElasticLayout::default().grid_size());
    let grid = &mut tab.grid_layout;
    let widgets = grid.containers.iter_mut().map(|w| &mut w.rect);
    for r in widgets.chain(grid.layouts.iter_mut().map(|l| &mut l.rect)) {
        for length in [&mut r.x, &mut r.y, &mut r.width, &mut r.height] {
            *length *= scale;
        }
    }
    let mut layout = ElasticLayout {
        grid_size: Some(cell as u32),
        tabs: vec![tab],
        ..ElasticLayout::default()
    };
    crate::widgets::upgrade(&mut layout);
    model::fit_layout_groups(&mut layout);
    layout.sanitize();
    model::tell_plugins_their_keys(&mut layout);
    layout.tabs.pop()
}

/// The Keep a copy of a page's right-click menus: whether it was picked. While
/// the layout is `locked` it's greyed out and says why.
fn keep_a_copy(ui: &mut egui::Ui, locked: bool) -> bool {
    let picked = ui
        .add_enabled(!locked, egui::Button::new("Keep a copy"))
        .on_hover_text("Add this page to your layout as an ordinary tab, to change as you like")
        .clicked();
    if locked {
        ui.weak("Unlock the layout first");
    }
    picked
}

impl DashboardApp {
    /// The tab the window shows, if it's one of a page's.
    fn shown_tab(&self) -> Option<&Tab> {
        self.page_tab(self.pages.shown.as_ref()?)
    }

    /// One of the pages' tabs, ready to draw.
    fn page_tab(&self, tab: &Shown) -> Option<&Tab> {
        let page = self.pages.open.get(&tab.id)?;
        if tab.keys {
            page.keys_tab(self.deck_out.keys)
        } else {
            Some(&page.tab)
        }
    }

    /// Whether a page is what the window shows.
    pub(super) fn page_shown(&self) -> bool {
        self.shown_tab().is_some() && !self.checklists.open
    }

    /// The id of the page the window shows, or whose keys it does.
    pub(super) fn shown_page(&self) -> Option<&str> {
        let shown = self.pages.shown.as_ref()?;
        self.page_shown().then_some(&*shown.id)
    }

    /// Back to the layout's own tab. The pages stay in the tab bar.
    pub(super) fn hide_page(&mut self) {
        self.pages.shown = None;
        self.pages.before.clear();
    }

    /// Whether `page` has keys for the deck plugged in, or for any with none.
    fn has_keys(&self, page: &OpenPage) -> bool {
        match self.deck_out.keys {
            Some(keys) => page.keys_for(keys).is_some(),
            None => !page.decks.is_empty(),
        }
    }

    /// The keys to draw on the deck plugged in, if a page has it.
    fn page_keys(&self) -> Option<&Tab> {
        let id = self.page_on_deck()?;
        self.pages.open.get(&id)?.keys_for(self.deck_out.keys?)
    }

    /// The id of the page that has the Stream Deck, if one does.
    pub(super) fn page_on_deck(&self) -> Option<String> {
        let id = self.pages.deck.as_ref()?;
        let page = self.pages.open.get(id)?;
        self.has_keys(page).then(|| id.clone())
    }

    /// The pages with keys for the deck: each one's id and tab name, by name.
    pub(super) fn pages_with_keys(&self) -> Vec<(String, String)> {
        let pages = self.pages.open.iter().filter(|(_, p)| self.has_keys(p));
        let mut pages: Vec<_> = pages.map(|(id, p)| (id.clone(), p.name())).collect();
        pages.sort_by_key(|(_, name)| name.to_lowercase());
        pages
    }

    /// Puts page `id`'s keys on the deck, whatever the window shows.
    pub(super) fn pick_page_keys(&mut self, id: String) {
        self.pages.deck = Some(id);
    }

    /// The deck goes back to the layout's Deck tab.
    pub(super) fn take_deck_from_page(&mut self) {
        self.pages.deck = None;
    }

    /// Where the page's keys are in the layout's tabs, while they're there.
    pub(super) fn page_deck_tab(&self) -> Option<usize> {
        self.pages.deck_at
    }

    /// Once a frame, before the deck's work: what keys were doing is
    /// forgotten when the page behind them changes.
    pub(super) fn follow_page_keys(&mut self) {
        let of = |tab: Shown| {
            let version = self.pages.open.get(&tab.id)?.version;
            Some((tab.id, version, tab.keys))
        };
        let shown = self.pages.shown.clone().filter(|_| self.page_shown());
        let deck = self.page_on_deck().map(|id| Shown { id, keys: true });
        let now = [deck.and_then(of), shown.and_then(of)];
        if now == self.pages.keys_were {
            return;
        }
        self.pages.keys_were = now;
        // Pages' tabs come after the layout's own.
        self.deck_out.forget_tabs_from(self.layout.tabs.len());
    }

    /// Runs `work` with the shown page as the open tab, locked, and then puts
    /// everything back. With no page it only runs `work`.
    pub(super) fn with_page<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        if !self.page_shown() {
            return work(self);
        }
        // Locked, so nothing changes in it that has to be kept.
        let Some(mut tab) = self.shown_tab().cloned() else {
            return work(self);
        };
        // Locked, it can't be scrolled or arranged for a small window, so
        // one too big for it is drawn smaller.
        if !tab.extra.contains_key(SCALE_KEY) {
            tab.set_scale(TabScale::Shrink);
        }
        self.layout.tabs.push(tab);
        let last = self.layout.tabs.len() - 1;
        let was = std::mem::replace(&mut self.current_tab, last);
        let locked = std::mem::replace(&mut self.locked, true);
        self.pages.layout_locked = locked;
        let selected = self.selected.take();
        let done = work(self);
        self.layout.tabs.pop();
        // A key on the page can open one of the layout's Deck tabs.
        if self.current_tab >= last {
            self.current_tab = was;
        }
        self.locked = locked;
        self.selected = selected;
        done
    }

    /// Runs `work` as [`Self::with_page`] does, with the keys of the page on
    /// the Stream Deck as a Deck tab after the rest.
    pub(super) fn with_page_keys<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        self.with_page(|app| {
            let Some(keys) = app.page_keys().cloned() else {
                return work(app);
            };
            // The window shows the same keys: one tab for both.
            let shown = app.pages.shown.as_ref().filter(|_| app.page_shown());
            if shown.is_some_and(|s| s.keys && Some(&s.id) == app.pages.deck.as_ref()) {
                app.pages.deck_at = Some(app.current_tab);
                let done = work(app);
                app.pages.deck_at = None;
                return done;
            }
            app.pages.deck_at = Some(app.layout.tabs.len());
            app.layout.tabs.push(keys);
            let done = work(app);
            app.layout.tabs.pop();
            app.pages.deck_at = None;
            done
        })
    }

    /// Once a frame: a tab for each of the robot's pages, as the robot has
    /// them now, or only for those asked for with "Robot pages" off. While the robot is away, or
    /// has just restarted, the last ones stay.
    pub(super) fn follow_pages(&mut self) {
        let connected = self.nt_connected();
        let pages = &mut self.pages;
        let now = Instant::now();
        if !connected || !pages.on {
            pages.since = None;
        }
        let running = connected
            && pages.on
            && now.duration_since(*pages.since.get_or_insert(now)) > STARTS_WITHIN;
        let robot = &self.checklists.robot.pages;
        let cell = f64::from(self.layout.grid_size());
        let (on, asked) = (pages.on, &pages.asked);
        let wanted = |id: &String| on || asked.contains(id);
        for (id, page) in robot.iter().filter(|(id, _)| wanted(id)) {
            let old = pages.open.get_mut(id);
            let version = old.as_ref().map_or(0, |p| p.version + 1);
            match old {
                Some(p) if p.source == *page && p.cell == cell => {
                    p.missing = None;
                    p.seen = true;
                }
                _ => {
                    let new = old.map_or(running, |p| p.new);
                    let page = OpenPage {
                        new,
                        ..OpenPage::new(page, cell, version)
                    };
                    pages.open.insert(id.clone(), page);
                }
            }
        }
        // One the robot took back goes at once, open or not. After a restart it
        // gets time to publish them again.
        pages.open.retain(|id, page| {
            if !wanted(id) {
                return false;
            }
            if !connected {
                page.seen = false;
                page.missing = None;
                return true;
            }
            robot.contains_key(id)
                || !page.seen && now < *page.missing.get_or_insert(now) + BACK_WITHIN
        });
        let open = &pages.open;
        pages.asked.retain(|id| open.contains_key(id));
        let gone = |s: &Shown| match open.get(&s.id) {
            Some(page) => s.keys && page.decks.is_empty(),
            None => true,
        };
        pages.before.retain(|s| !gone(s));
        if pages.shown.take_if(|s| gone(s)).is_some() {
            // Robot code opened it over another page: back to that.
            pages.shown = pages.before.pop();
        }
        pages.deck.take_if(|id| !open.contains_key(id));
    }

    /// Shows one of the pages' tabs.
    fn show_page(&mut self, tab: Shown) {
        self.checklists.open = false;
        self.pages.before.clear();
        if let Some(page) = self.pages.open.get_mut(&tab.id) {
            page.new = false;
        }
        if self.pages.shown.as_ref() == Some(&tab) {
            return;
        }
        self.pages.shown = Some(tab);
        self.grid.drag = None;
        self.grid.child_drag = None;
        // It starts at its top, not where another page was scrolled to.
        self.grid.scroll.remove(&self.layout.tabs.len());
    }

    /// Opens page `id`, as the operator asked on a checklist's step.
    pub(super) fn open_page(&mut self, id: &str) {
        if !self.checklists.robot.pages.contains_key(id) {
            self.status = format!("The robot took back its page \"{id}\"");
            return;
        }
        // With "Robot pages" off it has the only page's tab.
        self.pages.asked.insert(id.to_owned());
        self.show_page(Shown {
            id: id.to_owned(),
            keys: false,
        });
    }

    /// Opens page `id`, as robot code asked. Once the robot takes it back, the
    /// window shows the page it showed before, if it was one, else the
    /// layout's tab.
    pub(super) fn show_page_for_robot(&mut self, id: &str) {
        let shown = self.pages.shown.clone().filter(|_| self.page_shown());
        let mut before = std::mem::take(&mut self.pages.before);
        before.retain(|s| s.id != id && Some(s) != shown.as_ref());
        before.extend(shown.filter(|s| s.id != id));
        self.open_page(id);
        self.pages.before = before;
    }

    /// The id of the page robot code means by `asked`: its topic, its title
    /// (in any mix of capitals if none matches exactly) or its id.
    pub(super) fn page_called(&self, asked: &str) -> Option<String> {
        let pages = &self.checklists.robot.pages;
        let asked = asked.trim();
        let id = asked.strip_prefix(PAGES).unwrap_or(asked);
        let titled = |same: &dyn Fn(&str) -> bool| pages.values().find(|p| same(p.title.trim()));
        titled(&|t| t == asked)
            .or_else(|| titled(&|t| t.eq_ignore_ascii_case(asked)))
            .or_else(|| pages.get(id))
            .map(|p| p.id.clone())
    }

    /// The top bar's "Robot pages" checkbox, there once the robot has a page.
    pub(super) fn pages_checkbox(&mut self, ui: &mut egui::Ui) {
        if self.checklists.robot.pages.is_empty() && self.pages.open.is_empty() {
            return;
        }
        let hint = "Shows the tabs robot code made, after your own";
        let ticked = ui.checkbox(&mut self.pages.on, "Robot pages");
        if ticked.on_hover_text(hint).changed() && !self.pages.on {
            self.pages.asked.clear();
        }
    }

    /// The robot's pages' tabs, after the layout's: each page, then its Stream
    /// Deck keys if it has some.
    pub(super) fn page_tabs(&mut self, ui: &mut egui::Ui) {
        let shown = self.pages.shown.clone().filter(|_| self.page_shown());
        let mut pages: Vec<(&String, &OpenPage)> = self.pages.open.iter().collect();
        pages.sort_by_key(|(_, p)| p.name().to_lowercase());
        let new: Vec<String> = pages
            .iter()
            .filter(|(_, p)| p.new)
            .map(|(id, _)| (*id).clone())
            .collect();
        let tabs: Vec<(Shown, String)> = pages
            .into_iter()
            .flat_map(|(id, p)| {
                let tab = |keys| {
                    (
                        Shown {
                            id: id.clone(),
                            keys,
                        },
                        p.name(),
                    )
                };
                let keys = (!p.decks.is_empty()).then(|| tab(true));
                std::iter::once(tab(false)).chain(keys)
            })
            .collect();
        let on_deck = self.page_on_deck();
        let mut show = None;
        let mut keep = None;
        let last = tabs.len().saturating_sub(1);
        for (i, (tab, name)) in tabs.into_iter().enumerate() {
            let is_shown = shown.as_ref() == Some(&tab);
            // The button is after the last tab, so no tab moves as it comes and
            // goes, and on a row with it.
            together(ui, &format!("page {} {}", tab.id, tab.keys), |ui| {
                if i == 0 {
                    ui.separator();
                }
                let (label, hint): (egui::WidgetText, _) = if tab.keys {
                    // As the layout's Deck tabs: green if it's on the deck.
                    let on_deck = on_deck.as_ref() == Some(&tab.id);
                    let hint = if on_deck {
                        "A page's Stream Deck keys, from robot code. On the Stream Deck"
                    } else {
                        "A page's Stream Deck keys, from robot code. To put them on the deck, \
                         pick them in the Deck: dropdown"
                    };
                    (deck_tab_label(ui.style(), &name, on_deck).into(), hint)
                } else {
                    let hint = "A page from robot code. It isn't part of your layout";
                    if new.contains(&tab.id) {
                        let name = RichText::new(name).color(colors::BLUE).strong();
                        (name.into(), "Robot code just added this page")
                    } else {
                        (name.into(), hint)
                    }
                };
                // While the robot's pages are being checked.
                let found = self.check.of_tab(&tab.id, tab.keys);
                let hint = found.as_ref().map_or(hint, |(_, says)| says);
                let button = ui.selectable_label(is_shown, label).on_hover_text(hint);
                if let Some((mistake, _)) = found {
                    super::check_window::outline_tab(ui, button.rect, mistake);
                }
                button.context_menu(|ui| {
                    if keep_a_copy(ui, self.locked) {
                        keep = Some(tab.clone());
                    }
                });
                if button.clicked() {
                    show = Some(tab);
                }
                if i == last
                    && shown.is_some()
                    && ui
                        .add_enabled(!self.locked, egui::Button::new("Keep a copy").small())
                        .on_hover_text("Add the open page to your layout as an ordinary tab")
                        .on_disabled_hover_text(
                            "Unlock to add the open page to your layout as an ordinary tab",
                        )
                        .clicked()
                {
                    keep = shown.clone();
                }
            });
        }
        if let Some(tab) = show {
            self.show_page(tab);
        }
        if let Some(tab) = keep {
            self.keep_page(&tab);
        }
    }

    /// A right-click on the shown page, where no widget takes it. Not on its
    /// Stream Deck keys, where that's a long press.
    pub(super) fn page_menu(&mut self, page: &egui::Response) {
        if !self.page_shown() || self.deck_model().is_some() {
            return;
        }
        page.context_menu(|ui| {
            if keep_a_copy(ui, self.pages.layout_locked) {
                self.pages.keep = true;
            }
        });
    }

    /// After drawing the page: does what its menu asked for.
    pub(super) fn keep_if_asked(&mut self) {
        if std::mem::take(&mut self.pages.keep)
            && let Some(shown) = self.pages.shown.clone()
        {
            self.keep_page(&shown);
        }
    }

    /// Makes an ordinary tab of `page` (or a Deck tab of its keys), after the
    /// open tab, and shows that. The robot's own stays.
    fn keep_page(&mut self, page: &Shown) {
        let Some(open) = self.pages.open.get(&page.id) else {
            return;
        };
        let Some(mut tab) = self.page_tab(page).cloned() else {
            return;
        };
        tab.name = self.layout.unused_tab_name(&open.source.title);
        self.status = format!("Added \"{}\" to the layout", tab.name);
        let at = (self.current_tab + 1).min(self.layout.tabs.len());
        self.layout.tabs.insert(at, tab);
        self.current_tab = at;
        self.selected = None;
        self.hide_page();
    }

    /// Puts tab `index` on the clipboard for robot code to make a page of: a
    /// layout file with only that tab, which robot-2027's `Page.from_file`
    /// reads and Open… does too.
    pub(super) fn copy_as_page(&mut self, ctx: &egui::Context, index: usize) {
        let Some(from) = self.layout.tabs.get(index) else {
            return;
        };
        // Only what a page has: not a window or anything else of this tab's.
        let mut tab = Tab::new(&*from.name);
        tab.grid_layout = from.grid_layout.clone();
        if let Some(scale) = from.extra.get(SCALE_KEY) {
            tab.extra.insert(SCALE_KEY.into(), scale.clone());
        }
        self.status = format!(
            "Copied \"{}\". Paste it into a .json file for robot code's Page.from_file",
            tab.name
        );
        let file = ElasticLayout {
            grid_size: Some(self.layout.grid_size()),
            tabs: vec![tab],
            ..ElasticLayout::default()
        };
        ctx.copy_text(file.to_json());
    }

    /// Once a frame: tells robot code which page the window shows, so it can
    /// have a page's buttons work only while it's the one shown, as robot-2027's library does.
    /// Nothing is sent to a robot that has no page with controls.
    pub(super) fn say_open_page(&mut self) {
        if !self.nt_connected() {
            self.pages.told = None;
            return;
        }
        let robot = &self.checklists.robot.pages;
        if self.pages.told.is_none() && robot.values().all(|p| p.controls.is_empty()) {
            return;
        }
        let shown = self.pages.shown.as_ref().filter(|_| self.page_shown());
        let id = shown.map_or(String::new(), |s| s.id.clone());
        if self.pages.told.as_ref() == Some(&id) {
            return;
        }
        let value = nt4::Value::String(id.clone());
        let sent = self
            .nt
            .write_or_publish(OPEN_PAGE_TOPIC, value, nt4::NtType::String);
        if sent.is_ok() {
            self.pages.told = Some(id);
        }
    }

    /// Above a page: what the robot says its controller buttons do, as help
    /// for the person testing, and how they're doing. Only shown: the robot
    /// decides what a button does and when. Always as high, so the page under
    /// it doesn't move while someone is using it.
    pub(super) fn page_controls(&self, ui: &mut egui::Ui) {
        let Some(page) = self.pages.shown().filter(|_| self.page_shown()) else {
            return;
        };
        let controls = &page.source.controls;
        if controls.is_empty() {
            return;
        }
        let state = &self.checklists.robot.controls;
        let state = (self.nt_connected() && state.page == page.source.id).then_some(state);
        let running = state
            .filter(|s| s.phase == Phase::Running)
            .and_then(|s| s.running);
        ui.horizontal_wrapped(|ui| {
            for (i, control) in controls.iter().enumerate() {
                let on = running == Some(i);
                // Only the picture: that a button is down doesn't say what
                // it's doing.
                let lit = on || state.is_some_and(|s| s.pressed.contains(&i));
                together(ui, &format!("control {i}"), |ui| {
                    button_picture_sized(ui, &control.controller, lit, CONTROL_PICTURE);
                    let mut text = RichText::new(control_text(control)).size(16.0).strong();
                    if on {
                        text = text.color(colors::GREEN);
                    }
                    let label = ui.label(text);
                    if let Some(limit) = control.limit_s {
                        label.on_hover_text(format!("It stops by itself after {limit} s"));
                    }
                    ui.add_space(16.0);
                });
            }
        });
        // All the robot says about hints is which are pressed: no line for that.
        if controls.iter().any(|c| !c.hint) {
            let (color, says) = match state {
                _ if !self.nt_connected() => {
                    (colors::ORANGE, "Not connected to the robot".to_owned())
                }
                None => (colors::BLUE, String::new()),
                Some(s) => {
                    let color = match s.phase {
                        Phase::Running => colors::GREEN,
                        Phase::Ready => colors::BLUE,
                        _ => colors::ORANGE,
                    };
                    // On one line: "1. … 2. …".
                    (color, s.message.trim().replace('\n', "   "))
                }
            };
            let says = RichText::new(says).size(16.0).strong().color(color);
            ui.add(egui::Label::new(says).truncate());
        }
        ui.add_space(4.0);
    }
}

/// "Hold A on the driver controller: Spin".
fn control_text(control: &PageControl) -> String {
    let (use_it, to) = match control.control.as_str() {
        "hold" => ("Hold", ""),
        "move" => ("Move", ""),
        // Not to be taken for one press that does it all.
        "toggle" => ("Press", " to start and stop"),
        _ => ("Press", ""),
    };
    let button = control.controller.says();
    format!("{use_it} {button}{to}: {}", control.title)
}
