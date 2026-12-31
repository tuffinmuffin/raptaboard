//! The window's state, in groups: the layout file, the robot's address,
//! the Driver Station, the tree panel, the grid's interaction, what the tab
//! bar is waiting for, the alert history and failed sends. [`DashboardApp`](super::DashboardApp) holds one of each beside the
//! layout itself and the few things every part uses (the open tab, the
//! lock, the selection, the status line).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Instant;

use eframe::egui;
use raptaboard_layout::ElasticLayout;

use crate::alert_history::AlertHistory;
use crate::connection::AddressMode;
use crate::driver_station::DsLookup;
use crate::grid::WidgetAt;
use crate::tree::TreeSelection;

use super::alert_history_panel::AlertHistoryFilter;
use super::drag::{ChildDrag, Drag};
use super::{AfterSaving, LoadProblem};

/// The layout's file: where it is, what's saved in it, and the questions
/// about it waiting for an answer.
#[derive(Default)]
pub(super) struct LayoutFile {
    /// The file the layout was opened from or last saved to, if any.
    pub path: Option<PathBuf>,
    /// The layout as it is in the file, to tell when there are unsaved changes.
    pub saved: ElasticLayout,
    /// What [`ElasticLayout::sanitize`] fixed in the open file, until it's saved.
    pub fixes: Vec<String>,
    /// Waiting for an answer to "save changes?" before doing this.
    pub unsaved_prompt: Option<AfterSaving>,
    /// A layout file that couldn't be opened, until the user answers.
    pub load_problem: Option<LoadProblem>,
    /// The user chose to quit without saving, so let the window close.
    pub allow_close: bool,
    /// Asking whether to close while a checklist is going on.
    pub run_prompt: bool,
    /// The user chose to close and end the checklist, for the close that
    /// follows.
    pub end_run: bool,
    /// The window title last set, so it's only sent when it changes.
    pub title: String,
}

/// Where to find the robot, as set in the settings bar.
pub(super) struct Address {
    /// FRC team number; 0 if none has been set.
    pub team: u32,
    /// How the address is worked out.
    pub mode: AddressMode,
    /// The host for [`AddressMode::Custom`].
    pub custom: String,
    /// The NetworkTables server port.
    pub port: u16,
    /// Whether SystemCore's alerts are read too, from its own server.
    pub systemcore_alerts: bool,
    /// SystemCore's own server's port (6810).
    pub alerts_port: u16,
}

impl Address {
    /// The port SystemCore's alerts are read from, or `None` if they're
    /// turned off.
    pub fn alerts(&self) -> Option<u16> {
        self.systemcore_alerts.then_some(self.alerts_port)
    }
}

/// The NetworkTables tree panel.
#[derive(Default)]
pub(super) struct TreeView {
    /// Whether the panel shows.
    pub shown: bool,
    /// The filter typed above the tree.
    pub filter: String,
    /// Whether metadata topics (`.type`, `/.schema/`) show.
    pub show_metadata: bool,
    /// The rows picked, for adding several at once and for highlighting
    /// their widgets.
    pub selection: TreeSelection,
    /// Whether the status line shows why a clicked widget couldn't be found
    /// in the tree, so the next click that finds one clears it.
    pub find_status: bool,
}

