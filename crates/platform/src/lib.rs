//! Platform traits and native adapters for Klok.
//!
//! Native scheduling, autostart, tray and notification adapters land in
//! Phase 5. Phase 0 only exposes basic target detection so later code can
//! branch on capabilities instead of hard-coded assumptions.

#![forbid(unsafe_code)]

/// Operating system family targeted by the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatingSystem {
    Windows,
    Linux,
    Android,
    Other,
}

/// Basic compile-time platform information.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformInfo {
    pub os: OperatingSystem,
    pub arch: &'static str,
}

pub const fn current() -> PlatformInfo {
    let os = if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else if cfg!(target_os = "android") {
        OperatingSystem::Android
    } else if cfg!(target_os = "linux") {
        OperatingSystem::Linux
    } else {
        OperatingSystem::Other
    };

    PlatformInfo {
        os,
        arch: std::env::consts::ARCH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_compile_time_architecture() {
        assert!(!current().arch.is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detects_linux() {
        assert_eq!(current().os, OperatingSystem::Linux);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn detects_windows() {
        assert_eq!(current().os, OperatingSystem::Windows);
    }
}
