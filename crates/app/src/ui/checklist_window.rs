//! The checklists' own window, so the dashboard can be used beside a
//! checklist.
//!
//! It works as a popped-out tab does (`ui/pop_out.rs`): a raptaboard program
//! of its own, with its own connection to the robot, that the main window
//! starts and tells where the robot is. It shows the same screen as the main
//! window would (`ui/checklist_view/`). The main window keeps the run and sends this
//! one a copy, so opening, closing or moving the window loses nothing.
//!
//! Checklists belong to the robot, not to a layout, so whether they have a
//! window, and its place, are kept in the settings file.
//!
//! Written by Claude.

use std::collections::HashMap;
use std::time::Instant;

use eframe::egui;
use nt4::Value;
use raptaboard_layout::TabWindow;

use super::checklist_view::{self, Home};
use super::pop_out::PopOut;
use super::{DashboardApp, robot_state_view};
use crate::settings;
use crate::types::from_robot::{self, FromRobot};
use crate::window_link::{FromWindow, ToWindow};

/// The window's name: in its title, and on the taskbar or Dock.
const NAME: &str = "Checklists";
/// The window's size the first time, in points: beside the Driver Station
/// on a small laptop's screen.
const FIRST_SIZE: egui::Vec2 = egui::vec2(1000.0, 680.0);
/// The smallest it can be made: a step and its buttons still fit.
pub(super) const SMALLEST: [f32; 2] = [560.0, 420.0];

/// What the main window keeps for the checklists' window.
pub(super) struct ChecklistWindow {
    /// Whether checklists open in a window of their own (a setting).
    pub(super) own: bool,
    /// Its size and place, once it has been open (a setting).
    pub(super) place: Option<settings::Window>,
    /// The window, while it's open.
    link: Option<PopOut>,
    /// What it has: which lists ([`Desk::lists_changed`]), and the run.
    ///
    /// [`Desk::lists_changed`]: crate::checklist_desk::Desk::lists_changed
    has: Option<(u64, from_robot::Now)>,
}

impl ChecklistWindow {
    pub(super) fn new(own: bool, place: Option<settings::Window>) -> Self {
        ChecklistWindow {
            own,
            place,
            link: None,
            has: None,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.link.is_some()
    }

    /// The size and place to open it with.
    fn start(&self) -> TabWindow {
        let place = self.place.unwrap_or(settings::Window {
            width: FIRST_SIZE.x,
            height: FIRST_SIZE.y,
            x: None,
            y: None,
        });
        TabWindow {
            x: place.x,
            y: place.y,
            width: place.width,
            height: place.height,
            // It has no layout to edit, and no bar.
            locked: true,
        }
    }
}

/// The main window's side.
impl DashboardApp {
    /// Shows the checklists where the setting says: opens their window, or
    /// brings it to the front, or shows them in place of the tab. `list` is
    /// the list to show the start page of.
    pub(super) fn open_checklists(&mut self, ctx: &egui::Context, list: Option<String>) {
        if self.checklist_window.own {
            if !self.checklist_window.is_open() {
                match self.launch_window(ctx, NAME) {
                    Ok(window) => {
                        self.checklist_window.link = Some(window);
                        self.checklist_window.has = None;
                        // What it needs to open, before anything else.
                        self.follow_checklist_window(ctx);
                    }
                    Err(e) => self.status = format!("The checklists' window didn't open: {e}"),
                }
            }
            if let Some(window) = &mut self.checklist_window.link {
                if let Some(list) = list {
                    window.tell(&ToWindow::OpenList { list });
                }
                window.tell(&ToWindow::Focus);
                self.checklists.open = false;
                return;
            }
        }
        self.checklists.open = true;
        if let Some(list) = list {
            self.checklists.open_list(list);
        }
    }

    /// Shows the runs saved on this computer, where the checklists open.
    pub(super) fn open_past_runs(&mut self, ctx: &egui::Context) {
        self.open_checklists(ctx, None);
        match &mut self.checklist_window.link {
            Some(window) if !self.checklists.open => {
                window.tell(&ToWindow::OpenRuns);
            }
            _ => self.checklists.open_past(),
        }
    }

    /// Shows the checklists in the window `home` from now on, and moves them
    /// there if they're open.
    pub(super) fn move_checklists(&mut self, ctx: &egui::Context, home: Home) {
        self.checklist_window.own = home == Home::Window;
        match home {
            Home::Window if self.checklists.open => self.open_checklists(ctx, None),
            Home::Window => {}
            Home::Main => {
                // The next window opens where the computer puts it: a way to
                // get one back from a screen that isn't there any more.
                if let Some(place) = &mut self.checklist_window.place {
                    (place.x, place.y) = (None, None);
                }
                // Its input closes, and so does it.
                if self.checklist_window.link.take().is_some() {
                    self.checklists.open = true;
                }
            }
        }
    }

