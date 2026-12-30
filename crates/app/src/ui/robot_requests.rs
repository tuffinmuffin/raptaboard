//! Carries out what robot code asks for ([`crate::robot_requests`]): showing
//! a tab, and notifications in the window's bottom right corner.
//!
//! Written by Claude.

use std::time::{Duration, Instant};

use eframe::egui;

use super::DashboardApp;
use crate::robot_requests::{Allowed, Notification, Request, Requests, requested_tab};
use crate::tabs::TabAction;
use crate::types::checkout::PAGES;
use crate::widgets::shared::alert_sign;

/// The most notifications shown at once; the oldest make room.
const MOST: usize = 5;
/// How long to wait for a tab robot code asked for that isn't there: it may
/// be a page it has just made, which can arrive after the request.
const COMES_WITHIN: Duration = Duration::from_secs(1);
/// The longest text shown, in characters.
const LONGEST: usize = 600;
/// Room between a notification and the window's edge, and between two.
const MARGIN: f32 = 12.0;

/// What the app keeps for robot code's requests.
pub(super) struct RobotRequests {
    requests: Requests,
    /// A tab asked for that hasn't been shown yet: it waits while something
    /// would be interrupted, and since when.
    waiting: Option<(String, Instant)>,
    /// [`COMES_WITHIN`]; tests on slow computers wait longer.
    pub(super) comes_within: Duration,
    /// The notifications showing, oldest first.
    pub(super) shown: Vec<Shown>,
}

impl Default for RobotRequests {
    fn default() -> Self {
        RobotRequests {
            requests: Requests::default(),
            waiting: None,
            comes_within: COMES_WITHIN,
            shown: Vec::new(),
        }
    }
}

/// A notification showing.
pub(super) struct Shown {
    pub(super) note: Notification,
    from: Instant,
    /// How many times it was sent while it showed.
    pub(super) times: u32,
}

impl Shown {
    /// How much longer it shows, or `None` until it's closed.
    fn left(&self, now: Instant) -> Option<Duration> {
        let time = self.note.time?;
        Some(time.saturating_sub(now.duration_since(self.from)))
    }
}

impl RobotRequests {
    /// Show `note`; the same one again while it shows starts its time over.
    fn notify(&mut self, note: Notification, now: Instant) {
        let times = match self.shown.iter().position(|s| s.note == note) {
            Some(i) => self.shown.remove(i).times + 1,
            None => 1,
        };
        self.shown.push(Shown {
            note,
            from: now,
            times,
        });
        if self.shown.len() > MOST {
            self.shown.remove(0);
        }
    }
}

impl DashboardApp {
    /// Once a frame, before the tabs are drawn: take in what robot code asked
    /// for, and show the tab it wants.
    pub(super) fn follow_robot_code(&mut self, now: Instant) {
        let values = self.nt.take_requests();
        let now_us = self.nt.client().map_or(0, |c| c.now_us());
        let connected = self.nt_connected();
        let allowed = Allowed::of(&self.layout);
        let new = self.robot_requests.requests.read(
            connected,
            values.iter().map(|(name, value)| (&**name, value)),
            now_us,
        );
        for request in new {
            match request {
                Request::Tab(tab) if allowed.tabs() => {
                    self.robot_requests.waiting = Some((tab, now))
                }
                Request::Notify(note) if allowed.notifications() => {
                    self.robot_requests.notify(note, now);
                }
                Request::Unreadable if allowed.notifications() => {
                    self.status = "Robot code sent a notification that can't be read".into();
                }
                _ => {}
            }
        }
        if self.busy_on_tab() {
            return;
        }
        let Some((asked, since)) = self.robot_requests.waiting.take() else {
            return;
        };
        if let Ok(tab) = requested_tab(&asked, &self.layout) {
            if tab != self.current_tab || self.page_shown() {
                self.run_tab_action(TabAction::Select(tab));
            }
        } else if let Some(page) = self.page_called(&asked) {
            self.show_page_for_robot(&page);
        } else if now.duration_since(since) < self.robot_requests.comes_within {
            self.robot_requests.waiting = Some((asked, since));
        } else if !asked.starts_with(PAGES) {
            // A page asked for by its topic is one the robot took back since.
            self.status = format!("Robot code asked for tab \"{asked}\", which isn't there");
        }
    }

