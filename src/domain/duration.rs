//! How long a track is: read from its latest bounce, totalled per label, and remembered per bounce
//! file so a rescan only reads new or changed bounces (design 5, 6.7).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::iter::Sum;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// A track's length, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackDuration(u64);

impl TrackDuration {
    /// A length of `seconds`.
    pub const fn from_secs(seconds: u64) -> Self {
        Self(seconds)
    }

    /// A decoded file's length, rounded to the nearest second.
    pub fn rounded(length: std::time::Duration) -> Self {
        let seconds = length.as_secs();
        Self(seconds + u64::from(length.subsec_millis() >= 500))
    }
}

impl fmt::Display for TrackDuration {
    /// `3:40`, or `1:02:45` from an hour on.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (hours, minutes, seconds) = (self.0 / 3600, self.0 / 60 % 60, self.0 % 60);
        if hours > 0 {
            write!(f, "{hours}:{minutes:02}:{seconds:02}")
        } else {
            write!(f, "{minutes}:{seconds:02}")
        }
    }
}

/// The total length of a label's tracks: the sum of those with a known duration, and how many have
/// none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TotalDuration {
    /// Seconds of the tracks with a duration.
    known: u64,
    /// How many tracks have a duration; a 0:00 track still counts.
    known_tracks: usize,
    unknown: usize,
}

impl TotalDuration {
    /// The known part of the total; what the Labels list sorts by.
    pub fn known(self) -> TrackDuration {
        TrackDuration(self.known)
    }

    /// Why the total has a `+`: how many tracks have no duration. `None` when every track has one.
    pub fn hint(self) -> Option<String> {
        match self.unknown {
            0 => None,
            1 => Some("1 track has no duration: no bounce, or one that cannot be read.".to_owned()),
            n => Some(format!(
                "{n} tracks have no duration: no bounce, or one that cannot be read."
            )),
        }
    }
}

impl Sum<Option<TrackDuration>> for TotalDuration {
    fn sum<I: Iterator<Item = Option<TrackDuration>>>(tracks: I) -> Self {
        tracks.fold(Self::default(), |total, track| match track {
            Some(TrackDuration(seconds)) => Self {
                known: total.known + seconds,
                known_tracks: total.known_tracks + 1,
                ..total
            },
            None => Self {
                unknown: total.unknown + 1,
                ..total
            },
        })
    }
}

impl fmt::Display for TotalDuration {
    /// `38:12`; `38:12+` when some tracks have no duration; `—` when none has one.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.known_tracks, self.unknown) {
            (0, 1..) => f.write_str("—"),
            (_, 0) => write!(f, "{}", self.known()),
            _ => write!(f, "{}+", self.known()),
        }
    }
}

/// Durations read so far, per bounce file, with the modification time they were read at: a file
/// changed since is read again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DurationCache {
    files: BTreeMap<PathBuf, Reading>,
}

/// One file's duration as read at `modified`; `None` when it could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    modified: Option<Timestamp>,
    seconds: Option<TrackDuration>,
}

/// Whether a file's duration is known, as the cache tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cached {
    /// Read at this modification time: its duration, `None` if it could not be read.
    Read(Option<TrackDuration>),
    /// Never read, or changed since: it must be read.
    Missing,
}

/// The cache file's format version.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CacheFile {
    version: u32,
    files: BTreeMap<PathBuf, Reading>,
}

impl DurationCache {
    /// What is known of `file` as it is now (modified at `modified`).
    pub fn get(&self, file: &Path, modified: Option<Timestamp>) -> Cached {
        match self.files.get(file) {
            Some(reading) if reading.modified == modified => Cached::Read(reading.seconds),
            _ => Cached::Missing,
        }
    }

    /// `file`, modified at `modified`, was read: `duration` is its length, `None` if unreadable.
    pub fn record(
        &mut self,
        file: PathBuf,
        modified: Option<Timestamp>,
        duration: Option<TrackDuration>,
    ) {
        self.files.insert(
            file,
            Reading {
                modified,
                seconds: duration,
            },
        );
    }

    /// Forgets every file but `files` (bounces no longer the latest, or gone). Returns whether
    /// anything was forgotten.
    pub fn keep_only(&mut self, files: &BTreeSet<&Path>) -> bool {
        let before = self.files.len();
        self.files.retain(|file, _| files.contains(file.as_path()));
        self.files.len() != before
    }

    /// The cache file's text.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string_pretty(&CacheFile {
            version: VERSION,
            files: self.files.clone(),
        })?;
        text.push('\n');
        Ok(text)
    }

    /// Reads the cache file's text. Another version is an error: the cache is then rebuilt.
    pub fn from_json(text: &str) -> Result<Self, CacheFormatError> {
        let file: CacheFile = serde_json::from_str(text)?;
        if file.version != VERSION {
            return Err(CacheFormatError::Version(file.version));
        }
        Ok(Self { files: file.files })
    }
}

