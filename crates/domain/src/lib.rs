//! Klok domain core.
//!
//! Pure business types and rules. This crate must not depend on Tauri, React,
//! SQLx, audio backends or operating-system APIs.

#![forbid(unsafe_code)]

pub mod alarm;
pub mod audio;
pub mod clock;
pub mod duration;
pub mod error;
pub mod ids;
pub mod media;
pub mod occurrence;
pub mod playlist;
pub mod schedule;
pub mod stopwatch;
pub mod time;
pub mod timer;
pub mod weekday;

pub use alarm::{Alarm, Recurrence};
pub use audio::{AlarmAudioQueue, AlarmQueueDecision, DEFAULT_PREVIEW_VOLUME, validate_volume};
pub use clock::{MonotonicClock, MonotonicInstant};
pub use duration::DurationMs;
pub use error::DomainError;
pub use ids::{AlarmId, MediaId, OccurrenceId, PlaylistId, ScanJobId, TimerId};
pub use media::{MediaAvailability, MediaFile, MediaMetadata};
pub use occurrence::{AlarmOccurrence, OccurrenceStatus};
pub use playlist::Playlist;
pub use schedule::AlarmSchedule;
pub use stopwatch::{Stopwatch, StopwatchState};
pub use time::LocalTime;
pub use timer::{Timer, TimerState};
pub use weekday::Weekday;