    /// Each frame: sends the checklists' window what changed, and takes in
    /// what it sent.
    pub(super) fn follow_checklist_window(&mut self, ctx: &egui::Context) {
        if let Some(home) = self.checklists.move_to.take() {
            self.move_checklists(ctx, home);
        }
        if let Some(page) = self.checklists.open_page.take() {
            self.open_page(&page);
        }
        let start = self.checklist_window.start();
        let Some(window) = &mut self.checklist_window.link else {
            return;
        };
        let mut page_wanted = None;
        let mut gone = window.keep_in_step(
            &self.layout,
            NAME,
            self.server_host.as_deref(),
            &self.address,
            self.alert_sound,
            Some(start),
        );
        let mut tapped = Vec::new();
        for message in window.messages(&mut gone) {
            match message {
                FromWindow::Checklist { request } => tapped.push(request),
                FromWindow::Window(w) => {
                    self.checklist_window.place = Some(settings::Window {
                        width: w.width,
                        height: w.height,
                        x: w.x,
                        y: w.y,
                    });
                }
                FromWindow::Close => gone = true,
                FromWindow::Dock => {
                    self.move_checklists(ctx, Home::Main);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    return;
                }
                FromWindow::OpenPage { page } => page_wanted = Some(page),
                // It has no tab to edit, and nothing to undo or save.
                FromWindow::Tab(_) | FromWindow::Undo | FromWindow::Redo | FromWindow::Save => {}
            }
        }
        for request in tapped {
            self.checklist_request(&request);
        }
        gone |= self.tell_checklist_window();
        if gone {
            self.checklist_window.link = None;
        }
        if let Some(page) = page_wanted {
            self.open_page(&page);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }
}

impl DashboardApp {
    /// Sends the checklists' window the lists and the run, whichever changed.
    /// True if the window is gone.
    fn tell_checklist_window(&mut self) -> bool {
        let lists = self.checklists.desk.lists_changed();
        let board = &self.checklists.board;
        let ChecklistWindow { link, has, .. } = &mut self.checklist_window;
        let Some(window) = link else { return false };
        let mut gone = false;
        if has.as_ref().is_none_or(|(had, _)| *had != lists) {
            gone |= window.tell(&ToWindow::ChecklistLists(Box::new(board.lists.clone())));
        }
        if has.as_ref().is_none_or(|(_, now)| *now != board.now) {
            gone |= window.tell(&ToWindow::ChecklistNow(Box::new(board.now.clone())));
        } else if has.as_ref().is_some_and(|(had, _)| *had == lists) {
            return gone;
        }
        *has = Some((lists, board.now.clone()));
        gone
    }

    /// With this window minimized or behind others, nothing is drawn, but a
    /// checklist goes on in its own window: take in what the robot and that
    /// window say all the same.
    pub(super) fn checklists_while_hidden(&mut self, ctx: &egui::Context) {
        let hidden = ctx.input(|i| i.viewport().visible() == Some(false));
        if !hidden || self.is_window() {
            return;
        }
        let topics = self.nt.topics();
        let values: HashMap<&str, &Value> = topics
            .iter()
            .filter(|t| FromRobot::wants(&t.name))
            .filter_map(|t| Some((&*t.name, &t.value.as_ref()?.value)))
            .collect();
        self.follow_checklists(ctx, &values, Instant::now());
        self.follow_checklist_window(ctx);
    }
}

/// The window's side.
impl DashboardApp {
    /// Whether this is the checklists' own window.
    pub(super) fn is_checklist_window(&self) -> bool {
        self.window_mode
            .as_ref()
            .is_some_and(|m| m.showing.checklists.is_some())
    }

    /// One frame of the checklists' own window.
    pub(super) fn show_checklist_window(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        crate::input_log::log_frame(&ctx);
        self.window_inbox(&ctx);
        let topics = self.nt.topics();
        self.nt.update_structs(&topics);
        self.nt.update_units(&topics);
        let values: HashMap<&str, &Value> = topics
            .iter()
            .filter_map(|t| Some((&*t.name, &t.value.as_ref()?.value)))
            .collect();
        let now = Instant::now();
        self.follow_checklists(&ctx, &values, now);
        self.watch_robot(&topics, &values, now);
        self.estop_dialog(&ctx);
        let audio = self.sound.audio();
        crate::plugins::frame_started(&ctx, &self.layout, self.step_widgets(), &audio);
        self.record_traces(&topics);
        egui::CentralPanel::default()
            .show(ui, |ui| self.checklist_screen(ui, &topics, &values, now));
        let next_value = self.sampler.finish_frame(now);
        if self.checklists.move_to.take().is_some() {
            self.tell_main(&FromWindow::Dock);
        }
        if let Some(page) = self.checklists.open_page.take() {
            self.tell_main(&FromWindow::OpenPage { page });
        }
        // Its ×, or the window's own close button.
        let close = !self.checklists.open;
        if close || ctx.input(|i| i.viewport().close_requested()) {
            self.tell_main(&FromWindow::Close);
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.remember_place(&ctx);
        let mut wanted = self.tab_topics(&topics);
        wanted.push((robot_state_view::STATE_PERIOD_S, self.robot_topics(&topics)));
        wanted.push((checklist_view::PERIOD_S, self.checklist_topics(&topics)));
        self.nt.watch_widget_values(wanted);
        self.draw_robot_border(&ctx, now);
        if let Some(due) = next_value {
            ctx.request_repaint_after(due.max(super::MIN_REDRAW));
        }
    }
}
