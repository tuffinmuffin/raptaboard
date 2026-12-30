//! The main window: settings bar, tab bar and the widget grid.

mod alert_history_panel;
mod check_window;
mod checkout_view;
mod checkout_window;
mod content_window;
mod deck_out;
mod deck_select;
mod deck_settings;
mod dialogs;
mod drag;
mod grid_view;
mod live;
mod panels;
mod plugin_tab;
pub mod pop_out;
mod radio_wizard;
mod report_window;
mod robot_bar;
mod robot_page;
mod robot_requests;
pub mod robot_state_view;
mod run_notes;
mod sandbox_panel;
mod scrolling;
mod settings_window;
mod state;
mod style;
mod tab_picture;
mod taps;
mod tree_panel;
mod window_mode;

pub use window_mode::window_viewport;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use nt4::Value;
use raptaboard_layout::ElasticLayout;

use crate::cli::StartupOptions;
use crate::edit::{self, EditAction, History};
use crate::grid::Item;
use crate::layout_file::{self, FileAction, LoadError};
use crate::nt::NtConnection;
use crate::sampling::Sampler;
use crate::settings::{self, Settings};
use crate::sound::Sound;
use crate::tabs::{self, TabAction};
use crate::traces::Traces;

use self::dialogs::Editing;
use self::state::{Address, Alerts, GridState, LayoutFile, Sends, TreeView};

/// The shortest time between redraws: about 60 a second.
const MIN_REDRAW: Duration = Duration::from_millis(16);

/// What to do once the user has answered "save changes?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterSaving {
    /// Open another layout file.
    Open,
    /// Close the window.
    Quit,
}

/// A layout file that couldn't be opened, shown in a dialog until it's
/// answered, so it isn't missed in the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadProblem {
    /// The file asked for, as given (a relative path is from the folder
    /// raptaboard was started in).
    path: PathBuf,
    /// There's no file there (else it couldn't be read or isn't a layout).
    missing: bool,
    /// Why, in words.
    why: String,
}

impl LoadProblem {
    fn new(path: PathBuf, error: &LoadError) -> Self {
        LoadProblem {
            path,
            missing: matches!(error, LoadError::NotFound),
            why: error.to_string(),
        }
    }
}

