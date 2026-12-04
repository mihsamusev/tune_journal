use jiff::tz::TimeZone;

use super::*;
use crate::app::{Adapters, NoteBody, NoteView, NoteViewProblem, SaveStatus};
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

/// Whether the pane shows the editor.
fn editing(f: &Fixture) -> bool {
    f.note().body == NoteBody::Edit
}

#[test]
fn a_note_opens_rendered_and_an_empty_one_in_the_editor() {
    let mut f = fixture();
    let note = f.note();
    assert_eq!(
        (note.body, note.can_switch),
        (NoteBody::Preview(markdown::blocks("bass too loud")), true)
    );
    f.app.select(B.into());
    assert!(editing(&f));
}

#[test]
fn leaving_the_editor_saves_without_waiting() {
    let mut f = fixture();
    f.app.switch_note_mode();
    f.app.edit_note("- [ ] kick".into());
    f.app.switch_note_mode();
    assert!(!editing(&f));
    assert_eq!(f.notes.get(A).as_deref(), Some("- [ ] kick"));
}

#[test]
fn a_rescan_keeps_the_editor_open() {
    let mut f = fixture();
    f.app.switch_note_mode();
    f.app.refresh();
    assert!(editing(&f), "coming back to the window");
}

#[test]
fn typing_into_an_empty_note_stays_in_the_editor() {
    let mut f = fixture();
    f.app.select(B.into());
    f.app.edit_note("first".into());
    assert!(editing(&f), "not flipped to preview under the cursor");
}

#[test]
fn ticking_a_checkbox_in_preview_saves_after_the_pause() {
    let mut f = fixture();
    f.notes.put(A, "# todo\n- [ ] kick\n- [x] bass");
    f.app.refresh();
    f.app.toggle_task(1);
    f.app.toggle_task(2);
    assert_eq!(f.note().text, "# todo\n- [x] kick\n- [ ] bass");
    f.clock.advance_millis(1000);
    f.app.tick();
    assert_eq!(
        f.notes.get(A).as_deref(),
        Some("# todo\n- [x] kick\n- [ ] bass")
    );
    f.app.toggle_task(0);
    assert_eq!(
        f.note().text,
        "# todo\n- [x] kick\n- [ ] bass",
        "a heading has no box"
    );
}

/// Ticks in preview, then another editor changes the file before the save.
fn conflict_from_preview() -> Fixture {
    let mut f = fixture();
    f.notes.put(A, "- [ ] kick");
    f.app.refresh();
    f.app.toggle_task(0);
    f.notes.put(A, "- [ ] kick\n- [ ] theirs");
    f.clock.advance_millis(1000);
    f.app.tick();
    f
}

#[test]
fn a_conflict_shows_the_editor_and_blocks_switching_and_ticking() {
    let mut f = conflict_from_preview();
    assert_eq!((editing(&f), f.note().can_switch), (true, false));
    f.app.switch_note_mode();
    f.app.toggle_task(0);
    assert_eq!(f.note().text, "- [x] kick", "neither switches nor ticks");
}

#[test]
fn reload_keeps_the_mode_chosen_before_the_conflict() {
    let mut f = conflict_from_preview();
    f.app.reload_note();
    assert!(!editing(&f), "back to the preview it was in");

    f.app.switch_note_mode();
    f.app.edit_note("mine".into());
    f.notes.put(A, "theirs");
    f.clock.advance_millis(1000);
    f.app.tick();
    f.app.reload_note();
    assert_eq!((editing(&f), f.note().text), (true, "theirs".to_owned()));
}
