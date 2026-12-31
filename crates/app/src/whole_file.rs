//! Saving a file so it's never left half written.

use std::path::{Path, PathBuf};

/// Write `content` to the file at `path`, replacing any there: all of it or
/// none. It goes to a temporary file beside it first, renamed over the old
/// one once it's whole, so a crash or a full disk part way through leaves
/// the old file as it was. The temporary file's name has this program's
/// process number, so two raptaboards saving at once don't mix.
///
/// The folder must be there already.
///
/// ```
/// use raptaboard::whole_file::write;
/// let path = std::env::temp_dir().join("raptaboard_doctest_whole.txt");
/// write(&path, "first").unwrap();
/// write(&path, "second").unwrap();
/// assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
/// # std::fs::remove_file(&path).unwrap();
/// ```
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> std::io::Result<()> {
    let temp = temp_path(path);
    std::fs::write(&temp, content)
        .and_then(|()| std::fs::rename(&temp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
}

/// Where `path`'s content goes until it's whole.
fn temp_path(path: &Path) -> PathBuf {
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{}.saving", std::process::id()));
    PathBuf::from(temp)
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn a_save_replaces_the_file_or_leaves_everything_as_it_was() {
        let dir = std::env::temp_dir().join(format!("raptaboard-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = || std::fs::read_dir(&dir).unwrap().count();
        let path = dir.join("a.json");
        write(&path, "old").unwrap();
        write(&path, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(files(), 1, "no temporary file left");

        // A folder with something in it can't be replaced by a file.
        let taken = dir.join("taken");
        std::fs::create_dir_all(taken.join("inside")).unwrap();
        assert!(write(&taken, "x").is_err());
        assert!(taken.join("inside").is_dir());
        assert_eq!(files(), 2, "no temporary file left");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
