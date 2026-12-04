//! The selected project's note: opening, editing, saving after a pause, and changes made in another
//! editor. The rule throughout: never overwrite text the user has not seen, never drop typed text.

use std::path::PathBuf;

use super::{App, NoteView, NoteViewProblem, SaveStatus, error_chain};
use crate::domain::note::NoteDraft;

/// The note open in the detail pane.
#[derive(Debug)]
pub(super) struct OpenNote {
    pub(super) draft: NoteDraft,
    pub(super) problem: Option<NoteProblem>,
    /// A save of this note has written the file since it was selected ("Saved" is shown).
    pub(super) written: bool,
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
}

impl App {
    pub(super) fn open_note(&mut self, folder: PathBuf) {
        self.note = Some(match self.notes.read(&folder) {
            Ok(text) => OpenNote {
                draft: NoteDraft::opened(folder, text),
                problem: None,
                written: false,
            },
            Err(error) => OpenNote {
                draft: NoteDraft::opened(folder, None),
                problem: Some(NoteProblem::Unreadable(error_chain(&error))),
                written: false,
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
            let written = note.written;
            self.open_note(folder);
            if let Some(note) = &mut self.note {
                // Re-reading after a rescan is not a new selection: keep showing "Saved".
                note.written = written;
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
    pub fn reload_note(&mut self) {
        if let Some(note) = &self.note {
            let folder = note.draft.folder().to_owned();
            self.open_note(folder);
        }
    }

    /// Whether the app can close without losing typed text. Call [`Self::save_note_now`] first.
    pub fn can_quit(&self) -> bool {
        !self.note.as_ref().is_some_and(OpenNote::holds_unsaved_text)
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
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;

    use super::*;
    use crate::app::{Adapters, NoteView, NoteViewProblem, SaveStatus};
    use crate::domain::category::Category;
    use crate::domain::journal::Journal;
    use crate::testing::{FakeClock, FakeNotes, FakeScanner, FakeStore, found, layout};

    const A: &str = "/vault/__in_progress/a Project";
    const B: &str = "/vault/__in_progress/b Project";

    struct Fixture {
        app: App,
        scanner: FakeScanner,
        notes: FakeNotes,
        clock: FakeClock,
    }

    impl Fixture {
        fn note(&self) -> NoteView {
            self.app.view(&TimeZone::UTC).detail.unwrap().note
        }

        /// Types `text`, then lets `millis` pass before the next frame.
        fn type_and_wait(&mut self, text: &str, millis: i64) {
            self.app.edit_note(text.to_owned());
            self.clock.advance_millis(millis);
            self.app.tick();
        }
    }

    /// Two projects, `a` with a note on disk; `a` selected.
    fn fixture() -> Fixture {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            found(1, "a Project", Category::InProgress, 0),
            found(2, "b Project", Category::InProgress, 0),
        ]);
        let notes = FakeNotes::default();
        notes.put(A, "bass too loud");
        let clock = FakeClock::default();
        let adapters = Adapters {
            notes: Box::new(notes.clone()),
            clock: Box::new(clock.clone()),
            ..crate::testing::adapters(scanner.clone(), FakeStore::default())
        };
        let mut app = App::start(layout(), adapters, || Ok(Some(Journal::empty()))).unwrap();
        app.select(A.into());
        Fixture {
            app,
            scanner,
            notes,
            clock,
        }
    }

    #[test]
    fn selecting_a_project_shows_its_note() {
        let mut f = fixture();
        assert_eq!(f.note().text, "bass too loud");
        f.app.select(B.into());
        assert_eq!(f.note().text, "");
    }

    #[test]
    fn typing_is_saved_once_it_pauses_for_a_second() {
        let mut f = fixture();
        f.type_and_wait("bass fixed", 900);
        assert_eq!(f.notes.writes.get(), 0);
        f.clock.advance_millis(100);
        f.app.tick();
        assert_eq!(f.notes.get(A).as_deref(), Some("bass fixed"));
        assert!(!f.app.note_unsaved());
    }

    #[test]
    fn switching_project_saves_without_waiting() {
        let mut f = fixture();
        f.app.edit_note("bass fixed".into());
        f.app.select(B.into());
        assert_eq!(f.notes.get(A).as_deref(), Some("bass fixed"));
    }

    #[test]
    fn browsing_projects_creates_no_note_files() {
        let mut f = fixture();
        f.app.select(B.into());
        f.app.edit_note("x".into());
        f.app.edit_note(String::new());
        f.app.select(A.into());
        assert_eq!((f.notes.writes.get(), f.notes.get(B)), (0, None));
    }

    #[test]
    fn note_changed_in_another_editor_is_not_overwritten() {
        let mut f = fixture();
        f.app.edit_note("mine".into());
        f.notes.put(A, "theirs");
        f.clock.advance_millis(1000);
        f.app.tick();
        assert_eq!(f.notes.get(A).as_deref(), Some("theirs"));
        let note = f.note();
        assert_eq!(note.text, "mine");
        assert!(matches!(
            note.problem,
            Some(NoteViewProblem::ChangedOnDisk(_))
        ));

        // The typed text must not be dropped by moving on, quitting or a rescan either.
        f.app.select(B.into());
        f.app.refresh();
        assert_eq!(f.note().text, "mine");
        assert!(!f.app.can_quit());
        f.app.reload_note();
        assert!(f.app.can_quit());
    }

    #[test]
    fn overwrite_saves_the_typed_text_and_reload_drops_it() {
        let cases = [(true, "mine"), (false, "theirs")];
        for (overwrite, expected) in cases {
            let mut f = fixture();
            f.app.edit_note("mine".into());
            f.notes.put(A, "theirs");
            f.app.save_note_now();
            if overwrite {
                f.app.overwrite_note();
            } else {
                f.app.reload_note();
            }
            assert_eq!(f.notes.get(A).as_deref(), Some(expected), "{overwrite}");
            assert_eq!(f.note().text, expected, "{overwrite}");
            assert_eq!(f.note().problem, None, "{overwrite}");
        }
    }

    #[test]
    fn unreadable_note_is_read_only_and_never_written() {
        let mut f = fixture();
        f.notes.fail_reads.set(true);
        f.app.select(B.into());
        f.type_and_wait("typed over it", 2000);
        f.app.save_note_now();
        let note = f.note();
        assert_eq!((note.text.as_str(), note.editable()), ("", false));
        assert_eq!(f.notes.writes.get(), 0);
    }

    #[test]
    fn failed_save_keeps_the_text_and_retries_after_a_pause() {
        let mut f = fixture();
        f.notes.fail_writes.set(true);
        f.type_and_wait("bass fixed", 1000);
        assert_ne!(f.note().problem, None);
        assert!(!f.app.can_quit());

        f.notes.fail_writes.set(false);
        f.app.tick();
        assert_eq!(f.notes.writes.get(), 0, "retried on the very next frame");
        f.clock.advance_millis(1000);
        f.app.tick();
        assert_eq!(f.notes.get(A).as_deref(), Some("bass fixed"));
        assert_eq!((f.note().problem, f.app.can_quit()), (None, true));
    }

    #[test]
    fn typed_note_follows_its_project_when_the_folder_moves() {
        const DONE: &str = "/vault/__done/a Project";
        let mut f = fixture();
        f.app.edit_note("bass fixed".into());
        f.notes.move_folder(A, DONE);
        *f.scanner.0.borrow_mut() = vec![found(1, "a Project", Category::Done, 0)];
        f.app.refresh();
        f.clock.advance_millis(1000);
        f.app.tick();
        assert_eq!(f.notes.get(DONE).as_deref(), Some("bass fixed"));
        assert_eq!(f.note().problem, None);
    }

    #[test]
    fn unsaved_text_of_a_vanished_project_stays_in_a_banner() {
        let mut f = fixture();
        f.app.edit_note("bass fixed".into());
        f.notes.move_folder(A, "/trash/a Project");
        f.scanner.0.borrow_mut().clear();
        f.app.refresh();
        f.app.refresh();
        let view = f.app.view(&TimeZone::UTC);
        assert_eq!(view.detail, None);
        let kept = view
            .problems
            .iter()
            .filter(|p| p.contains("bass fixed"))
            .count();
        assert_eq!(kept, 1, "{:?}", view.problems);
    }

    #[test]
    fn a_rescan_shows_edits_made_in_another_editor() {
        let mut f = fixture();
        f.notes.put(A, "edited in VS Code");
        f.app.refresh();
        assert_eq!(f.note().text, "edited in VS Code");
    }

    #[test]
    fn failure_message_goes_once_nothing_is_left_to_save() {
        let mut f = fixture();
        f.notes.fail_writes.set(true);
        f.type_and_wait("bass fixed", 1000);
        f.app.edit_note("bass too loud".into());
        f.app.save_note_now();
        assert_eq!((f.note().problem, f.app.can_quit()), (None, true));
    }

    #[test]
    fn status_shows_unsaved_while_typing_and_saved_once_written() {
        let mut f = fixture();
        assert_eq!(f.note().status, None, "nothing typed yet");
        f.type_and_wait("bass fixed", 500);
        assert_eq!(f.note().status, Some(SaveStatus::Unsaved));
        f.clock.advance_millis(500);
        f.app.tick();
        assert_eq!(f.note().status, Some(SaveStatus::Saved));
        f.app.refresh();
        assert_eq!(
            f.note().status,
            Some(SaveStatus::Saved),
            "kept across a rescan"
        );
        f.app.select(B.into());
        assert_eq!(f.note().status, None, "another project");
    }

    #[test]
    fn status_gives_way_to_a_problem_message() {
        let mut f = fixture();
        f.notes.fail_writes.set(true);
        f.type_and_wait("bass fixed", 1000);
        assert_eq!(f.note().status, None);
    }
}
