//! Infrastructure adapters for Klok.
//!
//! Phase 0 provides the system clock adapter. SQLite persistence, audio,
//! media indexing and scheduler adapters arrive in later phases.

#![forbid(unsafe_code)]

pub mod clock;

pub use clock::SystemClock;
