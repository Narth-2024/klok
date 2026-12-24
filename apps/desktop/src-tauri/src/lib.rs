mod commands;
mod dto;
mod runtime;
mod state;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use klok_application::ports::Clock;
use klok_infrastructure::SystemClock;
use klok_platform::LaunchMode;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager};

pub use state::{AppState, default_data_dir};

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
        .plugin(tauri_plugin_dialog::init())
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
        .invoke_handler(tauri::generate_handler![
            commands::clock_get_current,
            commands::alarms_list,
            commands::alarm_save,
            commands::alarm_delete,
            commands::alarm_set_enabled,
            commands::alarms_active,
            commands::alarm_dismiss,
            commands::alarm_snooze,
            commands::alarm_test_sound,
            commands::alarm_stop_test_sound,
            commands::audio_get_state,
            commands::audio_list_devices,
            commands::audio_preview_media,
            commands::audio_preview_file,
            commands::audio_stop_preview,
            commands::audio_set_master_volume,
            commands::audio_set_alarm_volume,
            commands::media_list,
            commands::media_import,
            commands::media_refresh_availability,
            commands::media_relink,
            commands::media_delete,
            commands::playlists_list,
            commands::playlist_create,
            commands::playlist_rename,
            commands::playlist_delete,
            commands::playlist_add_item,
            commands::playlist_remove_item,
            commands::playlist_reorder,
            commands::timers_list,
            commands::timer_create,
            commands::timer_start,
            commands::timer_pause,
            commands::timer_resume,
            commands::timer_cancel,
            commands::timer_restart,
            commands::timer_stop_alert,
            commands::timer_delete,
            commands::stopwatch_get,
            commands::stopwatch_start,
            commands::stopwatch_stop,
            commands::stopwatch_lap,
            commands::stopwatch_reset,
            commands::settings_get_all,
            commands::settings_set,
            commands::backup_export,
            commands::backup_preview,
            commands::backup_import,
            commands::platform_get_status,
            commands::platform_set_autostart,
            commands::scheduler_reconcile,
            commands::window_hide,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Klok");
}
