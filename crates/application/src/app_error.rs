use klok_domain::{DomainError, OccurrenceId};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error("occurrence not found: {0}")]
    OccurrenceNotFound(OccurrenceId),

    #[error("storage error: {0}")]
    Storage(String),
}
