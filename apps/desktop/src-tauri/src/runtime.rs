use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use klok_application::ports::{AlarmRepository, OccurrenceRepository, SettingsRepository};
use klok_application::{AppError, ReconcileReport, RingOutcome};
use klok_domain::{OccurrenceId, OccurrenceStatus};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

const RING_EVENT: &str = "alarm://ringing";
const ERROR_EVENT: &str = "alarm://error";
const SCHEDULER_EVENT: &str = "scheduler://reconciled";

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn emit_error(app: &AppHandle, message: impl Into<String>) {
    let _ = app.emit(ERROR_EVENT, message.into());
}

pub fn handle_ring_command(app: AppHandle, occurrence_id: OccurrenceId) {
    // Opening the window is necessary so the user can snooze or dismiss the
    // alarm. The persisted transition and audio start still happen in the
    // core use case before the UI can react.
    show_main_window(&app);
    tauri::async_runtime::spawn(async move {
        if let Err(error) = trigger_occurrence(&app, occurrence_id).await {
            emit_error(&app, error.to_string());
        }
    });
}

/// Triggers one persisted occurrence through the idempotent core use case.
pub async fn trigger_occurrence(
    app: &AppHandle,
    occurrence_id: OccurrenceId,
) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let outcome = {
        let _guard = state.operation_lock.lock().await;
        state.ring.execute(occurrence_id).await
    }?;

    match outcome {
        RingOutcome::Started { occurrence, .. } => {
            let _ = app.emit(RING_EVENT, occurrence.id().to_string());
            eprintln!(
                "klok: alarme disparado {} ({})",
                occurrence.id(),
                occurrence.scheduled_at_utc()
            );
            let title = state
                .alarms
                .get(occurrence.alarm_id())
                .await
                .ok()
                .flatten()
                .map(|alarm| {
                    let title = alarm.title().trim();
                    if title.is_empty() {
                        "Alarme".to_owned()
                    } else {
                        title.to_owned()
                    }
                })
                .unwrap_or_else(|| "Alarme".to_owned());
            let notifications_enabled = state
                .settings
                .get("behavior.notifications")
                .await
                .ok()
                .flatten()
                .and_then(|value| value.as_bool())
                .unwrap_or(true);
            if notifications_enabled {
                let body = format!("Alarme disparado às {}", occurrence.scheduled_at_utc());
                drop(tauri::async_runtime::spawn_blocking(move || {
                    klok_platform::notify(&title, &body);
                }));
            }
        }
        RingOutcome::AlreadyFiring { occurrence, .. } => {
            let _ = app.emit(RING_EVENT, occurrence.id().to_string());
        }
        RingOutcome::AlreadyHandled(_) | RingOutcome::Cancelled(_) => {}
    }
    Ok(())
}

/// Reconciles persisted alarms with the scheduler and fires due occurrences.
pub async fn reconcile_and_fire(app: &AppHandle) -> Result<ReconcileReport, AppError> {
    let state = app.state::<AppState>();
    let report = {
        let _guard = state.operation_lock.lock().await;
        state.reconcile.execute().await?
    };
    let result = report.clone();

    for failure in &report.failures {
        eprintln!("klok: scheduler: {failure}");
    }
    let _ = app.emit(
        SCHEDULER_EVENT,
        serde_json::json!({
            "scheduled": report.scheduled.len(),
            "cancelled": report.cancelled.len(),
            "due": report.due.len(),
            "failures": report.failures,
        }),
    );

    for occurrence in &report.due {
        if let Err(error) = trigger_occurrence(app, occurrence.id()).await {
            emit_error(app, error.to_string());
        }
    }
    Ok(result)
}

async fn fire_due_occurrences(app: &AppHandle, now: DateTime<Utc>) {
    let state = app.state::<AppState>();
    let active = match state.occurrences.list_active().await {
        Ok(active) => active,
        Err(error) => {
            emit_error(
                app,
                format!("falha ao consultar ocorrências ativas: {error}"),
            );
            return;
        }
    };

    for occurrence in active {
        let due = match occurrence.status() {
            OccurrenceStatus::Scheduled => occurrence.scheduled_at_utc() <= now,
            OccurrenceStatus::Snoozed => occurrence.is_snooze_due(now),
            OccurrenceStatus::Firing => true,
            _ => false,
        };
        if !due {
            continue;
        }

        if occurrence.status() == OccurrenceStatus::Firing {
            // Retry audio only when the engine is not already handling this
            // occurrence (for example after a failed device open or restart).
            let snapshot = state.audio_engine.snapshot().await;
            let active_alarm = snapshot
                .active_alarm
                .as_ref()
                .is_some_and(|active| active.occurrence_id == occurrence.id());
            if active_alarm || snapshot.queued_alarms.contains(&occurrence.id()) {
                continue;
            }
        }

        if let Err(error) = trigger_occurrence(app, occurrence.id()).await {
            eprintln!("klok: falha ao disparar {}: {error}", occurrence.id());
            emit_error(app, error.to_string());
        }
    }
}

struct ClockSignature {
    now: DateTime<Utc>,
    timezone_id: String,
    offset_seconds: i32,
}

impl ClockSignature {
    fn read(state: &AppState) -> Self {
        Self {
            now: state.clock.now_utc(),
            timezone_id: state.clock.timezone_id(),
            offset_seconds: state.clock.local_now().offset().local_minus_utc(),
        }
    }

    fn needs_reconcile(&self, previous: &Self) -> bool {
        self.timezone_id != previous.timezone_id
            || self.offset_seconds != previous.offset_seconds
            || (self.now - previous.now).num_milliseconds().abs() > 3_000
    }
}

/// Starts the lifecycle ticker that reconciles on boot/login, resume, clock
/// jumps and timezone/offset changes, and checks due occurrences frequently.
pub fn spawn_runtime(app: AppHandle) {
    let worker_state = app.state::<AppState>();
    if let Some(process) = worker_state.process_fallback.clone() {
        let worker_app = app.clone();
        let _handle = process.spawn_worker(
            Duration::from_millis(250),
            Arc::new(move |occurrence| {
                let app = worker_app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = trigger_occurrence(&app, occurrence.id()).await {
                        eprintln!(
                            "klok: process scheduler falhou ao disparar {}: {error}",
                            occurrence.id()
                        );
                        emit_error(&app, error.to_string());
                    }
                });
            }),
        );
    }

    tauri::async_runtime::spawn(async move {
        if let Err(error) = reconcile_and_fire(&app).await {
            emit_error(&app, format!("falha na reconciliação inicial: {error}"));
        }

        let mut previous = {
            let state = app.state::<AppState>();
            ClockSignature::read(&state)
        };

        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let current = {
                let state = app.state::<AppState>();
                ClockSignature::read(&state)
            };

            if current.needs_reconcile(&previous) {
                if let Err(error) = reconcile_and_fire(&app).await {
                    emit_error(&app, format!("falha na reconciliação: {error}"));
                }
            } else {
                fire_due_occurrences(&app, current.now).await;
            }
            if let Err(error) = crate::commands::poll_timers(&app).await {
                eprintln!("klok: falha ao verificar timers: {error}");
            }
            previous = current;
        }
    });
}