/// Top-level app state.
pub struct DashboardApp {
    /// The layout shown, as it's being edited.
    layout: ElasticLayout,
    /// Its file, and the questions about it waiting for an answer.
    file: LayoutFile,
    /// The last thing that happened, shown in the settings bar.
    status: String,
    current_tab: usize,
    /// Which parts the settings and file bars show.
    bar: settings::BarParts,
    /// Robot code's own row has been needed since the robot connected.
    robot_row_used: bool,
    /// Where to find the robot.
    address: Address,
    nt: NtConnection,
    /// The NetworkTables tree panel.
    tree: TreeView,
    /// When locked, widgets and tabs can't be moved, resized or edited.
    locked: bool,
    /// Whether a settings dialog's "Preview" is on, on normal tabs:
    /// while one is open, the grid is drawn as it looks locked (titles in
    /// their place, no resize handles or pins). Off at first; kept for the run.
    preview_locked: bool,
    /// The same on Deck tabs, on at first: there the keys show the locked
    /// look, so the grid matches them.
    preview_locked_deck: bool,
    /// What's being dragged on the grid, and where it was.
    grid: GridState,
    /// Saves settings changed in the app to the settings file.
    settings: settings::Tracker,
    /// The tab being renamed, the name typed so far, and whether its text
    /// box has been given the keyboard yet.
    renaming: Option<(usize, String, bool)>,
    /// A tab with widgets on it, waiting for the user to confirm closing it.
    confirm_close: Option<usize>,
    /// The widget or List Layout picked on the open tab, for Delete and
    /// Duplicate. Always `None` while locked.
    selected: Option<Item>,
    /// Earlier versions of the layout, for undo and redo.
    history: History,
    /// The widget whose settings dialog is open, if any.
    editing: Option<Editing>,
    /// The Radio wizard, while it's open (`radio_wizard.rs`).
    radio_wizard: Option<radio_wizard::RadioWizard>,
    /// A Deck tab's Radio group tints as they were before the open settings
    /// dialog changed them, by tab: put back on Cancel.
    tints_before: Option<(usize, serde_json::Map<String, serde_json::Value>)>,
    /// The values widgets show, taken once per each widget's period.
    sampler: Sampler,
    /// Recent values of the series graphs on the open tab show.
    traces: Traces,
    /// Whether tones play (a failed send's, and Alerts widgets').
    alert_sound: bool,
    /// The Driver Station on this computer, listened to for the robot's
    /// address while the server choice is Driver Station.
    ds: Option<crate::driver_station::DsLookup>,
    /// Where that Driver Station is: `None` for the real places
    /// ([`DsLookup::start`](crate::driver_station::DsLookup::start)); tests
    /// set their own (the 2027 websocket's URL, the NI one's address).
    ds_at: Option<(String, std::net::SocketAddr)>,
    /// Plays the tones.
    sound: Sound,
    /// The alert history and its panel.
    alerts: Alerts,
    /// Values widgets couldn't send.
    sends: Sends,
    /// Pointer events held back after a touchscreen tap (see [`taps`]).
    taps: taps::TapHold,
    /// Keeps a scroll going one way (see [`scrolling`]).
    one_way: scrolling::OneWay,
    /// The ⚙ Settings and About windows.
    gear: settings_window::GearWindows,
    /// The robot's state for the whole window: the border and the e-stop
    /// pop-up.
    robot: robot_state_view::RobotView,
    /// Content packs: installed, offered, downloading; `None` with nowhere
    /// to keep them (tests, no home folder).
    content: Option<crate::content::Content>,
    /// Content sources added, beside the official one (a setting).
    content_sources: Vec<String>,
    /// How often to check them for updates, in minutes; 0 for never (a
    /// setting).
    content_check_minutes: u32,
    /// The official source's pre-release packs too (a setting).
    content_prereleases: bool,
    /// When the next background check is due.
    content_timer: crate::content::CheckTimer,
    /// The Content window and the first-run list.
    packs: content_window::ContentWindows,
    /// The plugin sandbox and its panel, in `raptaboard plugin dev`.
    sandbox: Option<sandbox_panel::SandboxView>,
    /// The Stream Deck, and what's drawn for it.
    deck_out: deck_out::DeckOut,
    /// Each popped-out tab's window, by the tab's name (where they are is
    /// in the layout: `Tab::window`).
    pop_outs: HashMap<String, pop_out::PopOut>,
    /// Starts popped-out tabs' windows (none at all unless set: see
    /// [`DashboardApp::launch_windows_with`]).
    launcher: Box<dyn pop_out::Launch>,
    /// The NetworkTables server's host as last found (for tabs' windows).
    server_host: Option<String>,
    /// Set when this is a tab's own window (`raptaboard window`).
    window_mode: Option<window_mode::WindowMode>,
    /// A picture of a tab asked for from its menu, and how the last went.
    pictures: tab_picture::TabPictures,
    /// Tabs and notifications robot code asked for.
    robot_requests: robot_requests::RobotRequests,
    /// The robot's checkout checklists, and their screen.
    checklists: checkout_view::Checklists,
    /// The checklists' own window, from the main window.
    checklist_window: checkout_window::ChecklistWindow,
    /// The robot's page that's open, beside the layout's tabs.
    pages: robot_page::RobotPages,
    /// The window that checks what robot code sends.
    check: check_window::CheckWindow,
    /// The window that saves a problem report, and the notice after a crash.
    report: report_window::ReportWindow,
    /// What this run's log was last told.
    notes: run_notes::RunNotes,
}

