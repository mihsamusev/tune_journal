//! Notes: a project's in `<project>/tune_journal.md`, plain Markdown next to the `.als`; a label's in
//! `label_notes/<label id>.md` next to `labels.json` (design 6.4).
#![expect(clippy::disallowed_methods, reason = "S3: notes file adapter")]

use std::fs;
use std::io;
use std::path::PathBuf;

use super::atomic::write_atomic_in_existing_folder;
use crate::domain::note::NoteOwner;

/// The note file's name inside a project folder.
pub const NOTE_FILE: &str = "tune_journal.md";

/// Reads and writes notes. A trait so the controller can be tested without files (S3).
pub trait NoteStore {
    /// The note of `owner`; `None` when it has no note file.
    fn read(&self, owner: &NoteOwner) -> Result<Option<String>, NoteError>;
    /// Replaces the note of `owner`. A project's fails if its folder is gone.
    fn write(&self, owner: &NoteOwner, text: &str) -> Result<(), NoteError>;
    /// Deletes the note of `owner` (a deleted label's); no note file is not an error.
    fn delete(&self, owner: &NoteOwner) -> Result<(), NoteError>;
}

/// Notes as files: in the project folders, and label notes in one folder of their own.
#[derive(Debug, Clone)]
pub struct FsNotes {
    label_folder: PathBuf,
}

impl FsNotes {
    /// Notes with label notes kept in `label_folder` (created when the first is saved).
    pub fn new(label_folder: PathBuf) -> Self {
        Self { label_folder }
    }

    fn path(&self, owner: &NoteOwner) -> PathBuf {
        match owner {
            NoteOwner::Project(folder) => folder.join(NOTE_FILE),
            NoteOwner::Label(id) => self.label_folder.join(format!("{id}.md")),
        }
    }
}

impl NoteStore for FsNotes {
    fn read(&self, owner: &NoteOwner) -> Result<Option<String>, NoteError> {
        let path = self.path(owner);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(NoteError::Read { path, source }),
        }
    }

    fn write(&self, owner: &NoteOwner, text: &str) -> Result<(), NoteError> {
        let path = self.path(owner);
        // A project's folder is never recreated around its note; the label notes' folder is ours.
        if matches!(owner, NoteOwner::Label(_))
            && let Err(source) = fs::create_dir_all(&self.label_folder)
        {
            return Err(NoteError::Write { path, source });
        }
        write_atomic_in_existing_folder(&path, text.as_bytes())
            .map_err(|source| NoteError::Write { path, source })
    }

    fn delete(&self, owner: &NoteOwner) -> Result<(), NoteError> {
        let path = self.path(owner);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(NoteError::Delete {
                path,
                source: error,
            }),
            _ => Ok(()),
        }
    }
}

/// A note could not be read, saved or deleted. Every variant names the file.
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
    /// A deleted label's note file cannot be removed.
    #[error("cannot delete note {}", path.display())]
    Delete {
        /// The note file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::domain::ids::LabelId;

    fn notes(dir: &Path) -> FsNotes {
        FsNotes::new(dir.join("label_notes"))
    }

    #[test]
    fn a_project_without_a_note_file_has_no_note() {
        let dir = tempfile::tempdir().unwrap();
        let owner = NoteOwner::Project(dir.path().to_owned());
        assert_eq!(notes(dir.path()).read(&owner).unwrap(), None);
    }

    #[test]
    fn written_note_reads_back_as_a_file_in_the_project_folder() {
        let dir = tempfile::tempdir().unwrap();
        let owner = NoteOwner::Project(dir.path().to_owned());
        notes(dir.path())
            .write(&owner, "bass too loud in drop")
            .unwrap();
        assert_eq!(
            notes(dir.path()).read(&owner).unwrap().as_deref(),
            Some("bass too loud in drop")
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("tune_journal.md")).unwrap(),
            "bass too loud in drop"
        );
    }

    #[test]
    fn a_project_note_is_not_written_into_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let error = notes(dir.path())
            .write(&NoteOwner::Project(gone.clone()), "x")
            .unwrap_err();
        assert!(matches!(error, NoteError::Write { .. }), "{error:?}");
        assert!(!gone.exists());
    }

    #[test]
    fn a_label_note_is_a_file_named_by_its_id_that_its_deletion_removes() {
        let dir = tempfile::tempdir().unwrap();
        let id = LabelId::random();
        let owner = NoteOwner::Label(id);
        let store = notes(dir.path());
        assert_eq!(store.read(&owner).unwrap(), None);
        store.write(&owner, "release in March").unwrap();
        let file = dir.path().join("label_notes").join(format!("{id}.md"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "release in March");

        store.delete(&owner).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn deleting_a_label_note_that_was_never_written_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        notes(dir.path())
            .delete(&NoteOwner::Label(LabelId::random()))
            .unwrap();
    }
}
