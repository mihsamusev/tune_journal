//! The notes open in the detail panes, the selected project's and the selected label's: opening,
//! editing, saving after a pause, and changes made in another editor. The rule throughout: never
//! overwrite text the user has not seen, never drop typed text.

use std::path::PathBuf;

use jiff::Timestamp;

use super::{App, Mode, NoteBody, NoteView, NoteViewProblem, SaveStatus, error_chain};
use crate::domain::ids::LabelId;
use crate::domain::markdown;
use crate::domain::note::{NoteDraft, NoteOwner};
use crate::store::notes::NoteStore;

/// How the note pane shows the note (design 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum NoteMode {
    /// Rendered: headings, bullets, checkboxes to tick.
    #[default]
    Preview,
    /// The text editor.
    Edit,
}

/// A note open in a detail pane.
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

/// `owner`'s note as it is on disk; an unreadable file opens read-only.
fn open(notes: &dyn NoteStore, owner: NoteOwner) -> OpenNote {
    match notes.read(&owner) {
        Ok(text) => {
            let draft = NoteDraft::opened(owner, text);
            OpenNote {
                mode: opening_mode(draft.text()),
                draft,
                problem: None,
                written: false,
            }
        }
        Err(error) => OpenNote {
            draft: NoteDraft::opened(owner, None),
            problem: Some(NoteProblem::Unreadable(error_chain(&error))),
            written: false,
            mode: NoteMode::Edit,
        },
    }
}

/// After a rescan: shows edits made in another editor meanwhile (and retries an unreadable file).
/// Skipped while typed text is unsaved or a conflict waits for the user.
fn reread(slot: &mut Option<OpenNote>, notes: &dyn NoteStore) {
    if let Some(note) = slot
        && note.draft.pending_write().is_none()
        && note.problem != Some(NoteProblem::ChangedOnDisk)
    {
        let mut fresh = open(notes, note.draft.owner().clone());
        // Re-reading after a rescan is not a new selection: keep showing "Saved", and keep the
        // editor open if it was.
        fresh.written = note.written;
        fresh.mode = note.mode;
        *note = fresh;
    }
}

