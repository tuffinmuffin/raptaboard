//! The link between the main window and a tab's own window, which runs as
//! a program of its own (`raptaboard window`, started by the main one), so
//! each has its own icon on the taskbar or Dock.
//!
//! The main window keeps the layout: it sends a window everything it needs
//! to show its tab ([`ToWindow::Show`], again whenever it changes), and the
//! window sends back what changed there ([`FromWindow`]). They talk in
//! lines of JSON, one message a line, over the window program's standard
//! input and output. When the main window closes (or stops), the window's
//! input ends and the window closes too.
//!
//! The checklists' window ([`Showing::checklists`]) works the same way, but
//! shows the robot's checklists rather than a tab. The main window keeps the
//! run, so that window gets a copy and sends back what's tapped.
//!
//! No egui here: `ui/pop_out.rs` is the main window's side and
//! `ui/window_mode.rs` the window's.
//!
//! Written by Claude.

use std::io::{BufRead, Write};
use std::sync::mpsc;

use raptaboard_layout::{ElasticLayout, Tab, TabWindow};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::types::from_robot;

/// The word on the command line that starts a tab's window
/// (`raptaboard window`); not for typing, so not in `--help`.
pub const WINDOW_COMMAND: &str = "window";

/// The Windows app ID of the window for the tab called `tab`, so it has a
/// taskbar button of its own: `Raptacon.raptaboard.Window.` and the name's
/// letters and digits (at most 128 characters in all, no spaces).
pub fn app_id(tab: &str) -> String {
    let name: String = tab
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(64)
        .collect();
    format!("Raptacon.raptaboard.Window.{name}")
}

/// What the main window tells a tab's window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToWindow {
    /// Everything the window shows: sent first, and again whenever any of
    /// it changes.
    Show(Box<Showing>),
    /// Come to the front ("Show its window" in the main window).
    Focus,
    /// The checklists' window: show the start page of the list with the id
    /// `list` (robot code suggested it, and the operator said yes).
    OpenList {
        /// The list's id.
        list: String,
    },
    /// The checklists' window: show the runs saved on this computer.
    OpenRuns,
    /// The checklists' window: the lists, again whenever they change.
    ChecklistLists(Box<from_robot::Lists>),
    /// The checklists' window: the run, again whenever it changes.
    ChecklistNow(Box<from_robot::Now>),
}

/// What a tab's window shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Showing {
    /// The whole layout (its other tabs too: settings shared across the
    /// layout, such as the robot state's look, are in it).
    pub layout: ElasticLayout,
    /// The name of the tab the window shows.
    pub tab: String,
    /// The NetworkTables server's host (`None` while it isn't known, as
    /// with no team number set), as the main window found it.
    pub host: Option<String>,
    /// The server's port.
    pub port: u16,
    /// The port SystemCore's alerts are read from on the same host, or
    /// `None` if they're turned off.
    #[serde(default)]
    pub alerts_port: Option<u16>,
    /// Whether tones play.
    pub sound: bool,
    /// Set for the checklists' window: its size and place. It shows no tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checklists: Option<TabWindow>,
}

impl Showing {
    /// The window's place, size and lock: the checklists' window's own, or
    /// from the tab in the layout.
    pub fn window(&self) -> Option<TabWindow> {
        if self.checklists.is_some() {
            return self.checklists;
        }
        self.layout
            .tabs
            .iter()
            .find(|t| t.name == self.tab)
            .and_then(Tab::window)
    }
}

/// What a tab's window tells the main window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FromWindow {
    /// The tab as edited in the window (its `"window"` aside: that comes
    /// as [`FromWindow::Window`]).
    Tab(Box<Tab>),
    /// The window moved, was resized, or was locked or unlocked.
    Window(TabWindow),
    /// Undo or redo (the main window keeps the layout's history).
    Undo,
    /// See [`FromWindow::Undo`].
    Redo,
    /// Save the layout (Ctrl+S in the window).
    Save,
    /// The window was closed: the tab goes back to the main window only.
    Close,
    /// The checklists' window: show them in the main window instead.
    Dock,
    /// The checklists' window: open the robot's page `page`, for the step
    /// it's at, in the main window.
    OpenPage {
        /// The page's id.
        page: String,
    },
    /// The checklists' window: do what was tapped there
    /// ([`from_robot::State::request`]). The main window keeps the run.
    Checklist {
        /// What to do.
        request: Map<String, Value>,
    },
}

