//! One-time import of `ableton-timer`'s `store.json` (design 6.3). The file is only ever read.
#![expect(
    clippy::disallowed_methods,
    reason = "S3: reads ableton-timer's store file"
)]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::domain::ids::{InvalidProjectId, ProjectId, Seconds};
use crate::domain::journal::{Journal, ProjectRecord};

/// The only `ableton-timer` store version this reads; the old tool migrated v1 stores itself.
const LEGACY_VERSION: u32 = 2;

#[derive(Debug, Deserialize)]
struct LegacyStore {
    version: u32,
    projects: BTreeMap<String, LegacyRecord>,
}

/// `deleted` is ignored: deleted projects are imported too, so their time survives if they reappear.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyRecord {
    path: PathBuf,
    seconds_spent: u64,
}

/// Reads the store at `path` into a journal; `None` if there is no file.
pub fn read_legacy(path: &Path) -> Result<Option<Journal>, LegacyError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(LegacyError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    parse_legacy(&text)
        .map(Some)
        .map_err(|source| LegacyError::Invalid {
            path: path.to_owned(),
            source,
        })
}

/// Converts store text into a journal: each project's time and last path carried over by ID.
fn parse_legacy(text: &str) -> Result<Journal, LegacyFormatError> {
    let store: LegacyStore = serde_json::from_str(text).map_err(LegacyFormatError::Json)?;
    if store.version != LEGACY_VERSION {
        return Err(LegacyFormatError::UnsupportedVersion(store.version));
    }
    let records = store
        .projects
        .into_iter()
        .map(|(id, record)| {
            Ok((
                ProjectId::parse(&id)?,
                ProjectRecord {
                    last_path: record.path,
                    imported_seconds: Seconds::new(record.seconds_spent),
                },
            ))
        })
        .collect::<Result<Vec<_>, InvalidProjectId>>()?;
    Ok(Journal::from_records(records))
}

/// The legacy store could not be imported.
#[derive(Debug, thiserror::Error)]
pub enum LegacyError {
    /// The file exists but cannot be read.
    #[error("cannot read ableton-timer store {}", path.display())]
    Read {
        /// The store file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The file's content is unusable.
    #[error("ableton-timer store {}", path.display())]
    Invalid {
        /// The store file.
        path: PathBuf,
        /// What is wrong.
        source: LegacyFormatError,
    },
}

/// Store text that cannot be imported.
#[derive(Debug, thiserror::Error)]
pub enum LegacyFormatError {
    /// Not the expected JSON.
    #[error("invalid JSON")]
    Json(#[source] serde_json::Error),
    /// Not a v2 store.
    #[error("store version {0} is not supported (expected {LEGACY_VERSION})")]
    UnsupportedVersion(u32),
    /// A key is not a UUID.
    #[error(transparent)]
    InvalidId(#[from] InvalidProjectId),
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID_A: &str = "3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b";
    const ID_B: &str = "0d1e2f3a-4b5c-4d6e-8f70-8192a3b4c5d6";

    #[test]
    fn every_project_keeps_its_seconds_and_path_including_deleted_ones() {
        let text = format!(
            r#"{{"version": 2, "projects": {{
                "{ID_A}": {{"path": "/v/__in_progress/a Project", "secondsSpent": 41820, "deleted": false}},
                "{ID_B}": {{"path": "/v/old/b Project", "secondsSpent": 600, "deleted": true}}
            }}}}"#
        );
        let journal = parse_legacy(&text).unwrap();
        let a = ProjectId::parse(ID_A).unwrap();
        let b = ProjectId::parse(ID_B).unwrap();
        assert_eq!(journal.time_spent(a), Seconds::new(41_820));
        assert_eq!(journal.time_spent(b), Seconds::new(600));
        assert_eq!(
            journal.record(b).unwrap().last_path,
            Path::new("/v/old/b Project")
        );
    }

    #[test]
    fn unusable_stores_are_rejected_with_the_reason() {
        let cases = [
            (r#"{"roots": {}}"#.to_owned(), "invalid JSON"),
            (
                r#"{"version": 1, "projects": {}}"#.to_owned(),
                "store version 1 is not supported",
            ),
            (
                r#"{"version": 2, "projects": {"nope": {"path": "/x", "secondsSpent": 1}}}"#
                    .to_owned(),
                "\"nope\" is not a project ID",
            ),
        ];
        for (text, message) in cases {
            let error = parse_legacy(&text).unwrap_err();
            assert!(
                error.to_string().contains(message),
                "{error} should mention {message}"
            );
        }
    }

    proptest::proptest! {
        #[test]
        fn import_keeps_every_projects_time_and_path(
            projects in proptest::collection::btree_map(
                proptest::prelude::any::<u128>(),
                ("[a-z /]{1,20}", proptest::prelude::any::<u64>()),
                0..20,
            )
        ) {
            let entries: Vec<_> = projects
                .iter()
                .map(|(n, (path, seconds))| {
                    let id = uuid::Uuid::from_u128(*n);
                    format!(r#""{id}": {{"path": "{path}", "secondsSpent": {seconds}, "deleted": false}}"#)
                })
                .collect();
            let text = format!(r#"{{"version": 2, "projects": {{{}}}}}"#, entries.join(","));
            let journal = parse_legacy(&text).unwrap();
            for (n, (path, seconds)) in &projects {
                let id = ProjectId::parse(&uuid::Uuid::from_u128(*n).to_string()).unwrap();
                proptest::prop_assert_eq!(journal.time_spent(id), Seconds::new(*seconds));
                proptest::prop_assert_eq!(&journal.record(id).unwrap().last_path, Path::new(path));
            }
        }
    }

    #[test]
    fn missing_store_file_means_nothing_to_import() {
        let dir = tempfile::tempdir().unwrap();
        let imported = read_legacy(&dir.path().join("store.json")).unwrap();
        assert_eq!(imported, None);
    }
}
