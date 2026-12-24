use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::Utc;
use klok_application::clock::GetClockSnapshot;
use klok_application::ports::{
    AlarmRepository, MediaRepository, OccurrenceRepository, ScanRequest, SettingsRepository,
    TimerRepository, TimerSnapshot,
};
use klok_application::settings::{default_settings, validate_setting};
use klok_application::{
    AppError, BackupService, PlaylistService, PreviewMedia, ReconcileReport,
    RefreshMediaAvailability, RelinkMedia, ScanMediaLibrary, SearchMedia, trigger_at_utc,
};
use klok_domain::{
    Alarm, AlarmId, DurationMs, MediaId, OccurrenceId, OccurrenceStatus, PlaylistId, ScanJobId,
    TimerId, TimerState,
};
use klok_infrastructure::FileSystemMediaScanner;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::dto::{
    ActiveAlarmDto, AlarmDto, AlarmInput, ApiError, ApiResult, AudioDeviceDto, AudioStateDto,
    AvailabilityReportDto, BackupExportDto, BackupImportDto, BackupSummaryDto, ClockDto, MediaDto,
    OccurrenceDto, PlatformStatusDto, PlaylistDto, ScanProgressDto, ScanSummaryDto,
    SchedulerReportDto, SettingsMap, StopwatchDto, TimerDto, parse_uuid,
};
use crate::state::AppState;

pub const SCAN_PROGRESS_EVENT: &str = "media://scan-progress";
pub const TIMER_COMPLETED_EVENT: &str = "timer://completed";

#[tauri::command]
pub fn clock_get_current(state: State<'_, AppState>) -> ClockDto {
    ClockDto::from_snapshot(GetClockSnapshot::new(state.clock.clone()).execute())
}

// ---------------------------------------------------------------------------
// Alarms
// ---------------------------------------------------------------------------

fn parse_alarm_id(value: &str) -> ApiResult<AlarmId> {
    Ok(AlarmId::from_uuid(parse_uuid(value, "alarm_id")?))
}

fn parse_playlist_id(value: &str) -> ApiResult<PlaylistId> {
    Ok(PlaylistId::from_uuid(parse_uuid(value, "playlist_id")?))
}

fn parse_media_id(value: &str) -> ApiResult<MediaId> {
    Ok(MediaId::from_uuid(parse_uuid(value, "media_id")?))
}

fn parse_occurrence_id(value: &str) -> ApiResult<OccurrenceId> {
    Ok(OccurrenceId::from_uuid(parse_uuid(value, "occurrence_id")?))
}

fn parse_timer_id(value: &str) -> ApiResult<TimerId> {
    Ok(TimerId::from_uuid(parse_uuid(value, "timer_id")?))
}

async fn alarm_dto_for(state: &AppState, alarm: &Alarm) -> ApiResult<AlarmDto> {
    let occurrences = state.occurrences.list_by_alarm(alarm.id()).await?;
    let now = state.clock.now_utc();
    let active_next = occurrences
        .iter()
        .filter(|occurrence| {
            matches!(
                occurrence.status(),
                OccurrenceStatus::Scheduled | OccurrenceStatus::Firing | OccurrenceStatus::Snoozed
            )
        })
        .min_by_key(|occurrence| (trigger_at_utc(occurrence), occurrence.id()));
    let next = match active_next {
        Some(occurrence) => Some(occurrence.clone()),
        None if alarm.enabled() => alarm.next_occurrence_after(now)?,
        None => None,
    };
    Ok(AlarmDto::from_alarm(alarm, next.as_ref()))
}

async fn list_alarm_dtos(state: &AppState) -> ApiResult<Vec<AlarmDto>> {
    let mut alarms = state.alarms.list().await?;
    alarms.sort_by_key(|alarm| (alarm.local_time().to_string(), alarm.title().to_owned()));
    let mut result = Vec::with_capacity(alarms.len());
    for alarm in &alarms {
        result.push(alarm_dto_for(state, alarm).await?);
    }
    Ok(result)
}

async fn reconcile_locked(state: &AppState) -> Result<ReconcileReport, AppError> {
    state.reconcile.execute().await
}

#[tauri::command]
pub async fn alarms_list(state: State<'_, AppState>) -> ApiResult<Vec<AlarmDto>> {
    list_alarm_dtos(state.inner()).await
}

