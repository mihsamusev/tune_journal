//! Test fixtures shared by the controller and UI tests: fake adapters and a sample vault.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jiff::Timestamp;

use crate::domain::category::{Category, Layout};
use crate::domain::ids::ProjectId;
use crate::domain::journal::Journal;
use crate::domain::project::ScannedProject;
use crate::store::journal_file::{JournalStore, StoreError};
use crate::vault::{ProjectScanner, Scan, ScanProblem};

pub fn id(n: u128) -> ProjectId {
    ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
}

pub fn layout() -> Layout {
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

pub fn found(n: u128, folder: &str, category: Category, edited: i64) -> ScannedProject {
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

/// Like [`found`] but with no set modification time.
pub fn undated(n: u128, folder: &str, category: Category) -> ScannedProject {
    ScannedProject {
        last_edited: None,
        ..found(n, folder, category, 0)
    }
}

/// A scanner whose results the test can change between refreshes.
#[derive(Clone, Default)]
pub struct FakeScanner(pub Rc<RefCell<Vec<ScannedProject>>>);

impl ProjectScanner for FakeScanner {
    fn scan(&self, _layout: &Layout) -> Scan {
        Scan {
            projects: self.0.borrow().clone(),
            problems: Vec::new(),
        }
    }
}

/// A scanner that finds what `inner` finds and also reports `folder` as unreadable.
#[derive(Clone)]
pub struct UnreadableFolder {
    pub inner: FakeScanner,
    pub folder: PathBuf,
}

impl ProjectScanner for UnreadableFolder {
    fn scan(&self, layout: &Layout) -> Scan {
        let mut scan = self.inner.scan(layout);
        scan.problems.push(ScanProblem::Io {
            action: "cannot read stage folder",
            path: self.folder.clone(),
            source: std::io::Error::other("permission denied"),
        });
        scan
    }
}

/// An in-memory store that counts saves and can be told to fail loading or the next save.
#[derive(Clone, Default)]
pub struct FakeStore {
    pub saved: Rc<RefCell<Option<Journal>>>,
    pub saves: Rc<RefCell<usize>>,
    pub fail_load: Rc<Cell<bool>>,
    pub fail_next_save: Rc<Cell<bool>>,
}

impl JournalStore for FakeStore {
    fn load(&self) -> Result<Option<Journal>, StoreError> {
        if self.fail_load.get() {
            return Err(StoreError::Read {
                path: "/app/journal.json".into(),
                source: std::io::Error::other("corrupt disk"),
            });
        }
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