/// Saves `note` if it has changes, refusing to overwrite a file changed in another editor.
fn save(note: &mut OpenNote, notes: &dyn NoteStore, now: Timestamp) {
    if note.blocks_saving() {
        return;
    }
    let Some(text) = note.draft.pending_write().map(str::to_owned) else {
        note.draft.mark_saved();
        note.problem = None;
        return;
    };
    let owner = note.draft.owner();
    let saved = notes.read(owner).and_then(|current| {
        if note.draft.changed_on_disk(current.as_deref()) {
            Ok(false)
        } else {
            notes.write(owner, &text).map(|()| true)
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

fn view(note: Option<&OpenNote>) -> NoteView {
    let Some(note) = note else {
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
        owner: match note.draft.owner() {
            NoteOwner::Project(folder) => folder.display().to_string(),
            NoteOwner::Label(id) => id.to_string(),
        },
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

impl App {
    pub(super) fn open_note(&mut self, folder: PathBuf) {
        self.note = Some(open(&*self.notes, NoteOwner::Project(folder)));
    }

    /// Opens the note of the label just selected; `None` closes it (no label selected).
    pub(super) fn open_label_note(&mut self, id: Option<LabelId>) {
        self.label_note = id.map(|id| open(&*self.notes, NoteOwner::Label(id)));
    }

    /// The note on screen (the selected project's or label's, by mode) and the store.
    fn shown_note(&mut self) -> (Option<&mut OpenNote>, &dyn NoteStore) {
        let slot = match self.mode {
            Mode::Overview => None,
            Mode::Projects => self.note.as_mut(),
            Mode::Labels => self.label_note.as_mut(),
        };
        (slot, &*self.notes)
    }

    /// Both open notes.
    fn open_notes(&self) -> impl Iterator<Item = &OpenNote> {
        self.note.iter().chain(&self.label_note)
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

    /// After a rescan: both notes show edits made in another editor meanwhile.
    pub(super) fn reread_note(&mut self) {
        reread(&mut self.note, &*self.notes);
        reread(&mut self.label_note, &*self.notes);
    }

    /// The selected project is gone. Text that could not be saved is put in a banner, not dropped.
    pub(super) fn drop_note(&mut self) {
        if let Some(note) = self.note.take()
            && let Some(text) = note.draft.pending_write()
            && let NoteOwner::Project(folder) = note.draft.owner()
        {
            self.lost_notes.push(format!(
                "Note for {} could not be saved, the folder is gone. Its text: {text}",
                folder.display()
            ));
        }
    }

    /// Whether the label note holds typed text not yet saved (the selection then stays).
    pub(super) fn label_note_holds_text(&self) -> bool {
        self.label_note
            .as_ref()
            .is_some_and(OpenNote::holds_unsaved_text)
    }

    /// Whether the label note open is `id`'s and has text, or a file that could not be read (which
    /// may hold text).
    pub(super) fn label_note_has_text(&self, id: LabelId) -> bool {
        self.label_note.as_ref().is_some_and(|note| {
            *note.draft.owner() == NoteOwner::Label(id)
                && (!note.draft.text().trim().is_empty()
                    || matches!(note.problem, Some(NoteProblem::Unreadable(_))))
        })
    }

    /// Label `id` is being deleted: its open note closes, typed text included (the question said
    /// so). The file goes once the deletion is saved ([`Self::delete_label_note_file`]).
    pub(super) fn close_label_note(&mut self, id: LabelId) {
        if self
            .label_note
            .as_ref()
            .is_some_and(|note| *note.draft.owner() == NoteOwner::Label(id))
        {
            self.label_note = None;
        }
    }

    /// Deletes the note file of label `id`, which is deleted on disk; a failure goes to the banner.
    pub(super) fn delete_label_note_file(&mut self, id: LabelId) {
        if let Err(error) = self.notes.delete(&NoteOwner::Label(id)) {
            self.problems.push(error_chain(&error));
        }
    }

    /// The user typed in the note editor on screen; `text` is its new content.
    pub fn edit_note(&mut self, text: String) {
        let now = self.clock.now();
        if let (Some(note), _) = self.shown_note()
            && !matches!(note.problem, Some(NoteProblem::Unreadable(_)))
        {
            note.draft.edit(text, now);
        }
    }

    /// Called every frame: saves a note once typing has paused for [`SAVE_DELAY`], notices a
    /// bounce that played to its end, checks on Live every few seconds, and saves the timer's
    /// heartbeat.
    ///
    /// [`SAVE_DELAY`]: crate::domain::note::SAVE_DELAY
    pub fn tick(&mut self) {
        self.poll_player();
        self.poll_live();
        self.poll_durations();
        self.poll_timer();
        let now = self.clock.now();
        for slot in [&mut self.note, &mut self.label_note] {
            if let Some(note) = slot
                && note.draft.save_due(now)
            {
                save(note, &*self.notes, now);
            }
        }
    }

    /// Whether a note editor holds text not yet on disk (the UI keeps ticking until it is).
    pub fn note_unsaved(&self) -> bool {
        self.open_notes().any(|note| note.draft.is_unsaved())
    }

    /// Saves both notes without waiting for the pause: on selection change, when the window loses
    /// focus, before a rescan and on quit. Refuses to overwrite a file changed in another editor.
    pub fn save_note_now(&mut self) {
        let now = self.clock.now();
        for note in [&mut self.note, &mut self.label_note].into_iter().flatten() {
            save(note, &*self.notes, now);
        }
    }

    /// Resolves a change made in another editor by keeping the typed text.
    pub fn overwrite_note(&mut self) {
        let now = self.clock.now();
        let (Some(note), notes) = self.shown_note() else {
            return;
        };
        match notes.read(note.draft.owner()) {
            Ok(current) => {
                note.draft.take_over(current);
                note.problem = None;
                save(note, notes, now);
            }
            Err(error) => note.problem = Some(NoteProblem::SaveFailed(error_chain(&error))),
        }
    }

    /// Resolves a change made in another editor by showing the file and dropping the typed text.
    /// The Edit/Preview choice stays, as the project or label is still selected.
    pub fn reload_note(&mut self) {
        let (Some(note), notes) = self.shown_note() else {
            return;
        };
        let mode = note.mode;
        *note = open(notes, note.draft.owner().clone());
        note.mode = mode;
    }

    /// The Edit/Preview button. Leaving the editor is a natural pause: the note saves at once.
    pub fn switch_note_mode(&mut self) {
        let now = self.clock.now();
        let (Some(note), notes) = self.shown_note() else {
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
            save(note, notes, now);
        }
    }

    /// Ticks or unticks the checkbox on `line` of the note shown in preview; saved like typing.
    pub fn toggle_task(&mut self, line: usize) {
        let (Some(note), _) = self.shown_note() else {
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
        !self.open_notes().any(OpenNote::holds_unsaved_text) && !self.labels_unsaved()
    }

    /// A close was refused: show what holds it up. A note's problem is in its mode's detail pane;
    /// a failed label save is in the banner, which both modes show.
    pub fn show_why_quit_waits(&mut self) {
        if self.note.as_ref().is_some_and(OpenNote::holds_unsaved_text) {
            self.mode = Mode::Projects;
        } else if self.label_note_holds_text() {
            self.mode = Mode::Labels;
        }
    }

    /// The selected project's note, for its detail pane.
    pub(super) fn note_view(&self) -> NoteView {
        view(self.note.as_ref())
    }

    /// The selected label's note, for its detail pane.
    pub(super) fn label_note_view(&self) -> NoteView {
        view(self.label_note.as_ref())
    }
}

#[cfg(test)]
mod tests;
