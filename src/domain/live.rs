//! Is a project open in Ableton Live? (design 7.1) Live has no API for it and does not keep the
//! `.als` open, so the answer comes from two facts: the set Live last loaded, read from its
//! `Log.txt`, and whether one of the project's sets was saved since Live started.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use super::project::Project;

/// What Live's log says about the current session: the last `Started: Live` line and the last set
/// loaded after it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveLog {
    /// When Live last started; `None` if the log has no start line.
    pub started: Option<Timestamp>,
    /// The last set loaded since then, track defaults left out.
    pub loaded_set: Option<PathBuf>,
}

/// Live, as far as the app can tell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LiveStatus {
    /// No Live process.
    #[default]
    NotRunning,
    /// Live runs, and its log was read.
    Running(LiveLog),
    /// Live may run, but it cannot be told which sets it has (the log or the process list cannot be
    /// read); the reason, for display. Moves treat this as "maybe open" and refuse.
    Unknown(String),
}

/// Why a project counts as open in Live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenInLive {
    /// The set Live loaded last is in the project folder.
    Loaded,
    /// One of its sets was saved after Live started (Save As into it, or a set opened another way):
    /// Live may still have it.
    SavedSinceStart,
    /// Live runs, but which sets it has is unknown.
    Unknown,
}

/// Reads Live's log, whose lines start with a local time (`2026-12-03T22:34:46.031148: info: …`).
/// Only the session after the last start counts; loads under `User Library/Defaults/` are track
/// defaults, not sets.
pub fn read_log(text: &str, time_zone: &TimeZone) -> LiveLog {
    read_more_log(LiveLog::default(), text, time_zone)
}

/// Continues [`read_log`] with lines appended to the log since `log` was read: a new start begins a
/// new session, a new load replaces the loaded set.
pub fn read_more_log(mut log: LiveLog, text: &str, time_zone: &TimeZone) -> LiveLog {
    for line in text.lines() {
        let Some((time, message)) = line.split_once(": info: ") else {
            continue;
        };
        if message.starts_with("Started: Live") {
            log.started = time
                .parse::<DateTime>()
                .ok()
                .and_then(|time| time_zone.to_timestamp(time).ok());
            log.loaded_set = None;
        } else if let Some(path) = message
            .strip_prefix("Loading document \"")
            .and_then(|rest| rest.strip_suffix('"'))
            && !path.contains("/User Library/Defaults/")
        {
            log.loaded_set = Some(PathBuf::from(path));
        }
    }
    log
}

/// Whether `project` is open in Live, and why; `None` if it is not (or Live is not running).
pub fn open_in_live(project: &Project, live: &LiveStatus) -> Option<OpenInLive> {
    let log = match live {
        LiveStatus::NotRunning => return None,
        LiveStatus::Unknown(_) => return Some(OpenInLive::Unknown),
        LiveStatus::Running(log) => log,
    };
    if log
        .loaded_set
        .as_deref()
        .is_some_and(|set| is_inside(set, &project.path))
    {
        return Some(OpenInLive::Loaded);
    }
    // Without a start time, a save cannot be placed before or after it.
    let Some(started) = log.started else {
        return Some(OpenInLive::Unknown);
    };
    project
        .sets
        .iter()
        .any(|set| set.modified.is_some_and(|modified| modified > started))
        .then_some(OpenInLive::SavedSinceStart)
}

/// The project whose folder holds the set Live loaded last, if it is one of `projects`.
pub fn loaded_project<'a>(projects: &'a [Project], live: &LiveStatus) -> Option<&'a Project> {
    let LiveStatus::Running(log) = live else {
        return None;
    };
    let set = log.loaded_set.as_deref()?;
    projects
        .iter()
        .find(|project| is_inside(set, &project.path))
}