impl DashboardApp {
    /// Create the app from the startup options, loading the layout file if one is given.
    ///
    /// Fails only if the tokio runtime for the NT client cannot start.
    pub fn new(options: StartupOptions) -> std::io::Result<Self> {
        let mut app = DashboardApp {
            layout: ElasticLayout::default(),
            file: LayoutFile::default(),
            status: String::new(),
            current_tab: 0,
            bar: options.bar,
            robot_row_used: false,
            address: Address {
                team: options.team,
                mode: options.mode,
                custom: options.custom_address,
                port: options.port,
                systemcore_alerts: options.systemcore_alerts,
                alerts_port: options.alerts_port,
            },
            nt: NtConnection::new()?,
            tree: TreeView {
                shown: options.show_tree,
                ..TreeView::default()
            },
            locked: options.locked,
            preview_locked: false,
            preview_locked_deck: true,
            grid: GridState::default(),
            // A stand-in with nowhere to save, replaced below once the
            // starting settings are known.
            settings: settings::Tracker::new(settings::Store::default(), Settings::default()),
            renaming: None,
            confirm_close: None,
            selected: None,
            history: History::new(&ElasticLayout::default()),
            editing: None,
            radio_wizard: None,
            tints_before: None,
            sampler: Sampler::default(),
            traces: Traces::default(),
            alert_sound: options.alert_sound,
            ds: None,
            ds_at: None,
            sound: Sound::new(),
            alerts: Alerts {
                history: {
                    let mut h = crate::alert_history::AlertHistory::new(options.alert_history);
                    h.set_ignored(options.alert_history_ignore);
                    h
                },
                panel_shown: false,
                filter: Default::default(),
            },
            sends: Sends::default(),
            taps: taps::TapHold::default(),
            one_way: scrolling::OneWay::default(),
            gear: Default::default(),
            robot: robot_state_view::RobotView::default(),
            content: None,
            content_sources: options.content_sources,
            content_check_minutes: options.content_check_minutes,
            content_prereleases: options.content_prereleases,
            content_timer: crate::content::CheckTimer::starting(
                Instant::now(),
                content_window::FIRST_CHECK_DELAY,
            ),
            packs: Default::default(),
            sandbox: None,
            deck_out: deck_out::DeckOut::with_settings(
                options.deck_refresh_ms,
                options.deck_brightness,
            ),
            pop_outs: HashMap::new(),
            launcher: Box::new(pop_out::NoLaunch),
            server_host: None,
            window_mode: None,
            pictures: Default::default(),
            robot_requests: Default::default(),
            checklists: Default::default(),
            checklist_window: checkout_window::ChecklistWindow::new(
                options.checklists_in_window,
                options.checklist_window,
            ),
            pages: robot_page::RobotPages::new(options.robot_pages),
            check: Default::default(),
            report: report_window::ReportWindow::new(options.logs_dir, options.cut_short),
            notes: Default::default(),
        };
        app.checklists.desk.check_fingerprint = options.checklist_fingerprint;
        if let Some(dir) = options.checkouts_dir {
            app.checklists.runs = crate::checkout_runs::Runs::new(dir);
        }
        if let Some(dir) = options.content_dir {
            app.content = Some(crate::content::Content::new(dir, app.sound.files()));
            app.start_content();
        }
        if let Some(path) = options.layout_path {
            let path = PathBuf::from(path);
            match layout_file::load(&path) {
                Ok(layout) => app.show_layout(layout, path),
                // Missing or bad: an empty layout, and a dialog saying so
                // (which can make a new file there).
                Err(e) => app.cant_open(path, &e),
            }
        }
        let names: Vec<&str> = app.layout.tabs.iter().map(|t| t.name.as_str()).collect();
        app.current_tab = settings::pick_tab(&names, options.tab.as_deref(), options.tab_index);
        if !options.notes.is_empty() {
            app.status = options.notes.join("; ");
        }
        // What the app started with isn't a change to save, except the
        // layout: the file opened is remembered however it was named, the
        // command line included.
        let start = Settings {
            layout: None,
            ..app.current_settings(None)
        };
        app.settings = settings::Tracker::new(options.store, start);
        Ok(app)
    }

    /// Starts popped-out tabs' windows with `launcher` (the program run
    /// again, [`pop_out::ProcessLaunch`], in the real app).
    pub fn launch_windows_with(&mut self, launcher: Box<dyn pop_out::Launch>) {
        self.launcher = launcher;
    }

