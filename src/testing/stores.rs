//! In-memory stores: the journal, notes, labels and the config.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::domain::category::Layout;
use crate::domain::duration::DurationCache;
use crate::domain::ids::LabelId;
use crate::domain::journal::Journal;
use crate::domain::labels::Labels;
use crate::domain::note::NoteOwner;
use crate::store::config::ConfigFile;
use crate::store::config_file::{ConfigError, ConfigStore, FolderError, Loaded};
use crate::store::durations_file::{DurationStore, DurationStoreError};
use crate::store::journal_file::{JournalStore, StoreError};
use crate::store::labels_file::{LabelStore, LabelStoreError};
use crate::store::notes::{NOTE_FILE, NoteError, NoteStore};

/// An in-memory store that counts saves and can be told to fail loading or the next save.
#[derive(Debug, Clone, Default)]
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
#[derive(Debug, Clone, Default)]
pub struct FakeNotes {
    pub files: Rc<RefCell<BTreeMap<NoteOwner, String>>>,
    pub writes: Rc<Cell<usize>>,
    pub fail_reads: Rc<Cell<bool>>,
    pub fail_writes: Rc<Cell<bool>>,
    /// Folders that no longer exist: reads find no note, writes fail (like `FsNotes`).
    pub gone: Rc<RefCell<Vec<PathBuf>>>,
}

fn project(folder: &str) -> NoteOwner {
    NoteOwner::Project(folder.into())
}

impl FakeNotes {
    /// The note of `folder` as a file, as another editor would leave it.
    pub fn put(&self, folder: &str, text: &str) {
        self.files
            .borrow_mut()
            .insert(project(folder), text.to_owned());
    }

    /// The project folder moved, with its note file.
    pub fn move_folder(&self, from: &str, to: &str) {
        let note = self.files.borrow_mut().remove(&project(from));
        if let Some(note) = note {
            self.files.borrow_mut().insert(project(to), note);
        }
        self.gone.borrow_mut().push(from.into());
    }

    pub fn get(&self, folder: &str) -> Option<String> {
        self.files.borrow().get(&project(folder)).cloned()
    }

    /// The note of label `id`, as a file.
    pub fn label(&self, id: LabelId) -> Option<String> {
        self.files.borrow().get(&NoteOwner::Label(id)).cloned()
    }

    /// The note of label `id` as another editor would leave it.
    pub fn put_label(&self, id: LabelId, text: &str) {
        self.files
            .borrow_mut()
            .insert(NoteOwner::Label(id), text.to_owned());
    }

    fn path(owner: &NoteOwner) -> PathBuf {
        match owner {
            NoteOwner::Project(folder) => folder.join(NOTE_FILE),
            NoteOwner::Label(id) => PathBuf::from(format!("/app/label_notes/{id}.md")),
        }
    }
}

impl NoteStore for FakeNotes {
    fn read(&self, owner: &NoteOwner) -> Result<Option<String>, NoteError> {
        if self.fail_reads.get() {
            return Err(NoteError::Read {
                path: Self::path(owner),
                source: std::io::Error::other("not UTF-8"),
            });
        }
        Ok(self.files.borrow().get(owner).cloned())
    }

    fn write(&self, owner: &NoteOwner, text: &str) -> Result<(), NoteError> {
        let gone = matches!(owner, NoteOwner::Project(folder)
            if self.gone.borrow().iter().any(|gone| gone == folder));
        if self.fail_writes.get() || gone {
            return Err(NoteError::Write {
                path: Self::path(owner),
                source: std::io::Error::other("folder is gone"),
            });
        }
        self.files
            .borrow_mut()
            .insert(owner.clone(), text.to_owned());
        self.writes.set(self.writes.get() + 1);
        Ok(())
    }

    fn delete(&self, owner: &NoteOwner) -> Result<(), NoteError> {
        if self.fail_writes.get() {
            return Err(NoteError::Delete {
                path: Self::path(owner),
                source: std::io::Error::other("no permission"),
            });
        }
        self.files.borrow_mut().remove(owner);
        Ok(())
    }
}

/// Labels in memory; counts saves and can be told to fail loading or saving.
#[derive(Debug, Clone, Default)]
pub struct FakeLabelStore {
    pub saved: Rc<RefCell<Labels>>,
    pub saves: Rc<Cell<usize>>,
    pub fail_load: Rc<Cell<bool>>,
    /// Every save fails while this is set.
    pub fail_saves: Rc<Cell<bool>>,
}

impl LabelStore for FakeLabelStore {
    fn load(&self) -> Result<Labels, LabelStoreError> {
        if self.fail_load.get() {
            return Err(LabelStoreError::Read {
                path: "/app/labels.json".into(),
                source: std::io::Error::other("corrupt disk"),
            });
        }
        Ok(self.saved.borrow().clone())
    }

    fn save(&self, labels: &Labels) -> Result<(), LabelStoreError> {
        if self.fail_saves.get() {
            return Err(LabelStoreError::Write {
                path: "/app/labels.json".into(),
                source: std::io::Error::other("disk full"),
            });
        }
        labels.clone_into(&mut self.saved.borrow_mut());
        self.saves.set(self.saves.get() + 1);
        Ok(())
    }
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
    /// The config of [`layout`](super::layout): `/vault` with one folder per category, all there.
    pub fn over_vault() -> Self {
        let store = Self::default();
        let mut file = ConfigFile::default();
        "/vault".clone_into(&mut file.vault_root);
        *store.file.borrow_mut() = Some(file);
        store.folders.borrow_mut().extend(
            ["__raw_ideas", "__in_progress", "__done", "__released"]
                .map(|name| Path::new("/vault").join(name)),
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

/// The duration cache in memory; counts saves and can be told to fail them.
#[derive(Debug, Clone, Default)]
pub struct FakeDurationStore {
    pub saved: Rc<RefCell<DurationCache>>,
    pub saves: Rc<Cell<usize>>,
    pub fail_saves: Rc<Cell<bool>>,
    /// Loading fails as an unreadable file would.
    pub fail_loads: Rc<Cell<bool>>,
}

impl DurationStore for FakeDurationStore {
    fn load(&self) -> Result<DurationCache, DurationStoreError> {
        if self.fail_loads.get() {
            return Err(DurationStoreError::Read {
                path: "/app/durations.json".into(),
                source: std::io::Error::other("permission denied"),
            });
        }
        Ok(self.saved.borrow().clone())
    }

    fn save(&self, cache: &DurationCache) -> Result<(), DurationStoreError> {
        if self.fail_saves.get() {
            return Err(DurationStoreError::Write {
                path: "/app/durations.json".into(),
                source: std::io::Error::other("disk full"),
            });
        }
        *self.saved.borrow_mut() = cache.clone();
        self.saves.set(self.saves.get() + 1);
        Ok(())
    }
}
