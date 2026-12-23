use std::path::{Path, PathBuf};

use klok_application::AppError;

/// State of login autostart integration.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    pub supported: bool,
    pub enabled: bool,
    pub path: Option<PathBuf>,
    pub detail: String,
}

/// Returns the current autostart state for the current platform.
pub fn status() -> AutostartStatus {
    #[cfg(target_os = "linux")]
    {
        linux::status()
    }
    #[cfg(target_os = "windows")]
    {
        windows::status()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        AutostartStatus {
            supported: false,
            enabled: false,
            path: None,
            detail: "Autostart não suportado nesta plataforma.".to_owned(),
        }
    }
}

/// Enables or disables login autostart for the given executable.
pub fn set_enabled(enabled: bool, executable: &Path) -> Result<AutostartStatus, AppError> {
    #[cfg(target_os = "linux")]
    {
        linux::set_enabled(enabled, executable)
    }
    #[cfg(target_os = "windows")]
    {
        windows::set_enabled(enabled, executable)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (enabled, executable);
        Err(AppError::Scheduler(
            "autostart não suportado nesta plataforma".to_owned(),
        ))
    }
}

/// Quotes an executable path for a freedesktop `.desktop` `Exec=` line.
pub fn desktop_exec_quote(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut escaped = String::with_capacity(raw.len() + 2);
    escaped.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '`' => escaped.push_str("\\`"),
            '$' => escaped.push_str("\\$"),
            '%' => escaped.push_str("%%"),
            other => escaped.push(other),
        }
    }
    escaped.push('"');
    escaped
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    fn entry_path() -> Option<PathBuf> {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(config_home.join("autostart").join("klok.desktop"))
    }

    pub(super) fn status() -> AutostartStatus {
        let Some(path) = entry_path() else {
            return AutostartStatus {
                supported: false,
                enabled: false,
                path: None,
                detail: "Não foi possível resolver XDG_CONFIG_HOME/HOME.".to_owned(),
            };
        };
        let enabled = path.is_file();
        AutostartStatus {
            supported: true,
            enabled,
            detail: if enabled {
                "Autostart de sessão XDG habilitado.".to_owned()
            } else {
                "Autostart de sessão XDG desabilitado.".to_owned()
            },
            path: Some(path),
        }
    }

    pub(super) fn set_enabled(
        enabled: bool,
        executable: &Path,
    ) -> Result<AutostartStatus, AppError> {
        let Some(path) = entry_path() else {
            return Err(AppError::Scheduler(
                "não foi possível resolver o diretório de autostart XDG".to_owned(),
            ));
        };
        if enabled {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    AppError::Scheduler(format!(
                        "falha ao criar diretório de autostart {}: {error}",
                        parent.display()
                    ))
                })?;
            }
            let content = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=Klok\n\
                 Comment=Relógio, alarmes, timer e biblioteca de áudio local\n\
                 Exec={}\n\
                 Terminal=false\n\
                 X-GNOME-Autostart-enabled=true\n",
                desktop_exec_quote(executable)
            );
            std::fs::write(&path, content).map_err(|error| {
                AppError::Scheduler(format!(
                    "falha ao gravar autostart {}: {error}",
                    path.display()
                ))
            })?;
        } else if path.exists() {
            std::fs::remove_file(&path).map_err(|error| {
                AppError::Scheduler(format!(
                    "falha ao remover autostart {}: {error}",
                    path.display()
                ))
            })?;
        }
        Ok(status())
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::process::Command;

    use super::*;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "Klok";

    pub(super) fn status() -> AutostartStatus {
        let output = Command::new("reg")
            .args(["query", RUN_KEY, "/v", VALUE_NAME])
            .output();
        let enabled = output
            .map(|output| output.status.success())
            .unwrap_or(false);
        AutostartStatus {
            supported: true,
            enabled,
            path: None,
            detail: if enabled {
                "Autostart do usuário (HKCU Run) habilitado.".to_owned()
            } else {
                "Autostart do usuário (HKCU Run) desabilitado.".to_owned()
            },
        }
    }

    pub(super) fn set_enabled(
        enabled: bool,
        executable: &Path,
    ) -> Result<AutostartStatus, AppError> {
        let output = if enabled {
            let command = format!("\"{}\"", executable.display());
            Command::new("reg")
                .args([
                    "add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &command, "/f",
                ])
                .output()
        } else {
            Command::new("reg")
                .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
                .output()
        }
        .map_err(|error| AppError::Scheduler(format!("falha ao executar reg.exe: {error}")))?;

        if !output.status.success() && enabled {
            return Err(AppError::Scheduler(format!(
                "reg.exe falhou ao configurar autostart: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_desktop_exec_paths() {
        let quoted = desktop_exec_quote(Path::new("/opt/Klok/klok bin"));
        assert_eq!(quoted, "\"/opt/Klok/klok bin\"");
        assert_eq!(
            desktop_exec_quote(Path::new(r#"/tmp/a"b$c%d"#)),
            r#""/tmp/a\"b\$c%%d""#
        );
    }
}