/// Sends messages of type `T` as lines of JSON.
pub struct Sender<T> {
    out: Box<dyn Write + Send>,
    kind: std::marker::PhantomData<fn(T)>,
}

impl<T: Serialize> Sender<T> {
    /// Messages to `out` (a pipe: the window program's input or output).
    pub fn new(out: Box<dyn Write + Send>) -> Self {
        Sender {
            out,
            kind: std::marker::PhantomData,
        }
    }

    /// As [`new`](Self::new), but sending never waits for the other side to
    /// read: a thread of its own does the writing. For the main window, which
    /// must not freeze when a window is slow to start or stops reading (a
    /// pipe holds little: 64 KB, and only 4 KB for some on Windows). Once this
    /// is dropped, `out` closes after what's left is written.
    pub fn queued(mut out: Box<dyn Write + Send>) -> std::io::Result<Self> {
        let (queue, lines) = mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("raptaboard-window-send".into())
            .spawn(move || {
                for line in lines {
                    if out.write_all(&line).and_then(|()| out.flush()).is_err() {
                        // The other side is gone, and the next send says so.
                        return;
                    }
                }
            })?;
        Ok(Self::new(Box::new(Queue(queue))))
    }

    /// Sends `message` at once. Fails if the other side is gone.
    pub fn send(&mut self, message: &T) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        self.out.write_all(&line)?;
        self.out.flush()
    }
}

/// Where a [`Sender::queued`] writes: to its thread.
struct Queue(mpsc::Sender<Vec<u8>>);

impl Write for Queue {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let gone = |_| std::io::ErrorKind::BrokenPipe;
        self.0.send(bytes.to_vec()).map_err(gone)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Reads messages of type `T`, a line of JSON each, from `input` on a
/// thread of its own. Each message calls `wake` (to redraw, so it's seen
/// soon); lines that aren't such a message are skipped. When the input
/// ends (the other side closed or stopped), `ended` is called and the
/// receiver is closed.
pub fn receive<T>(
    input: Box<dyn BufRead + Send>,
    wake: Box<dyn Fn() + Send>,
    ended: Box<dyn FnOnce() + Send>,
) -> mpsc::Receiver<T>
where
    T: for<'de> Deserialize<'de> + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("raptaboard-window-link".into())
        .spawn(move || {
            for line in input.lines() {
                let Ok(line) = line else { break };
                if let Ok(message) = serde_json::from_str::<T>(&line) {
                    if tx.send(message).is_err() {
                        return;
                    }
                    wake();
                } else if !line.trim().is_empty() {
                    crate::run_log::note(format!("not a window message ({} bytes)", line.len()));
                }
            }
            ended();
            drop(tx);
        });
    if spawned.is_err() {
        crate::run_log::note("the window link's thread didn't start");
    }
    rx
}

