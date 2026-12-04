//! Asks the system about Ableton Live (design 7.1): whether a `Live` process runs (`pgrep`), and what
//! its newest `Log.txt` says. Reading Live's log is the one place the app looks into Live's files;
//! it never writes there. Behind a trait so the controller is tested with a fake (S3).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "S3: Ableton Live probe adapter; reads Live's log and runs pgrep"
)]

use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use jiff::tz::TimeZone;

use crate::domain::live::{LiveLog, LiveStatus, read_more_log};

/// Tells whether Live runs and what it has loaded.
pub trait LiveProbe {
    /// Live now. Never fails: what cannot be read is [`LiveStatus::Unknown`], with the reason.
    fn status(&mut self) -> LiveStatus;
}

/// The real probe. On other systems than macOS there is no Live, so it always says not running.
#[derive(Debug)]
pub struct SystemLiveProbe {
    /// `~/Library/Preferences/Ableton`, holding one `Live <version>` folder per installed version.
    prefs: PathBuf,
    /// The program that finds a process by name; replaced by a stand-in script in tests.
    pgrep: PathBuf,
    /// Live writes its log in local time.
    time_zone: TimeZone,
    /// The log read so far. Live appends to it all the time and it grows to a few megabytes, so
    /// each check reads only what was added since.
    cache: Option<CachedLog>,
}

#[derive(Debug)]
struct CachedLog {
    path: PathBuf,
    /// The file's inode, so a new log written at the same path is read from the start.
    inode: u64,
    /// How far it was read: to the end of the last whole line.
    read_to: u64,
    log: LiveLog,
}

impl SystemLiveProbe {
    /// The probe for the user whose home is `home`.
    pub fn new(home: &Path, time_zone: TimeZone) -> Self {
        Self::at(
            home.join("Library/Preferences/Ableton"),
            "pgrep".into(),
            time_zone,
        )
    }

    fn at(prefs: PathBuf, pgrep: PathBuf, time_zone: TimeZone) -> Self {
        Self {
            prefs,
            pgrep,
            time_zone,
            cache: None,
        }
    }

    /// Whether a process named exactly `Live` runs. `pgrep` exits 0 when it finds one, 1 when not.
    fn running(&self) -> Result<bool, String> {
        let output = Command::new(&self.pgrep)
            .args(["-x", "Live"])
            .output()
            .map_err(|error| format!("cannot run {}: {error}", self.pgrep.display()))?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(format!(
                "{} exited with {}",
                self.pgrep.display(),
                output.status
            )),
        }
    }

    /// The newest `Live */Log.txt` (by modification time) and its metadata. A version folder
    /// without a log is skipped; any other error is returned, so an older log is never taken for it.
    fn newest_log(&self) -> Result<(PathBuf, fs::Metadata), String> {
        let cannot_read =
            |path: &Path, error: std::io::Error| format!("cannot read {}: {error}", path.display());
        let entries = fs::read_dir(&self.prefs).map_err(|error| cannot_read(&self.prefs, error))?;
        let mut newest: Option<(SystemTime, PathBuf, fs::Metadata)> = None;
        for entry in entries {
            let entry = entry.map_err(|error| cannot_read(&self.prefs, error))?;
            if !entry.file_name().to_string_lossy().starts_with("Live ") {
                continue;
            }
            let path = entry.path().join("Log.txt");
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(cannot_read(&path, error)),
            };
            let modified = metadata
                .modified()
                .map_err(|error| cannot_read(&path, error))?;
            if newest.as_ref().is_none_or(|(time, ..)| modified > *time) {
                newest = Some((modified, path, metadata));
            }
        }
        newest
            .map(|(_, path, metadata)| (path, metadata))
            .ok_or_else(|| format!("no Live log in {}", self.prefs.display()))
    }

    /// What the newest log says, reading only the lines added since the last check. A line still
    /// being written is left for the next check.
    fn log(&mut self) -> Result<LiveLog, String> {
        let (path, metadata) = self.newest_log()?;
        let (inode, len) = (metadata.ino(), metadata.len());
        let (start, log) = match self.cache.take() {
            Some(cache) if cache.path == path && cache.inode == inode && cache.read_to <= len => {
                (cache.read_to, cache.log)
            }
            _ => (0, LiveLog::default()),
        };
        let cannot_read =
            |error: std::io::Error| format!("cannot read {}: {error}", path.display());
        let mut added = Vec::new();
        if start < len {
            let mut file = fs::File::open(&path).map_err(cannot_read)?;
            file.seek(SeekFrom::Start(start)).map_err(cannot_read)?;
            file.read_to_end(&mut added).map_err(cannot_read)?;
        }
        // Leave a line still being written for the next check.
        let whole = added
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |last| last + 1);
        added.truncate(whole);
        let log = read_more_log(log, &String::from_utf8_lossy(&added), &self.time_zone);
        let read_to = start
            + u64::try_from(added.len())
                .map_err(|error| format!("{} is too big: {error}", path.display()))?;
        self.cache = Some(CachedLog {
            path,
            inode,
            read_to,
            log: log.clone(),
        });
        Ok(log)
    }
}

