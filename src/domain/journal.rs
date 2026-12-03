//! The journal: everything the app records about projects, keyed by [`ProjectId`] (design 6.1).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ids::{ProjectId, Seconds};

/// Persisted state for every project the app has seen or imported. Projects no longer found on disk
/// stay, so their time is not lost when a folder leaves the scanned stage folders.
///
/// Unknown fields are refused, not ignored: a build that dropped fields it does not know would lose
/// them on its next save. Adding a field therefore means a new [`Journal::VERSION`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    version: u32,
    projects: BTreeMap<ProjectId, ProjectRecord>,
}

/// What the journal knows about one project. Unknown fields are refused, as for [`Journal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRecord {
    /// Where the project folder was last seen.
    pub last_path: PathBuf,
    /// Time carried over from `ableton-timer`.
    #[serde(default)]
    pub imported_seconds: Seconds,
}

impl Journal {
    /// The format version this build reads and writes.
    pub const VERSION: u32 = 1;

    /// A journal with no projects.
    pub fn empty() -> Self {
        Self {
            version: Self::VERSION,
            projects: BTreeMap::new(),
        }
    }

    /// A journal holding the given records, e.g. from an `ableton-timer` import.
    pub fn from_records(records: impl IntoIterator<Item = (ProjectId, ProjectRecord)>) -> Self {
        Self {
            version: Self::VERSION,
            projects: records.into_iter().collect(),
        }
    }

    /// Notes that project `id` was found at `path`. Returns whether the journal changed, so the caller
    /// saves only when needed.
    pub fn record_seen(&mut self, id: ProjectId, path: &Path) -> bool {
        match self.projects.get_mut(&id) {
            Some(record) if record.last_path == path => false,
            Some(record) => {
                path.clone_into(&mut record.last_path);
                true
            }
            None => {
                self.projects.insert(
                    id,
                    ProjectRecord {
                        last_path: path.to_owned(),
                        imported_seconds: Seconds::default(),
                    },
                );
                true
            }
        }
    }

    /// Total time spent on a project; zero for an unknown one.
    pub fn time_spent(&self, id: ProjectId) -> Seconds {
        self.projects
            .get(&id)
            .map_or_else(Seconds::default, |record| record.imported_seconds)
    }

    /// The record for a project, if known.
    pub fn record(&self, id: ProjectId) -> Option<&ProjectRecord> {
        self.projects.get(&id)
    }

    /// Serialises the journal as pretty JSON.
    pub fn to_json(&self) -> Result<String, JournalFormatError> {
        serde_json::to_string_pretty(self).map_err(JournalFormatError::Json)
    }

    /// Parses journal JSON, refusing versions this build does not know.
    pub fn from_json(text: &str) -> Result<Self, JournalFormatError> {
        let journal: Self = serde_json::from_str(text).map_err(JournalFormatError::Json)?;
        if journal.version == Self::VERSION {
            Ok(journal)
        } else {
            Err(JournalFormatError::UnsupportedVersion(journal.version))
        }
    }
}

/// Journal text that cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum JournalFormatError {
    /// Not valid journal JSON.
    #[error("invalid journal JSON")]
    Json(#[source] serde_json::Error),
    /// Written by a newer (or unknown) version of the app.
    #[error("journal format version {0} is not supported (expected {expected})", expected = Journal::VERSION)]
    UnsupportedVersion(u32),
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn id(n: u128) -> ProjectId {
        ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
    }

    #[test]
    fn record_seen_adds_unknown_projects_with_no_time() {
        let mut journal = Journal::empty();
        assert!(journal.record_seen(id(1), Path::new("/vault/a")));
        assert_eq!(journal.time_spent(id(1)), Seconds::new(0));
        assert_eq!(
            journal.record(id(1)).unwrap().last_path,
            Path::new("/vault/a")
        );
    }

    #[test]
    fn record_seen_updates_a_moved_project_and_keeps_its_time() {
        let record = ProjectRecord {
            last_path: "/vault/a".into(),
            imported_seconds: Seconds::new(600),
        };
        let mut journal = Journal::from_records([(id(1), record)]);
        assert!(journal.record_seen(id(1), Path::new("/vault/b")));
        assert_eq!(
            journal.record(id(1)).unwrap().last_path,
            Path::new("/vault/b")
        );
        assert_eq!(journal.time_spent(id(1)), Seconds::new(600));
    }

    #[test]
    fn record_seen_reports_no_change_for_a_project_in_place() {
        let mut journal = Journal::empty();
        journal.record_seen(id(1), Path::new("/vault/a"));
        assert!(!journal.record_seen(id(1), Path::new("/vault/a")));
    }

    #[test]
    fn from_json_refuses_an_unknown_version() {
        let error = Journal::from_json(r#"{"version": 2, "projects": {}}"#).unwrap_err();
        assert!(matches!(error, JournalFormatError::UnsupportedVersion(2)));
    }

    #[test]
    fn journal_with_fields_from_a_newer_build_is_refused_not_truncated() {
        let newer = [
            r#"{"version": 1, "projects": {}, "timer": {"state": "paused"}}"#,
            r#"{"version": 1, "projects": {"3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b":
                {"last_path": "/v/a", "imported_seconds": 1, "intervals": []}}}"#,
        ];
        for text in newer {
            let error = Journal::from_json(text).unwrap_err();
            assert!(matches!(error, JournalFormatError::Json(_)), "{text}");
        }
    }

    proptest! {
        #[test]
        fn json_round_trip_is_identity(
            records in proptest::collection::vec((any::<u128>(), "[a-z /]{0,20}", any::<u64>()), 0..20)
        ) {
            let journal = Journal::from_records(records.into_iter().map(|(n, path, seconds)| {
                (id(n), ProjectRecord { last_path: path.into(), imported_seconds: Seconds::new(seconds) })
            }));
            let text = journal.to_json().unwrap();
            prop_assert_eq!(Journal::from_json(&text).unwrap(), journal);
        }
    }
}
