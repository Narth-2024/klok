use klok_domain::{AlarmId, DomainError, MediaId, OccurrenceId, PlaylistId};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error("{0}")]
    Validation(String),

    #[error("occurrence not found: {0}")]
    OccurrenceNotFound(OccurrenceId),

    #[error("alarm not found: {0}")]
    AlarmNotFound(AlarmId),

    #[error("database error: {0}")]
    Database(String),

    #[error("database failed integrity check: {0}")]
    DatabaseCorrupted(String),

    #[error("database migration failed: {0}")]
    Migration(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("media not found: {0}")]
    MediaNotFound(MediaId),

    #[error("playlist not found: {0}")]
    PlaylistNotFound(PlaylistId),

    #[error("media is already indexed at path: {0}")]
    MediaAlreadyExists(String),

    #[error("scan root not found: {0}")]
    PathNotFound(String),

    #[error("permission denied while accessing: {0}")]
    PermissionDenied(String),

    #[error("unsupported media format: {0}")]
    UnsupportedMediaFormat(String),

    #[error("failed to read media metadata: {0}")]
    MediaProbe(String),

    #[error("audio output device unavailable: {0}")]
    AudioDeviceUnavailable(String),

    #[error("failed to decode audio: {0}")]
    AudioDecoder(String),

    #[error("audio playback failed: {0}")]
    AudioPlayback(String),

    #[error("scheduler error: {0}")]
    Scheduler(String),
}
