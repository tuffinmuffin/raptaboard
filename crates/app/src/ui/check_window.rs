//! The "Check layout and robot pages" window: what
//! `raptaboard-cli checkout check` says ([`crate::checkout_check`]), about the
//! open layout and the robot connected now, and a tint over the widgets it's
//! about.
//!
//! It's for whoever writes the robot code or the layout. It opens only from
//! the raptaboard menu, and closing it takes the tint away, so nobody meets
//! it in the pit.

use std::path::Path;

use eframe::egui::{Color32, Sense, Stroke};
use nt4::Topic;

use super::style::{CELL_GAP, OUTLINE_WIDTH};
use super::*;
use crate::checkout_check::{self, Finding, OnPage};
use crate::tabs::TabAction;
use crate::types::checkout::PAGES;
use crate::widgets::shared::card;

/// How often everything is checked again while the window is open.
const EVERY: Duration = Duration::from_secs(1);
/// How strongly a widget is tinted: what it shows can still be read.
const TINT: f32 = 0.28;

/// The window's state, and what the last check found.
#[derive(Default)]
pub(super) struct CheckWindow {
    pub(super) open: bool,
    /// Tint the widgets that something is wrong with.
    pub(super) tint: bool,
    /// Check the open layout.
    layout: bool,
    /// Check what robot code sends.
    robot: bool,
    /// When all of it was last checked, and the layout then.
    at: Option<Instant>,
    checked: ElasticLayout,
    /// The server's topics, kept once it's gone to check against. Empty if
    /// there was none yet.
    topics: Vec<Topic>,
    pub(super) findings: Vec<Finding>,
    /// The last check in a line, and all of it, to copy.
    summary: String,
    report: String,
}

/// What a **Show** button opens: the robot's page with this id, or a tab.
enum Show {
    Page(String),
    Tab(usize),
}

/// What to say about a widget, tab or page: whether any of it is a mistake, and
/// all of it, a line each.
type Said = (bool, String);

impl CheckWindow {
    /// What's found, as one [`Said`].
    fn said<'a>(findings: impl Iterator<Item = &'a Finding>) -> Option<Said> {
        let mut mistake = false;
        let mut lines: Vec<&str> = Vec::new();
        for finding in findings {
            mistake |= finding.mistake;
            lines.push(&finding.says);
        }
        (!lines.is_empty()).then(|| (mistake, lines.join("\n")))
    }

    /// The findings to tint; none while they aren't wanted.
    fn to_tint(&self) -> impl Iterator<Item = &Finding> {
        let on = self.open && self.tint;
        self.findings.iter().filter(move |_| on)
    }

    /// Those for page `id`.
    fn on_page<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Finding> {
        self.to_tint()
            .filter(move |f| f.from.strip_prefix(PAGES) == Some(id))
    }

    /// What's wrong on tab `tab` of the layout.
    pub(super) fn of_layout_tab(&self, tab: usize) -> Option<Said> {
        let here = |f: &&Finding| f.widgets.iter().any(|w| w.tab == Some(tab));
        Self::said(self.to_tint().filter(here))
    }

    /// What's wrong on one of page `id`'s tabs: its Stream Deck keys, or the
    /// page itself, which has everything that isn't about the keys.
    pub(super) fn of_tab(&self, id: &str, keys: bool) -> Option<Said> {
        Self::said(self.on_page(id).filter(|f| {
            let on_keys = |w: &OnPage| w.deck.is_some();
            match keys {
                true => f.widgets.iter().any(on_keys),
                false => f.widgets.is_empty() || !f.widgets.iter().all(on_keys),
            }
        }))
    }
}

/// Red for a mistake, orange for something to look at.
fn color(visuals: &egui::Visuals, mistake: bool) -> Color32 {
    match mistake {
        true => visuals.error_fg_color,
        false => visuals.warn_fg_color,
    }
}

