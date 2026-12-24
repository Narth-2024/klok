use async_trait::async_trait;
use klok_application::AppError;
use klok_application::backup::BackupContent;
use klok_application::ports::BackupRepository;
use klok_domain::Recurrence;
use sqlx::SqlitePool;

use crate::alarm_repository::encode_utc;
use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`BackupRepository`].
///
/// The whole replacement runs inside one transaction: existing backups rows
/// (playlists, alarms, media references and settings) are cleared and the
/// validated backup content is inserted in foreign-key-safe order. A failure
/// rolls everything back.
#[derive(Debug, Clone)]
pub struct SqliteBackupRepository {
    pool: SqlitePool,
}

impl SqliteBackupRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn from_database(database: &SqliteDatabase) -> Self {
        Self::new(database.pool().clone())
    }
}

#[async_trait]
impl BackupRepository for SqliteBackupRepository {
    async fn replace_all(&self, content: &BackupContent) -> Result<(), AppError> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error("begin backup import", error))?;

        for statement in [
            "DELETE FROM playlists",
            "DELETE FROM alarms",
            "DELETE FROM media_files",
            "DELETE FROM app_settings",
        ] {
            sqlx::query(statement)
                .execute(&mut *transaction)
                .await
                .map_err(|error| database_error("clear backup tables", error))?;
        }

        for media in &content.media {
            let duration_ms = media
                .duration()
                .map(|duration| {
                    i64::try_from(duration.as_millis()).map_err(|_| {
                        storage_error("media duration", "exceeds SQLite INTEGER range")
                    })
                })
                .transpose()?;
            let file_size_bytes = media
                .file_size_bytes()
                .map(|size| {
                    i64::try_from(size)
                        .map_err(|_| storage_error("media size", "exceeds SQLite INTEGER range"))
                })
                .transpose()?;
            sqlx::query(
                "INSERT INTO media_files (
                    id, path, canonical_path, title, artist, album, duration_ms, format,
                    availability, fingerprint, file_size_bytes, modified_at_utc,
                    created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(media.id().as_uuid().to_string())
            .bind(media.path())
            .bind(media.canonical_path())
            .bind(media.title())
            .bind(media.artist())
            .bind(media.album())
            .bind(duration_ms)
            .bind(media.format())
            .bind(media.availability().as_str())
            .bind(media.fingerprint())
            .bind(file_size_bytes)
            .bind(media.modified_at_utc().map(encode_utc))
            .bind(encode_utc(media.created_at()))
            .bind(encode_utc(media.updated_at()))
            .execute(&mut *transaction)
            .await
            .map_err(|error| database_error("import media", error))?;
        }

        for alarm in &content.alarms {
            let (recurrence_type, once_date) = match alarm.recurrence() {
                Recurrence::Once { date } => ("once", Some(date.format("%Y-%m-%d").to_string())),
                Recurrence::Weekly { .. } => ("weekly", None),
            };
            sqlx::query(
                "INSERT INTO alarms (
                    id, title, enabled, local_time, timezone_id, recurrence_type, once_date,
                    sound_id, volume, fade_in_ms, snooze_minutes, created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(alarm.id().as_uuid().to_string())
            .bind(alarm.title())
            .bind(i64::from(alarm.enabled()))
            .bind(alarm.local_time().to_string())
            .bind(alarm.timezone_id())
            .bind(recurrence_type)
            .bind(once_date)
            .bind(alarm.sound_id())
            .bind(f64::from(alarm.volume()))
            .bind(i64::from(alarm.fade_in_ms()))
            .bind(i64::from(alarm.snooze_minutes()))
            .bind(encode_utc(alarm.created_at()))
            .bind(encode_utc(alarm.updated_at()))
            .execute(&mut *transaction)
            .await
            .map_err(|error| database_error("import alarm", error))?;

            if let Some(days) = alarm.recurrence().days() {
                for day in days {
                    sqlx::query("INSERT INTO alarm_days (alarm_id, weekday) VALUES (?, ?)")
                        .bind(alarm.id().as_uuid().to_string())
                        .bind(i64::from(day.iso_number()))
                        .execute(&mut *transaction)
                        .await
                        .map_err(|error| database_error("import alarm day", error))?;
                }
            }
        }

        for playlist in &content.playlists {
            sqlx::query(
                "INSERT INTO playlists (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)",
            )
            .bind(playlist.id().as_uuid().to_string())
            .bind(playlist.name())
            .bind(encode_utc(playlist.created_at()))
            .bind(encode_utc(playlist.updated_at()))
            .execute(&mut *transaction)
            .await
            .map_err(|error| database_error("import playlist", error))?;

            for (position, media_id) in playlist.items().iter().enumerate() {
                let position = i64::try_from(position)
                    .map_err(|_| storage_error("playlist position", "exceeds SQLite range"))?;
                sqlx::query(
                    "INSERT INTO playlist_items (playlist_id, media_id, position) VALUES (?, ?, ?)",
                )
                .bind(playlist.id().as_uuid().to_string())
                .bind(media_id.as_uuid().to_string())
                .bind(position)
                .execute(&mut *transaction)
                .await
                .map_err(|error| database_error("import playlist item", error))?;
            }
        }

        let setting_time = encode_utc(chrono::Utc::now());
        for (key, value) in &content.settings {
            let encoded = serde_json::to_string(value)
                .map_err(|error| storage_error("serialize imported setting", error))?;
            sqlx::query("INSERT INTO app_settings (key, value_json, updated_at) VALUES (?, ?, ?)")
                .bind(key)
                .bind(encoded)
                .bind(&setting_time)
                .execute(&mut *transaction)
                .await
                .map_err(|error| database_error("import setting", error))?;
        }

        transaction
            .commit()
            .await
            .map_err(|error| database_error("commit backup import", error))?;
        Ok(())
    }
}
