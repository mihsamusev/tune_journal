//! The current time, behind a trait so tests control it (S3, X4).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "S3: system clock adapter"
)]

use std::time::SystemTime;

use jiff::Timestamp;

/// Tells the time.
pub trait Clock {
    /// Now.
    fn now(&self) -> Timestamp;
}

/// The operating system's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        // A clock before 1970 or past jiff's range is not a state worth failing on: the time is only
        // used to pause between note saves.
        Timestamp::try_from(SystemTime::now()).unwrap_or(Timestamp::UNIX_EPOCH)
    }
}