#[tauri::command]
pub async fn alarm_save(state: State<'_, AppState>, input: AlarmInput) -> ApiResult<AlarmDto> {
    let local_time = klok_domain::LocalTime::parse(input.local_time.trim())?;
    let recurrence = input.recurrence.clone().into_domain()?;
    if input.fade_in_ms > 60_000 {
        return Err(ApiError::validation(
            "fade-in deve estar entre 0 e 60000 ms",
        ));
    }
    if input.snooze_minutes > 240 {
        return Err(ApiError::validation(
            "soneca deve estar entre 0 e 240 minutos",
        ));
    }
    let sound_id = input
        .sound_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    let _guard = state.operation_lock.lock().await;
    let now = state.clock.now_utc();
    let mut alarm = match input.id.as_deref().filter(|id| !id.trim().is_empty()) {
        Some(id) => {
            let id = parse_alarm_id(id)?;
            state
                .alarms
                .get(id)
                .await?
                .ok_or(AppError::AlarmNotFound(id))?
        }
        None => Alarm::new(
            AlarmId::new(),
            input.title.clone(),
            local_time,
            input.timezone_id.trim(),
            recurrence.clone(),
            now,
        )?,
    };

    alarm.set_title(input.title, now);
    alarm.set_enabled(input.enabled, now);
    alarm.set_local_time(local_time, now);
    alarm.set_timezone(input.timezone_id.trim(), now)?;
    alarm.set_recurrence(recurrence, now);
    alarm.set_sound(sound_id, now);
    alarm.set_volume(input.volume, now)?;
    alarm.set_fade_in_ms(input.fade_in_ms, now);
    alarm.set_snooze_minutes(input.snooze_minutes, now);
    state.alarms.save(&alarm).await?;

    let report = reconcile_locked(state.inner()).await?;
    if !report.all_ok() {
        eprintln!(
            "klok: reconciliação após salvar alarme: {:?}",
            report.failures
        );
    }
    alarm_dto_for(state.inner(), &alarm).await
}

#[tauri::command]
pub async fn alarm_delete(state: State<'_, AppState>, id: String) -> ApiResult<bool> {
    let alarm_id = parse_alarm_id(&id)?;
    let _guard = state.operation_lock.lock().await;
    let deleted = state.alarms.delete(alarm_id).await?;
    reconcile_locked(state.inner()).await?;
    Ok(deleted)
}

#[tauri::command]
pub async fn alarm_set_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> ApiResult<AlarmDto> {
    let alarm_id = parse_alarm_id(&id)?;
    let _guard = state.operation_lock.lock().await;
    let now = state.clock.now_utc();
    let mut alarm = state
        .alarms
        .get(alarm_id)
        .await?
        .ok_or(AppError::AlarmNotFound(alarm_id))?;
    alarm.set_enabled(enabled, now);
    state.alarms.save(&alarm).await?;
    reconcile_locked(state.inner()).await?;
    alarm_dto_for(state.inner(), &alarm).await
}

#[tauri::command]
pub async fn alarms_active(state: State<'_, AppState>) -> ApiResult<Vec<ActiveAlarmDto>> {
    let occurrences = state.occurrences.list_active().await?;
    let mut result = Vec::new();
    for occurrence in occurrences {
        if occurrence.status() != OccurrenceStatus::Firing {
            continue;
        }
        let Some(alarm) = state.alarms.get(occurrence.alarm_id()).await? else {
            continue;
        };
        let alarm_dto = alarm_dto_for(state.inner(), &alarm).await?;
        result.push(ActiveAlarmDto {
            occurrence: OccurrenceDto::from_occurrence(&occurrence),
            alarm: alarm_dto,
            snooze_minutes: alarm.snooze_minutes(),
            volume: alarm.volume(),
            fade_in_ms: alarm.fade_in_ms(),
        });
    }
    Ok(result)
}

#[tauri::command]
pub async fn alarm_dismiss(state: State<'_, AppState>, occurrence_id: String) -> ApiResult<bool> {
    let id = parse_occurrence_id(&occurrence_id)?;
    let _guard = state.operation_lock.lock().await;
    let now = state.clock.now_utc();
    let mut occurrence = state
        .occurrences
        .get(id)
        .await?
        .ok_or(AppError::OccurrenceNotFound(id))?;
    match occurrence.status() {
        OccurrenceStatus::Firing => {
            occurrence.dismiss(now)?;
            state.occurrences.save(&occurrence).await?;
        }
        OccurrenceStatus::Dismissed => {}
        _ => return Err(ApiError::validation("ocorrência não está tocando")),
    }
    let state_ref = state.inner();
    state_ref.audio_engine.stop_alarm(id).await?;
    reconcile_locked(state_ref).await?;
    Ok(true)
}

#[tauri::command]
pub async fn alarm_snooze(
    state: State<'_, AppState>,
    occurrence_id: String,
    minutes: Option<u32>,
) -> ApiResult<bool> {
    let id = parse_occurrence_id(&occurrence_id)?;
    let _guard = state.operation_lock.lock().await;
    let now = state.clock.now_utc();
    let mut occurrence = state
        .occurrences
        .get(id)
        .await?
        .ok_or(AppError::OccurrenceNotFound(id))?;
    let alarm = state
        .alarms
        .get(occurrence.alarm_id())
        .await?
        .ok_or(AppError::AlarmNotFound(occurrence.alarm_id()))?;
    let minutes = minutes.unwrap_or_else(|| alarm.snooze_minutes());
    if minutes == 0 || minutes > 240 {
        return Err(ApiError::validation(
            "soneca deve estar entre 1 e 240 minutos",
        ));
    }
    occurrence.snooze(now + chrono::Duration::minutes(i64::from(minutes)), now)?;
    state.occurrences.save(&occurrence).await?;
    let state_ref = state.inner();
    state_ref.audio_engine.stop_alarm(id).await?;
    reconcile_locked(state_ref).await?;
    Ok(true)
}

