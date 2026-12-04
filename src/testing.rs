//! Test fixtures shared by the controller and UI tests: fake adapters and a sample vault.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};

use crate::ableton::LiveProbe;
use crate::app::Adapters;
use crate::audio::{AudioPlayer, PlayError};
use crate::clock::Clock;
use crate::desktop::{Launcher, OpenError};
use crate::domain::bounce::{Bounce, bounce_version, default_patterns};
use crate::domain::category::{Category, Layout};
use crate::domain::ids::ProjectId;
use crate::domain::journal::Journal;
use crate::domain::live::LiveStatus;
use crate::domain::project::{ScannedProject, SetFile};
use crate::store::config::ConfigFile;
use crate::store::config_file::{ConfigError, ConfigStore, FolderError, Loaded};
use crate::store::journal_file::{JournalStore, StoreError};
use crate::store::notes::{NOTE_FILE, NoteError, NoteStore};
use crate::vault::{FolderMover, MoveError, ProjectScanner, Scan, ScanProblem};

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
        player: Box::new(FakePlayer::default()),
        live: Box::new(FakeLive::default()),
        mover: Box::new(FakeMover::default()),
        config: Box::new(FakeConfigStore::over_vault()),
    }
}

/// Moves projects in `vault` (a fake scanner's results) and their notes, as a rename on disk would;
/// refuses a destination where the vault has a project, and can be told to fail.
#[derive(Clone, Default)]
pub struct FakeMover {
    pub vault: FakeScanner,
    pub notes: FakeNotes,
    /// Each move: from, to.
    pub moves: Rc<RefCell<Vec<(PathBuf, PathBuf)>>>,
    pub fail: Rc<Cell<bool>>,
}

impl FolderMover for FakeMover {
    fn move_folder(&self, from: &Path, to: &Path) -> Result<(), MoveError> {
        if self.fail.get() {
            return Err(MoveError::Io {
                action: "cannot move it to",
                path: to.to_owned(),
                source: std::io::Error::other("disk ejected"),
            });
        }
        let mut projects = self.vault.0.borrow_mut();
        if projects.iter().any(|project| project.path == to) {
            return Err(MoveError::Exists(to.to_owned()));
        }
        for project in projects.iter_mut().filter(|project| project.path == from) {
            project.path = to.to_owned();
            project.folder_name = to.file_name().unwrap().to_string_lossy().into_owned();
            project.category = match to.parent().unwrap().file_name().unwrap().to_str() {
                Some("__done") => Category::Done,
                Some("__released") => Category::Released,
                _ => Category::InProgress,
            };
        }
        self.notes
            .move_folder(&from.to_string_lossy(), &to.to_string_lossy());
        self.moves
            .borrow_mut()
            .push((from.to_owned(), to.to_owned()));
        Ok(())
    }
}

/// Says what the test sets; counts how often it was asked.
#[derive(Clone, Default)]
pub struct FakeLive {
    pub status: Rc<RefCell<LiveStatus>>,
    pub checks: Rc<Cell<usize>>,
}

impl LiveProbe for FakeLive {
    fn status(&mut self) -> LiveStatus {
        self.checks.set(self.checks.get() + 1);
        self.status.borrow().clone()
    }
}

/// Records what it was asked to play and follows the [`AudioPlayer`] contract; the test sets the
/// position, the end, failures and a lost device.
#[derive(Clone, Default)]
pub struct FakePlayer {
    /// Each play: the file and where it started.
    pub plays: Rc<RefCell<Vec<(PathBuf, Duration)>>>,
    /// Something plays (started and not stopped, ended or lost).
    pub playing: Rc<Cell<bool>>,
    pub position: Rc<Cell<Duration>>,
    pub finished: Rc<Cell<bool>>,
    /// The length every file reports.
    pub duration: Rc<Cell<Option<Duration>>>,
    /// While set, every play fails as if the file were gone.
    pub fail: Rc<Cell<bool>>,
    /// The output device fails: reported once by `take_error`.
    pub lose_device: Rc<Cell<bool>>,
}

