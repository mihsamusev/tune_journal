//! Persistence: config, journal and the `ableton-timer` import. Only this layer writes files (E5).

pub mod atomic;
pub mod config;
pub mod config_file;
pub mod instance_lock;
pub mod journal_file;
pub mod legacy;
pub mod notes;
