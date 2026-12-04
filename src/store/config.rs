//! The config file's format and its parsing into a [`Config`] (design 4). Reading and writing the
//! file lives in [`super::config_file`].

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::bounce::{BouncePattern, PatternError};
use crate::domain::category::{Category, Layout, LayoutError};

const VERSION: u32 = 1;

/// The validated config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Vault root and stage folders per category.
    pub layout: Layout,
    /// `ableton-timer`'s store, imported once on first run.
    pub legacy_store: Option<PathBuf>,
}

/// The config as the file holds it, as text: what the settings window edits. [`ConfigFile::validate`]
/// turns it into a [`Config`]. Fields unknown to this build are ignored when reading, so a newer
/// config still opens (and saving from the settings window drops them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigFile {
    version: u32,
    /// The vault folder; a leading `~` means the home folder.
    pub vault_root: String,
    /// Stage folder names per category.
    pub categories: ConfigCategories,
    /// Bounce file name patterns, in order. Missing in configs written before bounces were shown:
    /// the defaults apply.
    #[serde(default = "default_pattern_texts")]
    pub bounce_patterns: Vec<String>,
    /// `ableton-timer`'s store; a leading `~` means the home folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_store: Option<String>,
}

/// Stage folder names per category, as written in the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigCategories {
    /// In progress.
    pub in_progress: Vec<String>,
    /// Done.
    pub done: Vec<String>,
    /// Released.
    pub released: Vec<String>,
}

impl ConfigCategories {
    /// The folder names of `category`.
    pub fn of(&self, category: Category) -> &Vec<String> {
        match category {
            Category::InProgress => &self.in_progress,
            Category::Done => &self.done,
            Category::Released => &self.released,
        }
    }

    /// The folder names of `category`, to edit.
    pub fn of_mut(&mut self, category: Category) -> &mut Vec<String> {
        match category {
            Category::InProgress => &mut self.in_progress,
            Category::Done => &mut self.done,
            Category::Released => &mut self.released,
        }
    }
}

fn default_pattern_texts() -> Vec<String> {
    [
        "{name} v{version}.mp3",
        "{name}_v{version}.mp3",
        "{name} (wip v{version}).mp3",
    ]
    .map(str::to_owned)
    .to_vec()
}

impl Default for ConfigFile {
    /// The defaults offered on first run (design 4).
    fn default() -> Self {
        Self {
            version: VERSION,
            vault_root: "~/Music/Ableton/Projects".to_owned(),
            categories: ConfigCategories {
                in_progress: vec!["__in_progress".to_owned()],
                done: vec!["__done".to_owned()],
                released: vec!["__released".to_owned()],
            },
            bounce_patterns: default_pattern_texts(),
            legacy_store: Some("~/Library/Application Support/ableton-timer/store.json".to_owned()),
        }
    }
}

impl ConfigFile {
    /// Reads config text, without validating it.
    pub fn from_json(text: &str) -> Result<Self, ConfigParseError> {
        serde_json::from_str(text).map_err(ConfigParseError::Json)
    }

    /// The text to write: pretty JSON with a trailing newline.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }

    /// Checks everything that needs no disk (version, folder names, patterns) and expands `~` with
    /// `home`. Whether the folders exist is the adapter's check.
    pub fn validate(&self, home: &Path) -> Result<Config, ConfigParseError> {
        if self.version != VERSION {
            return Err(ConfigParseError::UnsupportedVersion(self.version));
        }
        let root = expand_home(self.vault_root.trim(), home);
        if !root.is_absolute() {
            return Err(ConfigParseError::RelativeVault(self.vault_root.clone()));
        }
        let layout = Layout::new(
            root,
            &Category::ALL.map(|category| (category, self.categories.of(category).clone())),
        )?;
        let patterns = self
            .bounce_patterns
            .iter()
            .map(|text| BouncePattern::parse(text))
            .collect::<Result<_, _>>()?;
        Ok(Config {
            layout: layout.with_bounce_patterns(patterns),
            legacy_store: self
                .legacy_store
                .as_deref()
                .filter(|path| !path.trim().is_empty())
                .map(|path| expand_home(path, home)),
        })
    }
}

fn expand_home(path: &str, home: &Path) -> PathBuf {
    if path == "~" {
        home.to_owned()
    } else if let Some(rest) = path.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(path)
    }
}

