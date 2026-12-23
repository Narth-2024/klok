use std::process::Command;

/// Sends a best-effort desktop notification. Returns `true` when the platform
/// tool accepted the request. Lack of a notification daemon never fails alarm
/// playback; callers treat this as auxiliary feedback.
pub fn send(title: &str, body: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        if !super::command_available("notify-send") {
            return false;
        }
        Command::new("notify-send")
            .args(["--app-name", "Klok", title, body])
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (title, body);
        false
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, body);
        false
    }
}
