//! Labels mode with fake adapters.

use std::path::PathBuf;

use jiff::tz::TimeZone;

use super::*;
use crate::app::{Adapters, LabelsView, ListView};
use crate::domain::category::Category;
use crate::domain::ids::Seconds;
use crate::domain::journal::{Journal, ProjectRecord};
use crate::testing::{
    FakeClock, FakeLabelStore, FakeNotes, FakeScanner, FakeStore, adapters, found, id, layout,
};

struct Fixture {
    app: App,
    store: FakeLabelStore,
    winter: LabelId,
}

/// Projects a, b (in progress) and c (done); "Winter EP" holds a then b, "Autumn" is empty. The
/// journal has an hour on each, and on project 9, gone from disk, last seen as "gone Project".
fn fixture() -> Fixture {
    fixture_with(&[])
}

/// [`fixture`] with projects `also_on_winter` after a and b on "Winter EP".
fn fixture_with(also_on_winter: &[u128]) -> Fixture {
    fixture_over(also_on_winter, FakeNotes::default(), FakeClock::default())
}

/// [`fixture_with`], its notes in `notes` and its time from `clock`.
fn fixture_over(also_on_winter: &[u128], notes: FakeNotes, clock: FakeClock) -> Fixture {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a Project", Category::InProgress, 300),
        found(2, "b Project", Category::InProgress, 200),
        found(3, "c Project", Category::Done, 100),
    ]);
    let journal = FakeStore::default();
    *journal.saved.borrow_mut() = Some(Journal::from_records(
        [
            (1, "/x"),
            (2, "/x"),
            (3, "/x"),
            (9, "/vault/__done/gone Project"),
        ]
        .map(|(n, path)| {
            (
                id(n),
                ProjectRecord::new(PathBuf::from(path), Seconds::new(3_600)),
            )
        }),
    ));
    let store = FakeLabelStore::default();
    let winter = {
        let mut labels = store.saved.borrow_mut();
        let winter = labels.create("Winter EP").unwrap();
        labels.create("Autumn").unwrap();
        for project in [1, 2].iter().chain(also_on_winter) {
            labels.assign(id(*project), Some(winter)).unwrap();
        }
        winter
    };
    let mut app = App::start(
        layout(),
        Adapters {
            labels: Box::new(store.clone()),
            notes: Box::new(notes),
            clock: Box::new(clock),
            ..adapters(scanner, journal)
        },
    )
    .unwrap();
    app.show_mode(Mode::Projects);
    Fixture { app, store, winter }
}

fn view(app: &App) -> ListView {
    app.view(&TimeZone::UTC)
}

fn labels_view(app: &App) -> LabelsView {
    view(app).labels.unwrap()
}

fn label_names(app: &App) -> Vec<String> {
    labels_view(app)
        .rows
        .into_iter()
        .map(|row| row.name)
        .collect()
}

fn track_names(app: &App) -> Vec<String> {
    let detail = labels_view(app).detail.unwrap();
    detail.tracks.into_iter().map(|track| track.name).collect()
}

/// The label of each project row, by name.
fn project_labels(app: &App) -> Vec<(String, String)> {
    view(app)
        .rows
        .into_iter()
        .map(|row| (row.name, row.label))
        .collect()
}

fn labels_mode() -> Fixture {
    let mut fixture = fixture();
    fixture.app.show_mode(Mode::Labels);
    fixture
}

#[test]
fn labels_mode_lists_labels_a_to_z_with_their_tracks_and_time() {
    let Fixture { app, .. } = labels_mode();
    let rows: Vec<_> = labels_view(&app)
        .rows
        .into_iter()
        .map(|row| (row.name, row.tracks, row.time_spent))
        .collect();
    assert_eq!(
        rows,
        [
            ("Autumn".to_owned(), "0".to_owned(), "00:00".to_owned()),
            ("Winter EP".to_owned(), "2".to_owned(), "02:00".to_owned()),
        ]
    );
    assert_eq!(
        labels_view(&app).footer,
        "Time Spent 2 h 0 min across 2 labels"
    );
}

#[test]
fn a_new_label_is_made_selected_and_saved() {
    let Fixture { mut app, store, .. } = labels_mode();
    app.start_new_label();
    app.edit_label_name("  Spring single ".to_owned());
    app.confirm_label_name();
    let shown = labels_view(&app);
    assert_eq!(shown.new_label, None);
    assert_eq!(shown.detail.unwrap().name, "Spring single");
    let saved: Vec<_> = store
        .saved
        .borrow()
        .iter()
        .map(|l| l.name().to_owned())
        .collect();
    assert_eq!(saved, ["Winter EP", "Autumn", "Spring single"]);
}

