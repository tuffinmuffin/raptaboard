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
//! Written by Claude.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText};
use raptaboard_layout::{ElasticLayout, Tab};

use super::DashboardApp;
use super::panels::together;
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
}

struct OpenPage {
    /// As the robot published it, to notice a new version.
    source: Page,
    /// Its tab, ready to draw.
    tab: Tab,
}

impl OpenPage {
    fn new(source: &Page) -> Self {
        OpenPage {
            source: source.clone(),
            tab: ready(source),
        }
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

impl DashboardApp {
    /// Whether a page is what the window shows.
    pub(super) fn page_shown(&self) -> bool {
        self.pages.shown().is_some() && !self.checklists.open
    }

    /// Back to the layout's own tab. The pages stay in the tab bar.
    pub(super) fn hide_page(&mut self) {
        self.pages.shown = None;
    }

    /// Runs `work` with the shown page as the open tab, locked, and then puts
    /// everything back. With no page it only runs `work`.
    pub(super) fn with_page<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        if !self.page_shown() {
            return work(self);
        }
        // Put back by its id: `work` may show another tab.
        let id = self.pages.shown.clone().unwrap_or_default();
        let Some(open) = self.pages.open.get_mut(&id) else {
            return work(self);
        };
        let tab = std::mem::replace(&mut open.tab, Tab::new(""));
        self.layout.tabs.push(tab);
        let last = self.layout.tabs.len() - 1;
        let was = std::mem::replace(&mut self.current_tab, last);
        let locked = std::mem::replace(&mut self.locked, true);
        let selected = self.selected.take();
        let done = work(self);
        self.current_tab = was;
        self.locked = locked;
        self.selected = selected;
        if let Some(tab) = self.layout.tabs.pop()
            && let Some(open) = self.pages.open.get_mut(&id)
        {
            open.tab = tab;
        }
        done
    }

    /// Once a frame: a tab for each of the robot's pages, as the robot has
    /// them now, or none with "Robot pages" off. While the robot is away, or
    /// has just restarted, the last ones stay.
    pub(super) fn follow_pages(&mut self) {
        let pages = &mut self.pages;
        if !pages.on {
            pages.open.clear();
            pages.shown = None;
            return;
        }
        let robot = &self.checklists.robot.pages;
        for (id, page) in robot {
            if pages.open.get(id).is_none_or(|p| p.source != *page) {
                pages.open.insert(id.clone(), OpenPage::new(page));
            }
        }
        // One the robot no longer has goes, but not from under the user.
        if !robot.is_empty() {
            let shown = pages.shown.as_ref();
            pages
                .open
                .retain(|id, _| robot.contains_key(id) || shown == Some(id));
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
        let mut pages: Vec<(String, String)> = self
            .pages
            .open
            .iter()
            .map(|(id, p)| (id.clone(), p.source.title.clone()))
            .collect();
        pages.sort_by_key(|(_, title)| title.to_lowercase());
        let mut show = None;
        let mut keep = false;
        for (i, (id, title)) in pages.into_iter().enumerate() {
            let is_shown = shown.as_ref() == Some(&id);
            // The tab and its button stay together on a row.
            together(ui, &format!("page {id}"), |ui| {
                if i == 0 {
                    ui.separator();
                }
                let tab = ui
                    .selectable_label(is_shown, format!("{title} (robot)"))
                    .on_hover_text("A page from robot code. It isn't part of your layout");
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
        if let Some(id) = show {
            self.show_page(id);
        }
        if keep {
            self.keep_page();
        }
    }

    /// Makes an ordinary tab of the shown page, after the open tab, and shows
    /// that instead. The robot's own stays.
    fn keep_page(&mut self) {
        let Some(open) = self.pages.shown() else {
            return;
        };
        let mut tab = open.tab.clone();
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
