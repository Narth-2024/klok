use std::collections::BTreeMap;

use chrono::NaiveDate;
use klok_application::ports::{
    AudioOutputDevice, AvailabilityReport, ScanProgress, ScanSummary, TimerSnapshot,
};
use klok_application::{
    ActiveAlarmState, AppError, AudioStateSnapshot, BackupSummary, FallbackReason, PreviewState,
    ReconcileReport, SchedulerCapabilities,
};
use klok_domain::{
    Alarm, AlarmOccurrence, MediaAvailability, MediaFile, OccurrenceStatus, Playlist, Recurrence,
    Stopwatch, TimerState, Weekday,
};
use klok_platform::{AutostartStatus, PlatformReport};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: String,
    pub category: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self {
            code: "validation".to_owned(),
            category: "validation",
            message: message.into(),
        }
    }
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        let (code, category) = match &error {
            AppError::Domain(_) | AppError::Validation(_) => ("validation", "validation"),
            AppError::OccurrenceNotFound(_) | AppError::AlarmNotFound(_) => {
                ("not_found", "not_found")
            }
            AppError::MediaNotFound(_) => ("media_not_found", "not_found"),
            AppError::PlaylistNotFound(_) => ("playlist_not_found", "not_found"),
            AppError::Database(_) => ("database", "database"),
            AppError::DatabaseCorrupted(_) => ("database_corrupted", "database"),
            AppError::Migration(_) => ("migration", "database"),
            AppError::Storage(_) => ("storage", "io"),
            AppError::MediaAlreadyExists(_) => ("media_exists", "validation"),
            AppError::PathNotFound(_) => ("path_not_found", "not_found"),
            AppError::PermissionDenied(_) => ("permission_denied", "permission_denied"),
            AppError::UnsupportedMediaFormat(_) => ("unsupported_format", "unsupported"),
            AppError::MediaProbe(_) => ("media_probe", "validation"),
            AppError::AudioDeviceUnavailable(_) => ("audio_device_unavailable", "audio"),
            AppError::AudioDecoder(_) => ("audio_decoder", "audio"),
            AppError::AudioPlayback(_) => ("audio_playback", "audio"),
            AppError::Scheduler(_) => ("scheduler", "scheduler"),
        };
        Self {
            code: code.to_owned(),
            category,
            message: error.to_string(),
        }
    }
}

impl From<klok_domain::DomainError> for ApiError {
    fn from(error: klok_domain::DomainError) -> Self {
        AppError::from(error).into()
    }
}

