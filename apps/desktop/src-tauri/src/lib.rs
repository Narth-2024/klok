mod runtime;
mod state;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use klok_application::clock::GetClockSnapshot;
use klok_application::ports::Clock;
use klok_infrastructure::SystemClock;
use klok_platform::LaunchMode;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, State};

pub use state::{AppState, default_data_dir};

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

#[tauri::command]
fn clock_get_current(state: State<'_, AppState>) -> ClockDto {
    let snapshot = GetClockSnapshot::new(state.clock.clone()).execute();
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

fn setup_tray(app: &App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Abrir Klok", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("klok-tray")
        .tooltip("Klok")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => runtime::show_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                runtime::show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn handle_forwarded_args(app: &AppHandle, args: &[String]) {
    match klok_platform::parse_launch_mode(args.iter().map(String::as_str)) {
        LaunchMode::Ring(occurrence_id) => {
            runtime::handle_ring_command(app.clone(), occurrence_id);
        }
        LaunchMode::InvalidRing(message) => {
            eprintln!("Klok: {message}");
            runtime::show_main_window(app);
        }
        LaunchMode::Gui => runtime::show_main_window(app),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_ring = match klok_platform::parse_launch_mode(std::env::args().skip(1)) {
        LaunchMode::Ring(occurrence_id) => Some(occurrence_id),
        LaunchMode::InvalidRing(message) => {
            eprintln!("Klok: {message}");
            std::process::exit(2);
        }
        LaunchMode::Gui => None,
    };

    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    let data_dir = default_data_dir();
    let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("klok"));
    let app_state =
        match tauri::async_runtime::block_on(AppState::open(clock, &data_dir, &executable)) {
            Ok(state) => state,
            Err(error) => {
                eprintln!(
                    "Klok: falha ao inicializar o banco em {}: {error}",
                    data_dir.display()
                );
                std::process::exit(1);
            }
        };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            handle_forwarded_args(app, &args);
        }))
        .manage(app_state)
        .setup(move |app| {
            if let Err(error) = setup_tray(app) {
                eprintln!("Klok: bandeja indisponível: {error}");
            }
            runtime::spawn_runtime(app.handle().clone());
            if let Some(occurrence_id) = initial_ring {
                runtime::handle_ring_command(app.handle().clone(), occurrence_id);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                let state = window.state::<AppState>();
                if state.close_to_tray.load(Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![clock_get_current])
        .run(tauri::generate_context!())
        .expect("failed to run Klok");
}
