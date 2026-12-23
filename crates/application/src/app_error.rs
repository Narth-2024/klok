use klok_domain::{DomainError, OccurrenceId};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error("occurrence not found: {0}")]
    OccurrenceNotFound(OccurrenceId),

    #[error("database error: {0}")]
    Database(String),

    #[error("database failed integrity check: {0}")]
    DatabaseCorrupted(String),

    #[error("database migration failed: {0}")]
    Migration(String),

    #[error("storage error: {0}")]
    Storage(String),
}