/// The grid's interaction between frames: what's being dragged, and where
/// the grid was.
pub(super) struct GridState {
    /// A widget or list being moved or resized, if any.
    pub drag: Option<Drag>,
    /// A List Layout child being dragged, if any.
    pub child_drag: Option<ChildDrag>,
    /// Where empty grid was last right-clicked, in grid pixels, for the
    /// menu's "New List Layout".
    pub menu_at: (f64, f64),
    /// The visible grid's width and height last frame, in pixels, for
    /// finding room for a duplicate.
    pub room: (f64, f64),
    /// How the open tab's grid is drawn on the screen: its own points (as at
    /// 100 percent) to the screen's. No change at 100 percent.
    pub to_screen: egui::emath::TSTransform,
    /// The window's layer under the grid's, last frame.
    pub base: Option<egui::LayerId>,
    /// The layers above Groups' this frame, for what's in front of them.
    pub above: std::cell::RefCell<Vec<egui::LayerId>>,
    /// How far Ctrl and the wheel have turned since the last change of
    /// scale, as a factor.
    pub zoomed: f32,
    /// Where the grid was drawn last frame, in the grid's points: the whole
    /// grid, scrolled (its top left is the grid's origin), not only what
    /// shows.
    pub area: egui::Rect,
    /// The part of the grid on screen last frame, in the grid's points
    /// ([`GridState::on_screen`] for the screen's).
    pub visible: egui::Rect,
    /// How far each tab's grid is scrolled (by tab index), in points.
    pub scroll: std::collections::HashMap<usize, egui::Vec2>,
}

impl Default for GridState {
    fn default() -> Self {
        GridState {
            drag: None,
            child_drag: None,
            menu_at: (0.0, 0.0),
            room: (0.0, 0.0),
            to_screen: egui::emath::TSTransform::IDENTITY,
            base: None,
            above: Default::default(),
            zoomed: 1.0,
            area: egui::Rect::NOTHING,
            visible: egui::Rect::NOTHING,
            scroll: std::collections::HashMap::new(),
        }
    }
}

impl GridState {
    /// Where the grid shows on the window, in screen points.
    pub fn on_screen(&self) -> egui::Rect {
        self.to_screen * self.visible
    }

    /// A point on the screen, in the grid's points.
    pub fn in_grid(&self, p: egui::Pos2) -> egui::Pos2 {
        self.to_screen.inverse() * p
    }
}

/// The alert history and its panel.
pub(super) struct Alerts {
    /// Every alert seen since connecting, from every group.
    pub history: AlertHistory,
    /// Whether the history panel shows.
    pub panel_shown: bool,
    /// What the panel shows.
    pub filter: AlertHistoryFilter,
}

/// Values widgets couldn't send, so they can say so.
#[derive(Default)]
pub(super) struct Sends {
    /// When each widget (or list child) on a tab last failed to send its
    /// value: (tab, sender) to the time, so its border flashes red for a
    /// moment.
    pub failed: HashMap<(usize, WidgetAt), Instant>,
    /// The status message the last failed send left, so the next send that
    /// works clears it (if it's still showing).
    pub last_failure: Option<String>,
}

/// Whether settings dialogs' "Preview" is on: while a dialog is open, the
/// grid is drawn as it looks locked (titles in their place, no resize handles
/// or pins). Kept for the run.
pub(super) struct PreviewChoice {
    /// On normal tabs: off at first.
    pub normal: bool,
    /// On Deck tabs, on at first: there the keys show the locked look, so the
    /// grid matches them.
    pub deck: bool,
}

impl Default for PreviewChoice {
    fn default() -> Self {
        PreviewChoice {
            normal: false,
            deck: true,
        }
    }
}

impl PreviewChoice {
    /// The choice for a Deck tab, or for a normal one.
    pub fn on(&mut self, deck: bool) -> &mut bool {
        if deck {
            &mut self.deck
        } else {
            &mut self.normal
        }
    }
}

/// What the tab bar is waiting for the user to finish.
#[derive(Default)]
pub(super) struct TabEdit {
    /// The tab being renamed, the name typed so far, and whether its text
    /// box has been given the keyboard yet.
    pub renaming: Option<(usize, String, bool)>,
    /// A tab with widgets on it, waiting for the user to confirm closing it.
    pub closing: Option<usize>,
}

/// The Driver Station on this computer.
#[derive(Default)]
pub(super) struct DriverStation {
    /// Listened to for the robot's address while the server choice is Driver
    /// Station.
    pub lookup: Option<DsLookup>,
    /// Where it is: `None` for the real places ([`DsLookup::start`]); tests
    /// set their own (the 2027 websocket's URL, the NI one's address).
    pub at: Option<(String, SocketAddr)>,
}