impl AudioPlayer for FakePlayer {
    fn play(&mut self, path: &Path, from: Duration) -> Result<Option<Duration>, PlayError> {
        if self.fail.get() {
            return Err(PlayError::File {
                path: path.to_owned(),
                source: std::io::Error::from(std::io::ErrorKind::NotFound),
            });
        }
        self.plays.borrow_mut().push((path.to_owned(), from));
        self.position.set(from);
        self.finished.set(false);
        self.playing.set(true);
        Ok(self.duration.get())
    }

    fn stop(&mut self) {
        self.playing.set(false);
        self.finished.set(true);
    }

    fn position(&self) -> Duration {
        self.position.get()
    }

    fn finished(&self) -> bool {
        self.finished.get()
    }

    fn take_error(&mut self) -> Option<PlayError> {
        if !self.lose_device.replace(false) {
            return None;
        }
        self.stop();
        Some(PlayError::DeviceLost {
            reason: "device no longer available".to_owned(),
        })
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

/// The config file and the folders that exist, in memory. Home is `/Users/me`.
#[derive(Debug, Clone, Default)]
pub struct FakeConfigStore {
    /// The config file; `None` until saved.
    pub file: Rc<RefCell<Option<ConfigFile>>>,
    /// Folders that exist.
    pub folders: Rc<RefCell<std::collections::BTreeSet<PathBuf>>>,
    /// Every save, in order.
    pub saves: Rc<Cell<usize>>,
    /// The next save or folder creation fails.
    pub fail_next: Rc<Cell<bool>>,
}

impl FakeConfigStore {
    /// The config of [`layout`]: `/vault` with one folder per category, all there.
    pub fn over_vault() -> Self {
        let store = Self::default();
        let mut file = ConfigFile::default();
        "/vault".clone_into(&mut file.vault_root);
        *store.file.borrow_mut() = Some(file);
        store.folders.borrow_mut().extend(
            ["__in_progress", "__done", "__released"].map(|name| Path::new("/vault").join(name)),
        );
        store
    }

    fn fail(&self) -> Option<std::io::Error> {
        self.fail_next
            .replace(false)
            .then(|| std::io::Error::other("disk full"))
    }
}

impl ConfigStore for FakeConfigStore {
    fn home(&self) -> &Path {
        Path::new("/Users/me")
    }

    fn read(&self) -> Loaded {
        let Some(file) = self.file.borrow().clone() else {
            return Loaded::Missing;
        };
        let path = PathBuf::from("/app/config.json");
        let config = match file.validate(self.home()) {
            Ok(config) => config,
            Err(source) => {
                return Loaded::Unusable {
                    file,
                    problem: ConfigError::Invalid { path, source },
                };
            }
        };
        // As the real adapter: the first missing stage folder is named.
        match self.missing_folders(&config.layout) {
            Ok(missing) => match missing.into_iter().next() {
                None => Loaded::Ready { file, config },
                Some(folder) => Loaded::Unusable {
                    problem: ConfigError::NotAFolder { path, folder },
                    file,
                },
            },
            Err(FolderError { folder, source }) => Loaded::Unusable {
                problem: ConfigError::FolderUnreadable {
                    path,
                    folder,
                    source,
                },
                file,
            },
        }
    }

    fn missing_folders(&self, layout: &Layout) -> Result<Vec<PathBuf>, FolderError> {
        let folders = self.folders.borrow();
        Ok(layout
            .stage_paths()
            .map(|(_, folder)| folder)
            .filter(|folder| !folders.contains(folder))
            .collect())
    }

    fn create_folders(&self, folders: &[PathBuf]) -> Result<(), FolderError> {
        if let (Some(source), Some(folder)) = (self.fail(), folders.first()) {
            return Err(FolderError {
                folder: folder.clone(),
                source,
            });
        }
        self.folders.borrow_mut().extend(folders.iter().cloned());
        Ok(())
    }

    fn save(&self, file: &ConfigFile) -> Result<(), ConfigError> {
        if let Some(source) = self.fail() {
            return Err(ConfigError::Write {
                path: "/app/config.json".into(),
                source,
            });
        }
        *self.file.borrow_mut() = Some(file.clone());
        self.saves.set(self.saves.get() + 1);
        Ok(())
    }
}
