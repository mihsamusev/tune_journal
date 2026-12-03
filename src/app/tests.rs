//! Controller tests with fake scanner and store.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::*;
use crate::domain::ids::{ProjectId, Seconds};
use crate::domain::journal::ProjectRecord;
use crate::domain::project::ScannedProject;
use crate::vault::{Scan, ScanProblem};

fn id(n: u128) -> ProjectId {
    ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
}

fn layout() -> Layout {
    Layout::new(
        "/vault".into(),
        &[
            (Category::InProgress, vec!["__in_progress".into()]),
            (Category::Done, vec!["__done".into()]),
            (Category::Released, vec!["__released".into()]),
        ],
    )
    .unwrap()
}

fn found(n: u128, folder: &str, category: Category, edited: i64) -> ScannedProject {
    let stage = match category {
        Category::InProgress => "__in_progress",
        Category::Done => "__done",
        Category::Released => "__released",
    };
    ScannedProject {
        id: id(n),
        folder_name: folder.to_owned(),
        path: Path::new("/vault").join(stage).join(folder),
        category,
        last_edited: Some(Timestamp::from_second(edited).unwrap()),
    }
}

/// A scanner whose results the test can change between refreshes.
#[derive(Clone, Default)]
struct FakeScanner(Rc<RefCell<Vec<ScannedProject>>>);

impl ProjectScanner for FakeScanner {
    fn scan(&self, _layout: &Layout) -> Scan {
        Scan {
            projects: self.0.borrow().clone(),
            problems: Vec::new(),
        }
    }
}

struct BrokenScanner;

impl ProjectScanner for BrokenScanner {
    fn scan(&self, _layout: &Layout) -> Scan {
        Scan {
            projects: Vec::new(),
            problems: vec![ScanProblem::Io {
                action: "cannot read stage folder",
                path: "/vault/__done".into(),
                source: std::io::Error::other("permission denied"),
            }],
        }
    }
}

/// An in-memory store that counts saves and can be told to fail the next one.
#[derive(Clone, Default)]
struct FakeStore {
    saved: Rc<RefCell<Option<Journal>>>,
    saves: Rc<RefCell<usize>>,
    fail_next_save: Rc<Cell<bool>>,
}

impl JournalStore for FakeStore {
    fn load(&self) -> Result<Option<Journal>, StoreError> {
        Ok(self.saved.borrow().clone())
    }

    fn save(&self, journal: &Journal) -> Result<(), StoreError> {
        if self.fail_next_save.replace(false) {
            return Err(StoreError::Write {
                path: "/app/journal.json".into(),
                source: std::io::Error::other("disk full"),
            });
        }
        *self.saved.borrow_mut() = Some(journal.clone());
        *self.saves.borrow_mut() += 1;
        Ok(())
    }
}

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
    App::start(
        layout(),
        Box::new(scanner.clone()),
        Box::new(store.clone()),
        || Ok(import),
    )
    .unwrap()
}

fn row_names(app: &App) -> Vec<String> {
    app.view(&TimeZone::UTC)
        .rows
        .into_iter()
        .map(|row| row.name)
        .collect()
}

#[test]
fn first_run_imports_legacy_time_and_saves_the_journal() {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a Project", Category::InProgress, 100));
    let store = FakeStore::default();
    let app = start(
        &scanner,
        &store,
        Some(legacy(1, "/vault/old/a Project", 3_600)),
    );
    assert_eq!(app.view(&TimeZone::UTC).rows[0].time_spent, "01:00");
    let saved = store.saved.borrow().clone().unwrap();
    assert_eq!(
        saved.record(id(1)).unwrap().last_path,
        Path::new("/vault/__in_progress/a Project")
    );
}

#[test]
fn import_is_skipped_once_a_journal_exists() {
    let store = FakeStore::default();
    store.save(&Journal::empty()).unwrap();
    let app = App::start(
        layout(),
        Box::new(FakeScanner::default()),
        Box::new(store),
        || panic!("import must not run when a journal exists"),
    )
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
fn tabs_count_each_category_and_filter_the_rows() {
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
    assert_eq!(row_names(&app), ["a", "b"]);
}

#[test]
fn selection_is_dropped_when_the_project_disappears() {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a", Category::InProgress, 100));
    let mut app = start(&scanner, &FakeStore::default(), None);
    app.select("/vault/__in_progress/a".into());
    assert_eq!(
        app.view(&TimeZone::UTC).detail.map(|d| d.name),
        Some("a".to_owned())
    );
    scanner.0.borrow_mut().clear();
    app.refresh();
    assert_eq!(app.view(&TimeZone::UTC).detail, None);
}

#[test]
fn scan_problems_are_shown_and_the_app_still_starts() {
    let app = App::start(
        layout(),
        Box::new(BrokenScanner),
        Box::new(FakeStore::default()),
        || Ok(None),
    )
    .unwrap();
    assert_eq!(
        app.view(&TimeZone::UTC).problems,
        ["cannot read stage folder /vault/__done: permission denied"]
    );
}

#[test]
fn view_snapshot() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "orc clouds Project", Category::InProgress, 1_764_770_520),
        found(2, "summoner", Category::Released, 1_762_853_400),
        found(2, "summoner copy", Category::Released, 1_700_000_000),
    ]);
    let mut app = start(
        &scanner,
        &FakeStore::default(),
        Some(legacy(1, "/x", 45_600)),
    );
    app.select("/vault/__in_progress/orc clouds Project".into());
    insta::assert_debug_snapshot!(app.view(&TimeZone::UTC));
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
