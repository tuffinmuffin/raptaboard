//! raptaboard's unsafe calls, all to Windows, kept apart so every other
//! crate can forbid unsafe code (the workspace's `unsafe_code = "forbid"`).
//! Each is behind a safe function that does nothing on other systems.
//!
//! A Windows release build of raptaboard is a window program (no console
//! window opens beside the dashboard), so what it prints goes nowhere.
//! `raptaboard packs …`, `--help` and `--version` print, so they first join
//! the console (terminal) they were started from: [`attach_parent`].
//!
//! A popped-out tab's window is a program of its own; Windows would still
//! put it under raptaboard's taskbar button, as the same program, unless it
//! says it's a different app: [`set_app_id`].

/// Join the console of the program that started this one (cmd, PowerShell
/// or Windows Terminal), so printing shows there. Whether it joined one:
/// `false` when started without one (from the Start menu or Explorer), or
/// already having one (a debug build), and always off Windows.
pub fn attach_parent() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            // BOOL AttachConsole(DWORD dwProcessId);
            fn AttachConsole(process: u32) -> i32;
        }
        /// AttachConsole's "the parent process" (`(DWORD)-1`).
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        // SAFETY: AttachConsole takes a process id by value and touches no
        // memory of ours; given ATTACH_PARENT_PROCESS it either joins the
        // parent's console or fails, returning 0.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Give this program its own app ID (Windows' AppUserModelID): Windows
/// groups taskbar buttons by it, so a program with its own gets a button
/// of its own. Call it before any window opens. `id` is at most 128
/// characters, with no spaces, such as `Raptacon.raptaboard.Window.Pit`.
/// Whether it was set: always `false` off Windows.
pub fn set_app_id(id: &str) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        unsafe extern "system" {
            // HRESULT SetCurrentProcessExplicitAppUserModelID(PCWSTR AppID);
            fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        }
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the
        // call; Windows copies it and keeps no pointer to it. A negative
        // HRESULT is a failure.
        unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) >= 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        false
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    #[cfg(not(windows))]
    fn off_windows_there_is_nothing_to_join() {
        assert!(!attach_parent());
    }

    #[test]
    #[cfg(not(windows))]
    fn off_windows_there_is_no_app_id() {
        assert!(!set_app_id("Raptacon.raptaboard.Window.Pit"));
    }

    #[test]
    #[cfg(windows)]
    fn on_windows_a_test_gets_its_own_app_id() {
        assert!(set_app_id("Raptacon.raptaboard.Test"));
    }

    #[test]
    #[cfg(windows)]
    fn on_windows_it_returns_without_harm() {
        // A test already has a console (or none to join): either answer is
        // fine, it just mustn't crash.
        let _ = attach_parent();
    }
}
