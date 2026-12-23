use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{DateTime, Utc};
use klok_application::ports::SchedulerPort;
use klok_application::{AppError, SchedulerBackend, SchedulerCapabilities, trigger_at_utc};
use klok_domain::{AlarmOccurrence, OccurrenceId};
use uuid::Uuid;

const UNIT_PREFIX: &str = "klok-alarm-";

/// Linux `systemd --user` timer scheduler.
///
/// Each occurrence is rendered as a pair of user units under
/// `$XDG_CONFIG_HOME/systemd/user`: a one-shot service that runs
/// `<exe> --ring <occurrence_id>` and a timer with `Persistent=true` so missed
/// runs are recovered after a login/reboot. Wake from suspend is intentionally
/// not promised (`WakeSystem` requires privileged configuration on most
/// distributions).
pub struct SystemdUserScheduler {
    units_dir: PathBuf,
    systemctl: PathBuf,
    executable: PathBuf,
}

impl SystemdUserScheduler {
    /// Creates an adapter using the real `systemctl` and the user unit folder.
    pub fn try_new(executable: &Path) -> Result<Self, AppError> {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .ok_or_else(|| {
                AppError::Scheduler(
                    "não foi possível resolver XDG_CONFIG_HOME/HOME para units systemd".to_owned(),
                )
            })?;
        Ok(Self {
            units_dir: config_home.join("systemd").join("user"),
            systemctl: PathBuf::from("systemctl"),
            executable: executable.to_path_buf(),
        })
    }

    /// Constructor with explicit paths, used by tests and diagnostics.
    pub fn with_commands(
        units_dir: impl Into<PathBuf>,
        systemctl: impl Into<PathBuf>,
        executable: impl Into<PathBuf>,
    ) -> Self {
        Self {
            units_dir: units_dir.into(),
            systemctl: systemctl.into(),
            executable: executable.into(),
        }
    }

