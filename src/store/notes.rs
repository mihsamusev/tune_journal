//! Project notes: `<project>/tune_journal.md`, plain Markdown next to the `.als` (design 6.4).
#![expect(clippy::disallowed_methods, reason = "S3: notes file adapter")]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::atomic::write_atomic_in_existing_folder;

/// The note file's name inside a project folder.
pub const NOTE_FILE: &str = "tune_journal.md";

/// Reads and writes notes. A trait so the controller can be tested without files (S3).
pub trait NoteStore {
    /// The note of the project in `folder`; `None` when it has no note file.
    fn read(&self, folder: &Path) -> Result<Option<String>, NoteError>;
    /// Replaces the note of the project in `folder`. Fails if the folder is gone.
    fn write(&self, folder: &Path, text: &str) -> Result<(), NoteError>;
}

/// Notes as files in the project folders.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsNotes;

impl NoteStore for FsNotes {
    fn read(&self, folder: &Path) -> Result<Option<String>, NoteError> {
        let path = folder.join(NOTE_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(NoteError::Read { path, source }),
        }
    }

    fn write(&self, folder: &Path, text: &str) -> Result<(), NoteError> {
        let path = folder.join(NOTE_FILE);
        write_atomic_in_existing_folder(&path, text.as_bytes())
            .map_err(|source| NoteError::Write { path, source })
    }
}

/// A note could not be read or saved. Every variant names the file.
#[derive(Debug, thiserror::Error)]
pub enum NoteError {
    /// The note file exists but cannot be read (e.g. not UTF-8, no permission).
    #[error("cannot read note {}", path.display())]
    Read {
        /// The note file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The note cannot be saved (e.g. the project folder was moved).
    #[error("cannot save note {}", path.display())]
    Write {
        /// The note file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_without_a_note_file_has_no_note() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(FsNotes.read(dir.path()).unwrap(), None);
    }

    #[test]
    fn written_note_reads_back_as_a_file_in_the_project_folder() {
        let dir = tempfile::tempdir().unwrap();
        FsNotes.write(dir.path(), "bass too loud in drop").unwrap();
        assert_eq!(
            FsNotes.read(dir.path()).unwrap().as_deref(),
            Some("bass too loud in drop")
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("tune_journal.md")).unwrap(),
            "bass too loud in drop"
        );
    }
}