impl LiveProbe for SystemLiveProbe {
    fn status(&mut self) -> LiveStatus {
        if !cfg!(target_os = "macos") {
            return LiveStatus::NotRunning;
        }
        match self.running() {
            Ok(false) => LiveStatus::NotRunning,
            Ok(true) => match self.log() {
                Ok(log) => LiveStatus::Running(log),
                Err(reason) => LiveStatus::Unknown(format!("Live is running, but {reason}")),
            },
            Err(reason) => LiveStatus::Unknown(reason),
        }
    }
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A `pgrep` stand-in that exits with `code`.
    fn pgrep(dir: &Path, code: i32) -> PathBuf {
        let path = dir.join(format!("pgrep-{code}"));
        fs::write(&path, format!("#!/bin/sh\nexit {code}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn log_line(time: &str, message: &str) -> String {
        format!("{time}: info: {message}\n")
    }

    /// Two installed versions; the newer log (by modification time) holds the current session.
    fn prefs(dir: &Path) -> PathBuf {
        let prefs = dir.join("Ableton");
        for (version, set, second) in [
            ("Live 12.4.15", "old.als", 1_000),
            ("Live 12.4.16", "new.als", 2_000),
        ] {
            let folder = prefs.join(version);
            fs::create_dir_all(&folder).unwrap();
            let text = log_line("2026-12-03T22:34:46.000000", "Started: Live x")
                + &log_line(
                    "2026-12-03T22:34:49.000000",
                    &format!("Loading document \"/p/{set}\""),
                );
            let log = folder.join("Log.txt");
            fs::write(&log, text).unwrap();
            let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(second);
            fs::File::options()
                .write(true)
                .open(&log)
                .unwrap()
                .set_modified(time)
                .unwrap();
        }
        // Not a version folder.
        fs::create_dir_all(prefs.join("Shared")).unwrap();
        prefs
    }

    fn loaded(status: &LiveStatus) -> Option<PathBuf> {
        match status {
            LiveStatus::Running(log) => log.loaded_set.clone(),
            other => panic!("not running: {other:?}"),
        }
    }

    #[test]
    fn running_live_is_read_from_the_newest_log() {
        let dir = tempfile::tempdir().unwrap();
        let mut probe = SystemLiveProbe::at(prefs(dir.path()), pgrep(dir.path(), 0), TimeZone::UTC);
        assert_eq!(loaded(&probe.status()), Some(PathBuf::from("/p/new.als")));
    }

    #[test]
    fn a_changed_log_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = prefs(dir.path());
        let mut probe = SystemLiveProbe::at(prefs.clone(), pgrep(dir.path(), 0), TimeZone::UTC);
        probe.status();
        let log = prefs.join("Live 12.4.16/Log.txt");
        let mut text = fs::read_to_string(&log).unwrap();
        text += &log_line(
            "2026-12-03T22:40:00.000000",
            "Loading document \"/p/later.als\"",
        );
        fs::write(&log, text).unwrap();
        assert_eq!(loaded(&probe.status()), Some(PathBuf::from("/p/later.als")));
    }

    fn append(log: &Path, text: &str) {
        use std::io::Write;
        fs::File::options()
            .append(true)
            .open(log)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    #[test]
    fn lines_read_before_are_not_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = prefs(dir.path());
        let mut probe = SystemLiveProbe::at(prefs.clone(), pgrep(dir.path(), 0), TimeZone::UTC);
        probe.status();
        // Rewrite the first line in place, same length: a probe reading the whole log again would
        // see the new start time.
        let log = prefs.join("Live 12.4.16/Log.txt");
        let mut file = fs::File::options().write(true).open(&log).unwrap();
        std::io::Write::write_all(&mut file, b"2026-12-09").unwrap();
        append(
            &log,
            &log_line(
                "2026-12-03T22:40:00.000000",
                "Loading document \"/p/later.als\"",
            ),
        );
        let LiveStatus::Running(read) = probe.status() else {
            panic!("not running");
        };
        assert_eq!(
            read,
            LiveLog {
                started: Some(
                    TimeZone::UTC
                        .to_timestamp("2026-12-03T22:34:46".parse().unwrap())
                        .unwrap()
                ),
                loaded_set: Some(PathBuf::from("/p/later.als")),
            }
        );
    }

    #[test]
    fn a_line_still_being_written_is_read_once_it_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = prefs(dir.path());
        let mut probe = SystemLiveProbe::at(prefs.clone(), pgrep(dir.path(), 0), TimeZone::UTC);
        let log = prefs.join("Live 12.4.16/Log.txt");
        append(
            &log,
            "2026-12-03T22:40:00.000000: info: Loading document \"/p/la",
        );
        assert_eq!(loaded(&probe.status()), Some(PathBuf::from("/p/new.als")));
        append(&log, "ter.als\"\n");
        assert_eq!(loaded(&probe.status()), Some(PathBuf::from("/p/later.als")));
    }

