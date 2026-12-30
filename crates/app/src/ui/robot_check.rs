//! The "Check robot's checklists and pages" window: what
//! `raptaboard-cli checkout check` says ([`crate::checkout_check`]), about the
//! robot connected now, and a tint over the widgets it's about.
//!
//! It's for whoever writes the robot code. It opens only from the raptaboard
//! menu, and closing it takes the tint away, so nobody meets it in the pit.

use eframe::egui::{Color32, Sense, Stroke};
use nt4::Topic;

use super::style::{CELL_GAP, OUTLINE_WIDTH};
use super::*;
use crate::checkout_check::{self, Finding, OnPage};
use crate::types::checkout::PAGES;
use crate::widgets::shared::card;

/// How often the robot's topics are checked again while the window is open.
const EVERY: Duration = Duration::from_secs(1);
/// How strongly a widget is tinted: what it shows can still be read.
const TINT: f32 = 0.28;

/// The window's state, and what the last check found.
#[derive(Default)]
pub(super) struct RobotCheck {
    pub(super) open: bool,
    /// Tint the widgets on the robot's pages that something is wrong with.
    pub(super) tint: bool,
    /// When the robot was last checked.
    at: Option<Instant>,
    pub(super) findings: Vec<Finding>,
    /// The last check in a line, and all of it, to copy.
    summary: String,
    report: String,
}

/// What to say about a widget or a page: whether any of it is a mistake, and
/// all of it, a line each.
type Said = (bool, String);

impl RobotCheck {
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

    /// The findings to tint for page `id`; none while they aren't wanted.
    fn on_page<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Finding> {
        let on = self.open && self.tint;
        let of_page = move |f: &&Finding| on && f.from.strip_prefix(PAGES) == Some(id);
        self.findings.iter().filter(of_page)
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
pub(super) fn color(visuals: &egui::Visuals, mistake: bool) -> Color32 {
    match mistake {
        true => visuals.error_fg_color,
        false => visuals.warn_fg_color,
    }
}

impl DashboardApp {
    /// The raptaboard menu's item, for a robot that has something to check.
    pub(super) fn check_menu_item(&mut self, ui: &mut egui::Ui) {
        let robot = &self.checklists.robot;
        let any = robot.format.is_some()
            || !(robot.lists.is_empty() && robot.pages.is_empty() && robot.bar.is_empty())
            || !robot.unreadable.is_empty();
        let item = egui::Button::new("Check robot's checklists and pages…");
        let item = ui
            .add_enabled(any, item)
            .on_hover_text("Finds mistakes in what robot code sends, for whoever writes it")
            .on_disabled_hover_text("Connect to a robot or simulator that has some");
        if item.clicked() {
            self.check.open = true;
            self.check.tint = true;
            self.check.at = None;
        }
    }

    /// The window, and the check behind it.
    pub(super) fn check_window(&mut self, ctx: &egui::Context, topics: &[Topic]) {
        if !self.check.open {
            return;
        }
        let connected = self.nt_connected();
        let now = Instant::now();
        let due = |at: Instant| now.duration_since(at) >= EVERY;
        if connected && self.check.at.is_none_or(due) {
            let (items, mut findings) = checkout_check::from_topics(topics);
            findings.extend(checkout_check::check(&items, Some(topics)));
            self.check.summary = checkout_check::summary(&items, &findings);
            self.check.report = checkout_check::told(&items, &findings);
            self.check.findings = findings;
            self.check.at = Some(now);
        }
        let mut open = true;
        let mut page = None;
        egui::Window::new("Check robot's checklists and pages")
            .id(egui::Id::unique("check_window"))
            .open(&mut open)
            // At the bottom, as a page's widgets start at the top.
            .pivot(egui::Align2::LEFT_BOTTOM)
            .default_pos(ctx.content_rect().left_bottom() + egui::vec2(32.0, -16.0))
            .default_size([520.0, 320.0])
            .show(ctx, |ui| page = self.check_contents(ui, connected));
        self.check.open = open;
        if let Some(id) = page {
            self.open_page(&id);
        }
    }

    /// What's in the window. Returns the id of a page to show.
    fn check_contents(&mut self, ui: &mut egui::Ui, connected: bool) -> Option<String> {
        let mut page = None;
        if !connected {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Not connected. This is from the last connection.",
            );
        }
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
        ui.checkbox(&mut self.check.tint, "Tint them on the pages")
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
                                page = Some(id.to_owned());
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
                    });
                }
                if self.check.findings.iter().any(|f| !f.mistake) {
                    ui.add_space(6.0);
                    ui.weak("A topic to look at may come later, such as in Utility mode.");
                }
            });
        page
    }

    /// Tints the widgets of the open page that something is wrong with, over
    /// all of them, and says what on hover.
    pub(super) fn tint_findings(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        to_screen: impl Fn(&raptaboard_layout::Rect) -> egui::Rect,
    ) {
        let (Some(id), Some(tab)) = (self.shown_page(), self.tab()) else {
            return;
        };
        let deck = tab.deck_model().map(str::to_owned);
        for (piece, (_, r)) in crate::grid::items(&tab.grid_layout).iter().enumerate() {
            let this = OnPage {
                deck: deck.clone(),
                piece,
            };
            let about = self.check.on_page(id).filter(|f| f.widgets.contains(&this));
            let Some((mistake, says)) = RobotCheck::said(about) else {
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
