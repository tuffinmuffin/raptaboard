//! What raptaboard says when it can't start.
//!
//! A Windows release build has no terminal to print to, so without this a
//! failed start shows nothing at all: the icon is clicked and no window
//! comes. `main.rs` shows these messages in a small message box instead
//! (and prints them, for a terminal): graphics that don't work
//! ([`for_error`]), a panic before the window is up ([`catch_panics`]), and
//! options it doesn't know ([`for_options`]).
//!
//! A missing DLL can't be told this way, as Windows then never starts
//! raptaboard: `scripts/windows_dlls.py` checks each release for that.

use std::panic::PanicHookInfo;
use std::sync::atomic::{AtomicBool, Ordering};

/// Where to report a problem.
pub const ISSUES_URL: &str = "https://github.com/tuffinmuffin/raptaboard/issues";

/// Whether the window has drawn a frame: raptaboard has started.
static STARTED: AtomicBool = AtomicBool::new(false);

/// The window drew a frame, so problems from now on aren't about starting.
/// Called at the end of every frame.
pub fn window_drawn() {
    STARTED.store(true, Ordering::Relaxed);
}

/// The message for a window that couldn't open, or that closed with an
/// error: what went wrong, what to try, and what to send us.
///
/// ```
/// let error = eframe::Error::AppCreation("the settings are broken".into());
/// let message = raptaboard::startup_error::for_error(&error);
/// assert!(message.starts_with("raptaboard couldn't start."));
/// assert!(message.contains("the settings are broken"));
/// ```
pub fn for_error(error: &eframe::Error) -> String {
    let graphics = matches!(error, eframe::Error::Wgpu(_));
    message(
        &error.to_string(),
        graphics,
        STARTED.load(Ordering::Relaxed),
    )
}

/// The message for options raptaboard doesn't know, such as a typing
/// mistake in a shortcut. `problem` says which.
///
/// ```
/// let message = raptaboard::startup_error::for_options("unexpected argument '--tema'");
/// assert!(message.contains("--tema"));
/// ```
pub fn for_options(problem: &str) -> String {
    format!(
        "raptaboard couldn't start: it doesn't know the options it was given. \
         If you use a shortcut, check its options.\n\n{}",
        problem.trim()
    )
}

/// `problem` with what to do about it. `graphics`: it's about drawing the
/// window. `started`: the window was already up.
fn message(problem: &str, graphics: bool, started: bool) -> String {
    let what = match (started, graphics) {
        (true, _) => "raptaboard had to close.",
        (false, true) => "raptaboard couldn't start. It can't use this computer's graphics.",
        (false, false) => "raptaboard couldn't start.",
    };
    let fix = if graphics {
        "Update the graphics driver, restart the computer and try again."
    } else {
        "Restart the computer and try again, or install the newest raptaboard."
    };
    format!(
        "{what}\n\nThe problem: {}\n\n{fix} If it keeps happening, report it with a picture \
         of this message:\n{ISSUES_URL}\n\nraptaboard {} on {} ({})",
        problem.trim(),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// A panic as a problem to show: its message and where in the code.
fn panic_problem(info: &PanicHookInfo) -> String {
    let said = info
        .payload_as_str()
        .unwrap_or("an error with no description");
    match info.location() {
        Some(at) => format!("{said} ({}:{})", at.file(), at.line()),
        None => said.to_owned(),
    }
}

/// From now on, a panic before the window is up shows a message box. Later
/// ones don't: a box waiting for a click isn't wanted in a match.
pub fn catch_panics() {
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        print(info);
        // Only Windows can show a box from any thread.
        let can_show = cfg!(windows) || std::thread::current().name() == Some("main");
        if can_show && !STARTED.load(Ordering::Relaxed) {
            show(&message(&panic_problem(info), false, false));
        }
    }));
}

/// Show `message` in a box and wait for its OK.
pub fn show(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("raptaboard")
        .set_description(message)
        .show();
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn a_message_says_what_happened_and_what_to_do() {
        let text = message("out of memory\n", false, false);
        assert!(text.starts_with("raptaboard couldn't start.\n"));
        assert!(text.contains("The problem: out of memory\n"));
        assert!(text.contains(ISSUES_URL));
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(!text.contains("graphics"));
    }

    #[test]
    fn a_graphics_problem_says_to_update_the_driver() {
        let error = eframe::Error::Wgpu(
            eframe::egui_wgpu::WgpuError::CustomNativeAdapterSelectionError("none".into()),
        );
        let text = for_error(&error);
        assert!(text.contains("graphics driver"), "{text}");
        assert!(text.contains("none"), "{text}");
    }

    #[test]
    fn once_the_window_was_up_it_had_to_close() {
        let text = message("the display went away", false, true);
        assert!(text.starts_with("raptaboard had to close."));
    }

    #[test]
    fn unknown_options_are_shown_without_terminal_colors() {
        let error = crate::cli::parse_all(["--tema", "3200"].map(String::from))
            .expect_err("an unknown option");
        let text = for_options(&error.to_string());
        assert!(text.contains("--tema"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
    }
}