    #[test]
    fn a_new_log_at_the_same_path_is_read_from_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = prefs(dir.path());
        let mut probe = SystemLiveProbe::at(prefs.clone(), pgrep(dir.path(), 0), TimeZone::UTC);
        probe.status();
        let log = prefs.join("Live 12.4.16/Log.txt");
        // Longer than the old one, and put in its place as a new file.
        let replacement = dir.path().join("Log.txt");
        let text = log_line("2026-12-04T09:00:00.000000", "Started: Live x")
            + &log_line(
                "2026-12-04T09:00:01.000000",
                "Loading document \"/p/a much longer path than before/fresh.als\"",
            );
        fs::write(&replacement, text).unwrap();
        fs::rename(&replacement, &log).unwrap();
        assert_eq!(
            loaded(&probe.status()),
            Some(PathBuf::from("/p/a much longer path than before/fresh.als"))
        );
    }

    #[test]
    fn a_newer_log_that_cannot_be_read_is_not_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = prefs(dir.path());
        let locked = prefs.join("Live 12.4.17");
        fs::create_dir_all(&locked).unwrap();
        fs::write(locked.join("Log.txt"), "").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let status = SystemLiveProbe::at(prefs, pgrep(dir.path(), 0), TimeZone::UTC).status();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        match status {
            LiveStatus::Unknown(reason) => assert!(reason.contains("Live 12.4.17"), "{reason}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_cannot_be_read_is_unknown_with_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            (pgrep(dir.path(), 1), prefs(dir.path()), None),
            (pgrep(dir.path(), 2), prefs(dir.path()), Some("exited with")),
            (
                dir.path().join("no-pgrep"),
                prefs(dir.path()),
                Some("cannot run"),
            ),
            (
                pgrep(dir.path(), 0),
                dir.path().join("missing"),
                Some("Live is running, but cannot read"),
            ),
            (
                pgrep(dir.path(), 0),
                dir.path().to_owned(),
                Some("Live is running, but no Live log"),
            ),
        ];
        for (pgrep, prefs, reason) in cases {
            let status = SystemLiveProbe::at(prefs, pgrep.clone(), TimeZone::UTC).status();
            match (reason, &status) {
                (None, LiveStatus::NotRunning) => {}
                (Some(expected), LiveStatus::Unknown(reason)) => {
                    assert!(reason.contains(expected), "{reason}");
                }
                _ => panic!("{pgrep:?}: {status:?}"),
            }
        }
    }
}
