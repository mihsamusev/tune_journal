//! A note while it is being edited (design 6.4): whose it is, what is on disk, what is typed, and
//! when the typed text is due to be saved.

use std::path::PathBuf;

use jiff::{SignedDuration, Timestamp};

use super::ids::LabelId;

/// How long typing must pause before the note is saved.
pub const SAVE_DELAY: SignedDuration = SignedDuration::from_secs(1);

/// Whose note it is: the store keeps a project's note in its folder and a label's next to the
/// labels (design 6.4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoteOwner {
    /// The project in this folder.
    Project(PathBuf),
    /// A label.
    Label(LabelId),
}

/// One note, open in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteDraft {
    owner: NoteOwner,
    /// The note file's content as last read or written; `None` when there is no file.
    on_disk: Option<String>,
    text: String,
    /// When the text last changed without being saved; `None` when everything is saved.
    edited_at: Option<Timestamp>,
}

impl NoteDraft {
    /// The note of `owner` as found on disk (`None`: no note file yet).
    pub fn opened(owner: NoteOwner, on_disk: Option<String>) -> Self {
        Self {
            text: on_disk.clone().unwrap_or_default(),
            owner,
            on_disk,
            edited_at: None,
        }
    }

    /// Whose note it is.
    pub fn owner(&self) -> &NoteOwner {
        &self.owner
    }

    /// The text in the editor.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The user typed: `text` is the editor's new content.
    pub fn edit(&mut self, text: String, now: Timestamp) {
        if text != self.text {
            self.text = text;
            self.edited_at = Some(now);
        }
    }

    /// Whether the editor holds text that is not on disk.
    pub fn is_unsaved(&self) -> bool {
        self.edited_at.is_some()
    }

    /// Whether typing has paused long enough to save.
    pub fn save_due(&self, now: Timestamp) -> bool {
        self.edited_at
            .is_some_and(|edited_at| now.duration_since(edited_at) >= SAVE_DELAY)
    }

    /// What saving must write: `None` when nothing needs writing. Clearing a note that has no file,
    /// or typing back what is on disk, writes nothing, so a file is only created for a real note.
    pub fn pending_write(&self) -> Option<&str> {
        self.edited_at?;
        let unchanged = match &self.on_disk {
            Some(on_disk) => *on_disk == self.text,
            None => self.text.is_empty(),
        };
        (!unchanged).then_some(self.text.as_str())
    }

    /// Whether the file changed on disk since it was read or written here, e.g. in another editor.
    /// Saving over it would lose that change.
    pub fn changed_on_disk(&self, current: Option<&str>) -> bool {
        self.on_disk.as_deref() != current
    }

    /// The text is now on disk, or nothing needed writing.
    pub fn mark_saved(&mut self) {
        if self.pending_write().is_some() {
            self.on_disk = Some(self.text.clone());
        }
        self.edited_at = None;
    }

    /// Saving failed: try again after another [`SAVE_DELAY`] rather than on every frame.
    pub fn retry_later(&mut self, now: Timestamp) {
        if self.edited_at.is_some() {
            self.edited_at = Some(now);
        }
    }

    /// The project folder moved (the note file with it); unsaved text stays and saves there. A
    /// label's note does not move.
    pub fn moved_to(&mut self, folder: PathBuf) {
        if let NoteOwner::Project(old) = &mut self.owner {
            *old = folder;
        }
    }

    /// Accepts the current disk content as known, so the next save overwrites it.
    pub fn take_over(&mut self, on_disk: Option<String>) {
        self.on_disk = on_disk;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    fn draft(on_disk: Option<&str>) -> NoteDraft {
        NoteDraft::opened(
            NoteOwner::Project("/vault/a".into()),
            on_disk.map(str::to_owned),
        )
    }

    #[test]
    fn save_is_due_once_typing_has_paused_for_the_delay() {
        let mut note = draft(None);
        note.edit("b".into(), at(100));
        assert!(!note.save_due(at(100)));
        note.edit("bass".into(), at(100) + SignedDuration::from_millis(900));
        assert!(!note.save_due(at(101)));
        assert!(note.save_due(at(102)));
    }

    #[test]
    fn edit_that_changes_nothing_leaves_the_note_saved() {
        let mut note = draft(Some("same"));
        note.edit("same".into(), at(100));
        assert!(!note.is_unsaved());
    }

    #[test]
    fn pending_write_is_only_real_changes() {
        let cases = [
            (None, "", None),
            (None, "idea", Some("idea")),
            (Some("old"), "", Some("")),
            (Some("old"), "old", None),
            (Some("old"), "new", Some("new")),
        ];
        for (on_disk, typed, expected) in cases {
            let mut note = draft(on_disk);
            note.edit("something else".into(), at(1));
            note.edit(typed.into(), at(2));
            assert_eq!(note.pending_write(), expected, "{on_disk:?} -> {typed:?}");
        }
    }

    #[test]
    fn saved_text_becomes_what_is_on_disk() {
        let mut note = draft(None);
        note.edit("idea".into(), at(1));
        note.mark_saved();
        assert!(!note.is_unsaved());
        assert!(!note.changed_on_disk(Some("idea")));
        assert!(note.changed_on_disk(None));
    }
}
