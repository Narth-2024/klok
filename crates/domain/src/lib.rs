//! Klok domain core.
//!
//! Pure business types and rules. This crate must not depend on Tauri, React,
//! SQLx, audio backends or operating-system APIs.

#![forbid(unsafe_code)]

pub mod alarm;
pub mod error;
pub mod ids;
pub mod time;
pub mod weekday;

pub use alarm::{Alarm, Recurrence};
pub use error::DomainError;
pub use ids::AlarmId;
pub use time::LocalTime;
pub use weekday::Weekday;
