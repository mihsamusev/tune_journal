//! Controller tests with fake scanner and store.

use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;

use super::*;
use crate::domain::ids::Seconds;
use crate::domain::journal::ProjectRecord;
use crate::store::legacy::LegacyError;
use crate::testing::{
    FakeLauncher, FakeScanner, FakeStore, UnreadableFolder, adapters, found, id, layout, undated,
    with_files,
};

fn legacy(n: u128, path: &str, seconds: u64) -> Journal {
    Journal::from_records([(
        id(n),
        ProjectRecord {
            last_path: PathBuf::from(path),
            imported_seconds: Seconds::new(seconds),
        },
    )])
}

fn start(scanner: &FakeScanner, store: &FakeStore, import: Option<Journal>) -> App {
    App::start(layout(), adapters(scanner.clone(), store.clone()), || {
        Ok(import)
    })
    .unwrap()
}

#[test]
fn import_is_skipped_once_a_journal_exists() {
    let store = FakeStore::default();
    store.save(&Journal::empty()).unwrap();
    let app = App::start(layout(), adapters(FakeScanner::default(), store), || {
        panic!("import must not run when a journal exists")
    })
    .unwrap();
    assert_eq!(app.view(&TimeZone::UTC).rows, []);
}

#[test]
fn refresh_saves_only_when_a_project_appeared_or_moved() {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a", Category::InProgress, 100));
    let store = FakeStore::default();
    let mut app = start(&scanner, &store, None);
    let saves_after_start = *store.saves.borrow();

    app.refresh();
    assert_eq!(*store.saves.borrow(), saves_after_start);

    *scanner.0.borrow_mut() = vec![found(1, "a", Category::Released, 100)];
    app.refresh();
    assert_eq!(*store.saves.borrow(), saves_after_start + 1);
    assert_eq!(app.view(&TimeZone::UTC).rows[0].category, "Released");
}

#[test]
fn scan_problems_are_shown_and_the_app_still_starts() {
    let app = App::start(
        layout(),
        adapters(
            UnreadableFolder {
                inner: FakeScanner::default(),
                folder: "/vault/__done".into(),
            },
            FakeStore::default(),
        ),
        || Ok(None),
    )
    .unwrap();
    assert_eq!(
        app.view(&TimeZone::UTC).problems,
        ["cannot read stage folder /vault/__done: permission denied"]
    );
}

#[test]
fn failed_save_is_shown_and_retried_on_next_refresh() {
    let scanner = FakeScanner::default();
    let store = FakeStore::default();
    let mut app = start(&scanner, &store, None);
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a", Category::InProgress, 100));
    store.fail_next_save.set(true);

    app.refresh();
    assert_eq!(
        app.view(&TimeZone::UTC).problems,
        ["cannot save journal /app/journal.json: disk full"]
    );

    app.refresh();
    assert_eq!(app.view(&TimeZone::UTC).problems, Vec::<String>::new());
    let saved = store.saved.borrow().clone().unwrap();
    assert_eq!(
        saved.record(id(1)).unwrap().last_path,
        Path::new("/vault/__in_progress/a")
    );
}

#[test]
fn duplicated_ids_are_not_recorded_so_refresh_does_not_rewrite_the_journal() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a", Category::InProgress, 100),
        found(1, "a copy", Category::InProgress, 100),
    ]);
    let store = FakeStore::default();
    let mut app = start(&scanner, &store, None);
    let saves = *store.saves.borrow();
    app.refresh();
    assert_eq!(*store.saves.borrow(), saves);
    assert_eq!(store.saved.borrow().clone().unwrap().record(id(1)), None);
}

#[test]
fn only_the_clicked_copy_of_a_duplicated_project_is_selected() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a", Category::InProgress, 200),
        found(1, "a copy", Category::InProgress, 100),
    ]);
    let mut app = start(&scanner, &FakeStore::default(), None);
    app.select("/vault/__in_progress/a copy".into());
    let view = app.view(&TimeZone::UTC);
    let selected: Vec<_> = view.rows.iter().map(|row| row.selected).collect();
    assert_eq!(selected, [false, true]);
    assert_eq!(
        view.detail.map(|detail| detail.name),
        Some("a copy".to_owned())
    );
}

#[test]
fn unreadable_journal_stops_startup_without_saving() {
    let store = FakeStore::default();
    store.fail_load.set(true);
    let result = App::start(
        layout(),
        adapters(FakeScanner::default(), store.clone()),
        || Ok(Some(legacy(1, "/old/a", 600))),
    );
    assert!(matches!(result, Err(StartError::Store(_))));
    assert_eq!(*store.saves.borrow(), 0);
}

#[test]
fn failed_import_stops_startup_without_saving() {
    let store = FakeStore::default();
    let result = App::start(
        layout(),
        adapters(FakeScanner::default(), store.clone()),
        || {
            Err(LegacyError::Read {
                path: "/old/store.json".into(),
                source: std::io::Error::other("denied"),
            })
        },
    );
    assert!(matches!(result, Err(StartError::Legacy(_))));
    assert_eq!(*store.saves.borrow(), 0);
}