/// `path` as the settings window shows and writes it: under `home`, with a leading `~`.
pub fn with_home_tilde(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Config text that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum ConfigParseError {
    /// Not valid JSON, or a field is missing or has the wrong type.
    #[error("invalid config JSON")]
    Json(#[source] serde_json::Error),
    /// Written for another version of the app.
    #[error("config version {0} is not supported (expected {VERSION})")]
    UnsupportedVersion(u32),
    /// The vault is not a full path (or `~/...`), so where it is would depend on the working folder.
    #[error("vault {0:?} is not a full path")]
    RelativeVault(String),
    /// The category mapping is unusable.
    #[error(transparent)]
    Layout(#[from] LayoutError),
    /// A bounce pattern breaks the placeholder rules.
    #[error(transparent)]
    BouncePattern(#[from] PatternError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::bounce::default_patterns;

    const HOME: &str = "/Users/me";

    fn home() -> &'static Path {
        Path::new(HOME)
    }

    fn parse_config(text: &str, home: &Path) -> Result<Config, ConfigParseError> {
        ConfigFile::from_json(text)?.validate(home)
    }

    fn default_json() -> String {
        ConfigFile::default().to_json().unwrap()
    }

    #[test]
    fn the_default_config_expands_home() {
        let config = ConfigFile::default().validate(home()).unwrap();
        assert_eq!(
            config.layout.root(),
            Path::new("/Users/me/Music/Ableton/Projects")
        );
        assert_eq!(
            config.legacy_store.as_deref(),
            Some(Path::new(
                "/Users/me/Library/Application Support/ableton-timer/store.json"
            ))
        );
        assert_eq!(config.layout.bounce_patterns(), default_patterns());
    }

    #[test]
    fn vault_root_expands_only_a_leading_home_tilde() {
        let cases = [
            ("/abs/vault", "/abs/vault"),
            ("~", HOME),
            ("~/Music", "/Users/me/Music"),
        ];
        for (written, expected) in cases {
            let file = ConfigFile {
                vault_root: written.to_owned(),
                ..ConfigFile::default()
            };
            let config = file.validate(home()).unwrap();
            assert_eq!(config.layout.root(), Path::new(expected), "{written}");
        }
        // Another user's home is not expanded, so it is not a full path.
        let mut file = ConfigFile::default();
        "~other/x".clone_into(&mut file.vault_root);
        assert!(matches!(
            file.validate(home()),
            Err(ConfigParseError::RelativeVault(_))
        ));
    }

    #[test]
    fn paths_under_home_are_written_with_a_tilde() {
        let cases = [
            ("/Users/me", "~"),
            ("/Users/me/Music/Projects", "~/Music/Projects"),
            ("/Volumes/x", "/Volumes/x"),
            ("/Users/meadow", "/Users/meadow"),
        ];
        for (path, written) in cases {
            assert_eq!(with_home_tilde(Path::new(path), home()), written, "{path}");
        }
    }

    #[test]
    fn optional_fields_can_be_left_out_and_unknown_fields_are_ignored() {
        let text = r#"{"version": 1, "vault_root": "/v", "added_later": true,
            "categories": {"in_progress": ["a"], "done": ["b"], "released": ["c"]}}"#;
        let config = parse_config(text, home()).unwrap();
        assert_eq!(config.legacy_store, None);
        assert_eq!(config.layout.bounce_patterns(), default_patterns());
    }

    #[test]
    fn an_empty_legacy_store_means_none() {
        let file = ConfigFile {
            legacy_store: Some("  ".to_owned()),
            ..ConfigFile::default()
        };
        assert_eq!(file.validate(home()).unwrap().legacy_store, None);
    }

    #[test]
    fn bounce_patterns_come_from_the_config_in_order() {
        let file = ConfigFile {
            bounce_patterns: vec![
                "master {version}.wav".to_owned(),
                "{name} v{version}.mp3".to_owned(),
            ],
            ..ConfigFile::default()
        };
        let config = file.validate(home()).unwrap();
        let patterns: Vec<_> = config
            .layout
            .bounce_patterns()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(patterns, ["master {version}.wav", "{name} v{version}.mp3"]);
    }

    #[test]
    fn an_empty_pattern_list_finds_no_bounces() {
        let text = r#"{"version": 1, "vault_root": "/v", "bounce_patterns": [],
            "categories": {"in_progress": ["a"], "done": ["b"], "released": ["c"]}}"#;
        let config = parse_config(text, home()).unwrap();
        assert_eq!(config.layout.bounce_patterns(), []);
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let mut no_done = ConfigFile::default();
        no_done.categories.done.clear();
        let mut bad_pattern = ConfigFile::default();
        bad_pattern.bounce_patterns[1] = "{name}.mp3".to_owned();
        let cases = [
            (r#"{"version": 2}"#.to_owned(), "missing field"),
            (
                default_json().replace("\"version\": 1", "\"version\": 2"),
                "config version 2 is not supported (expected 1)",
            ),
            (
                no_done.to_json().unwrap(),
                "category \"done\" lists no folder",
            ),
            (
                default_json().replace("~/Music/Ableton/Projects", "Music"),
                "vault \"Music\" is not a full path",
            ),
            (
                default_json().replace("~/Music/Ableton/Projects", ""),
                "vault \"\" is not a full path",
            ),
            (
                bad_pattern.to_json().unwrap(),
                r#"bounce pattern "{name}.mp3": needs {version}"#,
            ),
        ];
        for (text, message) in cases {
            let error = anyhow::Error::from(parse_config(&text, home()).unwrap_err());
            let shown = format!("{error:#}");
            assert!(shown.contains(message), "{shown} should mention {message}");
        }
    }
}
