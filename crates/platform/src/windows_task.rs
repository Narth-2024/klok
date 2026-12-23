use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{DateTime, Utc};
use klok_application::ports::SchedulerPort;
use klok_application::{AppError, SchedulerBackend, SchedulerCapabilities, trigger_at_utc};
use klok_domain::{AlarmOccurrence, OccurrenceId};
use uuid::Uuid;

const TASK_FOLDER: &str = "Klok";
const MARKER_PREFIX: &str = "klok-";
const MARKER_SUFFIX: &str = ".xml";

/// Windows Task Scheduler adapter.
///
/// Tasks are created under `\Klok\<occurrence_id>` via `schtasks.exe /Create
/// /XML`, running `<exe> --ring <occurrence_id>`. The task requests a wake
/// timer (`WakeToRun`) and allows battery operation, but wake from suspend is
/// hardware/firmware/policy dependent and therefore never reported as
/// guaranteed.
pub struct WindowsTaskScheduler {
    tasks_dir: PathBuf,
    schtasks: PathBuf,
    executable: PathBuf,
}

impl WindowsTaskScheduler {
    pub fn try_new(executable: &Path) -> Result<Self, AppError> {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("TEMP").map(|temp| PathBuf::from(temp).join("Klok")))
            .ok_or_else(|| {
                AppError::Scheduler(
                    "não foi possível resolver LOCALAPPDATA/TEMP para tarefas".to_owned(),
                )
            })?;
        Ok(Self {
            tasks_dir: base.join("Klok").join("scheduler"),
            schtasks: PathBuf::from("schtasks.exe"),
            executable: executable.to_path_buf(),
        })
    }

    pub fn with_commands(
        tasks_dir: impl Into<PathBuf>,
        schtasks: impl Into<PathBuf>,
        executable: impl Into<PathBuf>,
    ) -> Self {
        Self {
            tasks_dir: tasks_dir.into(),
            schtasks: schtasks.into(),
            executable: executable.into(),
        }
    }

    pub fn is_available() -> bool {
        Command::new("schtasks.exe")
            .args(["/Query", "/?"])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn task_name(id: OccurrenceId) -> String {
        format!("\\{TASK_FOLDER}\\Klok-{id}")
    }

    fn xml_path(&self, id: OccurrenceId) -> PathBuf {
        self.tasks_dir
            .join(format!("{MARKER_PREFIX}{id}{MARKER_SUFFIX}"))
    }

    fn run_schtasks(&self, args: &[String]) -> Result<(), AppError> {
        let output = Command::new(&self.schtasks)
            .args(args)
            .output()
            .map_err(|error| {
                AppError::Scheduler(format!(
                    "falha ao executar {}: {error}",
                    self.schtasks.display()
                ))
            })?;
        if output.status.success() {
            Ok(())
        } else {
            Err(AppError::Scheduler(format!(
                "schtasks falhou: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )))
        }
    }
}

/// Renders the task XML consumed by `schtasks /Create /XML`.
pub fn render_task_xml(
    executable: &Path,
    occurrence_id: OccurrenceId,
    trigger_at_utc: DateTime<Utc>,
) -> String {
    let start_boundary = trigger_at_utc.format("%Y-%m-%dT%H:%M:%SZ");
    let command = xml_escape(&executable.to_string_lossy());
    let arguments = format!("--ring {occurrence_id}");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
         <Task version=\"1.4\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
           <RegistrationInfo>\n\
             <Description>Klok alarm {occurrence_id}</Description>\n\
           </RegistrationInfo>\n\
           <Triggers>\n\
             <TimeTrigger>\n\
               <StartBoundary>{start_boundary}</StartBoundary>\n\
               <Enabled>true</Enabled>\n\
             </TimeTrigger>\n\
           </Triggers>\n\
           <Principals>\n\
             <Principal id=\"Author\">\n\
               <LogonType>InteractiveToken</LogonType>\n\
               <RunLevel>LeastPrivilege</RunLevel>\n\
             </Principal>\n\
           </Principals>\n\
           <Settings>\n\
             <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
             <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
             <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
             <AllowHardTerminate>true</AllowHardTerminate>\n\
             <StartWhenAvailable>true</StartWhenAvailable>\n\
             <WakeToRun>true</WakeToRun>\n\
             <Enabled>true</Enabled>\n\
             <Hidden>false</Hidden>\n\
             <ExecutionTimeLimit>PT5M</ExecutionTimeLimit>\n\
           </Settings>\n\
           <Actions Context=\"Author\">\n\
             <Exec>\n\
               <Command>{command}</Command>\n\
               <Arguments>{arguments}</Arguments>\n\
             </Exec>\n\
           </Actions>\n\
         </Task>\n"
    )
}

fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

impl SchedulerPort for WindowsTaskScheduler {
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        std::fs::create_dir_all(&self.tasks_dir).map_err(|error| {
            AppError::Scheduler(format!(
                "falha ao criar diretório de tarefas {}: {error}",
                self.tasks_dir.display()
            ))
        })?;
        let id = occurrence.id();
        let xml_path = self.xml_path(id);
        let xml = render_task_xml(&self.executable, id, trigger_at_utc(occurrence));
        // schtasks accepts UTF-16 or UTF-8 XML; write UTF-8 without BOM.
        std::fs::write(&xml_path, xml).map_err(|error| {
            AppError::Scheduler(format!(
                "falha ao gravar XML da tarefa {}: {error}",
                xml_path.display()
            ))
        })?;

        let args = vec![
            "/Create".to_owned(),
            "/TN".to_owned(),
            Self::task_name(id),
            "/XML".to_owned(),
            xml_path.to_string_lossy().into_owned(),
            "/F".to_owned(),
        ];
        if let Err(error) = self.run_schtasks(&args) {
            let _ = std::fs::remove_file(&xml_path);
            return Err(error);
        }
        Ok(())
    }

    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError> {
        let xml_path = self.xml_path(occurrence_id);
        if !xml_path.exists() {
            return Ok(());
        }
        let args = vec![
            "/Delete".to_owned(),
            "/TN".to_owned(),
            Self::task_name(occurrence_id),
            "/F".to_owned(),
        ];
        self.run_schtasks(&args)?;
        match std::fs::remove_file(&xml_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(AppError::Scheduler(format!(
                    "falha ao remover XML {}: {error}",
                    xml_path.display()
                )));
            }
        }
        Ok(())
    }

    fn list_registered(&self) -> Result<Vec<OccurrenceId>, AppError> {
        let entries = match std::fs::read_dir(&self.tasks_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(AppError::Scheduler(format!(
                    "falha ao listar tarefas em {}: {error}",
                    self.tasks_dir.display()
                )));
            }
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                AppError::Scheduler(format!("falha ao ler tarefa agendada: {error}"))
            })?;
            let file_name = entry.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            let Some(rest) = file_name.strip_prefix(MARKER_PREFIX) else {
                continue;
            };
            let Some(uuid_text) = rest.strip_suffix(MARKER_SUFFIX) else {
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
        SchedulerBackend::WindowsTaskScheduler
    }

    fn capabilities(&self) -> SchedulerCapabilities {
        SchedulerCapabilities {
            backend: SchedulerBackend::WindowsTaskScheduler,
            native: true,
            survives_process_exit: true,
            wake_from_suspend: false,
            detail: "Windows Task Scheduler: executa `klok --ring` mesmo com o app fechado. \
                     WakeToRun é solicitado, mas acordar da suspensão depende de hardware, \
                     firmware e política de energia; não é garantido."
                .to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_wake_capable_task_xml_with_escaped_path() {
        let at = chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 12, 23, 7, 30, 0).unwrap();
        let occ = AlarmOccurrence::new(
            klok_domain::AlarmId::new(),
            at,
            at.with_timezone(&chrono_tz::UTC),
        );
        let xml = render_task_xml(
            Path::new(r"C:\Program Files\Klok & Co\klok.exe"),
            occ.id(),
            at,
        );
        assert!(xml.contains("<StartBoundary>2026-12-23T07:30:00Z</StartBoundary>"));
        assert!(xml.contains("<WakeToRun>true</WakeToRun>"));
        assert!(xml.contains("C:\\Program Files\\Klok &amp; Co\\klok.exe"));
        assert!(xml.contains(&format!("<Arguments>--ring {}</Arguments>", occ.id())));
    }
}
