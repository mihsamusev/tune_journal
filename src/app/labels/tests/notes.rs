//! The selected label's note: the same editor and rules as a project's (design 6.4).

use super::*;
use crate::app::{NoteBody, NoteViewProblem};

struct LabelNotes {
    app: App,
    notes: FakeNotes,
    clock: FakeClock,
    store: FakeLabelStore,
    winter: LabelId,
}

/// Labels mode with "Winter EP" selected, its note kept in `notes`.
fn winter_selected(notes: &FakeNotes) -> LabelNotes {
    let clock = FakeClock::default();
    let Fixture {
        mut app,
        store,
        winter,
    } = fixture_over(&[], notes.clone(), clock.clone());
    app.show_mode(Mode::Labels);
    app.select_label(winter);
    LabelNotes {
        app,
        notes: notes.clone(),
        clock,
        store,
        winter,
    }
}

fn note(app: &App) -> crate::app::NoteView {
    labels_view(app).detail.unwrap().note
}

fn autumn(app: &App) -> LabelId {
    labels_view(app)
        .rows
        .iter()
        .find(|row| row.name == "Autumn")
        .unwrap()
        .id
}

impl LabelNotes {
    /// Time passes for the save pause (`SAVE_DELAY`, 1 s), and a frame is drawn.
    fn after_the_pause(&mut self) {
        self.clock.advance_millis(1_000);
        self.app.tick();
    }

    /// Winter EP's note typed as `text` and saved.
    fn with_note(mut self, text: &str) -> Self {
        self.app.edit_note(text.to_owned());
        self.app.save_note_now();
        self
    }

    /// The typed text cannot be saved (and nothing else can be written).
    fn unsaved_note(mut self) -> Self {
        self.app.edit_note("mastering booked".to_owned());
        self.notes.fail_writes.set(true);
        self.app.save_note_now();
        self
    }

    fn delete_question(&mut self) -> String {
        self.app.request_delete_label();
        labels_view(&self.app).delete_question.unwrap()
    }
}

#[test]
fn a_label_note_opens_with_its_label_and_saves_after_typing_pauses() {
    let mut f = winter_selected(&FakeNotes::default());
    assert_eq!(
        note(&f.app).body,
        NoteBody::Edit,
        "an empty note opens in the editor"
    );
    f.app.edit_note("- [ ] artwork".to_owned());
    assert_eq!(f.notes.label(f.winter), None, "not before the pause");
    f.after_the_pause();
    assert_eq!(f.notes.label(f.winter).as_deref(), Some("- [ ] artwork"));
}

#[test]
fn a_label_note_saves_after_the_pause_while_projects_mode_is_shown() {
    let mut f = winter_selected(&FakeNotes::default());
    f.app.edit_note("artwork".to_owned());
    f.app.show_mode(Mode::Projects);
    f.after_the_pause();
    assert_eq!(f.notes.label(f.winter).as_deref(), Some("artwork"));
}

#[test]
fn each_label_shows_its_own_note() {
    let mut f = winter_selected(&FakeNotes::default()).with_note("winter plan");
    let autumn = autumn(&f.app);
    f.app.select_label(autumn);
    assert_eq!(note(&f.app).text, "");
    f.app.select_label(f.winter);
    assert_eq!(note(&f.app).text, "winter plan");
}

#[test]
fn typing_in_labels_mode_leaves_the_project_note_alone() {
    let notes = FakeNotes::default();
    notes.put("/vault/__in_progress/a Project", "project idea");
    let mut f = winter_selected(&notes);
    f.app.show_mode(Mode::Projects);
    f.app.select("/vault/__in_progress/a Project".into());
    f.app.show_mode(Mode::Labels);
    f.app.edit_note("winter plan".to_owned());
    f.app.save_note_now();
    assert_eq!(
        (
            f.notes.label(f.winter),
            f.notes.get("/vault/__in_progress/a Project")
        ),
        (
            Some("winter plan".to_owned()),
            Some("project idea".to_owned())
        )
    );
}

#[test]
fn a_rescan_shows_a_label_note_changed_in_another_editor() {
    let mut f = winter_selected(&FakeNotes::default());
    f.notes.put_label(f.winter, "edited elsewhere");
    f.app.refresh();
    assert_eq!(note(&f.app).text, "edited elsewhere");
}

#[test]
fn choosing_another_label_saves_the_note_first() {
    let mut f = winter_selected(&FakeNotes::default());
    f.app.edit_note("mastering booked".to_owned());
    let autumn = autumn(&f.app);
    f.app.select_label(autumn);
    assert_eq!(f.notes.label(f.winter).as_deref(), Some("mastering booked"));
}

#[test]
fn a_label_note_that_cannot_be_saved_keeps_its_label_selected() {
    let mut f = winter_selected(&FakeNotes::default()).unsaved_note();
    let autumn = autumn(&f.app);
    f.app.select_label(autumn);
    let detail = labels_view(&f.app).detail.unwrap();
    assert_eq!(detail.name, "Winter EP");
    assert!(matches!(
        detail.note.problem,
        Some(NoteViewProblem::SaveFailed(_))
    ));
}

