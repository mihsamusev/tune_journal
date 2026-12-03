//! Test fixtures shared by the controller and UI tests: fake adapters and a sample vault.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jiff::{SignedDuration, Timestamp};

use crate::app::Adapters;
use crate::clock::Clock;
use crate::desktop::{Launcher, OpenError};
use crate::domain::bounce::{Bounce, bounce_version, default_patterns};
use crate::domain::category::{Category, Layout};
use crate::domain::ids::ProjectId;
use crate::domain::journal::Journal;
use crate::domain::project::{ScannedProject, SetFile};
use crate::store::journal_file::{JournalStore, StoreError};
use crate::store::notes::{NOTE_FILE, NoteError, NoteStore};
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
        sets: vec![SetFile {
            file_name: format!("{}.als", folder.trim_end_matches(" Project")),
            modified: Some(Timestamp::from_second(edited).unwrap()),
        }],
        bounces: Vec::new(),
    }
}

/// Like [`found`] but with no set modification time.
pub fn undated(n: u128, folder: &str, category: Category) -> ScannedProject {
    let mut project = found(n, folder, category, 0);
    for set in &mut project.sets {
        set.modified = None;
    }
    project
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

/// Notes in memory, keyed by project folder. Reads and writes can be made to fail.
#[derive(Clone, Default)]
pub struct FakeNotes {
    pub files: Rc<RefCell<BTreeMap<PathBuf, String>>>,
    pub writes: Rc<Cell<usize>>,
    pub fail_reads: Rc<Cell<bool>>,
    pub fail_writes: Rc<Cell<bool>>,
    /// Folders that no longer exist: reads find no note, writes fail (like `FsNotes`).
    pub gone: Rc<RefCell<Vec<PathBuf>>>,
}

impl FakeNotes {
    /// The note of `folder` as a file, as another editor would leave it.
    pub fn put(&self, folder: &str, text: &str) {
        self.files
            .borrow_mut()
            .insert(folder.into(), text.to_owned());
    }

    /// The project folder moved, with its note file.
    pub fn move_folder(&self, from: &str, to: &str) {
        let note = self.files.borrow_mut().remove(Path::new(from));
        if let Some(note) = note {
            self.files.borrow_mut().insert(to.into(), note);
        }
        self.gone.borrow_mut().push(from.into());
    }

    pub fn get(&self, folder: &str) -> Option<String> {
        self.files.borrow().get(Path::new(folder)).cloned()
    }
}

impl NoteStore for FakeNotes {
    fn read(&self, folder: &Path) -> Result<Option<String>, NoteError> {
        if self.fail_reads.get() {
            return Err(NoteError::Read {
                path: folder.join(NOTE_FILE),
                source: std::io::Error::other("not UTF-8"),
            });
        }
        Ok(self.files.borrow().get(folder).cloned())
    }

    fn write(&self, folder: &Path, text: &str) -> Result<(), NoteError> {
        if self.fail_writes.get() || self.gone.borrow().iter().any(|gone| gone == folder) {
            return Err(NoteError::Write {
                path: folder.join(NOTE_FILE),
                source: std::io::Error::other("folder is gone"),
            });
        }
        self.files
            .borrow_mut()
            .insert(folder.to_owned(), text.to_owned());
        self.writes.set(self.writes.get() + 1);
        Ok(())
    }
}

/// A clock that only moves when the test says so.
#[derive(Clone)]
pub struct FakeClock(pub Rc<Cell<Timestamp>>);

impl Default for FakeClock {
    fn default() -> Self {
        Self(Rc::new(Cell::new(
            Timestamp::from_second(1_764_770_520).unwrap(),
        )))
    }
}

impl FakeClock {
    pub fn advance_millis(&self, millis: i64) {
        self.0
            .set(self.0.get() + SignedDuration::from_millis(millis));
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        self.0.get()
    }
}

/// Fake adapters around `scanner` and `store`, with no notes and a stopped clock.
pub fn adapters(scanner: impl ProjectScanner + 'static, store: FakeStore) -> Adapters {
    Adapters {
        scanner: Box::new(scanner),
        store: Box::new(store),
        notes: Box::new(FakeNotes::default()),
        clock: Box::new(FakeClock::default()),
        launcher: Box::new(FakeLauncher::default()),
    }
}

/// Records the folders it was asked to open; can be told the folder is gone.
#[derive(Clone, Default)]
pub struct FakeLauncher {
    pub opened: Rc<RefCell<Vec<PathBuf>>>,
    pub fail: Rc<Cell<bool>>,
}

impl Launcher for FakeLauncher {
    fn open(&self, path: &Path) -> Result<(), OpenError> {
        if self.fail.get() {
            return Err(OpenError {
                path: path.to_owned(),
                source: std::io::Error::other("open exited with exit status: 1"),
            });
        }
        self.opened.borrow_mut().push(path.to_owned());
        Ok(())
    }
}

/// `project` with these extra sets (modified `edited`) and bounces (undated, versions read with the
/// default patterns), as a real folder would hold them.
pub fn with_files(
    mut project: ScannedProject,
    sets: &[(&str, i64)],
    bounces: &[&str],
) -> ScannedProject {
    project
        .sets
        .extend(sets.iter().map(|(file_name, edited)| SetFile {
            file_name: (*file_name).to_owned(),
            modified: Some(Timestamp::from_second(*edited).unwrap()),
        }));
    let patterns = default_patterns();
    project
        .bounces
        .extend(bounces.iter().map(|file_name| Bounce {
            file_name: (*file_name).to_owned(),
            version: bounce_version(&patterns, file_name).unwrap(),
            modified: None,
        }));
    project
}
