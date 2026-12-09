//! A duration reader that answers from a table, when the test lets it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::domain::duration::TrackDuration;
use crate::durations::{DurationReader, DurationRequest, Outcome};

/// Answers each request from `lengths` as they are when it is asked (a file not listed is not
/// audio; one in `unopenable` cannot be opened). Answers wait in a queue, as on a busy thread: all
/// go at the next [`DurationReader::take_read`], or, while `hold` is set, only those
/// [`Self::release`] lets through.
#[derive(Debug, Clone, Default)]
pub struct FakeDurationReader {
    pub lengths: Rc<RefCell<BTreeMap<PathBuf, TrackDuration>>>,
    pub unopenable: Rc<RefCell<BTreeSet<PathBuf>>>,
    /// Every request, in order.
    pub asked: Rc<RefCell<Vec<DurationRequest>>>,
    pub hold: Rc<Cell<bool>>,
    released: Rc<Cell<usize>>,
    queued: Rc<RefCell<Vec<(DurationRequest, Outcome)>>>,
}

impl FakeDurationReader {
    /// `file` lasts `seconds`.
    pub fn set(&self, file: &str, seconds: u64) {
        self.lengths
            .borrow_mut()
            .insert(file.into(), TrackDuration::from_secs(seconds));
    }

    /// The files asked for, in order.
    pub fn asked_files(&self) -> Vec<PathBuf> {
        self.asked
            .borrow()
            .iter()
            .map(|request| request.file.clone())
            .collect()
    }

    /// While held, lets the next `count` answers through.
    pub fn release(&self, count: usize) {
        self.released.set(self.released.get() + count);
    }
}

impl DurationReader for FakeDurationReader {
    fn request(&mut self, files: Vec<DurationRequest>) {
        self.asked.borrow_mut().extend(files.iter().cloned());
        let lengths = self.lengths.borrow();
        let unopenable = self.unopenable.borrow();
        self.queued
            .borrow_mut()
            .extend(files.into_iter().map(|request| {
                let outcome = if unopenable.contains(&request.file) {
                    Outcome::NotRead
                } else {
                    Outcome::Read(lengths.get(&request.file).copied())
                };
                (request, outcome)
            }));
    }

    fn take_read(&mut self) -> Vec<(DurationRequest, Outcome)> {
        let mut queued = self.queued.borrow_mut();
        let count = if self.hold.get() {
            self.released.replace(0).min(queued.len())
        } else {
            queued.len()
        };
        queued.drain(..count).collect()
    }
}
