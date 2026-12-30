//! What a crash leaves behind: a file beside the run's log
//! (`crate::run_log`) with what went wrong, where in the code, and the calls
//! that led there.
//!
//! The program people run has no function names in it, only addresses, and
//! those differ each time it runs. So each is written as its distance from
//! one function ([`landmark`]), which is always the same in one build. To read
//! them, put that release's debug file beside the same program (`raptaboard.pdb`,
//! `raptaboard.dSYM` or `raptaboard.dwp`, from its `-debug` download) and run
//! `raptaboard read-crash <file>`: it looks the names up in itself.
//!
//! Written by Claude.

use std::ffi::c_void;
use std::fmt::Write as _;
use std::panic::PanicHookInfo;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::run_log;

/// What an address line starts with.
const CALL: &str = "  at ";
/// The most calls written: a function calling itself has no end.
const MOST_CALLS: usize = 200;

/// The function every address is measured from.
#[inline(never)]
fn landmark() -> u32 {
    // Unlike any other function's, so the compiler doesn't make them one.
    std::hint::black_box(0x3200_2027)
}

fn landmark_at() -> i128 {
    landmark as fn() -> u32 as usize as i128
}

/// A panic in a line: its message and where in the code.
pub fn problem(info: &PanicHookInfo) -> String {
    let said = info
        .payload_as_str()
        .unwrap_or("an error with no description");
    match info.location() {
        Some(at) => format!("{said} ({}:{})", at.file(), at.line()),
        None => said.to_owned(),
    }
}

/// With this environment variable set, raptaboard crashes 2 s after its window
/// opens: to try a release's crash report (the book's "Releasing").
const ON_PURPOSE: &str = "RAPTABOARD_CRASH";

/// Crashes if asked to. Called after each frame.
pub fn if_asked() {
    static ASKED: LazyLock<Option<Instant>> = LazyLock::new(|| {
        let asked = std::env::var_os(ON_PURPOSE).is_some_and(|v| !v.is_empty());
        asked.then(Instant::now)
    });
    if ASKED.is_some_and(|since| since.elapsed() >= Duration::from_secs(2)) {
        panic!("crashed on purpose, as {ON_PURPOSE} is set");
    }
}

/// Keeps a panic in the run's crash file. Called by the panic hook.
pub fn keep(info: &PanicHookInfo) {
    let problem = problem(info);
    let thread = std::thread::current();
    let thread = thread.name().unwrap_or("with no name");
    let text = format!(
        "{}\n\n{}\n{} (this computer's time)\nthread {thread}\n\nThe calls, the last first:\n{}\n",
        problem.replace('\n', " "),
        run_log::about_this_program(),
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        calls(),
    );
    run_log::crashed(&format!("crashed: {problem}"), &text);
}

/// The calls that led here, a line each, with names where the program has them.
fn calls() -> String {
    let mut text = String::new();
    let from = landmark_at();
    let mut left = MOST_CALLS;
    backtrace::trace(|frame| {
        let ip = frame.ip();
        let _ = writeln!(text, "{CALL}{}", offset(ip as usize as i128 - from));
        // One back: it's where the call returns to, maybe the next line.
        for name in names(ip.wrapping_byte_sub(1)) {
            let _ = writeln!(text, "       {name}");
        }
        left -= 1;
        left > 0
    });
    text
}

fn offset(distance: i128) -> String {
    let sign = if distance < 0 { '-' } else { '+' };
    format!("{sign}0x{:x}", distance.unsigned_abs())
}

/// What an address line says, if `line` is one.
fn read_offset(line: &str) -> Option<i128> {
    let number = line.strip_prefix(CALL)?.trim();
    let (sign, digits) = match number.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, number.strip_prefix('+')?),
    };
    let digits = digits.strip_prefix("0x")?;
    // An address has 64 bits at most.
    Some(sign * i128::from(u64::from_str_radix(digits, 16).ok()?))
}

