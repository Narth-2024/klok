//! Application layer for Klok.
//!
//! Use cases orchestrate domain rules through ports. Concrete adapters live in
//! `klok-infrastructure`, `klok-platform` and the Tauri shell.

#![forbid(unsafe_code)]

pub mod alarm;
pub mod app_error;
pub mod audio;
pub mod backup;
pub mod clock;
pub mod media;
pub mod playlist;
pub mod ports;
pub mod ring;
pub mod scheduler;
pub mod settings;
pub mod testing;

pub use alarm::{FireOccurrence, FireOutcome, ScheduleNextOccurrence};
pub use app_error::AppError;
pub use audio::{
    ActiveAlarmState, AlarmAudioRequest, AlarmAudioService, AlarmStartOutcome, AlarmStartStatus,
    AlarmStopOutcome, AlarmStopStatus, AudioEngine, AudioStateSnapshot, FallbackReason,
    PreviewMedia, PreviewState,
};
pub use backup::{BackupContent, BackupDocument, BackupService, BackupSummary};
pub use media::{RefreshMediaAvailability, RelinkMedia, ScanMediaLibrary, SearchMedia};
pub use playlist::PlaylistService;
pub use ring::{RingOccurrence, RingOutcome};
pub use scheduler::{
    ReconcileAlarms, ReconcileReport, SchedulerBackend, SchedulerCapabilities, trigger_at_utc,
};