fn rfc3339(value: chrono::DateTime<chrono::Utc>) -> String {
    value.to_rfc3339()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RecurrenceDto {
    Once { date: String },
    Weekly { days: Vec<u8> },
}

impl RecurrenceDto {
    pub fn from_domain(recurrence: &Recurrence) -> Self {
        match recurrence {
            Recurrence::Once { date } => Self::Once {
                date: date.format("%Y-%m-%d").to_string(),
            },
            Recurrence::Weekly { days } => Self::Weekly {
                days: days.iter().map(|day| day.iso_number()).collect(),
            },
        }
    }

    pub fn into_domain(self) -> ApiResult<Recurrence> {
        match self {
            Self::Once { date } => {
                let date = NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| {
                    ApiError::validation(format!("data inválida para alarme único: {date}"))
                })?;
                Ok(Recurrence::once(date))
            }
            Self::Weekly { days } => {
                let mut weekdays = Vec::with_capacity(days.len());
                for day in days {
                    weekdays.push(Weekday::from_iso_number(day).map_err(|_| {
                        ApiError::validation(format!("dia da semana inválido: {day}"))
                    })?);
                }
                Ok(Recurrence::weekly(weekdays)?)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OccurrenceDto {
    pub id: String,
    pub alarm_id: String,
    pub scheduled_at_utc: String,
    pub trigger_at_utc: String,
    pub local_datetime: String,
    pub timezone_id: String,
    pub status: &'static str,
    pub fired_at: Option<String>,
    pub dismissed_at: Option<String>,
    pub snoozed_until_utc: Option<String>,
}

impl OccurrenceDto {
    pub fn from_occurrence(occurrence: &AlarmOccurrence) -> Self {
        Self {
            id: occurrence.id().to_string(),
            alarm_id: occurrence.alarm_id().to_string(),
            scheduled_at_utc: rfc3339(occurrence.scheduled_at_utc()),
            trigger_at_utc: rfc3339(klok_application::trigger_at_utc(occurrence)),
            local_datetime: occurrence.local_datetime().to_rfc3339(),
            timezone_id: occurrence.local_datetime().timezone().name().to_owned(),
            status: occurrence_status_str(occurrence.status()),
            fired_at: occurrence.fired_at().map(rfc3339),
            dismissed_at: occurrence.dismissed_at().map(rfc3339),
            snoozed_until_utc: occurrence.snoozed_until_utc().map(rfc3339),
        }
    }
}

pub fn occurrence_status_str(status: OccurrenceStatus) -> &'static str {
    match status {
        OccurrenceStatus::Scheduled => "scheduled",
        OccurrenceStatus::Firing => "firing",
        OccurrenceStatus::Fired => "fired",
        OccurrenceStatus::Dismissed => "dismissed",
        OccurrenceStatus::Snoozed => "snoozed",
        OccurrenceStatus::Missed => "missed",
        OccurrenceStatus::Cancelled => "cancelled",
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlarmDto {
    pub id: String,
    pub title: String,
    pub enabled: bool,
    pub local_time: String,
    pub timezone_id: String,
    pub recurrence: RecurrenceDto,
    pub sound_id: Option<String>,
    pub volume: f32,
    pub fade_in_ms: u32,
    pub snooze_minutes: u32,
    pub created_at: String,
    pub updated_at: String,
    pub next_occurrence: Option<OccurrenceDto>,
}

impl AlarmDto {
    pub fn from_alarm(alarm: &Alarm, next_occurrence: Option<&AlarmOccurrence>) -> Self {
        Self {
            id: alarm.id().to_string(),
            title: alarm.title().to_owned(),
            enabled: alarm.enabled(),
            local_time: alarm.local_time().to_string(),
            timezone_id: alarm.timezone_id().to_owned(),
            recurrence: RecurrenceDto::from_domain(alarm.recurrence()),
            sound_id: alarm.sound_id().map(str::to_owned),
            volume: alarm.volume(),
            fade_in_ms: alarm.fade_in_ms(),
            snooze_minutes: alarm.snooze_minutes(),
            created_at: rfc3339(alarm.created_at()),
            updated_at: rfc3339(alarm.updated_at()),
            next_occurrence: next_occurrence.map(OccurrenceDto::from_occurrence),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlarmInput {
    pub id: Option<String>,
    pub title: String,
    pub enabled: bool,
    pub local_time: String,
    pub timezone_id: String,
    pub recurrence: RecurrenceDto,
    pub sound_id: Option<String>,
    pub volume: f32,
    pub fade_in_ms: u32,
    pub snooze_minutes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAlarmDto {
    pub occurrence: OccurrenceDto,
    pub alarm: AlarmDto,
    pub snooze_minutes: u32,
    pub volume: f32,
    pub fade_in_ms: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStateDto {
    pub path: String,
    pub volume: f32,
    pub fade_in_ms: u32,
}

impl PreviewStateDto {
    fn from_state(state: &PreviewState) -> Self {
        Self {
            path: state.path.to_string_lossy().into_owned(),
            volume: state.volume,
            fade_in_ms: state.fade_in_ms,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAudioAlarmDto {
    pub occurrence_id: String,
    pub source: Option<String>,
    pub volume: f32,
    pub fade_in_ms: u32,
    pub using_fallback: bool,
    pub fallback_reason: Option<&'static str>,
}

impl ActiveAudioAlarmDto {
    fn from_state(state: &ActiveAlarmState) -> Self {
        Self {
            occurrence_id: state.occurrence_id.to_string(),
            source: state
                .source
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            volume: state.volume,
            fade_in_ms: state.fade_in_ms,
            using_fallback: state.using_fallback,
            fallback_reason: state.fallback_reason.map(|reason| match reason {
                FallbackReason::MissingSource => "missing_source",
                FallbackReason::InvalidSource => "invalid_source",
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStateDto {
    pub preview: Option<PreviewStateDto>,
    pub active_alarm: Option<ActiveAudioAlarmDto>,
    pub queued_alarms: Vec<String>,
    pub master_volume: f32,
}

impl From<AudioStateSnapshot> for AudioStateDto {
    fn from(snapshot: AudioStateSnapshot) -> Self {
        Self {
            preview: snapshot.preview.as_ref().map(PreviewStateDto::from_state),
            active_alarm: snapshot
                .active_alarm
                .as_ref()
                .map(ActiveAudioAlarmDto::from_state),
            queued_alarms: snapshot
                .queued_alarms
                .iter()
                .map(ToString::to_string)
                .collect(),
            master_volume: snapshot.master_volume,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceDto {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

impl From<AudioOutputDevice> for AudioDeviceDto {
    fn from(device: AudioOutputDevice) -> Self {
        Self {
            id: device.id,
            name: device.name,
            is_default: device.is_default,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaDto {
    pub id: String,
    pub path: String,
    pub canonical_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub format: Option<String>,
    pub availability: &'static str,
    pub file_size_bytes: Option<u64>,
    pub modified_at_utc: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl MediaDto {
    pub fn from_media(media: &MediaFile) -> Self {
        let availability = match media.availability() {
            MediaAvailability::Available => "available",
            MediaAvailability::Missing => "missing",
            MediaAvailability::Unreadable => "unreadable",
        };
        Self {
            id: media.id().to_string(),
            path: media.path().to_owned(),
            canonical_path: media.canonical_path().to_owned(),
            title: media.title().map(str::to_owned),
            artist: media.artist().map(str::to_owned),
            album: media.album().map(str::to_owned),
            duration_ms: media.duration().map(|duration| duration.as_millis()),
            format: media.format().map(str::to_owned),
            availability,
            file_size_bytes: media.file_size_bytes(),
            modified_at_utc: media.modified_at_utc().map(rfc3339),
            created_at: rfc3339(media.created_at()),
            updated_at: rfc3339(media.updated_at()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressDto {
    pub job_id: String,
    pub phase: &'static str,
    pub roots_total: usize,
    pub roots_completed: usize,
    pub total_files: Option<usize>,
    pub processed_files: usize,
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub current_path: Option<String>,
}

impl From<ScanProgress> for ScanProgressDto {
    fn from(progress: ScanProgress) -> Self {
        use klok_application::ports::ScanPhase;
        let phase = match progress.phase {
            ScanPhase::Discovering => "discovering",
            ScanPhase::Probing => "probing",
            ScanPhase::Completed => "completed",
        };
        Self {
            job_id: progress.job_id.to_string(),
            phase,
            roots_total: progress.roots_total,
            roots_completed: progress.roots_completed,
            total_files: progress.total_files,
            processed_files: progress.processed_files,
            imported: progress.imported,
            updated: progress.updated,
            skipped: progress.skipped,
            failed: progress.failed,
            current_path: progress.current_path,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummaryDto {
    pub job_id: String,
    pub roots_scanned: usize,
    pub discovered: usize,
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub marked_missing: usize,
    pub started_at: String,
    pub finished_at: String,
}

impl From<ScanSummary> for ScanSummaryDto {
    fn from(summary: ScanSummary) -> Self {
        Self {
            job_id: summary.job_id.to_string(),
            roots_scanned: summary.roots_scanned,
            discovered: summary.discovered,
            imported: summary.imported,
            updated: summary.updated,
            skipped: summary.skipped,
            failed: summary.failed,
            marked_missing: summary.marked_missing,
            started_at: rfc3339(summary.started_at),
            finished_at: rfc3339(summary.finished_at),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityReportDto {
    pub checked: usize,
    pub available: usize,
    pub missing: usize,
    pub unreadable: usize,
    pub changed: usize,
}

impl From<AvailabilityReport> for AvailabilityReportDto {
    fn from(report: AvailabilityReport) -> Self {
        Self {
            checked: report.checked,
            available: report.available,
            missing: report.missing,
            unreadable: report.unreadable,
            changed: report.changed,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDto {
    pub id: String,
    pub name: String,
    pub items: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl PlaylistDto {
    pub fn from_playlist(playlist: &Playlist) -> Self {
        Self {
            id: playlist.id().to_string(),
            name: playlist.name().to_owned(),
            items: playlist.items().iter().map(ToString::to_string).collect(),
            created_at: rfc3339(playlist.created_at()),
            updated_at: rfc3339(playlist.updated_at()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerDto {
    pub id: String,
    pub duration_ms: u64,
    pub state: &'static str,
    pub remaining_ms: u64,
    pub started_at_utc: Option<String>,
    pub paused_at_utc: Option<String>,
    pub updated_at: String,
}

impl TimerDto {
    pub fn from_snapshot(snapshot: &TimerSnapshot, remaining_ms: u64) -> Self {
        Self {
            id: snapshot.id.to_string(),
            duration_ms: snapshot.duration.as_millis(),
            state: timer_state_str(snapshot.state),
            remaining_ms,
            started_at_utc: snapshot.started_at_utc.map(rfc3339),
            paused_at_utc: snapshot.paused_at_utc.map(rfc3339),
            updated_at: rfc3339(snapshot.updated_at),
        }
    }
}

pub fn timer_state_str(state: TimerState) -> &'static str {
    match state {
        TimerState::Idle => "idle",
        TimerState::Running => "running",
        TimerState::Paused => "paused",
        TimerState::Completed => "completed",
        TimerState::Cancelled => "cancelled",
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopwatchDto {
    pub state: &'static str,
    pub elapsed_ms: u64,
    pub current_lap_ms: u64,
    pub laps_ms: Vec<u64>,
}

impl StopwatchDto {
    pub fn from_stopwatch(stopwatch: &Stopwatch, clock: &dyn klok_domain::MonotonicClock) -> Self {
        let state = match stopwatch.state() {
            klok_domain::StopwatchState::Idle => "idle",
            klok_domain::StopwatchState::Running => "running",
            klok_domain::StopwatchState::Paused => "paused",
        };
        Self {
            state,
            elapsed_ms: stopwatch.elapsed(clock).as_millis(),
            current_lap_ms: stopwatch.current_lap_elapsed(clock).as_millis(),
            laps_ms: stopwatch.laps().iter().map(|lap| lap.as_millis()).collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerDto {
    pub backend: &'static str,
    pub native: bool,
    pub survives_process_exit: bool,
    pub wake_from_suspend: bool,
    pub detail: String,
}

impl From<SchedulerCapabilities> for SchedulerDto {
    fn from(capabilities: SchedulerCapabilities) -> Self {
        Self {
            backend: capabilities.backend.as_str(),
            native: capabilities.native,
            survives_process_exit: capabilities.survives_process_exit,
            wake_from_suspend: capabilities.wake_from_suspend,
            detail: capabilities.detail,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartDto {
    pub supported: bool,
    pub enabled: bool,
    pub path: Option<String>,
    pub detail: String,
}

impl From<AutostartStatus> for AutostartDto {
    fn from(status: AutostartStatus) -> Self {
        Self {
            supported: status.supported,
            enabled: status.enabled,
            path: status.path.map(|path| path.to_string_lossy().into_owned()),
            detail: status.detail,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformStatusDto {
    pub os: String,
    pub arch: String,
    pub session_type: String,
    pub systemd_user_available: bool,
    pub autostart: AutostartDto,
    pub tray_supported: bool,
    pub notifications_supported: bool,
    pub notifications_detail: String,
    pub notes: Vec<String>,
    pub scheduler: SchedulerDto,
    pub data_dir: String,
    pub database_path: String,
    pub app_version: String,
}

impl PlatformStatusDto {
    pub fn build(
        report: PlatformReport,
        scheduler: SchedulerCapabilities,
        data_dir: &std::path::Path,
        database_path: &std::path::Path,
    ) -> Self {
        Self {
            os: report.os.to_owned(),
            arch: report.arch.to_owned(),
            session_type: report.session_type,
            systemd_user_available: report.systemd_user_available,
            autostart: report.autostart.into(),
            tray_supported: report.tray_supported,
            notifications_supported: report.notifications_supported,
            notifications_detail: report.notifications_detail,
            notes: report.notes,
            scheduler: scheduler.into(),
            data_dir: data_dir.to_string_lossy().into_owned(),
            database_path: database_path.to_string_lossy().into_owned(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerReportDto {
    pub now: Option<String>,
    pub scheduled: usize,
    pub cancelled: usize,
    pub due: usize,
    pub failures: Vec<String>,
}

impl From<ReconcileReport> for SchedulerReportDto {
    fn from(report: ReconcileReport) -> Self {
        Self {
            now: report.now.map(rfc3339),
            scheduled: report.scheduled.len(),
            cancelled: report.cancelled.len(),
            due: report.due.len(),
            failures: report.failures,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummaryDto {
    pub exported_at: String,
    pub app_version: String,
    pub alarms: usize,
    pub media: usize,
    pub playlists: usize,
    pub settings: usize,
}

impl From<BackupSummary> for BackupSummaryDto {
    fn from(summary: BackupSummary) -> Self {
        Self {
            exported_at: rfc3339(summary.exported_at),
            app_version: summary.app_version,
            alarms: summary.alarms,
            media: summary.media,
            playlists: summary.playlists,
            settings: summary.settings,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportDto {
    pub path: String,
    pub summary: BackupSummaryDto,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportDto {
    pub path: String,
    pub summary: BackupSummaryDto,
    pub scheduler: SchedulerReportDto,
}

pub type SettingsMap = BTreeMap<String, Value>;

pub fn parse_uuid(value: &str, label: &str) -> ApiResult<uuid::Uuid> {
    uuid::Uuid::parse_str(value)
        .map_err(|_| ApiError::validation(format!("{label} inválido: {value}")))
}

/// IPC DTO for the current clock snapshot. Domain/application types are not
/// exposed directly to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockDto {
    pub utc_iso: String,
    pub local_iso: String,
    pub local_date: String,
    pub local_time: String,
    pub weekday_iso: u8,
    pub timezone_id: String,
    pub utc_offset_seconds: i32,
    pub unix_timestamp_ms: i64,
}

impl ClockDto {
    pub fn from_snapshot(snapshot: klok_application::clock::ClockSnapshot) -> Self {
        let local = snapshot.local;
        Self {
            utc_iso: rfc3339(snapshot.utc),
            local_iso: local.to_rfc3339(),
            local_date: local.format("%Y-%m-%d").to_string(),
            local_time: local.format("%H:%M:%S").to_string(),
            weekday_iso: snapshot.weekday.iso_number(),
            timezone_id: snapshot.timezone_id,
            utc_offset_seconds: local.offset().local_minus_utc(),
            unix_timestamp_ms: snapshot.utc.timestamp_millis(),
        }
    }
}
