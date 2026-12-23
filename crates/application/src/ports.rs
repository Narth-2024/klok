use chrono::{DateTime, FixedOffset, Utc};
use klok_domain::{AlarmOccurrence, OccurrenceId};

use crate::AppError;

/// Port for reading civil and absolute time.
///
/// Infrastructure provides the real implementation; tests provide deterministic
/// fakes so no sleep or real waiting is required.
pub trait Clock: Send + Sync {
    /// Current instant in UTC.
    fn now_utc(&self) -> DateTime<Utc>;

    /// Current civil time with the local UTC offset.
    fn local_now(&self) -> DateTime<FixedOffset>;

    /// IANA timezone identifier when the platform can resolve it.
    fn timezone_id(&self) -> String;
}

/// Port for registering and cancelling future occurrences in an external
/// scheduler (operating-system scheduler or in-process fallback).
pub trait SchedulerPort: Send + Sync {
    /// Register an occurrence. Implementations must be idempotent by
    /// `occurrence.id()`.
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError>;

    /// Cancel a previously registered occurrence; absent entries are ignored.
    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError>;
}

/// Port for persisting alarm occurrences before external effects happen.
pub trait OccurrenceRepository: Send + Sync {
    fn get(&self, id: OccurrenceId) -> Result<Option<AlarmOccurrence>, AppError>;

    /// Insert or update an occurrence keyed by its deterministic ID.
    fn save(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError>;
}