    /// Whether a usable `systemd --user` manager responds in this session.
    pub fn is_available() -> bool {
        Command::new("systemctl")
            .args(["--user", "show-environment"])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn timer_name(id: OccurrenceId) -> String {
        format!("{UNIT_PREFIX}{id}.timer")
    }

    fn service_name(id: OccurrenceId) -> String {
        format!("{UNIT_PREFIX}{id}.service")
    }

    fn run_systemctl(&self, args: &[&str]) -> Result<(), AppError> {
        let output = Command::new(&self.systemctl)
            .arg("--user")
            .args(args)
            .output()
            .map_err(|error| {
                AppError::Scheduler(format!(
                    "falha ao executar {} --user {}: {error}",
                    self.systemctl.display(),
                    args.join(" ")
                ))
            })?;
        if output.status.success() {
            return Ok(());
        }
        Err(AppError::Scheduler(format!(
            "{} --user {} falhou: {}",
            self.systemctl.display(),
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

/// Renders the `.service` unit for one occurrence.
pub fn render_service_unit(executable: &Path, occurrence_id: OccurrenceId) -> String {
    format!(
        "[Unit]\n\
         Description=Klok alarm {occurrence_id}\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart={} --ring {occurrence_id}\n",
        systemd_exec_quote(executable)
    )
}

/// Renders the `.timer` unit for one occurrence.
pub fn render_timer_unit(occurrence_id: OccurrenceId, trigger_at_utc: DateTime<Utc>) -> String {
    let calendar = trigger_at_utc.format("%Y-%m-%d %H:%M:%S UTC");
    format!(
        "[Unit]\n\
         Description=Klok alarm {occurrence_id} timer\n\
         \n\
         [Timer]\n\
         OnCalendar={calendar}\n\
         AccuracySec=1s\n\
         Persistent=true\n\
         Unit={}\n\
         \n\
         [Install]\n\
         WantedBy=timers.target\n",
        SystemdUserScheduler::service_name(occurrence_id)
    )
}

fn systemd_exec_quote(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut escaped = String::with_capacity(raw.len() + 2);
    escaped.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '%' => escaped.push_str("%%"),
            other => escaped.push(other),
        }
    }
    escaped.push('"');
    escaped
}

impl SchedulerPort for SystemdUserScheduler {
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        std::fs::create_dir_all(&self.units_dir).map_err(|error| {
            AppError::Scheduler(format!(
                "falha ao criar diretório de units {}: {error}",
                self.units_dir.display()
            ))
        })?;
        let id = occurrence.id();
        let service_path = self.units_dir.join(Self::service_name(id));
        let timer_path = self.units_dir.join(Self::timer_name(id));

        std::fs::write(&service_path, render_service_unit(&self.executable, id)).map_err(
            |error| {
                AppError::Scheduler(format!(
                    "falha ao gravar service {}: {error}",
                    service_path.display()
                ))
            },
        )?;
        std::fs::write(
            &timer_path,
            render_timer_unit(id, trigger_at_utc(occurrence)),
        )
        .map_err(|error| {
            AppError::Scheduler(format!(
                "falha ao gravar timer {}: {error}",
                timer_path.display()
            ))
        })?;

        self.run_systemctl(&["daemon-reload"])?;
        // Replacing a snoozed timer requires restarting the unit so the new
        // OnCalendar value takes effect; absent units are ignored by systemd.
        let _ = self.run_systemctl(&["stop", &Self::timer_name(id)]);
        self.run_systemctl(&["enable", "--now", &Self::timer_name(id)])
    }

    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError> {
        let timer_path = self.units_dir.join(Self::timer_name(occurrence_id));
        let service_path = self.units_dir.join(Self::service_name(occurrence_id));
        let mut removed = false;

        let _ = self.run_systemctl(&["stop", &Self::timer_name(occurrence_id)]);
        for path in [&timer_path, &service_path] {
            match std::fs::remove_file(path) {
                Ok(()) => removed = true,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(AppError::Scheduler(format!(
                        "falha ao remover unit {}: {error}",
                        path.display()
                    )));
                }
            }
        }
        if removed {
            self.run_systemctl(&["daemon-reload"])?;
        }
        Ok(())
    }

    fn list_registered(&self) -> Result<Vec<OccurrenceId>, AppError> {
        let entries = match std::fs::read_dir(&self.units_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(AppError::Scheduler(format!(
                    "falha ao listar units em {}: {error}",
                    self.units_dir.display()
                )));
            }
        };

        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                AppError::Scheduler(format!("falha ao ler unit systemd: {error}"))
            })?;
            let file_name = entry.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            let Some(rest) = file_name.strip_prefix(UNIT_PREFIX) else {
                continue;
            };
            let Some(uuid_text) = rest.strip_suffix(".timer") else {
                continue;
            };
            if let Ok(uuid) = Uuid::parse_str(uuid_text) {
                ids.push(OccurrenceId::from_uuid(uuid));
            }
        }
        ids.sort();
        Ok(ids)
    }

    fn backend(&self) -> SchedulerBackend {
        SchedulerBackend::LinuxSystemdUser
    }

    fn capabilities(&self) -> SchedulerCapabilities {
        SchedulerCapabilities {
            backend: SchedulerBackend::LinuxSystemdUser,
            native: true,
            survives_process_exit: true,
            wake_from_suspend: false,
            detail:
                "Timers systemd --user com Persistent=true: recuperam execuções após login/reboot \
                     com a sessão ativa, mas não acordam o computador da suspensão ou desligado."
                    .to_owned(),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use chrono::TimeZone;
    use klok_domain::AlarmId;
    use tempfile::tempdir;

    use super::*;

    fn occurrence(hour: u32) -> AlarmOccurrence {
        let at = Utc.with_ymd_and_hms(2026, 12, 23, hour, 0, 0).unwrap();
        AlarmOccurrence::new(AlarmId::new(), at, at.with_timezone(&chrono_tz::UTC))
    }

    #[test]
    fn renders_units_with_utc_calendar_and_headless_ring() {
        let occ = occurrence(7);
        let service = render_service_unit(Path::new("/opt/Klok/klok"), occ.id());
        assert!(service.contains(&format!("--ring {}", occ.id())));
        assert!(service.contains("ExecStart=\"/opt/Klok/klok\""));
        let timer = render_timer_unit(occ.id(), occurrence(7).scheduled_at_utc());
        assert!(timer.contains("OnCalendar=2026-12-23 07:00:00 UTC"));
        assert!(timer.contains("Persistent=true"));
    }

    #[test]
    fn schedules_lists_and_cancels_units_with_fake_systemctl() {
        let dir = tempdir().unwrap();
        let scheduler = SystemdUserScheduler::with_commands(
            dir.path().join("user"),
            Path::new("true"),
            Path::new("/opt/Klok/klok"),
        );
        let occ = occurrence(8);
        scheduler.schedule(&occ).unwrap();
        assert_eq!(scheduler.list_registered().unwrap(), vec![occ.id()]);
        assert!(
            dir.path()
                .join("user")
                .join(format!("{UNIT_PREFIX}{}.timer", occ.id()))
                .is_file()
        );

        scheduler.cancel(occ.id()).unwrap();
        assert!(scheduler.list_registered().unwrap().is_empty());
        // Cancelling again is harmless.
        scheduler.cancel(occ.id()).unwrap();
    }
}