/// The functions at an address, more than one where some were built into
/// another. Only those with a line in the code: without the debug file, names
/// are missing or wrong.
fn names(ip: *mut c_void) -> Vec<String> {
    let mut names = Vec::new();
    backtrace::resolve(ip, |symbol| {
        if let (Some(name), Some(file)) = (symbol.name(), symbol.filename()) {
            let line = symbol.lineno().unwrap_or(0);
            names.push(format!("{name:#} ({}:{line})", file.display()));
        }
    });
    names
}

/// A crash file's `text` with the function names, looked up in this program.
/// It must be the same build that crashed, with its debug file beside it.
///
/// ```
/// let text = "index out of bounds\n\nThe calls, the last first:\n";
/// assert!(raptaboard::crash::with_names(text).is_err()); // no addresses
/// ```
pub fn with_names(text: &str) -> Result<String, String> {
    let program = run_log::about_this_program();
    let (mut out, mut calls, mut named) = (String::new(), 0, 0);
    for line in text.lines() {
        let Some(distance) = read_offset(line) else {
            // Names found at the time are looked up again.
            if calls == 0 || !line.starts_with("       ") {
                let _ = writeln!(out, "{line}");
            }
            continue;
        };
        calls += 1;
        let _ = writeln!(out, "{line}");
        let at = usize::try_from(landmark_at() + distance).unwrap_or(0);
        // One back: it's where the call returns to, maybe the next line.
        let names = names(std::ptr::without_provenance_mut(at.saturating_sub(1)));
        named += usize::from(!names.is_empty());
        for name in names {
            let _ = writeln!(out, "       {name}");
        }
    }
    if calls == 0 {
        return Err("That isn't a raptaboard crash file: it has no addresses.".to_owned());
    }
    // The version and the commit; the system can differ.
    let build = |line: &str| line.split(" on ").next().map(str::to_owned);
    let theirs = text.lines().find(|l| l.starts_with("raptaboard "));
    if theirs.and_then(build) != build(&program) {
        return Err(format!(
            "The crash is from another build, so the names would be wrong.\n  It: {}\n  This: {program}",
            theirs.unwrap_or("not said"),
        ));
    }
    if named == 0 {
        return Err("No names found: put this build's debug file beside the program.".to_owned());
    }
    Ok(out)
}

/// `raptaboard read-crash <file>`: prints it with the names. Returns the exit
/// code.
pub fn read_file(path: &std::path::Path) -> i32 {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    match text.and_then(|text| with_names(&text)) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(why) => {
            eprintln!("raptaboard: {why}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn an_address_line_reads_back() {
        for distance in [0, 1, -1, 0x7fff_1234, -0x7fff_1234] {
            let line = format!("{CALL}{}", offset(distance));
            assert_eq!(read_offset(&line), Some(distance), "{line}");
        }
        for not_one in ["", "  at ", "  at +0x", "  at 0x12", "thread main"] {
            assert_eq!(read_offset(not_one), None, "{not_one}");
        }
        assert_eq!(read_offset(&format!("{CALL}+0x{}", "f".repeat(40))), None);
    }

    /// A crash file as a release writes it: addresses only.
    fn without_names() -> String {
        let calls = calls();
        let addresses = calls.lines().filter(|l| l.starts_with(CALL));
        let addresses: Vec<&str> = addresses.collect();
        format!(
            "oh no\n\n{}\n\n{}\n",
            run_log::about_this_program(),
            addresses.join("\n")
        )
    }

    #[test]
    fn the_names_are_found_again_from_the_addresses() {
        let bare = without_names();
        assert!(!bare.contains("without_names"), "{bare}");
        let named = with_names(&bare).unwrap();
        assert!(named.contains("crash::tests::without_names"), "{named}");
        assert!(named.starts_with("oh no\n"));
        // Read again, the same comes out, not the names twice.
        assert_eq!(with_names(&named).unwrap(), named);
    }

    #[test]
    fn another_builds_crash_is_refused() {
        let bare = without_names();
        let other = bare.replace(env!("CARGO_PKG_VERSION"), "0.0.1");
        assert!(with_names(&other).unwrap_err().contains("another build"));
        assert!(with_names("hello").is_err());
        let garbled = bare
            .replace("+0x", "+0xffffffff")
            .replace("-0x", "-0xffffffff");
        let _ = with_names(&garbled);
    }
}
