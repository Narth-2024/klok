use std::sync::Arc;

use klok_application::clock::GetClockSnapshot;
use klok_application::ports::Clock;
use klok_infrastructure::SystemClock;
use serde::Serialize;
use tauri::State;

/// IPC DTO for the current clock snapshot. Domain/application types are not
/// exposed directly to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockDto {
    utc_iso: String,
    local_iso: String,
    local_date: String,
    local_time: String,
    weekday_iso: u8,
    timezone_id: String,
    utc_offset_seconds: i32,
    unix_timestamp_ms: i64,
}

pub struct AppState {
    clock_snapshot: Arc<GetClockSnapshot>,
}

impl AppState {
    fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock_snapshot: Arc::new(GetClockSnapshot::new(clock)),
        }
    }
}

#[tauri::command]
fn clock_get_current(state: State<'_, AppState>) -> ClockDto {
    let snapshot = state.clock_snapshot.execute();
    let local = snapshot.local;

    ClockDto {
        utc_iso: snapshot.utc.to_rfc3339(),
        local_iso: local.to_rfc3339(),
        local_date: local.format("%Y-%m-%d").to_string(),
        local_time: local.format("%H:%M:%S").to_string(),
        weekday_iso: snapshot.weekday.iso_number(),
        timezone_id: snapshot.timezone_id,
        utc_offset_seconds: local.offset().local_minus_utc(),
        unix_timestamp_ms: snapshot.utc.timestamp_millis(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());

    tauri::Builder::default()
        .manage(AppState::new(clock))
        .invoke_handler(tauri::generate_handler![clock_get_current])
        .run(tauri::generate_context!())
        .expect("failed to run Klok");
}
