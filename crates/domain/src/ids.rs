use std::fmt;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::DomainError;

/// Identifier for an alarm. Generated as a time-ordered UUID v7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AlarmId(Uuid);

impl AlarmId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for AlarmId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AlarmId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Deterministic identifier for a concrete alarm occurrence.
///
/// Generated from `alarm_id` and the scheduled UTC instant so the same
/// occurrence always receives the same ID across callbacks and restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OccurrenceId(Uuid);

impl OccurrenceId {
    pub fn deterministic(alarm_id: AlarmId, scheduled_at_utc: DateTime<Utc>) -> Self {
        let timestamp = scheduled_at_utc.to_rfc3339_opts(SecondsFormat::Secs, true);
        let name = format!("klok:occurrence:{alarm_id}:{timestamp}");
        Self(Uuid::new_v5(&Uuid::NAMESPACE_URL, name.as_bytes()))
    }

    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl fmt::Display for OccurrenceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Identifier for a timer session. Generated as a time-ordered UUID v7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TimerId(Uuid);

impl TimerId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for TimerId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for TimerId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Identifier for an indexed media file. Generated as a time-ordered UUID v7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MediaId(Uuid);

impl MediaId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Parses a UUID string previously stored as a media reference (for
    /// example `alarms.sound_id`).
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Uuid::parse_str(value)
            .map(Self)
            .map_err(|_| DomainError::InvalidMediaData)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for MediaId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for MediaId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Identifier for a local playlist. Generated as a time-ordered UUID v7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlaylistId(Uuid);

impl PlaylistId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for PlaylistId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for PlaylistId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Identifier for one media scan/import job. Generated as UUID v7 so jobs are
/// time-ordered and progress events can be correlated by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ScanJobId(Uuid);

impl ScanJobId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for ScanJobId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ScanJobId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn generates_distinct_uuid_v7_identifiers() {
        let first = AlarmId::new();
        let second = AlarmId::new();

        assert_ne!(first, second);
        assert_eq!(first.as_uuid().get_version_num(), 7);
        assert_eq!(second.as_uuid().get_version_num(), 7);
    }

    #[test]
    fn occurrence_id_is_deterministic_and_depends_on_alarm_and_instant() {
        let alarm_id = AlarmId::new();
        let scheduled = Utc.with_ymd_and_hms(2026, 12, 25, 10, 30, 0).unwrap();
        let other_instant = Utc.with_ymd_and_hms(2026, 12, 25, 10, 30, 1).unwrap();

        let first = OccurrenceId::deterministic(alarm_id, scheduled);
        let repeated = OccurrenceId::deterministic(alarm_id, scheduled);
        let other_time = OccurrenceId::deterministic(alarm_id, other_instant);
        let other_alarm = OccurrenceId::deterministic(AlarmId::new(), scheduled);

        assert_eq!(first, repeated);
        assert_ne!(first, other_time);
        assert_ne!(first, other_alarm);
        assert_eq!(first.as_uuid().get_version_num(), 5);
    }

    #[test]
    fn timer_id_is_uuid_v7() {
        let timer_id = TimerId::new();
        assert_eq!(timer_id.as_uuid().get_version_num(), 7);
    }

    #[test]
    fn media_playlist_and_scan_job_ids_are_uuid_v7() {
        assert_eq!(MediaId::new().as_uuid().get_version_num(), 7);
        assert_eq!(PlaylistId::new().as_uuid().get_version_num(), 7);
        assert_eq!(ScanJobId::new().as_uuid().get_version_num(), 7);
        assert_ne!(MediaId::new(), MediaId::new());
    }
}
