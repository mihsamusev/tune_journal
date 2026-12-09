//! The selected project's note: opening, editing, saving after a pause, and changes made in another
//! editor. The rule throughout: never overwrite text the user has not seen, never drop typed text.

use std::path::PathBuf;

use super::{App, NoteBody, NoteView, NoteViewProblem, SaveStatus, error_chain};
use crate::domain::markdown;
use crate::domain::note::NoteDraft;

/// How the note pane shows the note (design 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum NoteMode {
    /// Rendered: headings, bullets, checkboxes to tick.
    #[default]
    Preview,
    /// The text editor.
    Edit,
}

/// The note open in the detail pane.
#[derive(Debug)]
pub(super) struct OpenNote {
    pub(super) draft: NoteDraft,
    pub(super) problem: Option<NoteProblem>,
    /// A save of this note has written the file since it was selected ("Saved" is shown).
    pub(super) written: bool,
    /// Chosen with the Edit/Preview button; a problem shows the editor whatever it is.
    pub(super) mode: NoteMode,
}

/// Why the note cannot simply be edited and saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NoteProblem {
    /// The file could not be read. The editor is read-only so the file is never overwritten unseen.
    Unreadable(String),
    /// The file changed in another editor since it was read. Saving waits for overwrite or reload.
    ChangedOnDisk,
    /// The last save failed; it is retried after a pause.
    SaveFailed(String),
}

impl OpenNote {
    /// Whether closing this note now would lose typed text.
    pub(super) fn holds_unsaved_text(&self) -> bool {
        self.draft.pending_write().is_some()
    }

    fn blocks_saving(&self) -> bool {
        matches!(
            self.problem,
            Some(NoteProblem::Unreadable(_) | NoteProblem::ChangedOnDisk)
        )
    }

    /// The mode shown: the editor while saving is blocked, so the text and Overwrite/Reload (or the
    /// read-only text) are in view.
    fn shown_mode(&self) -> NoteMode {
        if self.blocks_saving() {
            NoteMode::Edit
        } else {
            self.mode
        }
    }
}

/// A note with text opens rendered; an empty one opens in the editor, as there is nothing to see.
fn opening_mode(text: &str) -> NoteMode {
    if text.trim().is_empty() {
        NoteMode::Edit
    } else {
        NoteMode::Preview
    }
}

impl App {
    pub(super) fn open_note(&mut self, folder: PathBuf) {
        self.note = Some(match self.notes.read(&folder) {
            Ok(text) => {
                let draft = NoteDraft::opened(folder, text);
                OpenNote {
                    mode: opening_mode(draft.text()),
                    draft,
                    problem: None,
                    written: false,
                }
            }
            Err(error) => OpenNote {
                draft: NoteDraft::opened(folder, None),
                problem: Some(NoteProblem::Unreadable(error_chain(&error))),
                written: false,
                mode: NoteMode::Edit,
            },
        });
    }

    /// The selected project's folder moved: the note file moved with it.
    pub(super) fn move_note(&mut self, folder: PathBuf) {
        match &mut self.note {
            Some(note) => {
                note.draft.moved_to(folder);
                // A conflict or failure was judged against the old folder; the next save re-checks
                // the new one and finds a real conflict again if there is one.
                if !matches!(note.problem, Some(NoteProblem::Unreadable(_))) {
                    note.problem = None;
                }
            }
            None => self.open_note(folder),
        }
    }

    /// After a rescan: shows edits made in another editor meanwhile (and retries an unreadable
    /// file). Skipped while typed text is unsaved or a conflict waits for the user.
    pub(super) fn reread_note(&mut self) {
        if let Some(note) = &self.note
            && note.draft.pending_write().is_none()
            && note.problem != Some(NoteProblem::ChangedOnDisk)
        {
            let folder = note.draft.folder().to_owned();
            let (written, mode) = (note.written, note.mode);
            self.open_note(folder);
            if let Some(note) = &mut self.note {
                // Re-reading after a rescan is not a new selection: keep showing "Saved", and keep
                // the editor open if it was.
                note.written = written;
                note.mode = mode;
            }
        }
    }

    /// The selected project is gone. Text that could not be saved is put in a banner, not dropped.
    pub(super) fn drop_note(&mut self) {
        if let Some(note) = self.note.take()
            && let Some(text) = note.draft.pending_write()
        {
            self.lost_notes.push(format!(
                "Note for {} could not be saved, the folder is gone. Its text: {text}",
                note.draft.folder().display()
            ));
        }
    }

    /// The user typed in the note editor; `text` is its new content.
    pub fn edit_note(&mut self, text: String) {
        let now = self.clock.now();
        if let Some(note) = &mut self.note
            && !matches!(note.problem, Some(NoteProblem::Unreadable(_)))
        {
            note.draft.edit(text, now);
        }
    }

    /// Called every frame: saves the note once typing has paused for [`SAVE_DELAY`], notices a
    /// bounce that played to its end, checks on Live every few seconds, and saves the timer's
    /// heartbeat.
    ///
    /// [`SAVE_DELAY`]: crate::domain::note::SAVE_DELAY
    pub fn tick(&mut self) {
        self.poll_player();
        self.poll_live();
        self.poll_timer();
        let now = self.clock.now();
        if self
            .note
            .as_ref()
            .is_some_and(|note| !note.blocks_saving() && note.draft.save_due(now))
        {
            self.save_note_now();
        }
    }

