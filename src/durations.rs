//! Reads bounce durations on a background thread, so a scan of many projects never waits on
//! decoding (design 6.7). Behind a trait so the controller is tested with a fake (S3).

use std::collections::BTreeSet;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

use jiff::Timestamp;

use crate::audio::{self, PlayError};
use crate::domain::duration::TrackDuration;

/// A file to read, as it was when asked for: a result is filed under the version it was read from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DurationRequest {
    /// The audio file.
    pub file: PathBuf,
    /// Its modification time when it was asked for.
    pub modified: Option<Timestamp>,
}

/// What reading a file came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It was decoded: its duration, `None` if it is not audio the decoder can measure. Worth
    /// remembering until the file changes.
    Read(Option<TrackDuration>),
    /// It could not be opened (permission, a drive gone), or the reader stopped: ask again later.
    NotRead,
}

/// Reads the length of audio files.
pub trait DurationReader {
    /// Queues `files` to be read, in order.
    fn request(&mut self, files: Vec<DurationRequest>);
    /// Requests answered since the last call. Every request is answered once, if only with
    /// [`Outcome::NotRead`].
    fn take_read(&mut self) -> Vec<(DurationRequest, Outcome)>;
}

/// Measures one file; [`audio::length`] in the app.
type Measure = fn(&Path) -> Result<Option<Duration>, PlayError>;

/// The real reader: one thread, started with the first request, that decodes files in turn. A
/// thread that cannot start, or ends, answers what it was given as not read, and the next request
/// starts another.
#[derive(Debug)]
pub struct BackgroundReader {
    measure: Measure,
    worker: Option<Worker>,
    /// Sent to the thread and not answered yet.
    sent: BTreeSet<DurationRequest>,
    /// Answered without being read, waiting for [`DurationReader::take_read`].
    not_read: Vec<DurationRequest>,
}

#[derive(Debug)]
struct Worker {
    requests: Sender<DurationRequest>,
    results: Receiver<(DurationRequest, Outcome)>,
}

impl Default for BackgroundReader {
    fn default() -> Self {
        Self::measuring_with(audio::length)
    }
}

impl BackgroundReader {
    fn measuring_with(measure: Measure) -> Self {
        Self {
            measure,
            worker: None,
            sent: BTreeSet::new(),
            not_read: Vec::new(),
        }
    }

    /// The thread, started if there is none; `None` if the system refuses one.
    fn worker(&mut self) -> Option<&Worker> {
        if self.worker.is_none() {
            let measure = self.measure;
            let (requests, queue) = mpsc::channel::<DurationRequest>();
            let (done, results) = mpsc::channel();
            // The thread ends when the reader is dropped: the queue closes, or no one takes results.
            let started = thread::Builder::new()
                .name("durations".to_owned())
                .spawn(move || {
                    for request in queue {
                        let outcome = read(measure, &request.file);
                        if done.send((request, outcome)).is_err() {
                            break;
                        }
                    }
                });
            if started.is_ok() {
                self.worker = Some(Worker { requests, results });
            }
        }
        self.worker.as_ref()
    }
}

/// Reads one file. A decoder that panics on a broken file makes it unreadable, not the thread gone.
fn read(measure: Measure, file: &Path) -> Outcome {
    match panic::catch_unwind(AssertUnwindSafe(|| measure(file))) {
        Ok(Ok(length)) => Outcome::Read(length.map(TrackDuration::rounded)),
        Ok(Err(PlayError::File { .. })) => Outcome::NotRead,
        Ok(Err(_)) | Err(_) => Outcome::Read(None),
    }
}

impl DurationReader for BackgroundReader {
    fn request(&mut self, files: Vec<DurationRequest>) {
        for request in files {
            let sent = self
                .worker()
                .is_some_and(|worker| worker.requests.send(request.clone()).is_ok());
            if sent {
                self.sent.insert(request);
            } else {
                self.worker = None;
                self.not_read.push(request);
            }
        }
    }

    fn take_read(&mut self) -> Vec<(DurationRequest, Outcome)> {
        let mut answered = Vec::new();
        if let Some(worker) = &self.worker {
            loop {
                match worker.results.try_recv() {
                    Ok((request, outcome)) => {
                        self.sent.remove(&request);
                        answered.push((request, outcome));
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        // The thread ended: what it had is not coming.
                        self.worker = None;
                        self.not_read.extend(std::mem::take(&mut self.sent));
                        break;
                    }
                }
            }
        }
        answered.extend(
            self.not_read
                .drain(..)
                .map(|request| (request, Outcome::NotRead)),
        );
        answered
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn requests(dir: &Path, names: &[&str]) -> Vec<DurationRequest> {
        names
            .iter()
            .map(|name| DurationRequest {
                file: dir.join(name),
                modified: None,
            })
            .collect()
    }

    /// Takes answers until `count` have come, without a clock: the thread answers in order.
    fn answers(reader: &mut BackgroundReader, count: usize) -> Vec<Outcome> {
        let mut read = Vec::new();
        while read.len() < count {
            read.extend(reader.take_read().into_iter().map(|(_, outcome)| outcome));
            thread::yield_now();
        }
        read
    }

    #[test]
    fn files_are_read_in_the_background_and_ones_that_cannot_be_opened_are_not_read() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut reader = BackgroundReader::default();
        reader.request(requests(&fixtures, &["silence v1.mp3", "missing v1.mp3"]));
        assert_eq!(
            answers(&mut reader, 2),
            [
                Outcome::Read(Some(TrackDuration::from_secs(1))),
                Outcome::NotRead
            ]
        );
    }

    #[test]
    fn a_file_the_decoder_panics_on_is_unreadable_and_the_next_one_is_still_read() {
        let measure: Measure = |file| {
            assert!(!file.ends_with("broken v1.mp3"), "decoder bug");
            Ok(Some(Duration::from_secs(220)))
        };
        let mut reader = BackgroundReader::measuring_with(measure);
        reader.request(requests(Path::new("/v"), &["broken v1.mp3", "fine v1.mp3"]));
        assert_eq!(
            answers(&mut reader, 2),
            [
                Outcome::Read(None),
                Outcome::Read(Some(TrackDuration::from_secs(220)))
            ]
        );
    }
}