    /// Whether the user is in the middle of something on the open tab that
    /// another tab would interrupt: a dialog, a drag, a tab's new name, a
    /// checklist.
    fn busy_on_tab(&self) -> bool {
        self.editing.is_some()
            || self.checklists.open
            || self.radio_wizard.is_some()
            || self.renaming.is_some()
            || self.confirm_close.is_some()
            || self.file.unsaved_prompt.is_some()
            || self.file.run_prompt
            || self.file.load_problem.is_some()
            || self.grid.drag.is_some()
            || self.grid.child_drag.is_some()
    }

    /// Draw the notifications over everything, the newest at the bottom. A
    /// click on one closes it.
    pub(super) fn draw_notifications(&mut self, ctx: &egui::Context, now: Instant) {
        let shown = &mut self.robot_requests.shown;
        shown.retain(|s| s.left(now) != Some(Duration::ZERO));
        if shown.is_empty() {
            return;
        }
        if let Some(next) = shown.iter().filter_map(|s| s.left(now)).min() {
            ctx.request_repaint_after(next);
        }
        let room = ctx.content_rect().size() - egui::Vec2::splat(4.0 * MARGIN);
        let mut closed = None;
        egui::Area::new(egui::Id::unique("robot_notifications"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-MARGIN, -MARGIN])
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = MARGIN / 2.0;
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    for (i, one) in shown.iter().enumerate() {
                        if notification(ui, one, room) {
                            closed = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = closed {
            shown.remove(i);
        }
    }

    /// The ⚙ Settings window's rows for what robot code may do.
    pub(super) fn robot_code_rows(&mut self, ui: &mut egui::Ui) {
        let kept = Allowed::of(&self.layout);
        let (mut tabs, mut notes) = (kept.tabs(), kept.notifications());
        ui.checkbox(&mut tabs, "Robot code can switch tabs")
            .on_hover_text(format!(
                "Robot code shows a tab by writing its name, or its number from 0, to {}. Kept \
                 in the layout file.",
                crate::robot_requests::SELECTED_TAB
            ));
        ui.checkbox(&mut notes, "Show robot code's notifications")
            .on_hover_text(format!(
                "Messages robot code sends on {}, in the bottom right corner. Kept in the \
                 layout file.",
                crate::robot_requests::NOTIFICATIONS
            ));
        let allowed = Allowed {
            tabs: (!tabs).then_some(false),
            notifications: (!notes).then_some(false),
        };
        if (tabs, notes) != (kept.tabs(), kept.notifications()) {
            // A setting, not an edit: undo leaves it alone.
            self.history
                .set_everywhere(&mut self.layout, |l| allowed.write_to(l));
        }
    }
}

/// Draw one notification, at most `room` large. Returns whether it was closed.
fn notification(ui: &mut egui::Ui, one: &Shown, room: egui::Vec2) -> bool {
    let note = &one.note;
    let color = alert_sign::color(note.level);
    let short = |text: &str| match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    };
    let mut close = false;
    let frame = egui::Frame::popup(ui.style())
        .stroke(egui::Stroke::new(2.0, color))
        .show(ui, |ui| {
            ui.set_width(note.width.clamp(120.0, room.x.max(120.0)));
            if let Some(height) = note.height {
                ui.set_min_height(height.min(room.y));
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    let (sign, _) = ui.allocate_exact_size([22.0; 2].into(), egui::Sense::hover());
                    ui.painter().circle_filled(sign.center(), 10.0, color);
                    alert_sign::draw_sign(
                        ui.painter(),
                        note.level,
                        sign.center(),
                        12.0,
                        egui::Color32::BLACK,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = ui
                            .button("×")
                            .on_hover_text("Close this notification")
                            .clicked();
                        if one.times > 1 {
                            ui.weak(format!("{} times", one.times));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let title = egui::RichText::new(short(&note.title)).size(16.0).strong();
                            ui.add(egui::Label::new(title).wrap().selectable(false));
                        });
                    });
                });
                if !note.description.is_empty() {
                    let text = egui::RichText::new(short(&note.description)).size(14.0);
                    ui.add(egui::Label::new(text).wrap().selectable(false));
                }
            });
        });
    close || frame.response.interact(egui::Sense::click()).clicked()
}