#[tauri::command]
pub async fn alarm_test_sound(
    state: State<'_, AppState>,
    alarm_id: String,
) -> ApiResult<AudioStateDto> {
    let alarm_id = parse_alarm_id(&alarm_id)?;
    let alarm = state
        .alarms
        .get(alarm_id)
        .await?
        .ok_or(AppError::AlarmNotFound(alarm_id))?;
    let occurrence = OccurrenceId::from_uuid(alarm_id.as_uuid());
    let outcome = state
        .audio_service
        .start_for_alarm(occurrence, &alarm)
        .await?;
    Ok(outcome.snapshot.into())
}

// ---------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn alarm_stop_test_sound(
    state: State<'_, AppState>,
    alarm_id: String,
) -> ApiResult<AudioStateDto> {
    let alarm_id = parse_alarm_id(&alarm_id)?;
    let occurrence = OccurrenceId::from_uuid(alarm_id.as_uuid());
    let outcome = state.audio_engine.stop_alarm(occurrence).await?;
    Ok(outcome.snapshot.into())
}

#[tauri::command]
pub async fn audio_get_state(state: State<'_, AppState>) -> ApiResult<AudioStateDto> {
    Ok(state.audio_engine.snapshot().await.into())
}

#[tauri::command]
pub async fn audio_list_devices(state: State<'_, AppState>) -> ApiResult<Vec<AudioDeviceDto>> {
    let devices = state.audio_engine.list_output_devices().await?;
    Ok(devices.into_iter().map(AudioDeviceDto::from).collect())
}

#[tauri::command]
pub async fn audio_preview_media(
    state: State<'_, AppState>,
    media_id: String,
    volume: Option<f32>,
) -> ApiResult<AudioStateDto> {
    let media_id = parse_media_id(&media_id)?;
    let volume = volume.unwrap_or(0.7);
    let preview = PreviewMedia::new(state.audio_engine.clone(), state.media.clone());
    Ok(preview.execute(media_id, volume, 0).await?.into())
}

#[tauri::command]
pub async fn audio_preview_file(
    state: State<'_, AppState>,
    path: String,
    volume: Option<f32>,
) -> ApiResult<AudioStateDto> {
    let volume = volume.unwrap_or(0.7);
    let snapshot = state
        .audio_engine
        .play_preview(std::path::Path::new(&path), volume, 0)
        .await?;
    Ok(snapshot.into())
}

#[tauri::command]
pub async fn audio_stop_preview(state: State<'_, AppState>) -> ApiResult<AudioStateDto> {
    Ok(state.audio_engine.stop_preview().await.into())
}

#[tauri::command]
pub async fn audio_set_master_volume(
    state: State<'_, AppState>,
    volume: f32,
) -> ApiResult<AudioStateDto> {
    if !(0.0..=1.0).contains(&volume) || !volume.is_finite() {
        return Err(ApiError::validation("volume deve estar entre 0 e 1"));
    }
    let _guard = state.timer_lock.lock().await;
    let snapshot = state.audio_engine.set_master_volume(volume).await?;
    state
        .settings
        .set("audio.masterVolume", &json!(volume), state.clock.now_utc())
        .await?;
    Ok(snapshot.into())
}

#[tauri::command]
pub async fn audio_set_alarm_volume(
    state: State<'_, AppState>,
    occurrence_id: String,
    volume: f32,
) -> ApiResult<AudioStateDto> {
    let id = parse_occurrence_id(&occurrence_id)?;
    state.audio_engine.set_alarm_volume(id, volume).await?;
    Ok(state.audio_engine.snapshot().await.into())
}

// ---------------------------------------------------------------------------
// Media library
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn media_list(
    state: State<'_, AppState>,
    query: Option<String>,
) -> ApiResult<Vec<MediaDto>> {
    let media = match query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        Some(query) => SearchMedia::new(state.media.clone()).execute(query).await?,
        None => state.media.list().await?,
    };
    Ok(media.iter().map(MediaDto::from_media).collect())
}

