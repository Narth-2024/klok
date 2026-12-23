use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, Utc};
use klok_domain::{Alarm, AlarmId, AlarmOccurrence, DurationMs, OccurrenceId, TimerId, TimerState};
use serde_json::Value;
use std::collections::BTreeMap;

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
#[async_trait]
pub trait OccurrenceRepository: Send + Sync {
    async fn get(&self, id: OccurrenceId) -> Result<Option<AlarmOccurrence>, AppError>;

    /// Insert or update an occurrence keyed by its deterministic ID.
    async fn save(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError>;

    /// Occurrences for an alarm ordered by scheduled UTC instant.
    async fn list_by_alarm(&self, alarm_id: AlarmId) -> Result<Vec<AlarmOccurrence>, AppError>;

    /// Delete an occurrence. Returns whether a row existed.
    async fn delete(&self, id: OccurrenceId) -> Result<bool, AppError>;
}

/// Port for alarm CRUD. Saving an alarm atomically replaces its repeat days.
#[async_trait]
pub trait AlarmRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<Alarm>, AppError>;

    async fn get(&self, id: AlarmId) -> Result<Option<Alarm>, AppError>;

    /// Insert or update an alarm and its repeat days in one transaction.
    async fn save(&self, alarm: &Alarm) -> Result<(), AppError>;

    /// Delete an alarm, cascading repeat days and occurrences.
    async fn delete(&self, id: AlarmId) -> Result<bool, AppError>;
}

/// Port for structured application settings stored as JSON values.
#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Value>, AppError>;

    /// Insert or update a value, recording the provided UTC update instant.
    async fn set(
        &self,
        key: &str,
        value: &Value,
        updated_at: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn delete(&self, key: &str) -> Result<bool, AppError>;

    async fn list(&self) -> Result<BTreeMap<String, Value>, AppError>;
}

/// Persistable state of a timer session.
///
/// The in-process domain `Timer` uses a monotonic clock for edge-case-free
/// countdowns. Persistence stores the remaining time plus wall-clock metadata
/// so a later process can decide whether to resume, complete or tick again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerSnapshot {
    pub id: TimerId,
    pub duration: DurationMs,
    pub state: TimerState,
    pub remaining: DurationMs,
    pub started_at_utc: Option<DateTime<Utc>>,
    pub paused_at_utc: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

/// Port for persisting timer session state.
#[async_trait]
pub trait TimerRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<TimerSnapshot>, AppError>;

    async fn get(&self, id: TimerId) -> Result<Option<TimerSnapshot>, AppError>;

    async fn save(&self, timer: &TimerSnapshot) -> Result<(), AppError>;

    async fn delete(&self, id: TimerId) -> Result<bool, AppError>;
}
