//! A problem report: one zip file with what helps to find out what went wrong.
//! It's made only when the user asks for it, saved where they say, and never
//! sent: they can look inside, then attach it to an issue or a message.
//!
//! The window that makes one is `ui/report_window.rs`.
//!
//! Written by Claude.

use std::io::{Cursor, Write as _};
use std::path::Path;

use crate::run_log;

/// How many runs' logs go in it.
pub const RUNS: usize = 5;

/// What's in a report: each file's name and its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// The files, by name.
    pub files: Vec<(String, String)>,
}

impl Report {
    /// Add a file. The home folder isn't named in it.
    ///
    /// ```
    /// use raptaboard::problem_report::Report;
    /// let mut report = Report::default();
    /// report.add("what-happened.txt", "The window closed by itself.");
    /// assert_eq!(report.files.len(), 1);
    /// report.add("empty.txt", "  "); // nothing to say
    /// assert_eq!(report.files.len(), 1);
    /// ```
    pub fn add(&mut self, name: &str, text: &str) {
        if !text.trim().is_empty() {
            self.files.push((name.to_owned(), run_log::tidy(text)));
        }
    }

    /// Add the logs and crash files of the last few runs in `dir`.
    pub fn add_logs(&mut self, dir: &Path) {
        for path in run_log::newest(dir, RUNS) {
            let Some(name) = path.file_name() else {
                continue;
            };
            let name = format!("logs/{}", name.to_string_lossy());
            match std::fs::read(&path) {
                Ok(text) => self.add(&name, &String::from_utf8_lossy(&text)),
                Err(why) => self.add(&name, &format!("couldn't be read: {why}")),
            }
        }
    }

    /// The zip file's bytes.
    pub fn zip(&self) -> std::io::Result<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in &self.files {
            zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())?;
            zip.write_all(text.as_bytes())?;
        }
        Ok(zip.finish()?.into_inner())
    }

    /// Save it as the zip file `path`.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, self.zip()?)
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use std::io::Read as _;

    #[test]
    fn the_zip_has_every_file() {
        let mut report = Report::default();
        report.add("report.txt", "raptaboard\n");
        report.add("layout.json", &"{}".repeat(5000));
        let bytes = report.zip().unwrap();
        assert!(bytes.len() < 1000, "it's compressed: {}", bytes.len());
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(zip.len(), 2);
        let mut text = String::new();
        let mut file = zip.by_name("report.txt").unwrap();
        file.read_to_string(&mut text).unwrap();
        assert_eq!(text, "raptaboard\n");
    }

    #[test]
    fn the_logs_of_the_last_runs_are_in_it() {
        let dir = std::env::temp_dir().join(format!("raptaboard-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in 0..RUNS + 1 {
            std::fs::write(dir.join(format!("run{n}.log")), "started").unwrap();
        }
        std::fs::write(dir.join(format!("run{RUNS}.crash.txt")), b"bad \xff text").unwrap();
        let mut report = Report::default();
        report.add_logs(&dir);
        let names: Vec<&str> = report.files.iter().map(|(name, _)| &**name).collect();
        let expected = [
            "run5.log",
            "run5.crash.txt",
            "run4.log",
            "run3.log",
            "run2.log",
            "run1.log",
        ];
        assert_eq!(names, expected.map(|n| format!("logs/{n}")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