#[tauri::command]
pub async fn media_import(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    follow_symlinks: Option<bool>,
) -> ApiResult<ScanSummaryDto> {
    let roots: Vec<PathBuf> = paths
        .into_iter()
        .map(|path| path.trim().to_owned())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    if roots.is_empty() {
        return Err(ApiError::validation(
            "selecione ao menos um arquivo ou pasta",
        ));
    }
    let service = ScanMediaLibrary::new(
        state.media.clone(),
        Arc::new(FileSystemMediaScanner::new()),
        state.clock.clone(),
    );
    let payload = app.clone();
    let on_progress = Arc::new(move |progress: klok_application::ports::ScanProgress| {
        let _ = payload.emit(SCAN_PROGRESS_EVENT, ScanProgressDto::from(progress));
    });
    let summary = service
        .execute(
            ScanRequest {
                job_id: ScanJobId::new(),
                roots,
                follow_symlinks: follow_symlinks.unwrap_or(false),
            },
            on_progress,
        )
        .await?;
    Ok(summary.into())
}

#[tauri::command]
pub async fn media_refresh_availability(
    state: State<'_, AppState>,
) -> ApiResult<AvailabilityReportDto> {
    let service = RefreshMediaAvailability::new(
        state.media.clone(),
        Arc::new(FileSystemMediaScanner::new()),
        state.clock.clone(),
    );
    Ok(service.execute().await?.into())
}

