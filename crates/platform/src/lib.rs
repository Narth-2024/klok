//! Platform detection and native adapters for Klok.
//!
//! Provides the process scheduler fallback, Linux `systemd --user` and Windows
//! Task Scheduler adapters, login autostart management, headless `--ring`
//! argument parsing and reliability capability reporting. Native adapters are
//! selected only when the corresponding OS facility responds; otherwise the
//! process fallback is used and reported explicitly.

#![forbid(unsafe_code)]

pub mod args;
pub mod autostart;
pub mod notifications;
pub mod process_scheduler;
pub mod systemd;
pub mod windows_task;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use klok_application::SchedulerCapabilities;
use klok_application::ports::SchedulerPort;
use serde::Serialize;

pub use args::{LaunchMode, parse_launch_mode};
pub use autostart::AutostartStatus;
pub use notifications::send as notify;
pub use process_scheduler::ProcessScheduler;
pub use systemd::SystemdUserScheduler;
pub use windows_task::WindowsTaskScheduler;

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

pub const fn os_name(os: OperatingSystem) -> &'static str {
    match os {
        OperatingSystem::Windows => "windows",
        OperatingSystem::Linux => "linux",
        OperatingSystem::Android => "android",
        OperatingSystem::Other => "other",
    }
}

/// Selected scheduler and optional process fallback worker source.
pub struct SchedulerRuntime {
    pub scheduler: Arc<dyn SchedulerPort>,
    /// Present when the active scheduler is the in-process fallback.
    pub process_fallback: Option<Arc<ProcessScheduler>>,
}

impl SchedulerRuntime {
    pub fn capabilities(&self) -> SchedulerCapabilities {
        self.scheduler.capabilities()
    }
}

/// Selects the best available scheduler for this session.
///
/// Native schedulers are used only when the session facility is reachable.
/// If unit/task creation cannot even resolve its directory, the process
/// fallback is selected so the app remains functional.
pub fn create_scheduler(executable: &Path) -> SchedulerRuntime {
    #[cfg(target_os = "linux")]
    {
        if SystemdUserScheduler::is_available()
            && let Ok(systemd) = SystemdUserScheduler::try_new(executable)
        {
            return SchedulerRuntime {
                scheduler: Arc::new(systemd),
                process_fallback: None,
            };
        }
    }

    #[cfg(target_os = "windows")]
    {
        if WindowsTaskScheduler::is_available()
            && let Ok(task_scheduler) = WindowsTaskScheduler::try_new(executable)
        {
            return SchedulerRuntime {
                scheduler: Arc::new(task_scheduler),
                process_fallback: None,
            };
        }
    }

    let process = Arc::new(ProcessScheduler::new());
    SchedulerRuntime {
        scheduler: process.clone(),
        process_fallback: Some(process),
    }
}

/// Snapshot of platform integrations shown on the settings/status screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformReport {
    pub os: &'static str,
    pub arch: &'static str,
    pub session_type: String,
    pub systemd_user_available: bool,
    pub autostart: AutostartStatus,
    pub tray_supported: bool,
    pub notifications_supported: bool,
    pub notifications_detail: String,
    pub notes: Vec<String>,
}

pub fn report() -> PlatformReport {
    let info = current();
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_owned());
    let systemd_user_available = cfg!(target_os = "linux") && command_available("systemctl");

    let tray_supported = match info.os {
        OperatingSystem::Windows => true,
        OperatingSystem::Linux => {
            std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
        }
        _ => false,
    };
    let notifications_supported = match info.os {
        OperatingSystem::Windows => true,
        OperatingSystem::Linux => command_available("notify-send"),
        _ => false,
    };
    let notifications_detail = match info.os {
        OperatingSystem::Windows => "Notificações nativas do Windows disponíveis.".to_owned(),
        OperatingSystem::Linux if notifications_supported => {
            "Notificações via notify-send disponíveis.".to_owned()
        }
        OperatingSystem::Linux => "notify-send não encontrado no PATH.".to_owned(),
        _ => "Notificações não suportadas nesta plataforma.".to_owned(),
    };

    let mut notes = Vec::new();
    if info.os == OperatingSystem::Linux {
        if std::env::var("XDG_CURRENT_DESKTOP")
            .map(|desktop| desktop.to_ascii_lowercase().contains("gnome"))
            .unwrap_or(false)
        {
            notes.push(
                "GNOME pode exigir extensão de bandeja (AppIndicator) para exibir o ícone."
                    .to_owned(),
            );
        }
        if !systemd_user_available {
            notes.push(
                "systemd --user não detectado: o fallback em processo será usado enquanto o Klok estiver aberto."
                    .to_owned(),
            );
        }
        notes.push(
            "Acordar o computador da suspensão depende de RTC/firmware e configuração de energia; não é garantido."
                .to_owned(),
        );
    }
    if info.os == OperatingSystem::Windows {
        notes.push(
            "WakeToRun é solicitado ao Task Scheduler, mas suspensão moderna, hibernação e políticas de energia podem impedir o despertar."
                .to_owned(),
        );
    }
    if !tray_supported {
        notes.push("Bandeja não detectada: mantenha o app aberto para receber alarmes.".to_owned());
    }

    PlatformReport {
        os: os_name(info.os),
        arch: info.arch,
        session_type,
        systemd_user_available,
        autostart: autostart::status(),
        tray_supported,
        notifications_supported,
        notifications_detail,
        notes,
    }
}

pub fn autostart_status() -> AutostartStatus {
    autostart::status()
}

pub fn set_autostart(
    enabled: bool,
    executable: &Path,
) -> Result<AutostartStatus, klok_application::AppError> {
    autostart::set_enabled(enabled, executable)
}

fn command_available(program: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate: PathBuf = dir.join(program);
        if candidate.is_file() {
            return true;
        }
        #[cfg(target_os = "windows")]
        {
            for suffix in ["exe", "cmd", "bat"] {
                if dir.join(format!("{program}.{suffix}")).is_file() {
                    return true;
                }
            }
        }
    }
    false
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

    #[test]
    fn platform_report_contains_truthful_notes() {
        let report = report();
        assert!(!report.os.is_empty());
        assert!(!report.session_type.is_empty());
        if report.os == "linux" {
            assert!(
                report
                    .notes
                    .iter()
                    .any(|note| note.to_lowercase().contains("suspensão"))
            );
        }
    }
}
