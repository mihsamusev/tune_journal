//! The settings form (design 4.1): the config's fields as text, checked on every edit the way
//! startup checks the file, with the stage folders that do not exist yet. It writes nothing until
//! Save. The same form serves first run, a config that cannot be used, and later edits.

use std::path::{Path, PathBuf};

use super::{App, error_chain};
use crate::domain::category::{Category, LayoutError};
use crate::store::config::{Config, ConfigFile, ConfigParseError, with_home_tilde};
use crate::store::config_file::{ConfigStore, Loaded};

/// A field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsField {
    /// The vault folder.
    Vault,
    /// A category's stage folders, one per line.
    Folders(Category),
    /// The bounce patterns, one per line.
    Patterns,
    /// The `ableton-timer` store to import.
    LegacyStore,
}

/// Why the form is open, which decides what it offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// No config yet: the import field shows, and there is nothing to cancel back to.
    FirstRun,
    /// The config cannot be used: the app cannot start until it is fixed.
    Fix,
    /// From the running app: Cancel keeps the config as it is.
    Edit,
}

/// The form's state.
#[derive(Debug)]
pub struct SettingsForm {
    mode: Mode,
    /// What the form does not show is written back as it was (the version, and the import path
    /// after first run).
    base: ConfigFile,
    vault: String,
    folders: FolderTexts,
    patterns: String,
    legacy_store: String,
    /// Why the config could not be used, as loaded; shown until the form is saved or closed.
    problem: Option<String>,
    check: Check,
    /// The last Save or Create that failed on disk, or why the app could not start with the form.
    disk_error: Option<String>,
}

/// Each category's stage folders as typed, one per line.
#[derive(Debug, Default)]
struct FolderTexts {
    in_progress: String,
    done: String,
    released: String,
}

impl FolderTexts {
    fn of(&self, category: Category) -> &String {
        match category {
            Category::InProgress => &self.in_progress,
            Category::Done => &self.done,
            Category::Released => &self.released,
        }
    }

    fn of_mut(&mut self, category: Category) -> &mut String {
        match category {
            Category::InProgress => &mut self.in_progress,
            Category::Done => &mut self.done,
            Category::Released => &mut self.released,
        }
    }
}

/// The form's text checked: a field is wrong, or it is valid and some folders may be missing.
#[derive(Debug)]
enum Check {
    Invalid {
        field: Option<SettingsField>,
        message: String,
    },
    Valid(Box<Valid>),
}

#[derive(Debug)]
struct Valid {
    file: ConfigFile,
    config: Config,
    /// Stage folders that do not exist, or why they could not be looked at.
    missing: Result<Vec<PathBuf>, String>,
}

/// What the UI draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsView {
    /// The form's heading.
    pub title: &'static str,
    /// Why the config could not be used, if it could not.
    pub problem: Option<String>,
    /// The vault folder.
    pub vault: String,
    /// Each category's label and its stage folders, one per line.
    pub folders: Vec<(Category, &'static str, String)>,
    /// The bounce patterns, one per line.
    pub patterns: String,
    /// The import path; `None` when the field is not offered (after first run).
    pub legacy_store: Option<String>,
    /// What is wrong, and under which field (`None`: about the whole form).
    pub error: Option<(Option<SettingsField>, String)>,
    /// Stage folders to create before saving, as written (`~` for home).
    pub missing: Vec<String>,
    /// A failed Save or Create, folders that cannot be looked at, or why the app did not start.
    pub disk_error: Option<String>,
    /// Save does something.
    pub can_save: bool,
    /// Cancel is offered (the app runs behind the form).
    pub can_cancel: bool,
}

impl SettingsForm {
    /// First run: the defaults, nothing written yet.
    pub fn first_run(store: &dyn ConfigStore) -> Self {
        Self::new(Mode::FirstRun, ConfigFile::default(), None, store)
    }

    /// The config cannot be used: the form starts from what could be read and says why.
    pub fn fix(file: ConfigFile, problem: &dyn std::error::Error, store: &dyn ConfigStore) -> Self {
        Self::new(Mode::Fix, file, Some(error_chain(problem)), store)
    }

    /// The running app's config, to change.
    pub fn edit(file: ConfigFile, store: &dyn ConfigStore) -> Self {
        Self::new(Mode::Edit, file, None, store)
    }

    fn new(mode: Mode, file: ConfigFile, problem: Option<String>, store: &dyn ConfigStore) -> Self {
        let mut form = Self {
            mode,
            vault: file.vault_root.clone(),
            folders: FolderTexts {
                in_progress: file.categories.in_progress.join("\n"),
                done: file.categories.done.join("\n"),
                released: file.categories.released.join("\n"),
            },
            patterns: file.bounce_patterns.join("\n"),
            legacy_store: file.legacy_store.clone().unwrap_or_default(),
            base: file,
            problem,
            check: Check::Invalid {
                field: None,
                message: String::new(),
            },
            disk_error: None,
        };
        form.recheck(store);
        form
    }

