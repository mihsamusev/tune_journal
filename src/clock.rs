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
        // A system time outside jiff's range (years -9999 to 9999) cannot happen on a real machine.
        // If it did, the epoch would at worst close a timer span before it started, which counts
        // zero (design 6.2: a clock set back never makes negative time).
        Timestamp::try_from(SystemTime::now()).unwrap_or(Timestamp::UNIX_EPOCH)
    }
}