/// Marks a tab in the tab bar with something wrong on it.
pub(super) fn outline_tab(ui: &egui::Ui, rect: egui::Rect, mistake: bool) {
    // Not the name's color: it couldn't be read on the open tab.
    let stroke = Stroke::new(OUTLINE_WIDTH, color(ui.visuals(), mistake));
    let inside = egui::StrokeKind::Inside;
    ui.painter().rect_stroke(rect, 4.0, stroke, inside);
}

impl DashboardApp {
    /// The raptaboard menu's item.
    pub(super) fn check_menu_item(&mut self, ui: &mut egui::Ui) {
        let item = ui.button("Check layout and robot pages…").on_hover_text(
            "Finds mistakes in this layout, and in the checklists and pages robot code sends",
        );
        if item.clicked() {
            self.check = CheckWindow {
                open: true,
                tint: true,
                layout: true,
                robot: true,
                ..CheckWindow::default()
            };
        }
    }

    /// Checks everything asked for.
    fn check_now(&mut self) {
        let topics = (!self.check.topics.is_empty()).then_some(&*self.check.topics);
        let (mut items, mut findings) = (Vec::new(), Vec::new());
        if self.check.layout {
            let path = self.file.path.as_deref().and_then(Path::file_name);
            let from = path.map_or("This layout".into(), |n| n.to_string_lossy().into_owned());
            // Opening the file fixed these, so they aren't in the layout now.
            findings.extend(self.file.fixes.iter().map(|fix| Finding {
                from: from.clone(),
                says: format!("{fix}. Save the layout to keep this fix"),
                mistake: false,
                widgets: Vec::new(),
            }));
            items.push(checkout_check::from_layout(from, &self.layout));
        }
        if self.check.robot {
            let (sent, wrong) = checkout_check::from_topics(&self.check.topics);
            items.extend(sent);
            findings.extend(wrong);
        }
        findings.extend(checkout_check::check(&items, topics));
        // By file or topic, the layout first, and mistakes before the rest.
        let place = |f: &Finding| (f.from.starts_with('/'), f.from.clone(), !f.mistake);
        findings.sort_by_key(place);
        self.check.summary = checkout_check::summary(&items, &findings);
        self.check.report = checkout_check::told(&items, &findings);
        self.check.findings = findings;
        self.check.checked = self.layout.clone();
        self.check.at = Some(Instant::now());
    }

    /// The window, and the check behind it.
    pub(super) fn check_window(&mut self, ctx: &egui::Context, topics: &[Topic]) {
        if !self.check.open {
            return;
        }
        let connected = self.nt_connected();
        // An edit at once, so the tint is never on another widget.
        if self.check.at.is_none_or(|at| at.elapsed() >= EVERY) || self.check.checked != self.layout
        {
            if connected {
                self.check.topics = topics.to_vec();
            }
            self.check_now();
        }
        let mut open = true;
        let mut show = None;
        egui::Window::new("Check layout and robot pages")
            .id(egui::Id::unique("check_window"))
            .open(&mut open)
            // At the bottom, as a page's widgets start at the top.
            .pivot(egui::Align2::LEFT_BOTTOM)
            .default_pos(ctx.content_rect().left_bottom() + egui::vec2(32.0, -16.0))
            .default_size([520.0, 320.0])
            .show(ctx, |ui| show = self.check_contents(ui, connected));
        self.check.open = open;
        match show {
            Some(Show::Page(id)) => self.open_page(&id),
            Some(Show::Tab(tab)) => self.run_tab_action(TabAction::Select(tab)),
            None => {}
        }
    }