    /// Replaces a field's text and checks the form again.
    pub fn edit_field(&mut self, field: SettingsField, text: String, store: &dyn ConfigStore) {
        *self.text_mut(field) = text;
        self.disk_error = None;
        self.recheck(store);
    }

    /// Fills a path field with a folder or file chosen in the system dialog.
    pub fn choose(&mut self, field: SettingsField, path: &Path, store: &dyn ConfigStore) {
        let text = with_home_tilde(path, store.home());
        self.edit_field(field, text, store);
    }

    /// Where the system dialog for `field` should open: what the field names, if anything.
    pub fn chosen_path(&self, field: SettingsField, store: &dyn ConfigStore) -> Option<PathBuf> {
        let text = match field {
            SettingsField::Vault => &self.vault,
            SettingsField::LegacyStore => &self.legacy_store,
            SettingsField::Folders(_) | SettingsField::Patterns => return None,
        };
        let text = text.trim();
        let path = match text.strip_prefix('~') {
            Some(rest) => store.home().join(rest.trim_start_matches('/')),
            None if text.is_empty() => return None,
            None => PathBuf::from(text),
        };
        Some(path)
    }

    /// Creates the missing stage folders (empty), then checks again.
    pub fn create_missing(&mut self, store: &dyn ConfigStore) {
        if let Check::Valid(valid) = &self.check
            && let Ok(missing) = &valid.missing
        {
            self.disk_error = store
                .create_folders(missing)
                .err()
                .map(|error| error_chain(&error));
            self.recheck(store);
        }
    }

    /// Writes the config if the form is valid and every folder exists, and returns it to apply.
    pub fn save(&mut self, store: &dyn ConfigStore) -> Option<Config> {
        let (file, config) = self.checked(store)?;
        self.commit(&file, store).then_some(config)
    }

    /// The file to write and the config it gives, if the form is valid and every folder exists.
    /// The folders are looked at again first: they may have changed since the last edit.
    fn checked(&mut self, store: &dyn ConfigStore) -> Option<(ConfigFile, Config)> {
        self.recheck(store);
        let Check::Valid(valid) = &self.check else {
            return None;
        };
        valid
            .missing
            .as_ref()
            .is_ok_and(Vec::is_empty)
            .then(|| (valid.file.clone(), valid.config.clone()))
    }

    /// Writes `file`; a failure is shown on the form.
    fn commit(&mut self, file: &ConfigFile, store: &dyn ConfigStore) -> bool {
        match store.save(file) {
            Ok(()) => true,
            Err(error) => {
                self.disk_error = Some(error_chain(&error));
                false
            }
        }
    }

    /// What the UI draws.
    pub fn view(&self, store: &dyn ConfigStore) -> SettingsView {
        let (error, missing, folders_error, can_save) = match &self.check {
            Check::Invalid { field, message } => {
                (Some((*field, message.clone())), Vec::new(), None, false)
            }
            Check::Valid(valid) => match &valid.missing {
                Ok(missing) => (
                    None,
                    missing
                        .iter()
                        .map(|folder| with_home_tilde(folder, store.home()))
                        .collect(),
                    None,
                    missing.is_empty(),
                ),
                Err(message) => (None, Vec::new(), Some(message.clone()), false),
            },
        };
        SettingsView {
            title: match self.mode {
                Mode::FirstRun => "Set up tune_journal",
                Mode::Fix => "Fix the settings",
                Mode::Edit => "Settings",
            },
            problem: self.problem.clone(),
            vault: self.vault.clone(),
            folders: Category::ALL
                .into_iter()
                .map(|category| {
                    (
                        category,
                        category.label(),
                        self.folders.of(category).clone(),
                    )
                })
                .collect(),
            patterns: self.patterns.clone(),
            legacy_store: self.offers_import().then(|| self.legacy_store.clone()),
            error,
            missing,
            disk_error: self.disk_error.clone().or(folders_error),
            can_save,
            can_cancel: self.mode == Mode::Edit,
        }
    }

    /// Before the app runs there may be no journal yet, so the import may still happen: it is
    /// shown so the path it reads can be seen and changed. A running app has its journal.
    fn offers_import(&self) -> bool {
        matches!(self.mode, Mode::FirstRun | Mode::Fix)
    }

    fn text_mut(&mut self, field: SettingsField) -> &mut String {
        match field {
            SettingsField::Vault => &mut self.vault,
            SettingsField::Folders(category) => self.folders.of_mut(category),
            SettingsField::Patterns => &mut self.patterns,
            SettingsField::LegacyStore => &mut self.legacy_store,
        }
    }

