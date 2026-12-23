//! Infrastructure adapters for Klok.
//!
//! Provides the system clock and SQLite/SQLx persistence adapters. Audio,
//! media indexing and native scheduler adapters arrive in later phases.

#![forbid(unsafe_code)]

pub mod alarm_repository;
pub mod clock;
pub mod database;
pub mod occurrence_repository;
pub mod settings_repository;
pub mod timer_repository;

pub use alarm_repository::SqliteAlarmRepository;
pub use clock::SystemClock;
pub use database::SqliteDatabase;
pub use occurrence_repository::SqliteOccurrenceRepository;
pub use settings_repository::SqliteSettingsRepository;
pub use timer_repository::SqliteTimerRepository;
