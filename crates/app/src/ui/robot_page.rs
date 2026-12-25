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
//! A page can have Stream Deck keys of its own, a Deck tab for each model. They
//! go on the deck when the page is picked in the `Deck:` dropdown. Its tab in
//! the window shows either the page or its keys (`OpenPage::keys_view`): the
//! tab's right-click menu changes it, and picking the page for the deck shows
//! the keys.
//!
//! Written by Claude.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use raptaboard_layout::{ElasticLayout, Tab};

use super::DashboardApp;
use super::panels::{deck_tab_label, together};
use crate::deck::model::{self, DeckModel};
use crate::types::checkout::Page;
use crate::widgets::shared::colors;

/// The robot's pages in the tab bar.
#[derive(Default)]
pub(super) struct RobotPages {
    /// "Robot pages" is ticked: every page has a tab
    /// ([`crate::settings::Settings::robot_pages`]).
    pub on: bool,
    /// The pages with a tab, by id. Empty while it's not ticked.
    open: BTreeMap<String, OpenPage>,
    /// The id of the one the window shows, instead of the layout's tab.
    shown: Option<String>,
    /// The page whose keys are on the Stream Deck, by id: until another Deck
    /// tab is picked.
    deck: Option<String>,
    /// Where the page's Deck tab is in the layout's tabs, only inside
    /// [`DashboardApp::with_page_keys`].
    deck_at: Option<usize>,
    /// The page on the deck last frame and the one in the window, each with its
    /// version and view, to forget their keys' state when that changes.
    keys_were: [Option<(String, u64, bool)>; 2],
}

/// How long a page has to be missing before its tab goes, so they don't come
/// and go while robot code restarts.
const GONE_AFTER: Duration = Duration::from_secs(3);

struct OpenPage {
    /// As the robot published it, to notice a new version.
    source: Page,
    /// Its tab, ready to draw.
    tab: Tab,
    /// Its Stream Deck keys, a Deck tab for each model, ready to draw.
    decks: Vec<Tab>,
    /// The layout's cell size the keys were placed for, pixels.
    cell: f64,
    /// Its tab in the window shows its Stream Deck keys, not the page.
    keys_view: bool,
    /// Goes up each time the page changes.
    version: u64,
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
            keys_view: false,
            version,
            missing: None,
        }
    }

    /// Its tab's name in the window.
    fn name(&self) -> String {
        format!("{} (robot)", self.source.title)
    }

    /// Its Deck tab for a deck with these keys.
    fn keys_for(&self, keys: raptaboard_deck::Grid) -> Option<&Tab> {
        let fits = |t: &&Tab| DeckModel::of_tab(t).is_some_and(|m| m.grid() == keys);
        self.decks.iter().find(fits)
    }

    /// What its tab in the window shows: the page, or its keys for the deck
    /// plugged in (else the usual model's, else the first it has).
    fn view(&self, plugged_in: Option<raptaboard_deck::Grid>) -> &Tab {
        if !self.keys_view {
            return &self.tab;
        }
        plugged_in
            .and_then(|keys| self.keys_for(keys))
            .or_else(|| self.keys_for(model::MODELS[0].grid()))
            .or(self.decks.first())
            .unwrap_or(&self.tab)
    }
}

impl RobotPages {
    pub(super) fn new(on: bool) -> Self {
        RobotPages {
            on,
            ..RobotPages::default()
        }
    }

    /// The page the window shows, if it's one.
    fn shown(&self) -> Option<&OpenPage> {
        self.open.get(self.shown.as_ref()?)
    }
}

