//! The journal: everything the app records about projects, keyed by [`ProjectId`] (design 6.1),
//! and the app-wide timer (design 6.2, see [`Timer`]).

mod timer;
#[cfg(test)]
mod timer_properties;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use timer::{Interval, Recovered, Timer, TimerError};

use super::ids::{ProjectId, Seconds};

/// Persisted state for every project the app has seen. Projects no longer found on disk
/// stay, so their time is not lost when a folder leaves the scanned stage folders.
///
/// Unknown fields are refused, not ignored: a build that dropped fields it does not know would lose
/// them on its next save. Adding a field therefore means a new [`Journal::VERSION`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    version: u32,
    projects: BTreeMap<ProjectId, ProjectRecord>,
    /// The timer, unless it is idle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timer: Option<Timer>,
}

/// What the journal knows about one project. Unknown fields are refused, as for [`Journal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRecord {
    /// Where the project folder was last seen.
    pub last_path: PathBuf,
    /// Time from before intervals were kept, carried over as a total.
    #[serde(default)]
    pub imported_seconds: Seconds,
    /// Time worked with this app's timer, one span per start (or resume) to pause (or stop).
    #[serde(default)]
    intervals: Vec<Interval>,
}

impl ProjectRecord {
    /// A project seen at `last_path`, with `imported_seconds` of earlier time and no intervals.
    pub fn new(last_path: PathBuf, imported_seconds: Seconds) -> Self {
        Self {
            last_path,
            imported_seconds,
            intervals: Vec::new(),
        }
    }

    /// Its time: earlier time plus every closed interval (not a running span).
    fn time_spent(&self) -> Seconds {
        self.imported_seconds + timer::whole_seconds(self.worked())
    }

    /// Every closed interval added up exactly.
    fn worked(&self) -> jiff::SignedDuration {
        self.intervals
            .iter()
            .fold(jiff::SignedDuration::ZERO, |total, interval| {
                total.saturating_add(interval.duration())
            })
    }
}

impl Journal {
    /// The format version this build writes. Version 2 added `intervals` and `timer`.
    pub const VERSION: u32 = 2;

    /// Versions this build reads. A version 1 journal is one without intervals or a timer, so it
    /// reads as version 2 unchanged and is written back as version 2.
    const READS: [u32; 2] = [1, 2];

    /// A journal with no projects.
    pub fn empty() -> Self {
        Self::from_records([])
    }

    /// A journal holding the given records.
    pub fn from_records(records: impl IntoIterator<Item = (ProjectId, ProjectRecord)>) -> Self {
        Self {
            version: Self::VERSION,
            projects: records.into_iter().collect(),
            timer: None,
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
                self.projects
                    .insert(id, ProjectRecord::new(path.to_owned(), Seconds::default()));
                true
            }
        }
    }

    /// Time spent on a project, earlier time plus closed intervals; zero for an unknown one. A running
    /// timer's open span is not included: see [`Journal::running_seconds`].
    pub fn time_spent(&self, id: ProjectId) -> Seconds {
        self.projects
            .get(&id)
            .map_or_else(Seconds::default, ProjectRecord::time_spent)
    }

    /// Time from before intervals were kept, over every project. It has no dates.
    pub fn imported_total(&self) -> Seconds {
        self.projects
            .values()
            .map(|record| record.imported_seconds)
            .sum()
    }

    /// The record for a project, if known.
    pub fn record(&self, id: ProjectId) -> Option<&ProjectRecord> {
        self.projects.get(&id)
    }

    /// Serialises the journal as pretty JSON.
    pub fn to_json(&self) -> Result<String, JournalFormatError> {
        serde_json::to_string_pretty(self).map_err(JournalFormatError::Json)
    }

    /// Parses journal JSON, refusing versions this build does not know and a timer on a project the
    /// journal has no record of. An older version is upgraded.
    pub fn from_json(text: &str) -> Result<Self, JournalFormatError> {
        let mut journal: Self = serde_json::from_str(text).map_err(JournalFormatError::Json)?;
        if !Self::READS.contains(&journal.version) {
            return Err(JournalFormatError::UnsupportedVersion(journal.version));
        }
        if let Some(timer) = &journal.timer
            && !journal.projects.contains_key(&timer.project())
        {
            return Err(JournalFormatError::TimerOnUnknownProject(timer.project()));
        }
        journal.version = Self::VERSION;
        Ok(journal)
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
    /// The timer names a project the journal has no record of.
    #[error("the timer is on project {0}, which the journal does not know")]
    TimerOnUnknownProject(ProjectId),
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
        let record = ProjectRecord::new("/vault/a".into(), Seconds::new(600));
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
        let error = Journal::from_json(r#"{"version": 3, "projects": {}}"#).unwrap_err();
        assert!(matches!(error, JournalFormatError::UnsupportedVersion(3)));
    }

    #[test]
    fn journal_with_fields_from_a_newer_build_is_refused_not_truncated() {
        let newer = [
            r#"{"version": 2, "projects": {}, "settings": {}}"#,
            r#"{"version": 2, "projects": {"3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b":
                {"last_path": "/v/a", "imported_seconds": 1, "intervals": [], "tags": []}}}"#,
            r#"{"version": 2, "projects": {"3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b":
                {"last_path": "/v/a", "intervals": [{"start": "2026-12-03T13:02:11Z",
                "end": "2026-12-03T13:43:50Z", "tag": "mix"}]}}}"#,
            r#"{"version": 2, "projects": {"3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b":
                {"last_path": "/v/a"}}, "timer": {"state": "paused",
                "project": "3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b", "note": "x"}}"#,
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
                (id(n), ProjectRecord::new(path.into(), Seconds::new(seconds)))
            }));
            let text = journal.to_json().unwrap();
            prop_assert_eq!(Journal::from_json(&text).unwrap(), journal);
        }

        /// A version 1 journal, as the previous build wrote it, loads with every project's path and
        /// time, and is written back as version 2.
        #[test]
        fn a_version_1_journal_keeps_every_projects_time(
            records in proptest::collection::btree_map(any::<u128>(), ("[a-z /]{0,20}", any::<u64>()), 0..20)
        ) {
            let projects: serde_json::Map<String, serde_json::Value> = records
                .iter()
                .map(|(n, (path, seconds))| {
                    (id(*n).to_string(), serde_json::json!({"last_path": path, "imported_seconds": seconds}))
                })
                .collect();
            let v1 = serde_json::json!({"version": 1, "projects": projects}).to_string();
            let journal = Journal::from_json(&v1).unwrap();
            for (n, (path, seconds)) in &records {
                prop_assert_eq!(journal.time_spent(id(*n)), Seconds::new(*seconds));
                prop_assert_eq!(&journal.record(id(*n)).unwrap().last_path, Path::new(path));
            }
            prop_assert!(journal.to_json().unwrap().contains("\"version\": 2"));
        }
    }

    #[test]
    fn a_timer_on_a_project_the_journal_does_not_know_is_refused() {
        let text = r#"{"version": 2, "projects": {}, "timer": {"state": "paused",
            "project": "3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b"}}"#;
        let error = Journal::from_json(text).unwrap_err();
        assert!(
            matches!(error, JournalFormatError::TimerOnUnknownProject(_)),
            "{error}"
        );
    }
}