/// The cache file cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum CacheFormatError {
    /// Not the cache's JSON.
    #[error("invalid duration cache JSON")]
    Json(#[from] serde_json::Error),
    /// Written by another version of the app.
    #[error("duration cache version {0} is not supported (expected {VERSION})")]
    Version(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    #[test]
    fn durations_read_as_minutes_and_seconds_and_hours_from_an_hour_on() {
        let cases = [
            (0, "0:00"),
            (5, "0:05"),
            (220, "3:40"),
            (3_599, "59:59"),
            (3_765, "1:02:45"),
        ];
        for (seconds, shown) in cases {
            assert_eq!(TrackDuration::from_secs(seconds).to_string(), shown);
        }
    }

    #[test]
    fn a_decoded_length_rounds_to_the_nearest_second() {
        let cases = [(219_499, 219), (219_500, 220)];
        for (millis, seconds) in cases {
            let length = std::time::Duration::from_millis(millis);
            assert_eq!(
                TrackDuration::rounded(length),
                TrackDuration::from_secs(seconds)
            );
        }
    }

    /// Tracks, the total shown, and how its hint starts.
    type Case<'a> = (&'a [Option<TrackDuration>], &'a str, Option<&'a str>);

    #[test]
    fn a_total_marks_tracks_without_a_duration() {
        let track = |seconds| Some(TrackDuration::from_secs(seconds));
        let cases: [Case<'_>; 6] = [
            (&[], "0:00", None),
            (&[track(220), track(2_072)], "38:12", None),
            (&[track(220), None], "3:40+", Some("1 track has")),
            (&[track(220), None, None], "3:40+", Some("2 tracks have")),
            (&[None, None], "—", Some("2 tracks have")),
            (&[track(0), None], "0:00+", Some("1 track has")),
        ];
        for (tracks, shown, hint) in cases {
            let total: TotalDuration = tracks.iter().copied().sum();
            assert_eq!(total.to_string(), shown, "{tracks:?}");
            assert_eq!(
                total
                    .hint()
                    .is_some_and(|text| text.starts_with(hint.unwrap_or("-"))),
                hint.is_some(),
                "{tracks:?}"
            );
        }
    }

    #[test]
    fn a_cached_file_changed_since_it_was_read_must_be_read_again() {
        let mut cache = DurationCache::default();
        let file = Path::new("/vault/a/a v2.mp3");
        assert_eq!(cache.get(file, Some(at(100))), Cached::Missing);
        cache.record(
            file.to_owned(),
            Some(at(100)),
            Some(TrackDuration::from_secs(220)),
        );
        assert_eq!(
            cache.get(file, Some(at(100))),
            Cached::Read(Some(TrackDuration::from_secs(220)))
        );
        assert_eq!(cache.get(file, Some(at(200))), Cached::Missing);
    }

    #[test]
    fn an_unreadable_file_is_remembered_as_having_no_duration() {
        let mut cache = DurationCache::default();
        let file = Path::new("/vault/a/a v2.mp3");
        cache.record(file.to_owned(), Some(at(100)), None);
        assert_eq!(cache.get(file, Some(at(100))), Cached::Read(None));
    }

    #[test]
    fn keep_only_forgets_files_no_longer_wanted() {
        let mut cache = DurationCache::default();
        for name in ["/a.mp3", "/b.mp3"] {
            cache.record(name.into(), None, None);
        }
        let wanted = BTreeSet::from([Path::new("/a.mp3")]);
        assert!(cache.keep_only(&wanted));
        assert!(!cache.keep_only(&wanted), "nothing left to forget");
        assert_eq!(cache.get(Path::new("/b.mp3"), None), Cached::Missing);
    }

    #[test]
    fn a_cache_of_another_version_is_refused() {
        let error = DurationCache::from_json(r#"{"version": 2, "files": {}}"#).unwrap_err();
        assert!(matches!(error, CacheFormatError::Version(2)), "{error:?}");
    }

    proptest::proptest! {
        /// What the cache writes reads back the same, whatever the paths and times.
        #[test]
        fn the_cache_reads_back_what_it_wrote(
            entries in proptest::collection::vec(
                (
                    "/[^\\x00]{0,40}",
                    proptest::option::of((-10_000_000_000_i64..10_000_000_000, 0..1_000_000_000_i32)),
                    proptest::option::of(0..100_000_u64),
                ),
                0..8,
            )
        ) {
            let mut cache = DurationCache::default();
            for (path, modified, seconds) in entries {
                let modified = modified.map(|(second, nanos)| Timestamp::new(second, nanos).unwrap());
                cache.record(path.into(), modified, seconds.map(TrackDuration::from_secs));
            }
            let text = cache.to_json().unwrap();
            proptest::prop_assert_eq!(DurationCache::from_json(&text).unwrap(), cache);
        }
    }
}