    /// Whether the note editor holds text not yet on disk (the UI keeps ticking until it is).
    pub fn note_unsaved(&self) -> bool {
        self.note
            .as_ref()
            .is_some_and(|note| note.draft.is_unsaved())
    }

    /// Saves the note without waiting for the pause: on selection change, when the window loses
    /// focus, before a rescan and on quit. Refuses to overwrite a file changed in another editor.
    pub fn save_note_now(&mut self) {
        let now = self.clock.now();
        let Some(note) = &mut self.note else {
            return;
        };
        if note.blocks_saving() {
            return;
        }
        let Some(text) = note.draft.pending_write().map(str::to_owned) else {
            note.draft.mark_saved();
            note.problem = None;
            return;
        };
        let folder = note.draft.folder().to_owned();
        let saved = self.notes.read(&folder).and_then(|current| {
            if note.draft.changed_on_disk(current.as_deref()) {
                Ok(false)
            } else {
                self.notes.write(&folder, &text).map(|()| true)
            }
        });
        match saved {
            Ok(true) => {
                note.draft.mark_saved();
                note.problem = None;
                note.written = true;
            }
            Ok(false) => note.problem = Some(NoteProblem::ChangedOnDisk),
            Err(error) => {
                note.problem = Some(NoteProblem::SaveFailed(error_chain(&error)));
                note.draft.retry_later(now);
            }
        }
    }

    /// Resolves a change made in another editor by keeping the typed text.
    pub fn overwrite_note(&mut self) {
        let Some(note) = &mut self.note else {
            return;
        };
        match self.notes.read(note.draft.folder()) {
            Ok(current) => {
                note.draft.take_over(current);
                note.problem = None;
                self.save_note_now();
            }
            Err(error) => note.problem = Some(NoteProblem::SaveFailed(error_chain(&error))),
        }
    }

    /// Resolves a change made in another editor by showing the file and dropping the typed text.
    /// The Edit/Preview choice stays, as the project is still selected.
    pub fn reload_note(&mut self) {
        if let Some(note) = &self.note {
            let (folder, mode) = (note.draft.folder().to_owned(), note.mode);
            self.open_note(folder);
            if let Some(note) = &mut self.note {
                note.mode = mode;
            }
        }
    }

    /// The Edit/Preview button. Leaving the editor is a natural pause: the note saves at once.
    pub fn switch_note_mode(&mut self) {
        // In Labels mode the note is not on screen.
        if self.mode != super::Mode::Projects {
            return;
        }
        let Some(note) = &mut self.note else {
            return;
        };
        if note.blocks_saving() {
            return;
        }
        note.mode = match note.mode {
            NoteMode::Preview => NoteMode::Edit,
            NoteMode::Edit => NoteMode::Preview,
        };
        if note.mode == NoteMode::Preview {
            self.save_note_now();
        }
    }

    /// Ticks or unticks the checkbox on `line` of the note shown in preview; saved like typing.
    pub fn toggle_task(&mut self, line: usize) {
        let Some(note) = &self.note else {
            return;
        };
        if note.shown_mode() != NoteMode::Preview {
            return;
        }
        if let Some(text) = markdown::toggle_task(note.draft.text(), line) {
            self.edit_note(text);
        }
    }

    /// Whether the app can close without losing typed text or label changes. Call
    /// [`Self::save_note_now`] first.
    pub fn can_quit(&self) -> bool {
        !self.note.as_ref().is_some_and(OpenNote::holds_unsaved_text) && !self.labels_unsaved()
    }

    /// A close was refused: show what holds it up. The note's problem is in Projects mode's detail
    /// pane; a failed label save is in the banner, which both modes show.
    pub fn show_why_quit_waits(&mut self) {
        if self.note.as_ref().is_some_and(OpenNote::holds_unsaved_text) {
            self.mode = super::Mode::Projects;
        }
    }

    pub(super) fn note_view(&self) -> NoteView {
        let Some(note) = &self.note else {
            return NoteView::default();
        };
        let problem = note.problem.as_ref().map(|problem| match problem {
            NoteProblem::Unreadable(error) => NoteViewProblem::Unreadable(format!(
                "{error}. Shown read-only so it is not overwritten."
            )),
            NoteProblem::ChangedOnDisk => NoteViewProblem::ChangedOnDisk(
                "Changed in another editor since it was opened. Overwrite it with this text, or \
                 reload it and drop this text?"
                    .to_owned(),
            ),
            NoteProblem::SaveFailed(error) => {
                NoteViewProblem::SaveFailed(format!("{error}. Retrying."))
            }
        });
        // A problem message says more than the status, so the status stays out of its way.
        let status = if problem.is_some() {
            None
        } else if note.draft.is_unsaved() {
            Some(SaveStatus::Unsaved)
        } else if note.written {
            Some(SaveStatus::Saved)
        } else {
            None
        };
        NoteView {
            text: note.draft.text().to_owned(),
            problem,
            status,
            body: match note.shown_mode() {
                NoteMode::Preview => NoteBody::Preview(markdown::blocks(note.draft.text())),
                NoteMode::Edit => NoteBody::Edit,
            },
            can_switch: !note.blocks_saving(),
        }
    }
}

#[cfg(test)]
mod tests;