/// Whether `file` is inside `folder`, comparing whole path components (so a folder name that starts
/// with a space, or is a prefix of another, is told apart).
fn is_inside(file: &Path, folder: &Path) -> bool {
    file.starts_with(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::category::Category;
    use crate::domain::ids::{ProjectId, Seconds};
    use crate::domain::project::SetFile;

    const BABY: &str =
        "/Users/me/Music/Ableton/Projects/__in_progress/ 28_10_25_baby_cant_u_hear Project";

    fn utc(text: &str) -> Timestamp {
        TimeZone::UTC
            .to_timestamp(text.parse::<DateTime>().unwrap())
            .unwrap()
    }

    /// Lines as Live writes them, from two sessions.
    const LOG: &str = r#"2026-11-20T17:50:00.000001: info: Started: Live 12.4.15 Build: 2026-10-01_aaaa
2026-11-20T17:56:26.089210: info: Loading document "/Users/me/Music/Ableton/Projects/__raw_ideas/ 28_10_25_baby_cant_u_hear Project/ 28_10_25_baby_cant_u_hear.als"
2026-11-20T18:30:00.000000: info: Live App: GlobalExit(): End
2026-12-03T22:34:46.031148: info: Started: Live 12.4.16 Build: 2026-10-30_e33287a1c7
2026-12-03T22:34:47.000000: info: Loading document "/Users/me/Music/Ableton/User Library/Defaults/Creating Tracks/Audio Track/Default Audio Track.als"
2026-12-03T22:34:49.212004: info: Loading document "/Users/me/Music/Ableton/Projects/__in_progress/ 28_10_25_baby_cant_u_hear Project/ 28_10_25_baby_cant_u_hear.als"
2026-12-03T22:34:50.000000: info: Loading document "/Users/me/Music/Ableton/User Library/Defaults/Creating Tracks/MIDI Track/Default MIDI Track.als"
2026-12-03T22:35:00.000000: info: Loaded document was created by Ableton Live 12.4.16
    file:///Users/me/Music/Ableton/Projects/__in_progress/other%20Project/other.als
"#;

    #[test]
    fn the_log_gives_the_last_start_and_the_last_set_loaded_since() {
        let log = read_log(LOG, &TimeZone::UTC);
        assert_eq!(
            log,
            LiveLog {
                started: Some(utc("2026-12-03T22:34:46.031148")),
                loaded_set: Some(Path::new(BABY).join(" 28_10_25_baby_cant_u_hear.als")),
            }
        );
    }

    #[test]
    fn a_set_loaded_in_an_earlier_session_does_not_count() {
        let earlier_only = LOG
            .lines()
            .take(3)
            .chain(std::iter::once(
                "2026-12-03T22:34:46.031148: info: Started: Live 12.4.16 Build: x",
            ))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(read_log(&earlier_only, &TimeZone::UTC).loaded_set, None);
    }

    #[test]
    fn log_times_are_local_time() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let log = read_log(LOG, &berlin);
        assert_eq!(log.started, Some(utc("2026-12-03T21:34:46.031148")));
    }

    #[test]
    fn a_log_without_a_start_or_loads_tells_nothing() {
        for text in [
            "",
            "garbage\nmore garbage",
            "2026-12-03T22:34:46: info: Started: Live x",
        ] {
            let log = read_log(text, &TimeZone::UTC);
            assert_eq!(log.loaded_set, None, "{text:?}");
        }
        assert_eq!(read_log("", &TimeZone::UTC).started, None);
    }

    #[test]
    fn appended_lines_continue_the_log() {
        let (before, after) = LOG.split_at(LOG.find("2026-12-03T22:34:47").unwrap());
        let log = read_more_log(read_log(before, &TimeZone::UTC), after, &TimeZone::UTC);
        assert_eq!(log, read_log(LOG, &TimeZone::UTC));
    }

    #[test]
    fn a_start_in_appended_lines_begins_a_new_session() {
        let log = read_more_log(
            read_log(LOG, &TimeZone::UTC),
            "2026-12-04T09:00:00.000000: info: Started: Live 12.4.16 Build: x\n",
            &TimeZone::UTC,
        );
        assert_eq!(
            log,
            LiveLog {
                started: Some(utc("2026-12-04T09:00:00")),
                loaded_set: None,
            }
        );
    }

    fn baby(set_saved: &str) -> Project {
        Project {
            id: ProjectId::random(),
            name: "28_10_25_baby_cant_u_hear".to_owned(),
            path: PathBuf::from(BABY),
            category: Category::InProgress,
            last_edited: None,
            sets: vec![SetFile {
                file_name: " 28_10_25_baby_cant_u_hear.als".to_owned(),
                modified: Some(utc(set_saved)),
            }],
            bounces: Vec::new(),
            time_spent: Seconds::new(0),
            issue: None,
            label: None,
            duration: None,
        }
    }

    fn running(started: &str, loaded: Option<&str>) -> LiveStatus {
        LiveStatus::Running(LiveLog {
            started: Some(utc(started)),
            loaded_set: loaded.map(PathBuf::from),
        })
    }

    #[test]
    fn a_project_is_open_when_its_set_is_loaded_or_saved_since_live_started() {
        let loaded_here = format!("{BABY}/ 28_10_25_baby_cant_u_hear.als");
        let elsewhere = "/Users/me/Music/Ableton/Projects/__in_progress/other Project/other.als";
        // A folder whose name starts with this one's is another project.
        let longer = format!("{BABY} 2/x.als");
        let unspaced = "/Users/me/Music/Ableton/Projects/__in_progress/28_10_25_baby_cant_u_hear Project/x.als";
        let cases = [
            (LiveStatus::NotRunning, "2026-12-03T23:00:00", None),
            (
                running("2026-12-03T22:00:00", Some(&loaded_here)),
                "2026-11-20T18:25:00",
                Some(OpenInLive::Loaded),
            ),
            (
                running("2026-12-03T22:00:00", Some(elsewhere)),
                "2026-11-20T18:25:00",
                None,
            ),
            (
                running("2026-12-03T22:00:00", Some(unspaced)),
                "2026-11-20T18:25:00",
                None,
            ),
            (
                running("2026-12-03T22:00:00", Some(&longer)),
                "2026-11-20T18:25:00",
                None,
            ),
            (
                running("2026-12-03T22:00:00", Some(elsewhere)),
                "2026-12-03T22:10:00",
                Some(OpenInLive::SavedSinceStart),
            ),
            (
                running("2026-12-03T22:00:00", None),
                "2026-12-03T22:10:00",
                Some(OpenInLive::SavedSinceStart),
            ),
            (
                LiveStatus::Running(LiveLog::default()),
                "2026-11-20T18:25:00",
                Some(OpenInLive::Unknown),
            ),
            (
                LiveStatus::Unknown("cannot read".to_owned()),
                "2026-11-20T18:25:00",
                Some(OpenInLive::Unknown),
            ),
        ];
        for (live, saved, expected) in cases {
            assert_eq!(
                open_in_live(&baby(saved), &live),
                expected,
                "{live:?}, saved {saved}"
            );
        }
    }

    #[test]
    fn the_loaded_project_is_the_one_whose_folder_holds_the_set() {
        let projects = [baby("2026-11-20T18:25:00")];
        let longer = format!("{BABY} 2/x.als");
        let cases = [
            (format!("{BABY}/ 28_10_25_baby_cant_u_hear.als"), true),
            (longer, false),
            ("/elsewhere/x.als".to_owned(), false),
        ];
        for (loaded, found) in cases {
            let live = running("2026-12-03T22:00:00", Some(&loaded));
            assert_eq!(
                loaded_project(&projects, &live).is_some(),
                found,
                "{loaded}"
            );
        }
        assert!(loaded_project(&projects, &LiveStatus::NotRunning).is_none());
    }
}