/// A page's tab with everything done to it that's done to a layout file's:
/// old names, and values raptaboard can't show. Only its widgets are taken,
/// not a window or a Stream Deck of its own.
fn ready(page: &Page) -> Tab {
    let mut tab = Tab::new(&*page.title);
    tab.grid_layout = page.tab.grid_layout.clone();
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

impl DashboardApp {
    /// Whether a page is what the window shows.
    pub(super) fn page_shown(&self) -> bool {
        self.pages.shown().is_some() && !self.checklists.open
    }

    /// Back to the layout's own tab. The pages stay in the tab bar.
    pub(super) fn hide_page(&mut self) {
        self.pages.shown = None;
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

    /// Puts page `id`'s keys on the deck, whatever the window shows. Its tab
    /// shows them too, until that's changed on the tab.
    pub(super) fn pick_page_keys(&mut self, id: String) {
        self.show_page_as(&id, true);
        self.pages.deck = Some(id);
    }

    /// Whether page `id`'s tab shows its keys (`keys`) or the page.
    fn show_page_as(&mut self, id: &str, keys: bool) {
        let Some(page) = self.pages.open.get_mut(id) else {
            return;
        };
        if page.keys_view != keys && self.pages.shown.as_deref() == Some(id) {
            self.grid.scroll.remove(&self.layout.tabs.len());
        }
        page.keys_view = keys;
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
        let of = |id: Option<String>| {
            let page = self.pages.open.get(id.as_ref()?)?;
            Some((id?, page.version, page.keys_view))
        };
        let shown = self.pages.shown.clone().filter(|_| self.page_shown());
        let now = [of(self.page_on_deck()), of(shown)];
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
        let Some(open) = self.pages.shown() else {
            return work(self);
        };
        // Locked, so nothing changes in it that has to be kept.
        let tab = open.view(self.deck_out.keys).clone();
        self.layout.tabs.push(tab);
        let last = self.layout.tabs.len() - 1;
        let was = std::mem::replace(&mut self.current_tab, last);
        let locked = std::mem::replace(&mut self.locked, true);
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
            let same = app.pages.shown.is_some() && app.pages.shown == app.pages.deck;
            if same && app.page_shown() && app.pages.shown().is_some_and(|p| p.keys_view) {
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
    /// them now, or none with "Robot pages" off. While the robot is away, or
    /// has just restarted, the last ones stay.
    pub(super) fn follow_pages(&mut self) {
        let connected = self.nt_connected();
        let pages = &mut self.pages;
        if !pages.on {
            pages.open.clear();
            pages.shown = None;
            pages.deck = None;
            return;
        }
        let robot = &self.checklists.robot.pages;
        let cell = f64::from(self.layout.grid_size());
        for (id, page) in robot {
            let old = pages.open.get_mut(id);
            let version = old.as_ref().map_or(0, |p| p.version + 1);
            match old {
                Some(p) if p.source == *page && p.cell == cell => p.missing = None,
                _ => {
                    let keys_view = old.is_some_and(|p| p.keys_view) && !page.decks.is_empty();
                    let page = OpenPage {
                        keys_view,
                        ..OpenPage::new(page, cell, version)
                    };
                    pages.open.insert(id.clone(), page);
                }
            }
        }
        // One the robot took back goes, but not from under the user.
        let now = Instant::now();
        let shown = pages.shown.as_ref();
        pages.open.retain(|id, page| {
            if robot.contains_key(id) || !connected {
                page.missing = None;
                return true;
            }
            let since = *page.missing.get_or_insert(now);
            shown == Some(id) || now < since + GONE_AFTER
        });
        if pages
            .deck
            .as_ref()
            .is_some_and(|id| !pages.open.contains_key(id))
        {
            pages.deck = None;
        }
    }

    /// Shows the page `id`, which has a tab.
    fn show_page(&mut self, id: String) {
        self.checklists.open = false;
        if self.pages.shown.as_ref() == Some(&id) {
            return;
        }
        self.pages.shown = Some(id);
        self.grid.drag = None;
        self.grid.child_drag = None;
        // It starts at its top, not where another page was scrolled to.
        self.grid.scroll.remove(&self.layout.tabs.len());
    }

    /// The top bar's "Robot pages" checkbox, there once the robot has a page.
    pub(super) fn pages_checkbox(&mut self, ui: &mut egui::Ui) {
        if self.checklists.robot.pages.is_empty() && self.pages.open.is_empty() {
            return;
        }
        ui.checkbox(&mut self.pages.on, "Robot pages")
            .on_hover_text("Shows the tabs robot code made, after your own");
    }

    /// The robot's pages' tabs, after the layout's.
    pub(super) fn page_tabs(&mut self, ui: &mut egui::Ui) {
        let shown = self.pages.shown.clone().filter(|_| self.page_shown());
        let mut pages: Vec<(String, String, bool, bool)> = self
            .pages
            .open
            .iter()
            .map(|(id, p)| (id.clone(), p.name(), p.keys_view, !p.decks.is_empty()))
            .collect();
        pages.sort_by_key(|(_, name, ..)| name.to_lowercase());
        let on_deck = self.page_on_deck();
        let mut show = None;
        let mut view = None;
        let mut keep = false;
        for (i, (id, name, keys_view, has_keys)) in pages.into_iter().enumerate() {
            let is_shown = shown.as_ref() == Some(&id);
            let on_deck = on_deck.as_ref() == Some(&id);
            // The tab and its button stay together on a row.
            together(ui, &format!("page {id}"), |ui| {
                if i == 0 {
                    ui.separator();
                }
                let mut hint = "A page from robot code. It isn't part of your layout".to_owned();
                if on_deck {
                    hint.push_str("\nIts keys are on the Stream Deck");
                }
                if has_keys {
                    hint.push_str("\nRight-click to change between the page and its keys");
                }
                // The Deck tabs' mark, green if its keys are on the deck.
                let label: egui::WidgetText = if on_deck || keys_view {
                    deck_tab_label(ui.style(), &name, on_deck).into()
                } else {
                    name.into()
                };
                let tab = ui.selectable_label(is_shown, label).on_hover_text(hint);
                tab.context_menu(|ui| {
                    let (label, hint) = if keys_view {
                        ("Show as page", "The page, instead of its Stream Deck keys")
                    } else {
                        (
                            "Show as Stream Deck",
                            "Its Stream Deck keys, to see and to click",
                        )
                    };
                    if ui
                        .add_enabled(has_keys, egui::Button::new(label))
                        .on_hover_text(hint)
                        .on_disabled_hover_text("This page has no Stream Deck keys")
                        .clicked()
                    {
                        view = Some((id.clone(), !keys_view));
                        ui.close();
                    }
                });
                if tab.clicked() {
                    show = Some(id);
                }
                if is_shown {
                    keep = ui
                        .add_enabled(!self.locked, egui::Button::new("Keep a copy").small())
                        .on_hover_text("Add it to your layout as an ordinary tab")
                        .on_disabled_hover_text(
                            "Unlock to add it to your layout as an ordinary tab",
                        )
                        .clicked();
                }
            });
        }
        if let Some((id, keys)) = view {
            self.show_page_as(&id, keys);
            show = Some(id);
        }
        if let Some(id) = show {
            self.show_page(id);
        }
        if keep {
            self.keep_page();
        }
    }

    /// Makes an ordinary tab of the shown page (or Deck tab of its keys), after the open tab, and shows
    /// that instead. The robot's own stays.
    fn keep_page(&mut self) {
        let Some(open) = self.pages.shown() else {
            return;
        };
        let mut tab = open.view(self.deck_out.keys).clone();
        tab.name = self.layout.unused_tab_name(&open.source.title);
        self.status = format!("Added \"{}\" to the layout", tab.name);
        let at = (self.current_tab + 1).min(self.layout.tabs.len());
        self.layout.tabs.insert(at, tab);
        self.current_tab = at;
        self.selected = None;
        self.hide_page();
    }

    /// Above a page that runs motors: this raptaboard can't start them.
    pub(super) fn page_notice(&self, ui: &mut egui::Ui) {
        let runs = |p: &OpenPage| p.source.control.is_some();
        if self.page_shown() && self.pages.shown().is_some_and(runs) {
            let text = "This raptaboard can't run this page's motors yet. It only shows the page.";
            ui.label(RichText::new(text).color(colors::ORANGE).strong());
        }
    }
}