#[tauri::command]
pub async fn media_relink(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> ApiResult<MediaDto> {
    let media_id = parse_media_id(&id)?;
    let service = RelinkMedia::new(
        state.media.clone(),
        Arc::new(FileSystemMediaScanner::new()),
        state.clock.clone(),
    );
    let media = service.execute(media_id, path).await?;
    Ok(MediaDto::from_media(&media))
}

#[tauri::command]
pub async fn media_delete(state: State<'_, AppState>, id: String) -> ApiResult<bool> {
    let media_id = parse_media_id(&id)?;
    Ok(state.media.delete(media_id).await?)
}

// ---------------------------------------------------------------------------
// Playlists
// ---------------------------------------------------------------------------

fn playlist_service(state: &AppState) -> PlaylistService {
    PlaylistService::new(
        state.playlists.clone(),
        state.media.clone(),
        state.clock.clone(),
    )
}

#[tauri::command]
pub async fn playlists_list(state: State<'_, AppState>) -> ApiResult<Vec<PlaylistDto>> {
    let playlists = playlist_service(state.inner()).list().await?;
    Ok(playlists.iter().map(PlaylistDto::from_playlist).collect())
}

#[tauri::command]
pub async fn playlist_create(state: State<'_, AppState>, name: String) -> ApiResult<PlaylistDto> {
    let playlist = playlist_service(state.inner()).create(name).await?;
    Ok(PlaylistDto::from_playlist(&playlist))
}

#[tauri::command]
pub async fn playlist_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> ApiResult<PlaylistDto> {
    let playlist_id = parse_playlist_id(&id)?;
    let playlist = playlist_service(state.inner())
        .rename(playlist_id, name)
        .await?;
    Ok(PlaylistDto::from_playlist(&playlist))
}

#[tauri::command]
pub async fn playlist_delete(state: State<'_, AppState>, id: String) -> ApiResult<bool> {
    let playlist_id = parse_playlist_id(&id)?;
    Ok(playlist_service(state.inner()).delete(playlist_id).await?)
}

#[tauri::command]
pub async fn playlist_add_item(
    state: State<'_, AppState>,
    id: String,
    media_id: String,
) -> ApiResult<PlaylistDto> {
    let playlist_id = parse_playlist_id(&id)?;
    let media_id = parse_media_id(&media_id)?;
    let playlist = playlist_service(state.inner())
        .add_item(playlist_id, media_id)
        .await?;
    Ok(PlaylistDto::from_playlist(&playlist))
}

#[tauri::command]
pub async fn playlist_remove_item(
    state: State<'_, AppState>,
    id: String,
    media_id: String,
) -> ApiResult<PlaylistDto> {
    let playlist_id = parse_playlist_id(&id)?;
    let media_id = parse_media_id(&media_id)?;
    let playlist = playlist_service(state.inner())
        .remove_item(playlist_id, media_id)
        .await?;
    Ok(PlaylistDto::from_playlist(&playlist))
}

#[tauri::command]
pub async fn playlist_reorder(
    state: State<'_, AppState>,
    id: String,
    item_ids: Vec<String>,
) -> ApiResult<PlaylistDto> {
    let playlist_id = parse_playlist_id(&id)?;
    let mut items = Vec::with_capacity(item_ids.len());
    for item in item_ids {
        items.push(parse_media_id(&item)?);
    }
    let playlist = playlist_service(state.inner())
        .reorder(playlist_id, items)
        .await?;
    Ok(PlaylistDto::from_playlist(&playlist))
}

// ---------------------------------------------------------------------------
// Timers
// ---------------------------------------------------------------------------

fn timer_occurrence(id: TimerId) -> OccurrenceId {
    OccurrenceId::from_uuid(id.as_uuid())
}

fn remaining_for(snapshot: &TimerSnapshot, now: chrono::DateTime<Utc>) -> DurationMs {
    if snapshot.state != TimerState::Running {
        return snapshot.remaining;
    }
    let Some(started_at) = snapshot.started_at_utc else {
        return snapshot.remaining;
    };
    let elapsed = (now - started_at).num_milliseconds().max(0) as u64;
    snapshot
        .remaining
        .saturating_sub(DurationMs::from_millis(elapsed))
}

async fn timer_dto(state: &AppState, snapshot: &TimerSnapshot) -> ApiResult<TimerDto> {
    let now = state.clock.now_utc();
    let remaining = remaining_for(snapshot, now);
    Ok(TimerDto::from_snapshot(snapshot, remaining.as_millis()))
}

async fn start_timer_alert(app: &AppHandle, state: &AppState, timer_id: TimerId) -> ApiResult<()> {
    let occurrence = timer_occurrence(timer_id);
    let outcome = state
        .audio_engine
        .start_alarm(klok_application::AlarmAudioRequest {
            occurrence_id: occurrence,
            source: None,
            volume: 1.0,
            fade_in_ms: 0,
        })
        .await?;
    let _ = app.emit(
        TIMER_COMPLETED_EVENT,
        json!({
            "timerId": timer_id.to_string(),
            "audio": AudioStateDto::from(outcome.snapshot),
        }),
    );
    Ok(())
}

/// Checks a running timer snapshot and persists completion, starting the alert
/// audio once. Caller must hold `timer_lock`.
async fn maybe_complete_timer(
    app: &AppHandle,
    state: &AppState,
    snapshot: &mut TimerSnapshot,
) -> ApiResult<bool> {
    if snapshot.state != TimerState::Running {
        return Ok(false);
    }
    let now = state.clock.now_utc();
    if !remaining_for(snapshot, now).is_zero() {
        return Ok(false);
    }
    snapshot.state = TimerState::Completed;
    snapshot.remaining = DurationMs::ZERO;
    snapshot.started_at_utc = None;
    snapshot.paused_at_utc = None;
    snapshot.updated_at = now;
    state.timers.save(snapshot).await?;
    start_timer_alert(app, state, snapshot.id).await?;
    Ok(true)
}

/// Polls running timers from the runtime ticker, completing those that reached
/// zero and triggering their alert. Also refreshes pending timer state.
pub async fn poll_timers(app: &AppHandle) -> Result<usize, AppError> {
    let state = app.state::<AppState>();
    let _guard = state.timer_lock.lock().await;
    let snapshots = state.timers.list().await?;
    let mut completed = 0usize;
    for mut snapshot in snapshots {
        if snapshot.state == TimerState::Running {
            let now = state.clock.now_utc();
            if remaining_for(&snapshot, now).is_zero() {
                snapshot.state = TimerState::Completed;
                snapshot.remaining = DurationMs::ZERO;
                snapshot.started_at_utc = None;
                snapshot.paused_at_utc = None;
                snapshot.updated_at = now;
                state.timers.save(&snapshot).await?;
                let _ = start_timer_alert(app, &state, snapshot.id).await;
                completed += 1;
            }
        }
    }
    Ok(completed)
}

async fn load_timer(state: &AppState, id: TimerId) -> ApiResult<TimerSnapshot> {
    state
        .timers
        .get(id)
        .await?
        .ok_or_else(|| ApiError::validation(format!("timer não encontrado: {id}")))
}

#[tauri::command]
pub async fn timers_list(app: AppHandle, state: State<'_, AppState>) -> ApiResult<Vec<TimerDto>> {
    let _guard = state.timer_lock.lock().await;
    let snapshots = state.timers.list().await?;
    let mut result = Vec::with_capacity(snapshots.len());
    for mut snapshot in snapshots {
        maybe_complete_timer(&app, state.inner(), &mut snapshot).await?;
        result.push(TimerDto::from_snapshot(
            &snapshot,
            remaining_for(&snapshot, state.clock.now_utc()).as_millis(),
        ));
    }
    Ok(result)
}

#[tauri::command]
pub async fn timer_create(state: State<'_, AppState>, duration_ms: u64) -> ApiResult<TimerDto> {
    if duration_ms == 0 {
        return Err(ApiError::validation("duração deve ser maior que zero"));
    }
    if duration_ms > 7 * 24 * 60 * 60 * 1000 {
        return Err(ApiError::validation("duração máxima é de 7 dias"));
    }
    let _guard = state.timer_lock.lock().await;
    let settings = current_settings(state.inner()).await?;
    let max_active = settings
        .get("timer.maxActive")
        .and_then(Value::as_u64)
        .unwrap_or(5) as usize;
    let active = state
        .timers
        .list()
        .await?
        .into_iter()
        .filter(|timer| {
            matches!(
                timer.state,
                TimerState::Idle | TimerState::Running | TimerState::Paused
            )
        })
        .count();
    if active >= max_active {
        return Err(ApiError::validation(format!(
            "limite de {max_active} timers ativos atingido; conclua ou exclua um timer antes de criar outro"
        )));
    }
    let now = state.clock.now_utc();
    let duration = DurationMs::from_millis(duration_ms);
    let snapshot = TimerSnapshot {
        id: TimerId::new(),
        duration,
        state: TimerState::Idle,
        remaining: duration,
        started_at_utc: None,
        paused_at_utc: None,
        updated_at: now,
    };
    state.timers.save(&snapshot).await?;
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_start(state: State<'_, AppState>, id: String) -> ApiResult<TimerDto> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    let now = state.clock.now_utc();
    let mut snapshot = load_timer(state.inner(), timer_id).await?;
    match snapshot.state {
        TimerState::Idle | TimerState::Cancelled => {
            snapshot.state = TimerState::Running;
            snapshot.remaining = snapshot.duration;
            snapshot.started_at_utc = Some(now);
            snapshot.paused_at_utc = None;
        }
        TimerState::Paused => {
            snapshot.state = TimerState::Running;
            snapshot.started_at_utc = Some(now);
            snapshot.paused_at_utc = None;
        }
        TimerState::Completed => {
            snapshot.state = TimerState::Running;
            snapshot.remaining = snapshot.duration;
            snapshot.started_at_utc = Some(now);
            snapshot.paused_at_utc = None;
        }
        TimerState::Running => {
            return Err(ApiError::validation("timer já está em execução"));
        }
    }
    snapshot.updated_at = now;
    state.timers.save(&snapshot).await?;
    state
        .audio_engine
        .stop_alarm(timer_occurrence(timer_id))
        .await?;
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_pause(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> ApiResult<TimerDto> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    let now = state.clock.now_utc();
    let mut snapshot = load_timer(state.inner(), timer_id).await?;
    if snapshot.state != TimerState::Running {
        return Err(ApiError::validation("timer não está em execução"));
    }
    let remaining = remaining_for(&snapshot, now);
    snapshot.remaining = remaining;
    snapshot.started_at_utc = None;
    snapshot.updated_at = now;
    if remaining.is_zero() {
        snapshot.state = TimerState::Completed;
        snapshot.paused_at_utc = None;
        state.timers.save(&snapshot).await?;
        start_timer_alert(&app, state.inner(), timer_id).await?;
    } else {
        snapshot.state = TimerState::Paused;
        snapshot.paused_at_utc = Some(now);
        state.timers.save(&snapshot).await?;
    }
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_resume(state: State<'_, AppState>, id: String) -> ApiResult<TimerDto> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    let now = state.clock.now_utc();
    let mut snapshot = load_timer(state.inner(), timer_id).await?;
    if snapshot.state != TimerState::Paused {
        return Err(ApiError::validation("timer não está pausado"));
    }
    snapshot.state = TimerState::Running;
    snapshot.started_at_utc = Some(now);
    snapshot.paused_at_utc = None;
    snapshot.updated_at = now;
    state.timers.save(&snapshot).await?;
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_cancel(state: State<'_, AppState>, id: String) -> ApiResult<TimerDto> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    let now = state.clock.now_utc();
    let mut snapshot = load_timer(state.inner(), timer_id).await?;
    match snapshot.state {
        TimerState::Idle | TimerState::Running | TimerState::Paused => {
            snapshot.state = TimerState::Cancelled;
            snapshot.started_at_utc = None;
            snapshot.paused_at_utc = None;
            snapshot.updated_at = now;
            state.timers.save(&snapshot).await?;
        }
        _ => {
            return Err(ApiError::validation(
                "timer não pode ser cancelado neste estado",
            ));
        }
    }
    state
        .audio_engine
        .stop_alarm(timer_occurrence(timer_id))
        .await?;
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_restart(state: State<'_, AppState>, id: String) -> ApiResult<TimerDto> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    let now = state.clock.now_utc();
    let mut snapshot = load_timer(state.inner(), timer_id).await?;
    snapshot.state = TimerState::Running;
    snapshot.remaining = snapshot.duration;
    snapshot.started_at_utc = Some(now);
    snapshot.paused_at_utc = None;
    snapshot.updated_at = now;
    state.timers.save(&snapshot).await?;
    state
        .audio_engine
        .stop_alarm(timer_occurrence(timer_id))
        .await?;
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_stop_alert(state: State<'_, AppState>, id: String) -> ApiResult<TimerDto> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    let mut snapshot = load_timer(state.inner(), timer_id).await?;
    state
        .audio_engine
        .stop_alarm(timer_occurrence(timer_id))
        .await?;
    if snapshot.state == TimerState::Completed {
        snapshot.state = TimerState::Cancelled;
        snapshot.updated_at = state.clock.now_utc();
        state.timers.save(&snapshot).await?;
    }
    timer_dto(state.inner(), &snapshot).await
}

#[tauri::command]
pub async fn timer_delete(state: State<'_, AppState>, id: String) -> ApiResult<bool> {
    let timer_id = parse_timer_id(&id)?;
    let _guard = state.timer_lock.lock().await;
    state
        .audio_engine
        .stop_alarm(timer_occurrence(timer_id))
        .await?;
    Ok(state.timers.delete(timer_id).await?)
}

// ---------------------------------------------------------------------------
// Stopwatch
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn stopwatch_get(state: State<'_, AppState>) -> StopwatchDto {
    let stopwatch = state.stopwatch.lock().expect("stopwatch lock poisoned");
    StopwatchDto::from_stopwatch(&stopwatch, state.monotonic_clock.as_ref())
}

#[tauri::command]
pub fn stopwatch_start(state: State<'_, AppState>) -> ApiResult<StopwatchDto> {
    let mut stopwatch = state.stopwatch.lock().expect("stopwatch lock poisoned");
    stopwatch.start(state.monotonic_clock.as_ref())?;
    Ok(StopwatchDto::from_stopwatch(
        &stopwatch,
        state.monotonic_clock.as_ref(),
    ))
}

#[tauri::command]
pub fn stopwatch_stop(state: State<'_, AppState>) -> ApiResult<StopwatchDto> {
    let mut stopwatch = state.stopwatch.lock().expect("stopwatch lock poisoned");
    stopwatch.stop(state.monotonic_clock.as_ref())?;
    Ok(StopwatchDto::from_stopwatch(
        &stopwatch,
        state.monotonic_clock.as_ref(),
    ))
}

#[tauri::command]
pub fn stopwatch_lap(state: State<'_, AppState>) -> ApiResult<StopwatchDto> {
    let mut stopwatch = state.stopwatch.lock().expect("stopwatch lock poisoned");
    stopwatch.lap(state.monotonic_clock.as_ref())?;
    Ok(StopwatchDto::from_stopwatch(
        &stopwatch,
        state.monotonic_clock.as_ref(),
    ))
}

#[tauri::command]
pub fn stopwatch_reset(state: State<'_, AppState>) -> StopwatchDto {
    let mut stopwatch = state.stopwatch.lock().expect("stopwatch lock poisoned");
    stopwatch.reset();
    StopwatchDto::from_stopwatch(&stopwatch, state.monotonic_clock.as_ref())
}

// ---------------------------------------------------------------------------
// Backup / export / import
// ---------------------------------------------------------------------------

const MAX_BACKUP_BYTES: u64 = 32 * 1024 * 1024;
const SCHEDULER_EVENT: &str = "scheduler://reconciled";

fn backup_service(state: &AppState) -> BackupService {
    BackupService::new(
        state.alarms.clone(),
        state.media.clone(),
        state.playlists.clone(),
        state.settings.clone(),
        state.backup.clone(),
    )
}

fn read_backup_file(path: &str) -> ApiResult<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(ApiError::validation(
            "informe o caminho do arquivo de backup",
        ));
    }
    let metadata = std::fs::metadata(trimmed).map_err(|error| {
        ApiError::from(AppError::Storage(format!(
            "falha ao abrir arquivo de backup: {error}"
        )))
    })?;
    if !metadata.is_file() {
        return Err(ApiError::validation(
            "o caminho selecionado não é um arquivo de backup",
        ));
    }
    if metadata.len() > MAX_BACKUP_BYTES {
        return Err(ApiError::validation(
            "arquivo de backup excede o limite de 32 MiB",
        ));
    }
    std::fs::read_to_string(trimmed).map_err(|error| {
        ApiError::from(AppError::Storage(format!(
            "falha ao ler arquivo de backup: {error}"
        )))
    })
}

#[tauri::command]
pub async fn backup_export(state: State<'_, AppState>, path: String) -> ApiResult<BackupExportDto> {
    let target = path.trim().to_owned();
    if target.is_empty() {
        return Err(ApiError::validation(
            "informe o caminho do arquivo de backup",
        ));
    }
    let _operation = state.operation_lock.lock().await;
    let _timer = state.timer_lock.lock().await;
    let service = backup_service(state.inner());
    let document = service
        .export(state.clock.now_utc(), env!("CARGO_PKG_VERSION"))
        .await?;
    let encoded = serde_json::to_string_pretty(&document).map_err(|error| {
        ApiError::from(AppError::Storage(format!("falha ao gerar backup: {error}")))
    })?;
    std::fs::write(&target, encoded).map_err(|error| {
        ApiError::from(AppError::Storage(format!(
            "falha ao escrever arquivo de backup: {error}"
        )))
    })?;
    Ok(BackupExportDto {
        path: target,
        summary: document.summary().into(),
    })
}

#[tauri::command]
pub fn backup_preview(path: String) -> ApiResult<BackupSummaryDto> {
    let input = read_backup_file(&path)?;
    Ok(BackupService::preview(&input)?.into())
}

#[tauri::command]
pub async fn backup_import(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> ApiResult<BackupImportDto> {
    let target = path.trim().to_owned();
    let input = read_backup_file(&target)?;
    let _operation = state.operation_lock.lock().await;
    let _timer = state.timer_lock.lock().await;
    let state_ref = state.inner();

    let active_firing: Vec<OccurrenceId> = state_ref
        .occurrences
        .list_active()
        .await?
        .into_iter()
        .filter(|occurrence| occurrence.status() == OccurrenceStatus::Firing)
        .map(|occurrence| occurrence.id())
        .collect();

    let service = backup_service(state_ref);
    let summary = service.import_json(&input).await?;

    for occurrence in active_firing {
        let _ = state_ref.audio_engine.stop_alarm(occurrence).await;
    }

    let imported = state_ref.settings.list().await?;
    let master_volume = imported
        .get("audio.masterVolume")
        .and_then(Value::as_f64)
        .filter(|volume| (0.0..=1.0).contains(volume))
        .unwrap_or(1.0) as f32;
    state_ref
        .audio_engine
        .set_master_volume(master_volume)
        .await?;
    let close_to_tray = imported
        .get("behavior.closeToTray")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    state_ref
        .close_to_tray
        .store(close_to_tray, Ordering::Relaxed);

    let scheduler = match reconcile_locked(state_ref).await {
        Ok(report) => {
            let dto: SchedulerReportDto = report.into();
            let _ = app.emit(
                SCHEDULER_EVENT,
                json!({
                    "scheduled": dto.scheduled,
                    "cancelled": dto.cancelled,
                    "due": dto.due,
                    "failures": dto.failures,
                }),
            );
            dto
        }
        Err(error) => SchedulerReportDto {
            now: None,
            scheduled: 0,
            cancelled: 0,
            due: 0,
            failures: vec![format!("falha na reconciliação após importação: {error}")],
        },
    };

    Ok(BackupImportDto {
        path: target,
        summary: summary.into(),
        scheduler,
    })
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

async fn current_settings(state: &AppState) -> ApiResult<SettingsMap> {
    let mut map = default_settings();
    let stored = state.settings.list().await?;
    map.extend(stored);
    Ok(map)
}

#[tauri::command]
pub async fn settings_get_all(state: State<'_, AppState>) -> ApiResult<SettingsMap> {
    current_settings(state.inner()).await
}

#[tauri::command]
pub async fn settings_set(
    state: State<'_, AppState>,
    key: String,
    value: Value,
) -> ApiResult<SettingsMap> {
    validate_setting(&key, &value).map_err(ApiError::from)?;
    let _guard = state.timer_lock.lock().await;
    state
        .settings
        .set(&key, &value, state.clock.now_utc())
        .await?;
    if key == "audio.masterVolume" {
        let volume = value.as_f64().unwrap_or(1.0) as f32;
        state.audio_engine.set_master_volume(volume).await?;
    }
    if key == "behavior.closeToTray" {
        state
            .close_to_tray
            .store(value.as_bool().unwrap_or(false), Ordering::Relaxed);
    }
    current_settings(state.inner()).await
}

// ---------------------------------------------------------------------------
// Platform / scheduler / window
// ---------------------------------------------------------------------------

fn platform_status(state: &AppState) -> PlatformStatusDto {
    PlatformStatusDto::build(
        klok_platform::report(),
        state.scheduler.capabilities(),
        &state.data_dir,
        &AppState::database_path(&state.data_dir),
    )
}

#[tauri::command]
pub async fn platform_get_status(state: State<'_, AppState>) -> ApiResult<PlatformStatusDto> {
    Ok(platform_status(state.inner()))
}

#[tauri::command]
pub async fn platform_set_autostart(
    state: State<'_, AppState>,
    enabled: bool,
) -> ApiResult<PlatformStatusDto> {
    let executable = std::env::current_exe()
        .map_err(|error| ApiError::validation(format!("executável atual indisponível: {error}")))?;
    klok_platform::set_autostart(enabled, &executable)?;
    Ok(platform_status(state.inner()))
}

#[tauri::command]
pub async fn scheduler_reconcile(app: AppHandle) -> ApiResult<SchedulerReportDto> {
    let report = crate::runtime::reconcile_and_fire(&app).await?;
    Ok(report.into())
}

#[tauri::command]
pub fn window_hide(app: AppHandle) -> ApiResult<()> {
    if let Some(window) = app.get_webview_window("main") {
        window
            .hide()
            .map_err(|error| ApiError::validation(format!("falha ao ocultar janela: {error}")))?;
    }
    Ok(())
}
