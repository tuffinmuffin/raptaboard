//! Pages from the robot: tabs that robot code builds and publishes
//! (`docs/checklists.md` "Pages"), and the Utility menu that opens them.
//!
//! A page is a tab for as long as it's open, beside the layout's own. It's
//! the robot's, so it's locked and is never saved: `with_page` puts it
//! at the end of the layout's tabs only while something draws it or asks what
//! it needs. Saving, undo and popped-out tabs run outside that, and never see
//! it.
//!
//! Written by Claude.

use eframe::egui::{self, RichText};
use raptaboard_layout::{ElasticLayout, Tab};

use super::DashboardApp;
use crate::types::checkout::Page;
use crate::widgets::shared::colors;

/// The page that's open, if any.
#[derive(Default)]
pub(super) struct RobotPage {
    open: Option<OpenPage>,
    /// How wide its tab and buttons were last frame (points).
    width: f32,
}

struct OpenPage {
    /// As the robot published it, to notice a new version.
    source: Page,
    /// Its tab, ready to draw.
    tab: Tab,
    /// Whether it's what the window shows. Picking another tab leaves the
    /// page's in the bar.
    shown: bool,
}

impl OpenPage {
    fn new(source: &Page) -> Self {
        OpenPage {
            source: source.clone(),
            tab: ready(source),
            shown: true,
        }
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
        self.page.open.as_ref().is_some_and(|p| p.shown) && !self.checklists.open
    }

    /// Back to the layout's own tab. The page stays in the tab bar.
    pub(super) fn hide_page(&mut self) {
        if let Some(open) = &mut self.page.open {
            open.shown = false;
        }
    }

    /// Runs `work` with the shown page as the open tab, locked, and then puts
    /// everything back. With no page it only runs `work`.
    pub(super) fn with_page<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        if !self.page_shown() {
            return work(self);
        }
        let Some(open) = &mut self.page.open else {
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
            && let Some(open) = &mut self.page.open
        {
            open.tab = tab;
        }
        done
    }

    /// Once a frame: the open page as the robot has it now. While the robot
    /// is away, or has just restarted, the last one stays.
    pub(super) fn follow_page(&mut self) {
        if let Some(open) = &mut self.page.open
            && let Some(new) = self.checklists.robot.pages.get(&open.source.id)
            && *new != open.source
        {
            open.tab = ready(new);
            open.source = new.clone();
        }
    }

    /// Opens the robot's page `id`, in place of any other.
    pub(super) fn open_page(&mut self, id: &str) {
        let Some(page) = self.checklists.robot.pages.get(id) else {
            return;
        };
        self.page.open = Some(OpenPage::new(page));
        self.checklists.open = false;
        self.grid.drag = None;
        self.grid.child_drag = None;
        // It starts at its top, not where another page was scrolled to.
        self.grid.scroll.remove(&self.layout.tabs.len());
    }

    /// The top bar's Utility menu: every page and checklist the robot has.
    /// It's there once the robot has a page; the checklists have a button of
    /// their own.
    pub(super) fn utility_menu(&mut self, ui: &mut egui::Ui) {
        if self.checklists.robot.pages.is_empty() {
            return;
        }
        let mut page = None;
        let mut list = None;
        ui.menu_button("Utility", |ui| {
            ui.weak("Pages");
            let mut pages: Vec<&Page> = self.checklists.robot.pages.values().collect();
            pages.sort_by_key(|p| p.title.to_lowercase());
            for p in pages {
                if ui.button(&p.title).clicked() {
                    page = Some(p.id.clone());
                    ui.close();
                }
            }
            let (whole, parts) = self.checklists.robot.menu();
            if !whole.is_empty() {
                ui.separator();
                ui.weak("Checklists");
            }
            for l in whole.into_iter().chain(parts) {
                if ui.button(&l.title).clicked() {
                    list = Some(l.id.clone());
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("Pages and checklists from robot code");
        if let Some(id) = page {
            self.open_page(&id);
        }
        if let Some(id) = list {
            let ctx = ui.ctx().clone();
            self.open_checklists(&ctx, Some(id));
        }
    }

    /// The open page's tab, after the layout's.
    pub(super) fn page_tab(&mut self, ui: &mut egui::Ui) {
        let shown = self.page_shown();
        let Some(open) = &mut self.page.open else {
            return;
        };
        // Its tab and buttons stay together on a row.
        if ui.available_size_before_wrap().x < self.page.width {
            ui.end_row();
        } else {
            ui.separator();
        }
        let tab = ui
            .selectable_label(shown, format!("{} (robot)", open.source.title))
            .on_hover_text("A page from robot code. It isn't part of your layout");
        if tab.clicked() {
            open.shown = true;
            self.checklists.open = false;
        }
        let keep = shown.then(|| {
            ui.add_enabled(!self.locked, egui::Button::new("Keep a copy").small())
                .on_hover_text("Add it to your layout as an ordinary tab")
                .on_disabled_hover_text("Unlock to add it to your layout as an ordinary tab")
        });
        let close = ui
            .small_button("×")
            .on_hover_text("Close the page. It stays in the Utility menu");
        let space = ui.spacing().item_spacing.x;
        let parts = [Some(&tab), keep.as_ref(), Some(&close)];
        let widths = parts.iter().flatten().map(|r| r.rect.width() + space);
        // And the separator before them.
        self.page.width = widths.sum::<f32>() + 6.0 + space;
        let close = close.clicked();
        if keep.is_some_and(|k| k.clicked()) {
            self.keep_page();
        } else if close {
            self.page.open = None;
        }
    }

    /// Makes an ordinary tab of the open page, after the open tab, and shows
    /// that instead.
    fn keep_page(&mut self) {
        let Some(open) = self.page.open.take() else {
            return;
        };
        let mut tab = open.tab;
        tab.name = self.layout.unused_tab_name(&open.source.title);
        self.status = format!("Added \"{}\" to the layout", tab.name);
        let at = (self.current_tab + 1).min(self.layout.tabs.len());
        self.layout.tabs.insert(at, tab);
        self.current_tab = at;
        self.selected = None;
    }

    /// Above a page that runs motors: this raptaboard can't start them.
    pub(super) fn page_notice(&self, ui: &mut egui::Ui) {
        let runs = |p: &OpenPage| p.source.control.is_some();
        if self.page_shown() && self.page.open.as_ref().is_some_and(runs) {
            let text = "This raptaboard can't run this page's motors yet. It only shows the page.";
            ui.label(RichText::new(text).color(colors::ORANGE).strong());
        }
    }
}
