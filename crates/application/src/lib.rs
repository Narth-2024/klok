//! Application layer for Klok.
//!
//! Use cases orchestrate domain rules through ports. Concrete adapters live in
//! `klok-infrastructure`, `klok-platform` and the Tauri shell.

#![forbid(unsafe_code)]

pub mod alarm;
pub mod app_error;
pub mod clock;
pub mod ports;
pub mod testing;

pub use alarm::{FireOccurrence, FireOutcome, ScheduleNextOccurrence};
pub use app_error::AppError;
