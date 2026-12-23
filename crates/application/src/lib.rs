//! Application layer for Klok.
//!
//! Use cases orchestrate domain rules through ports. Concrete adapters live in
//! `klok-infrastructure`, `klok-platform` and the Tauri shell.

#![forbid(unsafe_code)]

pub mod clock;
pub mod ports;
