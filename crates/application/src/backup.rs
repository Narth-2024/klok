//! Versioned JSON backup export/import.
//!
//! A backup contains user configuration and library references — alarms,
//! indexed media metadata, playlists and settings. Audio bytes, transient
//! timers and stopwatch state are intentionally excluded. Import validates the
//! whole document before replacing persisted data atomically.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use klok_domain::{
    Alarm, AlarmId, LocalTime, MediaAvailability, MediaFile, MediaId, MediaMetadata, Playlist,
    PlaylistId, Recurrence, Weekday,
};
use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::ports::{
    AlarmRepository, BackupRepository, MediaRepository, PlaylistRepository, SettingsRepository,
};
use crate::settings::{SettingsMap, validate_setting};

pub const BACKUP_FORMAT: &str = "klok-backup";
pub const BACKUP_VERSION: u32 = 1;

const MAX_ALARM_FADE_IN_MS: u32 = 60_000;
const MAX_ALARM_SNOOZE_MINUTES: u32 = 240;

/// Serialized backup document. The `format` and `version` fields make the
/// file self-describing and let future releases reject incompatible files
/// with an explicit message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupDocument {
    pub format: String,
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    pub app_version: String,
    pub alarms: Vec<BackupAlarm>,
    pub media: Vec<BackupMedia>,
    pub playlists: Vec<BackupPlaylist>,
    pub settings: SettingsMap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAlarm {
    pub id: String,
    pub title: String,
    pub enabled: bool,
    pub local_time: String,
    pub timezone_id: String,
    pub recurrence: BackupRecurrence,
    pub sound_id: Option<String>,
    pub volume: f32,
    pub fade_in_ms: u32,
    pub snooze_minutes: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BackupRecurrence {
    Once { date: String },
    Weekly { days: Vec<u8> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupMedia {
    pub id: String,
    pub path: String,
    pub canonical_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub format: Option<String>,
    pub availability: String,
    pub fingerprint: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub modified_at_utc: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlaylist {
    pub id: String,
    pub name: String,
    pub items: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Domain-validated content ready to be written in one transaction.
#[derive(Debug, Clone)]
pub struct BackupContent {
    pub alarms: Vec<Alarm>,
    pub media: Vec<MediaFile>,
    pub playlists: Vec<Playlist>,
    pub settings: SettingsMap,
}

/// Counts and metadata shown before/after export and import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSummary {
    pub exported_at: DateTime<Utc>,
    pub app_version: String,
    pub alarms: usize,
    pub media: usize,
    pub playlists: usize,
    pub settings: usize,
}

impl BackupDocument {
    pub fn from_parts(
        now: DateTime<Utc>,
        app_version: impl Into<String>,
        alarms: &[Alarm],
        media: &[MediaFile],
        playlists: &[Playlist],
        settings: &SettingsMap,
    ) -> Self {
        Self {
            format: BACKUP_FORMAT.to_owned(),
            version: BACKUP_VERSION,
            exported_at: now,
            app_version: app_version.into(),
            alarms: alarms.iter().map(BackupAlarm::from_alarm).collect(),
            media: media.iter().map(BackupMedia::from_media).collect(),
            playlists: playlists
                .iter()
                .map(BackupPlaylist::from_playlist)
                .collect(),
            settings: settings.clone(),
        }
    }

    pub fn summary(&self) -> BackupSummary {
        BackupSummary {
            exported_at: self.exported_at,
            app_version: self.app_version.clone(),
            alarms: self.alarms.len(),
            media: self.media.len(),
            playlists: self.playlists.len(),
            settings: self.settings.len(),
        }
    }

    /// Checks the envelope (`format`/`version`) and reconstructs every domain
    /// entity with the same invariants used by normal persistence.
    pub fn validate(&self) -> Result<BackupContent, AppError> {
        if self.format != BACKUP_FORMAT {
            return Err(AppError::Validation(
                "arquivo não é um backup do Klok".to_owned(),
            ));
        }
        if self.version != BACKUP_VERSION {
            return Err(AppError::Validation(format!(
                "versão de backup não suportada: {} (versão suportada: {BACKUP_VERSION})",
                self.version
            )));
        }

        let media = self.validate_media()?;
        let media_ids: HashSet<MediaId> = media.iter().map(MediaFile::id).collect();
        let alarms = self.validate_alarms(&media_ids)?;
        let playlists = self.validate_playlists(&media_ids)?;
        for (key, value) in &self.settings {
            validate_setting(key, value)?;
        }

        Ok(BackupContent {
            alarms,
            media,
            playlists,
            settings: self.settings.clone(),
        })
    }

    fn validate_alarms(&self, media_ids: &HashSet<MediaId>) -> Result<Vec<Alarm>, AppError> {
        let mut seen = HashSet::with_capacity(self.alarms.len());
        let mut alarms = Vec::with_capacity(self.alarms.len());
        for (index, alarm) in self.alarms.iter().enumerate() {
            let label = format!("alarme #{}", index + 1);
            let id = parse_uuid_id(&alarm.id, "alarm_id")
                .map(AlarmId::from_uuid)
                .map_err(|message| AppError::Validation(format!("{label}: {message}")))?;
            if !seen.insert(id) {
                return Err(AppError::Validation(format!(
                    "{label}: id duplicado {}",
                    alarm.id
                )));
            }
            let local_time = LocalTime::parse(alarm.local_time.trim()).map_err(|error| {
                AppError::Validation(format!("{label}: horário inválido: {error}"))
            })?;
            let recurrence = alarm.recurrence.to_domain().map_err(|message| {
                AppError::Validation(format!("{label}: recorrência inválida: {message}"))
            })?;
            if alarm.fade_in_ms > MAX_ALARM_FADE_IN_MS {
                return Err(AppError::Validation(format!(
                    "{label}: fade-in deve estar entre 0 e {MAX_ALARM_FADE_IN_MS} ms"
                )));
            }
            if alarm.snooze_minutes > MAX_ALARM_SNOOZE_MINUTES {
                return Err(AppError::Validation(format!(
                    "{label}: soneca deve estar entre 0 e {MAX_ALARM_SNOOZE_MINUTES} minutos"
                )));
            }
            // Dangling media references are cleared so the alarm falls back to
            // the embedded sound instead of blocking the whole import.
            let sound_id = alarm
                .sound_id
                .as_deref()
                .and_then(|value| MediaId::parse(value.trim()).ok())
                .filter(|media_id| media_ids.contains(media_id))
                .map(|media_id| media_id.to_string());
            let restored = Alarm::restore(
                id,
                alarm.title.clone(),
                alarm.enabled,
                local_time,
                alarm.timezone_id.trim(),
                recurrence,
                sound_id,
                alarm.volume,
                alarm.fade_in_ms,
                alarm.snooze_minutes,
                alarm.created_at,
                alarm.updated_at,
            )
            .map_err(|error| AppError::Validation(format!("{label}: {error}")))?;
            alarms.push(restored);
        }
        Ok(alarms)
    }

    fn validate_media(&self) -> Result<Vec<MediaFile>, AppError> {
        let mut seen_ids = HashSet::with_capacity(self.media.len());
        let mut seen_paths = HashSet::with_capacity(self.media.len());
        let mut media = Vec::with_capacity(self.media.len());
        for (index, entry) in self.media.iter().enumerate() {
            let label = format!("mídia #{}", index + 1);
            let id = parse_uuid_id(&entry.id, "media_id")
                .map(MediaId::from_uuid)
                .map_err(|message| AppError::Validation(format!("{label}: {message}")))?;
            if !seen_ids.insert(id) {
                return Err(AppError::Validation(format!(
                    "{label}: id duplicado {}",
                    entry.id
                )));
            }
            if !seen_paths.insert(entry.canonical_path.clone()) {
                return Err(AppError::Validation(format!(
                    "{label}: caminho canônico duplicado {}",
                    entry.canonical_path
                )));
            }
            let availability = MediaAvailability::parse(&entry.availability).map_err(|_| {
                AppError::Validation(format!(
                    "{label}: disponibilidade inválida {}",
                    entry.availability
                ))
            })?;
            let restored = MediaFile::restore(
                id,
                entry.path.clone(),
                entry.canonical_path.clone(),
                MediaMetadata {
                    title: entry.title.clone(),
                    artist: entry.artist.clone(),
                    album: entry.album.clone(),
                    duration: entry.duration_ms.map(klok_domain::DurationMs::from_millis),
                    format: entry.format.clone(),
                },
                availability,
                entry.fingerprint.clone(),
                entry.file_size_bytes,
                entry.modified_at_utc,
                entry.created_at,
                entry.updated_at,
            )
            .map_err(|error| AppError::Validation(format!("{label}: {error}")))?;
            media.push(restored);
        }
        Ok(media)
    }

    fn validate_playlists(&self, media_ids: &HashSet<MediaId>) -> Result<Vec<Playlist>, AppError> {
        let mut seen = HashSet::with_capacity(self.playlists.len());
        let mut playlists = Vec::with_capacity(self.playlists.len());
        for (index, entry) in self.playlists.iter().enumerate() {
            let label = format!("playlist #{}", index + 1);
            let id = parse_uuid_id(&entry.id, "playlist_id")
                .map(PlaylistId::from_uuid)
                .map_err(|message| AppError::Validation(format!("{label}: {message}")))?;
            if !seen.insert(id) {
                return Err(AppError::Validation(format!(
                    "{label}: id duplicado {}",
                    entry.id
                )));
            }
            let mut items = Vec::with_capacity(entry.items.len());
            for item in &entry.items {
                let media_id = MediaId::parse(item.trim()).map_err(|_| {
                    AppError::Validation(format!("{label}: item de mídia inválido: {item}"))
                })?;
                if !media_ids.contains(&media_id) {
                    return Err(AppError::Validation(format!(
                        "{label}: item referencia mídia ausente do backup: {item}"
                    )));
                }
                items.push(media_id);
            }
            let restored = Playlist::restore(
                id,
                entry.name.clone(),
                items,
                entry.created_at,
                entry.updated_at,
            )
            .map_err(|error| AppError::Validation(format!("{label}: {error}")))?;
            playlists.push(restored);
        }
        Ok(playlists)
    }
}

impl BackupAlarm {
    fn from_alarm(alarm: &Alarm) -> Self {
        let recurrence = match alarm.recurrence() {
            Recurrence::Once { date } => BackupRecurrence::Once {
                date: date.format("%Y-%m-%d").to_string(),
            },
            Recurrence::Weekly { days } => BackupRecurrence::Weekly {
                days: days.iter().map(|day| day.iso_number()).collect(),
            },
        };
        Self {
            id: alarm.id().to_string(),
            title: alarm.title().to_owned(),
            enabled: alarm.enabled(),
            local_time: alarm.local_time().to_string(),
            timezone_id: alarm.timezone_id().to_owned(),
            recurrence,
            sound_id: alarm.sound_id().map(str::to_owned),
            volume: alarm.volume(),
            fade_in_ms: alarm.fade_in_ms(),
            snooze_minutes: alarm.snooze_minutes(),
            created_at: alarm.created_at(),
            updated_at: alarm.updated_at(),
        }
    }
}

impl BackupRecurrence {
    fn to_domain(&self) -> Result<Recurrence, String> {
        match self {
            Self::Once { date } => {
                let date = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
                    .map_err(|_| format!("data inválida para alarme único: {date}"))?;
                Ok(Recurrence::once(date))
            }
            Self::Weekly { days } => {
                if days.is_empty() {
                    return Err("recorrência semanal deve ter ao menos um dia".to_owned());
                }
                let mut weekdays = Vec::with_capacity(days.len());
                for day in days {
                    weekdays.push(
                        Weekday::from_iso_number(*day)
                            .map_err(|_| format!("dia da semana inválido: {day}"))?,
                    );
                }
                Recurrence::weekly(weekdays).map_err(|error| error.to_string())
            }
        }
    }
}

impl BackupMedia {
    fn from_media(media: &MediaFile) -> Self {
        Self {
            id: media.id().to_string(),
            path: media.path().to_owned(),
            canonical_path: media.canonical_path().to_owned(),
            title: media.title().map(str::to_owned),
            artist: media.artist().map(str::to_owned),
            album: media.album().map(str::to_owned),
            duration_ms: media.duration().map(klok_domain::DurationMs::as_millis),
            format: media.format().map(str::to_owned),
            availability: media.availability().as_str().to_owned(),
            fingerprint: media.fingerprint().map(str::to_owned),
            file_size_bytes: media.file_size_bytes(),
            modified_at_utc: media.modified_at_utc(),
            created_at: media.created_at(),
            updated_at: media.updated_at(),
        }
    }
}

impl BackupPlaylist {
    fn from_playlist(playlist: &Playlist) -> Self {
        Self {
            id: playlist.id().to_string(),
            name: playlist.name().to_owned(),
            items: playlist.items().iter().map(ToString::to_string).collect(),
            created_at: playlist.created_at(),
            updated_at: playlist.updated_at(),
        }
    }
}

fn parse_uuid_id(value: &str, label: &str) -> Result<uuid::Uuid, String> {
    uuid::Uuid::parse_str(value.trim()).map_err(|_| format!("{label} inválido: {value}"))
}

/// Application service for exporting and importing backups.
pub struct BackupService {
    alarms: Arc<dyn AlarmRepository>,
    media: Arc<dyn MediaRepository>,
    playlists: Arc<dyn PlaylistRepository>,
    settings: Arc<dyn SettingsRepository>,
    store: Arc<dyn BackupRepository>,
}

impl BackupService {
    pub fn new(
        alarms: Arc<dyn AlarmRepository>,
        media: Arc<dyn MediaRepository>,
        playlists: Arc<dyn PlaylistRepository>,
        settings: Arc<dyn SettingsRepository>,
        store: Arc<dyn BackupRepository>,
    ) -> Self {
        Self {
            alarms,
            media,
            playlists,
            settings,
            store,
        }
    }

    /// Collects persisted alarms, media references, playlists and settings.
    pub async fn export(
        &self,
        now: DateTime<Utc>,
        app_version: &str,
    ) -> Result<BackupDocument, AppError> {
        let alarms = self.alarms.list().await?;
        let media = self.media.list().await?;
        let playlists = self.playlists.list().await?;
        // Persisted settings are already validated on write; keep only values
        // that still pass validation so an export can never produce a file
        // that its own importer rejects.
        let mut settings = self.settings.list().await?;
        settings.retain(|key, value| validate_setting(key, value).is_ok());
        Ok(BackupDocument::from_parts(
            now,
            app_version,
            &alarms,
            &media,
            &playlists,
            &settings,
        ))
    }

    pub async fn export_json(
        &self,
        now: DateTime<Utc>,
        app_version: &str,
    ) -> Result<String, AppError> {
        let document = self.export(now, app_version).await?;
        serde_json::to_string_pretty(&document)
            .map_err(|error| AppError::Storage(format!("failed to serialize backup: {error}")))
    }

    pub fn parse(input: &str) -> Result<BackupDocument, AppError> {
        serde_json::from_str(input)
            .map_err(|error| AppError::Validation(format!("arquivo de backup inválido: {error}")))
    }

    /// Parses and fully validates a backup without touching persisted data.
    pub fn preview(input: &str) -> Result<BackupSummary, AppError> {
        let document = Self::parse(input)?;
        document.validate()?;
        Ok(document.summary())
    }

    /// Parses, validates and atomically replaces all backed-up entities.
    pub async fn import_json(&self, input: &str) -> Result<BackupSummary, AppError> {
        let document = Self::parse(input)?;
        let summary = document.summary();
        let content = document.validate()?;
        self.store.replace_all(&content).await?;
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_envelope_version_and_format() {
        let mut document = BackupDocument {
            format: "other".to_owned(),
            version: BACKUP_VERSION,
            exported_at: Utc::now(),
            app_version: "1.0.0".to_owned(),
            alarms: Vec::new(),
            media: Vec::new(),
            playlists: Vec::new(),
            settings: SettingsMap::new(),
        };
        assert!(document.validate().is_err());

        document.format = BACKUP_FORMAT.to_owned();
        document.version = BACKUP_VERSION + 1;
        assert!(document.validate().is_err());

        document.version = BACKUP_VERSION;
        assert!(document.validate().unwrap().alarms.is_empty());
    }

    #[test]
    fn rejects_playlist_referencing_unknown_media() {
        let mut document = BackupDocument {
            format: BACKUP_FORMAT.to_owned(),
            version: BACKUP_VERSION,
            exported_at: Utc::now(),
            app_version: "1.0.0".to_owned(),
            alarms: Vec::new(),
            media: Vec::new(),
            playlists: vec![BackupPlaylist {
                id: PlaylistId::new().to_string(),
                name: "Foco".to_owned(),
                items: vec![MediaId::new().to_string()],
                created_at: Utc::now(),
                updated_at: Utc::now(),
            }],
            settings: SettingsMap::new(),
        };
        assert!(document.validate().is_err());
        document.playlists.clear();
        assert!(document.validate().is_ok());
    }

    #[test]
    fn deduplicates_weekly_days_and_validates_limits() {
        let recurrence = BackupRecurrence::Weekly {
            days: vec![1, 1, 7],
        };
        let parsed = recurrence.to_domain().unwrap();
        assert_eq!(parsed.days().unwrap().len(), 2);
        assert!(
            BackupRecurrence::Weekly { days: vec![0] }
                .to_domain()
                .is_err()
        );
        assert!(
            BackupRecurrence::Weekly { days: Vec::new() }
                .to_domain()
                .is_err()
        );
        assert!(
            BackupRecurrence::Once {
                date: "bad".to_owned()
            }
            .to_domain()
            .is_err()
        );
    }
}