    /// What's in the window. Returns what to show in the grid.
    fn check_contents(&mut self, ui: &mut egui::Ui, connected: bool) -> Option<Show> {
        let mut show = None;
        if !connected {
            let says = match self.check.topics.is_empty() {
                true => "Not connected, so topics aren't checked.",
                false => "Not connected. Topics are those of the last connection.",
            };
            ui.colored_label(ui.visuals().warn_fg_color, says);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Check:");
            let layout = ui.checkbox(&mut self.check.layout, "This layout");
            let robot = ui
                .checkbox(&mut self.check.robot, "From robot code")
                .on_hover_text("The robot's checklists, pages and menus");
            if layout.changed() || robot.changed() {
                self.check.at = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(&self.check.summary);
            if ui
                .button("Copy")
                .on_hover_text("Copy all of this as text")
                .clicked()
            {
                ui.ctx().copy_text(self.check.report.clone());
            }
        });
        ui.checkbox(&mut self.check.tint, "Tint the widgets")
            .on_hover_text(
                "Red for mistakes and orange for things to look at, until this window is closed. \
                 Point at a tinted widget to read why",
            );
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut from = "";
                for finding in &self.check.findings {
                    if finding.from != from {
                        from = &finding.from;
                        ui.horizontal(|ui| {
                            ui.strong(from);
                            let id = from.strip_prefix(PAGES);
                            let id = id.filter(|id| self.checklists.robot.pages.contains_key(*id));
                            if let Some(id) = id
                                && ui
                                    .small_button("Show")
                                    .on_hover_text("Open this page")
                                    .clicked()
                            {
                                show = Some(Show::Page(id.to_owned()));
                            }
                        });
                    }
                    let kind = if finding.mistake {
                        "Mistake"
                    } else {
                        "Look at"
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(color(ui.visuals(), finding.mistake), kind);
                        ui.label(&finding.says);
                        let tab = finding.widgets.iter().find_map(|w| w.tab);
                        if let Some(tab) = tab
                            && ui
                                .small_button("Show tab")
                                .on_hover_text("Open the tab it's on")
                                .clicked()
                        {
                            show = Some(Show::Tab(tab));
                        }
                    });
                }
                if !self.check.topics.is_empty() && self.check.findings.iter().any(|f| !f.mistake) {
                    ui.add_space(6.0);
                    ui.weak("A topic to look at may come later, such as in Utility mode.");
                }
            });
        show
    }

    /// Tints the widgets of the open tab or page that something is wrong
    /// with, over all of them, and says what on hover.
    pub(super) fn tint_findings(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        to_screen: impl Fn(&raptaboard_layout::Rect) -> egui::Rect,
    ) {
        let Some(tab) = self.tab().filter(|_| self.check.open) else {
            return;
        };
        let page = self.shown_page();
        // A layout's Deck tab is a tab like the others.
        let deck = page.and(tab.deck_model()).map(str::to_owned);
        let on_tab = page.is_none().then_some(self.current_tab);
        for (piece, (_, r)) in crate::grid::items(&tab.grid_layout).iter().enumerate() {
            let this = OnPage {
                tab: on_tab,
                deck: deck.clone(),
                piece,
            };
            let about = self.check.to_tint().filter(|f| {
                let from = f.from.strip_prefix(PAGES);
                f.widgets.contains(&this) && (page.is_none() || page == from)
            });
            let Some((mistake, says)) = CheckWindow::said(about) else {
                continue;
            };
            let rect = to_screen(r).shrink(CELL_GAP);
            let color = color(ui.visuals(), mistake);
            painter.rect(
                rect,
                f32::from(card::CORNER_RADIUS),
                color.gamma_multiply(TINT),
                Stroke::new(OUTLINE_WIDTH, color),
                egui::StrokeKind::Inside,
            );
            // Named for screen readers (and tests), as painted things aren't.
            let id = ui.scope_id().with(("finding", piece));
            let over = ui.interact(rect, id, Sense::hover());
            over.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, &says)
            });
            // Not `over.hovered()`: a Group's widgets are on a layer above.
            let pointer = ui.input(|i| i.pointer.hover_pos());
            let here = pointer.filter(|p| {
                let top = ui.ctx().layer_id_at(*p).map(|l| l.order);
                rect.contains(self.grid.in_grid(*p)) && top == Some(ui.layer_id().order)
            });
            if here.is_some() {
                let layer = ui.layer_id();
                egui::Tooltip::always_open(ui.ctx().clone(), layer, id, egui::PopupAnchor::Pointer)
                    .show(|ui| ui.label(&says));
            }
        }
    }
}
