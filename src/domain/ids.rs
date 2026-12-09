//! Identity and quantity newtypes (T1).

use std::fmt;
use std::iter::Sum;
use std::ops::Add;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A project's identity: the UUID in its `.tune_journal-id` marker. It follows the folder when the
/// folder moves, so time is keyed by it rather than by path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectId(Uuid);

impl ProjectId {
    /// A fresh random ID for a project that has no marker yet.
    pub fn random() -> Self {
        Self(Uuid::new_v4())
    }

    /// Parses marker or store text, ignoring surrounding whitespace.
    pub fn parse(text: &str) -> Result<Self, InvalidProjectId> {
        Uuid::parse_str(text.trim())
            .map(Self)
            .map_err(|source| InvalidProjectId {
                text: text.trim().to_owned(),
                source,
            })
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

/// Text that is not a UUID where a project ID was expected.
#[derive(Debug, thiserror::Error)]
#[error("{text:?} is not a project ID (UUID)")]
pub struct InvalidProjectId {
    text: String,
    source: uuid::Error,
}

/// A label's identity, so renaming a label changes only its name (design 6.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LabelId(Uuid);

impl LabelId {
    /// A fresh random ID for a new label.
    pub fn random() -> Self {
        Self(Uuid::new_v4())
    }
}

impl fmt::Display for LabelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

/// A whole number of seconds spent on a project.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Seconds(u64);

impl Seconds {
    /// Wraps a count of seconds.
    pub const fn new(seconds: u64) -> Self {
        Self(seconds)
    }
}

impl Add for Seconds {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl Sum for Seconds {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), Add::add)
    }
}

impl Seconds {
    /// Spelled out for sentences: "19 h 50 min". Hours are always shown, even when zero.
    pub fn hours_and_minutes(self) -> String {
        let minutes = self.0 / 60;
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

impl Seconds {
    /// A running clock, `hh:mm:ss`: [`Seconds`]'s display with the seconds added.
    pub fn clock(self) -> String {
        format!("{self}:{:02}", self.0 % 60)
    }
}

/// `hh:mm`; hours grow past two digits.
impl fmt::Display for Seconds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let minutes = self.0 / 60;
        write!(f, "{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_id_parses_marker_text_with_trailing_newline() {
        let id = ProjectId::parse("3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b\n").unwrap();
        assert_eq!(id.to_string(), "3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b");
    }

    #[test]
    fn project_id_rejects_non_uuid_text() {
        let error = ProjectId::parse("not-a-uuid").unwrap_err();
        assert_eq!(
            error.to_string(),
            "\"not-a-uuid\" is not a project ID (UUID)"
        );
    }

    #[test]
    fn seconds_display_as_hours_and_minutes() {
        let cases = [
            (0, "00:00"),
            (59, "00:00"),
            (3_660, "01:01"),
            (360_000, "100:00"),
        ];
        for (seconds, shown) in cases {
            assert_eq!(Seconds::new(seconds).to_string(), shown, "{seconds}s");
        }
    }

    #[test]
    fn a_clock_adds_the_seconds() {
        let cases = [(0, "00:00:00"), (3_661, "01:01:01"), (360_059, "100:00:59")];
        for (seconds, shown) in cases {
            assert_eq!(Seconds::new(seconds).clock(), shown, "{seconds}s");
        }
    }

    #[test]
    fn seconds_sum_saturates_instead_of_overflowing() {
        let total: Seconds = [Seconds::new(u64::MAX), Seconds::new(1)].into_iter().sum();
        assert_eq!(total, Seconds::new(u64::MAX));
    }

    #[test]
    fn hours_and_minutes_spell_out_whole_minutes() {
        let cases = [
            (0, "0 h 0 min"),
            (59, "0 h 0 min"),
            (2_700, "0 h 45 min"),
            (71_400, "19 h 50 min"),
        ];
        for (seconds, text) in cases {
            assert_eq!(Seconds::new(seconds).hours_and_minutes(), text, "{seconds}");
        }
    }
}
