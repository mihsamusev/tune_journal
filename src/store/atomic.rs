//! The one place that writes files (E5): temp file, fsync, rename, fsync the directory.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "S3: atomic file writer adapter"
)]

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// Replaces `path` with `bytes` so a crash leaves either the old file or the new one, never a mix.
/// Creates missing parent directories: for the app's own files.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(parent_dir(path))?;
    write_atomic_in_existing_folder(path, bytes)
}

/// Like [`write_atomic`], but fails with `NotFound` if the folder is missing. For files inside
/// project folders: a project moved or deleted meanwhile must not be recreated around one file.
pub fn write_atomic_in_existing_folder(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = parent_dir(path);
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;

    let mut temp_name = file_name.to_owned();
    temp_name.push(".tmp");
    let temp_path = dir.join(temp_name);

    let mut file = File::create(&temp_path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp_path, path)?;
    // Persist the rename itself.
    File::open(dir)?.sync_all()
}

/// The folder holding `path`; `.` for a bare file name, whose parent is the empty path.
fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        Some(_) | None => Path::new("."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_of_a_bare_file_name_is_the_current_folder() {
        let cases = [("journal.json", "."), ("dir/journal.json", "dir")];
        for (path, dir) in cases {
            assert_eq!(parent_dir(Path::new(path)), Path::new(dir), "{path}");
        }
    }

    #[test]
    fn writing_into_a_missing_folder_fails_without_creating_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("moved Project");
        let error = write_atomic_in_existing_folder(&folder.join("note.md"), b"x").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(!fs::exists(&folder).unwrap(), "folder was created");
    }

    #[test]
    fn writes_new_file_and_creates_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/journal.json");
        write_atomic(&path, b"first").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    }

    #[test]
    fn replaces_existing_file_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["journal.json"]);
    }

    #[test]
    fn failed_write_leaves_the_old_file_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        write_atomic(&path, b"old").unwrap();
        // A directory where the temp file should go makes the write fail before the rename.
        fs::create_dir(dir.path().join("journal.json.tmp")).unwrap();
        let error = write_atomic(&path, b"new").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::IsADirectory);
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    }
}