#[test]
fn a_name_that_cannot_be_used_keeps_the_field_open_until_edited() {
    let Fixture { mut app, store, .. } = labels_mode();
    app.start_new_label();
    app.edit_label_name("winter ep".to_owned());
    app.confirm_label_name();
    let field = labels_view(&app).new_label.unwrap();
    assert_eq!(
        field.problem.as_deref(),
        Some("there is a label \"Winter EP\" already")
    );
    app.edit_label_name("winter".to_owned());
    assert_eq!(labels_view(&app).new_label.unwrap().problem, None);
    assert_eq!(store.saves.get(), 0);
}

#[test]
fn a_new_label_the_filter_would_hide_clears_the_filter() {
    let Fixture { mut app, .. } = labels_mode();
    app.set_filter_text("win".to_owned());
    app.start_new_label();
    app.edit_label_name("Spring single".to_owned());
    app.confirm_label_name();
    assert_eq!(app.filter_text(), "");
    assert_eq!(label_names(&app), ["Autumn", "Spring single", "Winter EP"]);
}

#[test]
fn renaming_a_label_renames_it_in_the_project_list() {
    let Fixture {
        mut app, winter, ..
    } = labels_mode();
    app.select_label(winter);
    app.start_renaming_label();
    app.edit_label_name("Winter LP".to_owned());
    app.confirm_label_name();
    assert_eq!(label_names(&app), ["Autumn", "Winter LP"]);
    assert_eq!(
        project_labels(&app),
        [
            ("a".to_owned(), "Winter LP".to_owned()),
            ("b".to_owned(), "Winter LP".to_owned()),
            ("c".to_owned(), "—".to_owned())
        ]
    );
}

#[test]
fn renaming_to_the_same_name_closes_the_field_without_saving() {
    let Fixture {
        mut app,
        store,
        winter,
    } = labels_mode();
    app.select_label(winter);
    app.start_renaming_label();
    app.edit_label_name(" Winter EP".to_owned());
    app.confirm_label_name();
    assert_eq!(labels_view(&app).detail.unwrap().rename, None);
    assert_eq!(store.saves.get(), 0);
}

#[test]
fn delete_asks_first_and_then_only_takes_the_label_off_its_projects() {
    let Fixture {
        mut app,
        store,
        winter,
    } = labels_mode();
    app.select_label(winter);
    app.request_delete_label();
    assert_eq!(
        labels_view(&app).delete_question.as_deref(),
        Some("Delete Winter EP? Its 2 tracks stay, without a label.")
    );
    app.cancel_delete_label();
    assert_eq!(label_names(&app), ["Autumn", "Winter EP"]);
    app.request_delete_label();
    app.confirm_delete_label();
    let shown = labels_view(&app);
    assert_eq!((shown.delete_question, shown.detail), (None, None));
    assert_eq!(label_names(&app), ["Autumn"]);
    assert!(project_labels(&app).iter().all(|(_, label)| label == "—"));
    assert_eq!(view(&app).rows.len(), 3);
    assert_eq!(store.saved.borrow().get(winter), None);
}

#[test]
fn tracks_are_reordered_and_removed_on_the_selected_label() {
    let Fixture {
        mut app,
        store,
        winter,
    } = labels_mode();
    app.select_label(winter);
    app.move_in_label(id(2), Step::Up);
    assert_eq!(track_names(&app), ["b", "a"]);
    app.remove_from_label(id(2));
    assert_eq!(track_names(&app), ["a"]);
    assert_eq!(store.saved.borrow().get(winter).unwrap().tracks(), [id(1)]);
    assert_eq!(store.saves.get(), 2);
}

#[test]
fn the_tracklist_numbers_tracks_and_offers_only_moves_that_go_somewhere() {
    let Fixture {
        mut app, winter, ..
    } = labels_mode();
    app.select_label(winter);
    let detail = labels_view(&app).detail.unwrap();
    assert_eq!(detail.summary, "2 tracks · Duration — · Time Spent 02:00");
    let tracks: Vec<_> = detail
        .tracks
        .iter()
        .map(|t| (t.number, t.category, t.can_move_up, t.can_move_down))
        .collect();
    assert_eq!(
        tracks,
        [
            (1, "In progress", false, true),
            (2, "In progress", true, false)
        ]
    );
}

