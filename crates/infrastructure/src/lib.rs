//! Infrastructure adapters for Klok.
//!
//! Provides the system clock, SQLite/SQLx persistence adapters, the local
//! media scanner and the Rodio/CPAL audio output adapter. Native scheduler
//! adapters arrive in later phases.

#![forbid(unsafe_code)]

pub mod alarm_repository;
pub mod backup_repository;
pub mod clock;
pub mod database;
pub mod media_repository;
pub mod media_scanner;
pub mod monotonic;
pub mod occurrence_repository;
pub mod playlist_repository;
pub mod rodio_audio;
pub mod settings_repository;
pub mod timer_repository;

pub use alarm_repository::SqliteAlarmRepository;
pub use backup_repository::SqliteBackupRepository;
pub use clock::SystemClock;
pub use database::SqliteDatabase;
pub use media_repository::SqliteMediaRepository;
pub use media_scanner::FileSystemMediaScanner;
pub use monotonic::SystemMonotonicClock;
pub use occurrence_repository::SqliteOccurrenceRepository;
pub use playlist_repository::SqlitePlaylistRepository;
pub use rodio_audio::{
    DecodedAudioInfo, RodioAudioOutput, SUPPORTED_AUDIO_FORMATS, probe_audio_file,
};
pub use settings_repository::SqliteSettingsRepository;
pub use timer_repository::SqliteTimerRepository;
