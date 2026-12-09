//! Persistence: config, journal and labels. Only this layer writes files (E5).

pub mod atomic;
pub mod config;
pub mod config_file;
pub mod durations_file;
pub mod instance_lock;
pub mod journal_file;
pub mod labels_file;
pub mod notes;