#[test]
fn a_new_label_is_not_selected_while_the_label_note_cannot_be_saved() {
    let mut f = winter_selected(&FakeNotes::default()).unsaved_note();
    f.app.start_new_label();
    f.app.edit_label_name("Spring".to_owned());
    f.app.confirm_label_name();
    assert!(label_names(&f.app).contains(&"Spring".to_owned()));
    assert_eq!(labels_view(&f.app).detail.unwrap().name, "Winter EP");
}

#[test]
fn a_new_label_opens_with_an_empty_note_in_the_editor() {
    let mut f = winter_selected(&FakeNotes::default()).with_note("winter plan");
    f.app.start_new_label();
    f.app.edit_label_name("Spring".to_owned());
    f.app.confirm_label_name();
    let detail = labels_view(&f.app).detail.unwrap();
    assert_eq!(
        (
            detail.name.as_str(),
            detail.note.text.as_str(),
            detail.note.body
        ),
        ("Spring", "", NoteBody::Edit)
    );
}

#[test]
fn an_unsaved_label_note_holds_up_quitting() {
    let f = winter_selected(&FakeNotes::default()).unsaved_note();
    assert!(!f.app.can_quit());
}

#[test]
fn a_close_held_up_by_the_label_note_shows_labels_mode() {
    let mut f = winter_selected(&FakeNotes::default()).unsaved_note();
    f.app.show_mode(Mode::Projects);
    f.app.show_why_quit_waits();
    assert_eq!(f.app.mode, Mode::Labels);
}

#[test]
fn a_label_note_changed_in_another_editor_asks_before_overwriting() {
    let mut f = winter_selected(&FakeNotes::default());
    f.notes.put_label(f.winter, "from another editor");
    f.app.edit_note("typed here".to_owned());
    f.after_the_pause();
    assert!(matches!(
        note(&f.app).problem,
        Some(NoteViewProblem::ChangedOnDisk(_))
    ));
    f.app.overwrite_note();
    assert_eq!(f.notes.label(f.winter).as_deref(), Some("typed here"));
}

#[test]
fn command_e_switches_the_label_note_to_preview_and_saves_it() {
    let mut f = winter_selected(&FakeNotes::default());
    f.app.edit_note("# Winter EP".to_owned());
    f.app.switch_note_mode();
    assert!(matches!(note(&f.app).body, NoteBody::Preview(_)));
    assert_eq!(f.notes.label(f.winter).as_deref(), Some("# Winter EP"));
}

#[test]
fn the_delete_question_mentions_the_note_only_when_it_has_text() {
    let mut f = winter_selected(&FakeNotes::default());
    assert!(!f.delete_question().contains("note"));
    f.app.cancel_delete_label();
    let mut f = f.with_note("release in March");
    assert!(f.delete_question().ends_with("Its note is deleted."));
}

#[test]
fn the_delete_question_mentions_a_note_that_cannot_be_read() {
    let notes = FakeNotes::default();
    notes.fail_reads.set(true);
    let mut f = winter_selected(&notes);
    assert!(f.delete_question().ends_with("Its note is deleted."));
}

#[test]
fn deleting_a_label_deletes_its_note() {
    let mut f = winter_selected(&FakeNotes::default()).with_note("release in March");
    f.app.request_delete_label();
    f.app.confirm_delete_label();
    assert_eq!(f.notes.label(f.winter), None);
}

#[test]
fn a_label_deleted_while_its_note_is_unsaved_does_not_hold_up_quitting() {
    let notes = FakeNotes::default();
    let mut f = winter_selected(&notes);
    f.app.edit_note("typed, then the label deleted".to_owned());
    f.app.request_delete_label();
    f.app.confirm_delete_label();
    assert!(f.app.can_quit());
}

#[test]
fn a_label_note_stays_on_disk_until_the_label_deletion_is_saved() {
    let mut f = winter_selected(&FakeNotes::default()).with_note("release in March");
    f.store.fail_saves.set(true);
    f.app.request_delete_label();
    f.app.confirm_delete_label();
    assert_eq!(f.notes.label(f.winter).as_deref(), Some("release in March"));
    f.store.fail_saves.set(false);
    f.app.save_labels();
    assert_eq!(f.notes.label(f.winter), None);
}

#[test]
fn a_label_note_that_cannot_be_deleted_is_reported_in_the_banner() {
    let mut f = winter_selected(&FakeNotes::default()).with_note("release in March");
    f.notes.fail_writes.set(true);
    f.app.request_delete_label();
    f.app.confirm_delete_label();
    let problems = view(&f.app).problems;
    assert!(
        problems
            .iter()
            .any(|problem| problem.starts_with("cannot delete note")),
        "{problems:?}"
    );
}
