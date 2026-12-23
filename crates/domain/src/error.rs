use thiserror::Error;

/// Errors produced by domain invariants.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("local time must use HH:MM or HH:MM:SS with a valid 24-hour time: {0}")]
    InvalidLocalTime(String),

    #[error("weekday must be between 1 (Monday) and 7 (Sunday): {0}")]
    InvalidWeekday(u8),

    #[error("invalid IANA timezone: {0}")]
    InvalidTimezone(String),

    #[error("weekly recurrence must contain at least one weekday")]
    EmptyRecurrence,

    #[error("volume must be between 0.0 and 1.0")]
    InvalidVolume,

    #[error("local time does not resolve to a valid instant in this timezone")]
    UnresolvableLocalTime,

    #[error("invalid occurrence state transition")]
    InvalidOccurrenceTransition,

    #[error("persisted occurrence data violates invariants")]
    InvalidOccurrenceData,

    #[error("snooze time must be after the current instant")]
    InvalidSnooze,

    #[error("timer duration must be greater than zero")]
    InvalidDuration,

    #[error("invalid timer state transition")]
    InvalidTimerTransition,

    #[error("persisted timer data violates invariants")]
    InvalidTimerData,

    #[error("invalid stopwatch state transition")]
    InvalidStopwatchTransition,

    #[error("persisted media data violates invariants")]
    InvalidMediaData,

    #[error("playlist name must not be empty")]
    EmptyPlaylistName,

    #[error("persisted playlist data violates invariants")]
    InvalidPlaylistData,

    #[error("media item is already in the playlist")]
    DuplicatePlaylistItem,

    #[error("playlist reorder must contain the current items exactly once")]
    InvalidPlaylistOrder,
}
