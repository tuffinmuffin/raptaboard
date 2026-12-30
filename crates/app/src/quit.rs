//! Doing something before the program is ended from outside: Ctrl+C in its
//! terminal, or the system asking it to stop (a shutdown, `kill`). The
//! program ends at once then, without closing its window or dropping
//! anything, so what has to be put right first is done here (a Stream Deck
//! would go on showing its last keys).
//!
//! Written by Claude.

/// The exit status of a program ended by Ctrl+C, as shells expect it.
const INTERRUPTED: i32 = 130;

/// Runs `first` when the program is told to quit, on a thread of its own,
/// then exits. `first` must be quick: nothing else stops the program
/// meanwhile. If the system won't tell it, nothing changes.
pub fn when_told_to(first: impl FnOnce() + Send + 'static) {
    let wait = move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        if runtime.is_ok_and(|r| r.block_on(told())) {
            first();
            crate::run_log::note("told to quit");
            crate::run_log::end();
            std::process::exit(INTERRUPTED);
        }
    };
    let _ = std::thread::Builder::new()
        .name("raptaboard-quit".into())
        .spawn(wait);
}

/// Waits to be told to quit. False if the system can't say.
#[cfg(unix)]
async fn told() -> bool {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut stop), Ok(mut hang_up)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::hangup()),
    ) else {
        return false;
    };
    tokio::select! {
        pressed = tokio::signal::ctrl_c() => pressed.is_ok(),
        _ = stop.recv() => true,
        // Its terminal was closed.
        _ = hang_up.recv() => true,
    }
}

/// Waits to be told to quit. False if the system can't say.
#[cfg(not(unix))]
async fn told() -> bool {
    tokio::signal::ctrl_c().await.is_ok()
}