    /// The form's text as a config file: one entry per non-blank line, trimmed.
    fn file(&self) -> ConfigFile {
        let mut file = self.base.clone();
        self.vault.trim().clone_into(&mut file.vault_root);
        for category in Category::ALL {
            *file.categories.of_mut(category) = lines(self.folders.of(category));
        }
        file.bounce_patterns = lines(&self.patterns);
        if self.offers_import() {
            let legacy = self.legacy_store.trim();
            file.legacy_store = (!legacy.is_empty()).then(|| legacy.to_owned());
        }
        file
    }

    fn recheck(&mut self, store: &dyn ConfigStore) {
        let file = self.file();
        self.check = match file.validate(store.home()) {
            Ok(config) => Check::Valid(Box::new(Valid {
                missing: store
                    .missing_folders(&config.layout)
                    .map_err(|error| error_chain(&error)),
                file,
                config,
            })),
            Err(error) => Check::Invalid {
                field: self.field_of(&error),
                message: error_chain(&error),
            },
        };
    }

    /// The field an error is about, so it is shown under it.
    fn field_of(&self, error: &ConfigParseError) -> Option<SettingsField> {
        match error {
            ConfigParseError::RelativeVault(_) => Some(SettingsField::Vault),
            ConfigParseError::BouncePattern(_) => Some(SettingsField::Patterns),
            ConfigParseError::Layout(LayoutError::EmptyCategory(category)) => {
                Some(SettingsField::Folders(*category))
            }
            // The last category listing it: for a duplicate, where it was listed again.
            ConfigParseError::Layout(
                LayoutError::DuplicateFolder(name) | LayoutError::InvalidFolderName(name),
            ) => Category::ALL
                .into_iter()
                .rev()
                .find(|category| lines(self.folders.of(*category)).contains(name))
                .map(SettingsField::Folders),
            ConfigParseError::Json(_) | ConfigParseError::UnsupportedVersion(_) => None,
        }
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Starts the app with a config; the error, if it cannot (the journal, the import), as text.
pub type Opener<'a> = Box<dyn FnMut(Config) -> Result<App, String> + 'a>;

/// The settings form before the app runs: first run, or a config that cannot be used. Save hands
/// the config over so the app starts with it.
#[derive(Debug)]
pub struct Setup {
    /// The form.
    pub form: SettingsForm,
    /// Where it saves.
    pub store: Box<dyn ConfigStore>,
}

impl Setup {
    /// Starts the app with the form's config, and only then writes the config: if the app cannot
    /// start (a bad import path, say), nothing is written and the form stays open with why, so the
    /// next start does not skip the form and fail the same way.
    pub fn save(&mut self, open: &mut Opener<'_>) -> Option<App> {
        let (file, config) = self.form.checked(&*self.store)?;
        match open(config) {
            Ok(app) => self.form.commit(&file, &*self.store).then_some(app),
            Err(message) => {
                self.form.disk_error = Some(message);
                None
            }
        }
    }
}

/// What the window starts on.
#[derive(Debug)]
pub enum Launch {
    /// The config is fine: the app.
    Ready(Box<App>),
    /// The settings form comes first.
    Setup(Box<Setup>),
}

impl Launch {
    /// What the config at `store` calls for. `open` starts the app with a usable config.
    pub fn from_config<E>(
        store: Box<dyn ConfigStore>,
        open: impl FnOnce(Config) -> Result<App, E>,
    ) -> Result<Self, E> {
        let form = match store.read() {
            Loaded::Ready { config, .. } => {
                return open(config).map(|app| Self::Ready(Box::new(app)));
            }
            Loaded::Missing => SettingsForm::first_run(&*store),
            Loaded::Unusable { file, problem } => SettingsForm::fix(file, &problem, &*store),
        };
        Ok(Self::Setup(Box::new(Setup { form, store })))
    }
}

impl App {
    /// Opens the settings form on the config as the file holds it now (it may have been edited by
    /// hand since startup).
    pub fn open_settings(&mut self) {
        let store = &*self.config_store;
        let form = match store.read() {
            Loaded::Ready { file, .. } => SettingsForm::edit(file, store),
            Loaded::Missing => SettingsForm::edit(ConfigFile::default(), store),
            Loaded::Unusable { file, problem } => {
                let mut form = SettingsForm::edit(file, store);
                form.problem = Some(error_chain(&problem));
                form
            }
        };
        self.settings = Some(form);
    }

    /// The open settings form and where it saves, if it is open.
    pub fn settings(&mut self) -> Option<(&mut SettingsForm, &dyn ConfigStore)> {
        self.settings
            .as_mut()
            .map(|form| (form, &*self.config_store))
    }

    /// Saves the open form and, if that worked, rescans with the new folders and patterns.
    pub fn save_settings(&mut self) {
        let Some(form) = &mut self.settings else {
            return;
        };
        if let Some(config) = form.save(&*self.config_store) {
            self.settings = None;
            self.layout = config.layout;
            self.refresh();
        }
    }

    /// Closes the form; the config stays as it was.
    pub fn cancel_settings(&mut self) {
        self.settings = None;
    }
}

#[cfg(test)]
mod tests;