#[test]
fn a_track_not_found_shows_where_it_was_last_seen_and_cannot_be_shown() {
    // Projects that are not on disk: one the journal knows, one it does not.
    let Fixture {
        mut app, winter, ..
    } = fixture_with(&[9, 42]);
    app.show_mode(Mode::Labels);
    app.select_label(winter);
    let detail = labels_view(&app).detail.unwrap();
    let tracks: Vec<_> = detail
        .tracks
        .into_iter()
        .skip(2)
        .map(|t| (t.name, t.category, t.found))
        .collect();
    assert_eq!(
        tracks,
        [
            ("gone".to_owned(), "(not found)", false),
            ("Unknown project".to_owned(), "(not found)", false),
        ]
    );
    // The track not found still counts towards the label's time: 1 h each for a, b and gone.
    assert_eq!(detail.summary, "4 tracks · Duration — · Time Spent 03:00");
    app.show_project(id(9));
    assert_eq!(view(&app).mode(), Mode::Labels);
}

#[test]
fn showing_a_project_selects_it_in_projects_mode_and_unhides_it() {
    let Fixture { mut app, .. } = fixture();
    app.show_category(Some(Category::Done));
    app.set_filter_text("c".to_owned());
    app.show_mode(Mode::Labels);
    app.show_project(id(1));
    let shown = view(&app);
    assert_eq!(shown.mode(), Mode::Projects);
    assert_eq!(shown.detail.unwrap().name, "a");
    assert_eq!(app.filter_text(), "");
    assert!(shown.tabs[0].active, "the All tab");
    assert!(app.take_scroll_to_selection());
    assert!(!app.take_scroll_to_selection());
}

#[test]
fn showing_a_project_the_list_shows_keeps_its_filter() {
    let Fixture { mut app, .. } = fixture();
    app.set_filter_text("a".to_owned());
    app.show_mode(Mode::Labels);
    app.show_project(id(1));
    app.show_mode(Mode::Projects);
    assert_eq!(app.filter_text(), "a");
}

#[test]
fn each_mode_keeps_its_own_filter_text() {
    let Fixture { mut app, .. } = fixture();
    app.set_filter_text("a".to_owned());
    app.show_mode(Mode::Labels);
    assert_eq!(app.filter_text(), "");
    app.set_filter_text("win".to_owned());
    assert_eq!(label_names(&app), ["Winter EP"]);
    app.show_mode(Mode::Projects);
    assert_eq!(app.filter_text(), "a");
}

#[test]
fn arrows_walk_the_labels_as_shown() {
    let Fixture { mut app, .. } = labels_mode();
    let selected = |app: &App| labels_view(app).detail.map(|detail| detail.name);
    app.select_next();
    assert_eq!(selected(&app).as_deref(), Some("Autumn"));
    app.select_next();
    app.select_next();
    assert_eq!(selected(&app).as_deref(), Some("Winter EP"));
    app.select_previous();
    assert_eq!(selected(&app).as_deref(), Some("Autumn"));
}

#[test]
fn a_failed_save_stays_in_the_banner_until_a_later_save_succeeds() {
    let Fixture {
        mut app,
        store,
        winter,
    } = labels_mode();
    store.fail_saves.set(true);
    app.select_label(winter);
    app.remove_from_label(id(1));
    let failure = "cannot save labels /app/labels.json: disk full";
    assert_eq!(view(&app).problems, [failure]);
    app.refresh();
    assert_eq!(view(&app).problems, [failure]);
    store.fail_saves.set(false);
    app.refresh();
    assert_eq!(view(&app).problems, Vec::<String>::new());
    assert_eq!(store.saved.borrow().get(winter).unwrap().tracks(), [id(2)]);
}

#[test]
fn quitting_saves_labels_a_failed_save_left_unsaved() {
    let Fixture {
        mut app,
        store,
        winter,
    } = labels_mode();
    store.fail_saves.set(true);
    app.select_label(winter);
    app.remove_from_label(id(1));
    store.fail_saves.set(false);
    app.quit();
    assert_eq!(store.saved.borrow().get(winter).unwrap().tracks(), [id(2)]);
}

#[test]
fn edit_preview_in_labels_mode_leaves_the_hidden_project_note_alone() {
    let Fixture {
        mut app, winter, ..
    } = fixture();
    app.select("/vault/__in_progress/a Project".into());
    let before = view(&app).detail.unwrap().note.body;
    app.show_mode(Mode::Labels);
    app.switch_note_mode();
    app.select_label(winter);
    app.switch_note_mode();
    app.show_mode(Mode::Projects);
    assert_eq!(view(&app).detail.unwrap().note.body, before);
}

#[test]
fn a_close_waits_while_labels_are_unsaved() {
    let Fixture {
        mut app,
        store,
        winter,
    } = labels_mode();
    store.fail_saves.set(true);
    app.select_label(winter);
    app.remove_from_label(id(1));
    assert!(!app.can_quit());
    store.fail_saves.set(false);
    app.save_labels();
    assert!(app.can_quit());
}

mod notes;
mod picker;
