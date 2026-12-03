//! The config file's format and its parsing into a [`Config`] (design 4). Reading the file lives in
//! [`super::config_file`].

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::domain::bounce::{BouncePattern, PatternError};
use crate::domain::category::{Category, Layout, LayoutError};

/// Written on first run when no config exists.
pub(super) const DEFAULT_CONFIG: &str = r#"{
  "version": 1,
  "vault_root": "~/Music/Ableton/Projects",
  "categories": {
    "in_progress": ["__in_progress"],
    "done": ["__done"],
    "released": ["__released"]
  },
  "bounce_patterns": ["{name} v{version}.mp3", "{name}_v{version}.mp3", "{name} (wip v{version}).mp3"],
  "legacy_store": "~/Library/Application Support/ableton-timer/store.json"
}
"#;

const VERSION: u32 = 1;

/// The validated config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Vault root and stage folders per category.
    pub layout: Layout,
    /// `ableton-timer`'s store, imported once on first run.
    pub legacy_store: Option<PathBuf>,
}

/// Fields unknown to this build are ignored, so a newer config still opens.
#[derive(Debug, Deserialize)]
struct RawConfig {
    version: u32,
    vault_root: String,
    categories: RawCategories,
    #[serde(default)]
    legacy_store: Option<String>,
    /// Missing in configs written before bounces were shown: the defaults apply.
    #[serde(default)]
    bounce_patterns: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct RawCategories {
    in_progress: Vec<String>,
    done: Vec<String>,
    released: Vec<String>,
}

/// Parses config text. A leading `~` in a path means `home`.
pub(super) fn parse_config(text: &str, home: &Path) -> Result<Config, ConfigParseError> {
    let raw: RawConfig = serde_json::from_str(text).map_err(ConfigParseError::Json)?;
    if raw.version != VERSION {
        return Err(ConfigParseError::UnsupportedVersion(raw.version));
    }
    let mut layout = Layout::new(
        expand_home(&raw.vault_root, home),
        &[
            (Category::InProgress, raw.categories.in_progress),
            (Category::Done, raw.categories.done),
            (Category::Released, raw.categories.released),
        ],
    )?;
    if let Some(patterns) = raw.bounce_patterns {
        let patterns = patterns
            .iter()
            .map(|text| BouncePattern::parse(text))
            .collect::<Result<_, _>>()?;
        layout = layout.with_bounce_patterns(patterns);
    }
    Ok(Config {
        layout,
        legacy_store: raw.legacy_store.map(|path| expand_home(&path, home)),
    })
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

/// Config text that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum ConfigParseError {
    /// Not valid JSON, or a field is missing or has the wrong type.
    #[error("invalid config JSON")]
    Json(#[source] serde_json::Error),
    /// Written for another version of the app.
    #[error("config version {0} is not supported (expected {VERSION})")]
    UnsupportedVersion(u32),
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

    #[test]
    fn default_config_parses_with_home_expanded() {
        let config = parse_config(DEFAULT_CONFIG, Path::new(HOME)).unwrap();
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
    }

    #[test]
    fn vault_root_expands_only_a_leading_home_tilde() {
        let cases = [
            ("/abs/vault", "/abs/vault"),
            ("~", HOME),
            ("~/Music", "/Users/me/Music"),
            ("~other/x", "~other/x"),
        ];
        for (written, expected) in cases {
            let text = DEFAULT_CONFIG.replace("~/Music/Ableton/Projects", written);
            let config = parse_config(&text, Path::new(HOME)).unwrap();
            assert_eq!(config.layout.root(), Path::new(expected), "{written}");
        }
    }

    #[test]
    fn optional_fields_can_be_left_out_and_unknown_fields_are_ignored() {
        let text = r#"{"version": 1, "vault_root": "/v", "added_later": true,
            "categories": {"in_progress": ["a"], "done": ["b"], "released": ["c"]}}"#;
        let config = parse_config(text, Path::new(HOME)).unwrap();
        assert_eq!(config.legacy_store, None);
        assert_eq!(config.layout.bounce_patterns(), default_patterns());
    }

    #[test]
    fn bounce_patterns_come_from_the_config_in_order() {
        let text = DEFAULT_CONFIG.replace(
            r#""bounce_patterns": ["{name} v{version}.mp3", "{name}_v{version}.mp3", "{name} (wip v{version}).mp3"]"#,
            r#""bounce_patterns": ["master {version}.wav", "{name} v{version}.mp3"]"#,
        );
        let config = parse_config(&text, Path::new(HOME)).unwrap();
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
        let config = parse_config(text, Path::new(HOME)).unwrap();
        assert_eq!(config.layout.bounce_patterns(), []);
    }

    #[test]
    fn default_config_lists_the_default_patterns() {
        let config = parse_config(DEFAULT_CONFIG, Path::new(HOME)).unwrap();
        assert_eq!(config.layout.bounce_patterns(), default_patterns());
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let cases = [
            (r#"{"version": 2}"#.to_owned(), "missing field"),
            (
                DEFAULT_CONFIG.replace("\"version\": 1", "\"version\": 2"),
                "config version 2 is not supported (expected 1)",
            ),
            (
                DEFAULT_CONFIG.replace("[\"__done\"]", "[]"),
                "category \"done\" lists no folder",
            ),
            (
                DEFAULT_CONFIG.replace("{name}_v{version}.mp3", "{name}.mp3"),
                r#"bounce pattern "{name}.mp3": needs {version}"#,
            ),
        ];
        for (text, message) in cases {
            let error = anyhow::Error::from(parse_config(&text, Path::new(HOME)).unwrap_err());
            let shown = format!("{error:#}");
            assert!(shown.contains(message), "{shown} should mention {message}");
        }
    }
}