/// Reads the first [`ToWindow::Show`] from `input`, waiting for it: a
/// window needs it before it opens (its place and size are in it).
pub fn first_showing(input: &mut dyn BufRead) -> std::io::Result<Showing> {
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "the main window sent nothing",
            ));
        }
        if let Ok(ToWindow::Show(showing)) = serde_json::from_str(&line) {
            return Ok(*showing);
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use std::io::BufReader;
    use std::sync::{Arc, atomic::AtomicBool, atomic::Ordering};
    use std::time::Duration;

    fn showing() -> Showing {
        let mut tab = Tab::new("Pit");
        tab.set_window(Some(TabWindow {
            x: Some(10.0),
            y: Some(20.0),
            width: 800.0,
            height: 600.0,
            locked: true,
        }));
        Showing {
            layout: ElasticLayout {
                tabs: vec![Tab::new("Main"), tab],
                ..ElasticLayout::default()
            },
            tab: "Pit".into(),
            host: Some("127.0.0.1".into()),
            port: 5810,
            alerts_port: Some(6810),
            sound: false,
            checklists: None,
        }
    }

    #[test]
    fn messages_cross_a_pipe_and_odd_lines_are_skipped() {
        let (read, write) = std::io::pipe().unwrap();
        let mut sender = Sender::<FromWindow>::new(Box::new(write.try_clone().unwrap()));
        let woken = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let (w, e) = (woken.clone(), ended.clone());
        let rx = receive::<FromWindow>(
            Box::new(BufReader::new(read)),
            Box::new(move || w.store(true, Ordering::SeqCst)),
            Box::new(move || e.store(true, Ordering::SeqCst)),
        );
        // Something else printed on the same output is skipped.
        let mut raw = write.try_clone().unwrap();
        raw.write_all(b"hello\n").unwrap();
        sender.send(&FromWindow::Undo).unwrap();
        let window = showing().window().unwrap();
        sender.send(&FromWindow::Window(window)).unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(wait).unwrap(), FromWindow::Undo);
        assert_eq!(rx.recv_timeout(wait).unwrap(), FromWindow::Window(window));
        assert!(woken.load(Ordering::SeqCst));
        // The other side gone: the receiver ends, and says so.
        drop((sender, raw, write));
        assert!(rx.recv_timeout(wait).is_err());
        assert!(ended.load(Ordering::SeqCst));
    }

    #[test]
    fn every_message_can_be_sent_and_read_back() {
        let list = "after".to_owned();
        let place = showing().window().unwrap();
        let checklists = Showing {
            checklists: Some(place),
            ..showing()
        };
        for message in [
            ToWindow::Show(Box::new(showing())),
            ToWindow::Show(Box::new(checklists)),
            ToWindow::Focus,
            ToWindow::OpenList { list },
            ToWindow::OpenRuns,
            ToWindow::ChecklistLists(Box::default()),
            ToWindow::ChecklistNow(Box::default()),
        ] {
            let text = serde_json::to_string(&message).unwrap();
            assert_eq!(serde_json::from_str::<ToWindow>(&text).unwrap(), message);
        }
        for message in [
            FromWindow::Tab(Box::new(Tab::new("Pit"))),
            FromWindow::Window(place),
            FromWindow::Undo,
            FromWindow::Redo,
            FromWindow::Save,
            FromWindow::Close,
            FromWindow::Dock,
            FromWindow::Checklist {
                request: from_robot::State::default().request("pass"),
            },
        ] {
            let text = serde_json::to_string(&message).unwrap();
            assert_eq!(serde_json::from_str::<FromWindow>(&text).unwrap(), message);
        }
    }

    #[test]
    fn a_windows_app_id_has_no_spaces_and_is_not_too_long() {
        assert_eq!(
            app_id("Pit display 2"),
            "Raptacon.raptaboard.Window.Pitdisplay2"
        );
        let long = app_id(&"x".repeat(500));
        assert!(long.len() <= 128 && !long.contains(' '));
    }

    #[test]
    fn the_first_showing_is_read_before_the_window_opens() {
        let (read, write) = std::io::pipe().unwrap();
        let mut sender = Sender::<ToWindow>::new(Box::new(write));
        sender.send(&ToWindow::Focus).unwrap();
        sender.send(&ToWindow::Show(Box::new(showing()))).unwrap();
        drop(sender);
        let mut input = BufReader::new(read);
        let first = first_showing(&mut input).unwrap();
        assert_eq!(first, showing());
        assert_eq!(first.window().unwrap().width, 800.0);
        // Nothing more: an error, not a wait.
        assert!(first_showing(&mut input).is_err());
    }

    #[test]
    fn the_main_window_never_waits_for_a_window_to_read() {
        let (read, write) = std::io::pipe().unwrap();
        // More than any pipe holds, with nobody reading yet.
        let mut big = showing();
        big.tab = "x".repeat(4 << 20);
        let message = ToWindow::Show(Box::new(big.clone()));
        let (tell, sent) = mpsc::channel();
        std::thread::spawn(move || {
            let mut sender = Sender::<ToWindow>::queued(Box::new(write)).unwrap();
            sender.send(&message).unwrap();
            sender.send(&ToWindow::Focus).unwrap();
            // Closed too: what's left still arrives.
            drop(sender);
            tell.send(()).unwrap();
        });
        sent.recv_timeout(Duration::from_secs(10))
            .expect("sending waited for the reader");
        let mut input = BufReader::new(read);
        assert!(first_showing(&mut input).unwrap() == big);
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut input, &mut rest).unwrap();
        assert_eq!(
            serde_json::from_str::<ToWindow>(&rest).unwrap(),
            ToWindow::Focus
        );
    }

    #[test]
    fn a_queued_sender_notices_the_other_side_is_gone() {
        let (read, write) = std::io::pipe().unwrap();
        drop(read);
        let mut sender = Sender::<ToWindow>::queued(Box::new(write)).unwrap();
        let begun = std::time::Instant::now();
        while sender.send(&ToWindow::Focus).is_ok() {
            assert!(begun.elapsed() < Duration::from_secs(10), "never noticed");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