#[test]
fn first_run_saves_the_import_even_when_nothing_on_disk_changed() {
    let imported = legacy(7, "/vault/old/gone Project", 600);
    let store = FakeStore::default();
    start(&FakeScanner::default(), &store, Some(imported.clone()));
    assert_eq!(*store.saved.borrow(), Some(imported));
    assert_eq!(*store.saves.borrow(), 1);
}

#[test]
fn imported_time_is_shown_for_a_project_found_on_disk() {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a Project", Category::InProgress, 100));
    let app = start(
        &scanner,
        &FakeStore::default(),
        Some(legacy(1, "/old/a Project", 3_600)),
    );
    assert_eq!(app.view(&TimeZone::UTC).rows[0].time_spent, "01:00");
}

#[test]
fn tab_counts_stay_totals_while_a_category_is_shown() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a", Category::InProgress, 300),
        found(2, "b", Category::InProgress, 200),
        found(3, "c", Category::Released, 100),
    ]);
    let mut app = start(&scanner, &FakeStore::default(), None);
    app.show_category(Some(Category::InProgress));
    let view = app.view(&TimeZone::UTC);
    let labels: Vec<_> = view
        .tabs
        .iter()
        .map(|tab| (tab.label.as_str(), tab.active))
        .collect();
    assert_eq!(
        labels,
        [
            ("All 3", false),
            ("In progress 2", true),
            ("Done 0", false),
            ("Released 1", false)
        ]
    );
}

#[test]
fn a_project_that_disappears_is_not_reselected_when_it_comes_back() {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a", Category::InProgress, 100));
    let mut app = start(&scanner, &FakeStore::default(), None);
    app.select("/vault/__in_progress/a".into());
    let gone = std::mem::take(&mut *scanner.0.borrow_mut());
    app.refresh();
    *scanner.0.borrow_mut() = gone;
    app.refresh();
    assert_eq!(app.view(&TimeZone::UTC).detail, None);
}

/// The view model for a vault with the formatting edge cases: an undated project, copied folders
/// that share time, and the "All" tab.
#[test]
fn view_snapshot() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        with_files(
            found(1, "orc clouds Project", Category::InProgress, 1_764_770_520),
            &[("orc clouds old.als", 1_700_000_000)],
            &["orc clouds v5.mp3", "mixanite - orc clouds (wip v4).mp3"],
        ),
        found(2, "summoner", Category::Released, 1_762_853_400),
        found(2, "summoner copy", Category::Released, 1_700_000_000),
        undated(3, "no date Project", Category::Done),
    ]);
    let journal = Journal::from_records([
        (
            id(1),
            ProjectRecord {
                last_path: "/x".into(),
                imported_seconds: Seconds::new(45_600),
            },
        ),
        (
            id(2),
            ProjectRecord {
                last_path: "/y".into(),
                imported_seconds: Seconds::new(3_600),
            },
        ),
    ]);
    let mut app = start(&scanner, &FakeStore::default(), Some(journal));
    app.select("/vault/__in_progress/orc clouds Project".into());
    insta::assert_debug_snapshot!(app.view(&TimeZone::UTC));
}

#[test]
fn footer_summarises_only_the_visible_rows() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a", Category::InProgress, 300),
        found(2, "b", Category::Released, 100),
    ]);
    let mut app = start(
        &scanner,
        &FakeStore::default(),
        Some(legacy(2, "/old/b", 600)),
    );
    app.show_category(Some(Category::Released));
    assert_eq!(
        app.view(&TimeZone::UTC).footer,
        "Time Spent 0 h 10 min across 1 project"
    );
}

/// The app over two projects with a recording launcher.
fn app_with_launcher(launcher: &FakeLauncher) -> App {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a Project", Category::InProgress, 0),
        found(2, "b Project", Category::Done, 0),
    ]);
    let adapters = Adapters {
        launcher: Box::new(launcher.clone()),
        ..adapters(scanner, FakeStore::default())
    };
    App::start(layout(), adapters, || Ok(None)).unwrap()
}

#[test]
fn open_folder_opens_the_selected_projects_folder() {
    let launcher = FakeLauncher::default();
    let mut app = app_with_launcher(&launcher);
    app.open_selected_folder();
    assert_eq!(launcher.opened.borrow().len(), 0, "nothing selected");
    app.select("/vault/__done/b Project".into());
    app.open_selected_folder();
    assert_eq!(
        *launcher.opened.borrow(),
        [PathBuf::from("/vault/__done/b Project")]
    );
}

#[test]
fn a_folder_that_cannot_be_opened_is_reported() {
    let launcher = FakeLauncher::default();
    launcher.fail.set(true);
    let mut app = app_with_launcher(&launcher);
    app.select("/vault/__done/b Project".into());
    app.open_selected_folder();
    assert_eq!(
        app.view(&TimeZone::UTC).problems,
        ["cannot open /vault/__done/b Project: open exited with exit status: 1"]
    );
}