    /// The settings as the app has them now. `window` is the window's size
    /// and place, if known.
    fn current_settings(&self, window: Option<settings::Window>) -> Settings {
        Settings {
            team: Some(self.address.team),
            address: Some(self.address.mode.keyword(&self.address.custom)),
            port: Some(self.address.port),
            systemcore_alerts: Some(self.address.systemcore_alerts),
            alerts_port: Some(self.address.alerts_port),
            show_tree: Some(self.tree.shown),
            locked: Some(self.locked),
            alert_sound: Some(self.alert_sound),
            alert_history: Some(self.alerts.history.capacity()),
            alert_history_ignore: Some(self.alerts.history.ignored().to_vec()),
            content_sources: Some(self.content_sources.clone()),
            content_check_minutes: Some(self.content_check_minutes),
            content_prereleases: Some(self.content_prereleases),
            deck_refresh_ms: Some(self.deck_out.refresh_ms),
            deck_brightness: Some(self.deck_out.brightness),
            checklists_in_window: Some(self.checklist_window.own),
            checklist_fingerprint: Some(self.checklists.desk.check_fingerprint),
            bar_connection: Some(self.bar.connection),
            bar_deck: Some(self.bar.deck),
            bar_robot: Some(self.bar.robot),
            robot_pages: Some(self.pages.on),
            checklist_window: self.checklist_window.place,
            tab: self
                .layout
                .tabs
                .get(self.current_tab)
                .map(|t| t.name.clone()),
            tab_index: Some(self.current_tab),
            layout: self
                .file
                .path
                .as_ref()
                .map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()))
                .map(|p| p.to_string_lossy().into_owned()),
            window,
        }
    }

    /// Whether the layout has changed since it was opened or saved. Which
    /// tab the Stream Deck shows doesn't count: robot code and keys change it
    /// while driving. It's still written when the file is saved, so the deck
    /// starts on it next time.
    fn unsaved(&self) -> bool {
        if self.layout == self.file.saved {
            return false;
        }
        let without_deck_tab = |layout: &ElasticLayout| {
            let mut layout = layout.clone();
            let mut choice = crate::deck::choice::DeckChoice::of(&layout);
            choice.active_tab = None;
            choice.write_to(&mut layout);
            layout
        };
        without_deck_tab(&self.layout) != without_deck_tab(&self.file.saved)
    }

    /// Show a layout just read from `path`.
    /// Values raptaboard can't show are fixed first; the fixes count as
    /// unsaved changes, so saving writes them to the file.
    fn show_layout(&mut self, layout: ElasticLayout, path: PathBuf) {
        // Its name in the bar says it's open; an old message isn't about it.
        self.status.clear();
        // Old widget types become today's as the file is read, so they
        // aren't shown as fixes or unsaved changes; the next save writes them.
        let mut layout = layout;
        crate::widgets::upgrade(&mut layout);
        crate::deck::model::fit_layout_groups(&mut layout);
        crate::deck::model::tell_plugins_their_keys(&mut layout);
        self.file.saved = layout.clone();
        self.file.fixes = layout.sanitize();
        self.layout = layout;
        self.file.path = Some(path);
        self.current_tab = 0;
        self.grid.drag = None;
        self.grid.child_drag = None;
        self.renaming = None;
        self.confirm_close = None;
        self.selected = None;
        // Undo goes back to the file as opened, fixes included.
        self.history = History::new(&self.layout);
    }

    /// Carry out Open, Save or Save as. Opening with unsaved changes asks
    /// to save them first.
    fn run_file_action(&mut self, action: FileAction) {
        match action {
            FileAction::Open if self.unsaved() => {
                self.file.unsaved_prompt = Some(AfterSaving::Open)
            }
            FileAction::Open => self.open(),
            FileAction::Save => {
                self.save(false);
            }
            FileAction::SaveAs => {
                self.save(true);
            }
        }
    }

    /// Ask for a layout file and open it.
    fn open(&mut self) {
        let Some(path) = layout_file::pick_open(self.file.path.as_deref()) else {
            return;
        };
        match layout_file::load(&path) {
            Ok(layout) => self.show_layout(layout, path),
            Err(e) => self.cant_open(path, &e),
        }
    }

    /// Say that the layout file at `path` couldn't be opened: in the status
    /// line, and in a dialog until it's answered.
    fn cant_open(&mut self, path: PathBuf, error: &LoadError) {
        self.status = format!("Could not open {}: {error}", path.display());
        self.file.load_problem = Some(LoadProblem::new(path, error));
    }

    /// The "couldn't open the layout" dialog, while one is open: open
    /// another, or carry on with what's open (for a missing file, also
    /// start a new layout that saves there).
    fn load_problem_dialog(&mut self, ctx: &egui::Context) {
        let Some(problem) = self.file.load_problem.clone() else {
            return;
        };
        enum Answer {
            Open,
            NewHere,
            Close,
        }
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("load_problem")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(if problem.missing {
                "Layout file not found"
            } else {
                "Couldn't open the layout"
            });
            ui.label(if problem.missing {
                "There's no layout file at:"
            } else {
                "This file couldn't be opened as a layout:"
            });
            ui.monospace(problem.path.display().to_string());
            if problem.missing {
                if let Ok(folder) = std::env::current_dir() {
                    ui.label(format!(
                        "A path given without a folder is looked for in the folder raptaboard \
                         was started in, {}.",
                        folder.display()
                    ));
                }
            } else {
                ui.label(&problem.why);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Open a layout…").clicked() {
                    answer = Some(Answer::Open);
                }
                if problem.missing
                    && ui
                        .button("New layout saved here")
                        .on_hover_text("Start an empty layout; Save writes it to this path")
                        .clicked()
                {
                    answer = Some(Answer::NewHere);
                }
                if ui.button("Close").clicked() {
                    answer = Some(Answer::Close);
                }
            });
        });
        let answer = match answer {
            Some(a) => a,
            None if modal.should_close() => Answer::Close,
            None => return,
        };
        self.file.load_problem = None;
        match answer {
            Answer::Open => self.run_file_action(FileAction::Open),
            Answer::NewHere => {
                self.status = format!("New layout; Save writes {}", problem.path.display());
                self.file.path = Some(problem.path);
            }
            Answer::Close => {}
        }
    }

    /// Save the layout, asking where if `choose` is set or it has no file
    /// yet. Returns whether it was saved.
    fn save(&mut self, choose: bool) -> bool {
        let path = match &self.file.path {
            Some(path) if !choose => path.clone(),
            near => match layout_file::pick_save(near.as_deref()) {
                Some(path) => path,
                None => return false,
            },
        };
        match layout_file::save(&self.layout, &path) {
            Ok(()) => {
                self.status = format!("Saved {}", path.display());
                self.file.saved = self.layout.clone();
                self.file.fixes.clear();
                self.file.path = Some(path);
                true
            }
            Err(e) => {
                self.status = format!("Could not save {}: {e}", path.display());
                false
            }
        }
    }

    /// The question before closing with a checklist going on, while it's open.
    fn run_going_dialog(&mut self, ctx: &egui::Context) {
        // It may finish, or the robot's code change, while this is asked.
        self.file.run_prompt &= self.checklists.desk.going();
        if !self.file.run_prompt {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("run_going")).show(ctx, |ui| {
            ui.heading("Close during a checklist?");
            ui.label("A checklist is going on. Closing raptaboard ends it as Aborted.");
            ui.label("The steps done so far are kept in its report.");
            ui.horizontal(|ui| {
                if ui.button("Keep going").clicked() {
                    self.file.run_prompt = false;
                }
                if ui.button("End it and close").clicked() {
                    self.file.run_prompt = false;
                    self.file.end_run = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        if modal.should_close() {
            self.file.run_prompt = false;
        }
    }

    /// The "save changes?" question, while one is open.
    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(after) = self.file.unsaved_prompt else {
            return;
        };
        let name = layout_file::display_name(self.file.path.as_deref());
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("unsaved_changes")).show(ctx, |ui| {
            ui.heading(format!("Save changes to {name}?"));
            ui.label(match after {
                AfterSaving::Open => "Opening another layout replaces this one.",
                AfterSaving::Quit => "Your changes will be lost if you don't save them.",
            });
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    answer = Some(true);
                }
                if ui.button("Don't save").clicked() {
                    answer = Some(false);
                }
                if ui.button("Cancel").clicked() {
                    self.file.unsaved_prompt = None;
                }
            });
        });
        if answer.is_none() {
            if modal.should_close() {
                self.file.unsaved_prompt = None;
            }
            return;
        }
        self.file.unsaved_prompt = None;
        if answer == Some(true) && !self.save(false) {
            return;
        }
        match after {
            AfterSaving::Open => self.open(),
            AfterSaving::Quit => {
                self.file.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Carry out a tab action from the tab bar or a shortcut. Edits are
    /// ignored while locked, and closing a tab that has widgets asks first.
    fn run_tab_action(&mut self, action: TabAction) {
        if self.locked && action.edits_layout() {
            return;
        }
        if let TabAction::Close(i) = action
            && self.confirm_close != Some(i)
            && self.layout.tabs.get(i).is_some_and(|t| {
                !t.grid_layout.containers.is_empty() || !t.grid_layout.layouts.is_empty()
            })
        {
            self.confirm_close = Some(i);
            return;
        }
        self.confirm_close = None;
        self.hide_page();
        self.grid.drag = None;
        self.grid.child_drag = None;
        self.selected = None;
        self.current_tab = tabs::apply(&mut self.layout, self.current_tab, action);
    }

    /// Carry out an editing command: undo, redo, or Delete, Duplicate and
    /// Deselect on the selected widget. Ignored while locked.
    fn run_edit_action(&mut self, ctx: &egui::Context, action: EditAction) {
        // Esc also unpicks tree rows, which can be picked while locked.
        if action == EditAction::Deselect {
            self.tree.selection.clear();
        }
        if self.locked {
            return;
        }
        let undo_key = ctx.format_shortcut(&EditAction::Undo.shortcut());
        match action {
            EditAction::Undo | EditAction::Redo => {
                let done = if action == EditAction::Undo {
                    self.history.undo(&mut self.layout)
                } else {
                    self.history.redo(&mut self.layout)
                };
                if done {
                    self.current_tab = self
                        .current_tab
                        .min(self.layout.tabs.len().saturating_sub(1));
                    self.selected = None;
                    self.grid.drag = None;
                    self.grid.child_drag = None;
                    self.renaming = None;
                    self.confirm_close = None;
                }
            }
            EditAction::Delete => {
                let Some(item) = self.selected.take() else {
                    return;
                };
                let Some(tab) = self.layout.tabs.get_mut(self.current_tab) else {
                    return;
                };
                let title = item.title(&tab.grid_layout).unwrap_or_default().to_owned();
                item.remove(&mut tab.grid_layout);
                self.grid.drag = None;
                self.grid.child_drag = None;
                self.status = format!("Deleted \"{title}\"; {undo_key} brings it back");
            }
            EditAction::Duplicate => {
                let Some(item) = self.selected else { return };
                let cell = f64::from(self.layout.grid_size());
                let Some(tab) = self.layout.tabs.get_mut(self.current_tab) else {
                    return;
                };
                match item.duplicate(&mut tab.grid_layout, cell, self.grid.room) {
                    Some(copy) => self.selected = Some(copy),
                    None => {
                        let title = item.title(&tab.grid_layout).unwrap_or_default();
                        self.status = format!("No free space for a copy of \"{title}\"");
                    }
                }
            }
            EditAction::Deselect => self.selected = None,
            EditAction::Edit => {
                let tab = self.current_tab;
                let Some(grid) = self.layout.tabs.get(tab).map(|t| &t.grid_layout) else {
                    return;
                };
                self.editing = match self.selected {
                    Some(Item::Widget(index)) => {
                        grid.containers.get(index).map(|w| Editing::Widget {
                            tab,
                            index,
                            original: w.clone(),
                            new: false,
                        })
                    }
                    Some(Item::List(index)) => grid.layouts.get(index).map(|l| Editing::List {
                        tab,
                        index,
                        original: Box::new(l.clone()),
                        child: None,
                        child_only: false,
                    }),
                    None => None,
                };
                self.grid.drag = None;
                self.grid.child_drag = None;
            }
        }
    }
}

impl eframe::App for DashboardApp {
    /// Before egui reads a frame's input: a touchscreen tap's move back to
    /// the mouse waits a frame, so the tap lands where it was (see `ui/taps.rs`).
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        taps::hold_after_taps(&mut self.taps, ctx, raw_input);
        let time = raw_input.time.unwrap_or_else(|| ctx.input(|i| i.time));
        self.one_way.apply(&mut raw_input.events, time);
    }

    /// Before each frame, and while the window is hidden (minimized, or
    /// behind others) whenever a repaint is asked for: the Stream Deck's
    /// presses and pictures, so it keeps working with the window out of
    /// sight.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _busy = run_notes::Busy::now();
        self.deck_tick(ctx);
        self.checklists_while_hidden(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _busy = run_notes::Busy::now();
        self.show(ui);
        self.note_changes();
        crate::startup_error::window_drawn();
        crate::crash::if_asked();
    }

    /// The window closed, or the system is ending the program (on a Mac, Quit
    /// in the Dock's menu does, without going back to `main`).
    fn on_exit(&mut self) {
        crate::run_log::end();
    }
}

impl DashboardApp {
    /// One frame of the whole window: bars, tree, grid and dialogs, and
    /// saving settings and asking for values. Kept apart from
    /// [`eframe::App::ui`] so tests can run frames without an
    /// [`eframe::Frame`].
    fn show(&mut self, ui: &mut egui::Ui) {
        scrolling::stop_at_ends(ui.ctx());
        // Before anything reads the keyboard: Space and Enter don't press
        // buttons on the checklist screen.
        self.checkout_keys(ui.ctx());
        // A tab's own window draws only its tab, and the checklists' only
        // them.
        if self.is_window() {
            self.show_window(ui);
            return;
        }
        // Pointer and touch events, when RAPTABOARD_LOG_INPUT is set.
        crate::input_log::log_frame(ui.ctx());
        // The sound pickers in settings dialogs list the installed packs'.
        crate::sound::share_files(ui.ctx(), &self.sound.files());
        // Plugin widgets: reload changed plugins, stop those of deleted widgets.
        self.sound.audio().set_enabled(self.alert_sound);
        let audio = self.sound.audio();
        self.with_page_keys(|app| {
            crate::plugins::frame_started(ui.ctx(), &app.layout, app.step_widgets(), &audio);
        });
        self.share_server(ui.ctx());
        // One copy of every topic per frame, shared by the tab marks, the tree
        // and the grid.
        let topics = self.nt.topics();
        self.nt.update_structs(&topics);
        self.nt.update_units(&topics);
        let values: HashMap<&str, &Value> = topics
            .iter()
            .filter_map(|t| Some((&*t.name, &t.value.as_ref()?.value)))
            .collect();
        self.follow_robot_code(Instant::now());
        self.follow_checkout(ui.ctx(), &values, Instant::now());
        self.follow_pages();
        let clicked = egui::Panel::top("settings")
            .show(ui, |ui| {
                self.settings_bar(ui, &values);
                self.tab_bar(ui, &values)
            })
            .inner;
        let ctx = ui.ctx().clone();
        // A dialog, or a tab plugin with the keyboard (a game): the
        // dashboard's shortcuts are off.
        let dialog_open = self.confirm_close.is_some()
            || self.file.unsaved_prompt.is_some()
            || self.file.run_prompt
            || self.file.load_problem.is_some()
            || self.editing.is_some()
            || self.plugin_has_keys(&ctx);
        let pressed = if dialog_open {
            None
        } else {
            tabs::shortcut(&ctx)
        };
        if let Some(action) = clicked.or(pressed) {
            // A tab was picked: it takes the checklist screen's place. The run
            // waits.
            self.checklists.open = false;
            self.run_tab_action(action);
        }
        if !dialog_open && let Some(action) = layout_file::shortcut(&ctx) {
            self.run_file_action(action);
        }
        // The grid can't be edited while it's out of sight.
        if !dialog_open
            && !self.checklists.open
            && !self.page_shown()
            && let Some(action) = edit::shortcut(&ctx)
        {
            self.run_edit_action(&ctx, action);
        }
        // Closing the window during a checklist, or with unsaved changes, asks
        // first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.file.allow_close {
            let end_run = std::mem::take(&mut self.file.end_run);
            if self.checklists.desk.going() && !end_run {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.file.run_prompt = true;
            } else if self.unsaved() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.file.unsaved_prompt = Some(AfterSaving::Quit);
            }
        }
        self.close_dialog(&ctx);
        self.run_going_dialog(&ctx);
        self.unsaved_dialog(&ctx);
        self.load_problem_dialog(&ctx);
        self.widget_dialog(&ctx);
        self.radio_wizard_window(&ctx);
        self.gear_windows(&ctx);
        self.content_windows(&ctx);
        self.check_window(&ctx, &topics);
        self.report_window(&ctx);
        let title = format!(
            "{}{} - raptaboard",
            layout_file::display_name(self.file.path.as_deref()),
            if self.unsaved() { " •" } else { "" }
        );
        if title != self.file.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.file.title = title;
        }
        self.record_alert_history(&values);
        // The robot's state for the border and the e-stop pop-up.
        self.watch_robot(&topics, &values, Instant::now());
        self.estop_dialog(&ctx);
        // The robot state sounds, played from the NetworkTables thread.
        self.update_state_sounds(&ctx);
        // A hidden tree costs nothing: it isn't built and asks for no values.
        let tree_topics = if self.tree.shown {
            egui::Panel::left("nt_tree")
                .resizable(true)
                .default_size(300.0)
                .show(ui, |ui| self.tree_panel(ui, &topics))
                .inner
        } else {
            Vec::new()
        };
        self.tree_arrow(ui);
        if self.alerts.panel_shown {
            egui::Panel::right("alert_history")
                .resizable(true)
                .default_size(460.0)
                .show(ui, |ui| self.alert_history_panel(ui));
        }
        self.sandbox_panel(ui);
        // "Add to grid" from the tree's right-click menu: widgets in the
        // free spots nearest the top left of the open tab.
        if let Some(topic) = self.tree.selection.radio.take() {
            self.open_radio_wizard_on(topic);
        }
        let add = std::mem::take(&mut self.tree.selection.add);
        if !add.is_empty() && !self.locked {
            self.checklists.open = false;
            self.hide_page();
            let (to, as_type) = (self.tree.selection.add_to, self.tree.selection.add_as);
            self.add_topics(&add, to, as_type);
        }
        let now = Instant::now();
        self.with_page_keys(|app| app.record_traces(&topics));
        // The arrow's strip is the grid's left margin.
        let mut frame = egui::Frame::central_panel(ui.style());
        frame.inner_margin.left = 2;
        let pane = egui::CentralPanel::default().frame(frame);
        self.with_page(|app| {
            pane.show(ui, |ui| match app.tab_plugin() {
                _ if app.checklists.open => app.checkout_screen(ui, &topics, &values, now),
                Some(ty) => app.plugin_tab(ui, ty, &values),
                None => {
                    app.page_controls(ui);
                    app.grid(ui, &values, now);
                }
            });
        });
        self.keep_if_asked();
        self.say_open_page();
        // A picture of the tab, asked for from its menu.
        self.take_tab_picture(&ctx);
        // The tabs in windows of their own.
        self.pop_out_windows(&ctx);
        self.follow_checklist_window(&ctx);
        let next_value = self.sampler.finish_frame(now);
        let closing = ctx.input(|i| i.viewport().close_requested());
        let now = self.current_settings(settings::window_of(&ctx));
        if let Err(e) = self.settings.update(now, closing) {
            self.status = e;
        }
        // Before the layout's changes are recorded, as part of them.
        crate::deck::model::tell_plugins_their_keys(&mut self.layout);
        // Whatever changed the layout this frame can be undone. Changes in
        // the settings dialog are recorded once, when it closes.
        if self.editing.is_none() {
            self.history.record(&self.layout);
        }

        self.nt.watch_values(tree_topics);
        // The history records every alert group, whatever the tab shows.
        let mut wanted = self.with_page_keys(|app| app.tab_topics(&topics));
        wanted.push((
            alert_history_panel::ALERT_HISTORY_PERIOD_S,
            self.alert_history_topics(&topics),
        ));
        wanted.push((robot_state_view::STATE_PERIOD_S, self.robot_topics(&topics)));
        wanted.push((0.1, self.radio_wizard_topics()));
        wanted.push((checkout_view::PERIOD_S, self.checkout_topics(&topics)));
        self.nt.watch_widget_values(wanted);
        self.draw_robot_border(ui.ctx(), Instant::now());
        self.draw_notifications(ui.ctx(), Instant::now());
        self.checkout_offer(ui.ctx());

        // The client runs on its own thread, so egui doesn't know when values
        // change. Redraw when the next widget is due for a new value, and at
        // least a few times a second so connection changes and first values
        // still show.
        // At most about 60 a second: graphs' values are recorded as they
        // arrive, so drawing them more often adds nothing.
        let idle = Duration::from_millis(250);
        let wait = next_value.map_or(idle, |due| due.min(idle)).max(MIN_REDRAW);
        ui.ctx().request_repaint_after(wait);
    }
}
