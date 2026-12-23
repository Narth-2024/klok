use async_trait::async_trait;
use klok_application::AppError;
use klok_application::ports::MediaRepository;
use klok_domain::{DurationMs, MediaAvailability, MediaFile, MediaId, MediaMetadata};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::alarm_repository::{encode_utc, parse_utc};
use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`MediaRepository`].
#[derive(Debug, Clone)]
pub struct SqliteMediaRepository {
    pool: SqlitePool,
}

impl SqliteMediaRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn from_database(database: &SqliteDatabase) -> Self {
        Self::new(database.pool().clone())
    }

    fn map_row(row: &sqlx::sqlite::SqliteRow) -> Result<MediaFile, AppError> {
        let id: String = row
            .try_get("id")
            .map_err(|error| storage_error("decode media id", error))?;
        let id = MediaId::from_uuid(
            Uuid::parse_str(&id).map_err(|error| storage_error("invalid media id", error))?,
        );
        let path: String = row
            .try_get("path")
            .map_err(|error| storage_error("decode media path", error))?;
        let canonical_path: String = row
            .try_get("canonical_path")
            .map_err(|error| storage_error("decode media canonical path", error))?;
        let title: Option<String> = row
            .try_get("title")
            .map_err(|error| storage_error("decode media title", error))?;
        let artist: Option<String> = row
            .try_get("artist")
            .map_err(|error| storage_error("decode media artist", error))?;
        let album: Option<String> = row
            .try_get("album")
            .map_err(|error| storage_error("decode media album", error))?;
        let duration_ms: Option<i64> = row
            .try_get("duration_ms")
            .map_err(|error| storage_error("decode media duration", error))?;
        let duration = duration_ms
            .map(|value| {
                u64::try_from(value)
                    .map(DurationMs::from_millis)
                    .map_err(|_| storage_error("invalid media duration", value))
            })
            .transpose()?;
        let format: Option<String> = row
            .try_get("format")
            .map_err(|error| storage_error("decode media format", error))?;
        let availability: String = row
            .try_get("availability")
            .map_err(|error| storage_error("decode media availability", error))?;
        let availability = MediaAvailability::parse(&availability)
            .map_err(|error| storage_error("invalid media availability", error))?;
        let fingerprint: Option<String> = row
            .try_get("fingerprint")
            .map_err(|error| storage_error("decode media fingerprint", error))?;
        let file_size_bytes: Option<i64> = row
            .try_get("file_size_bytes")
            .map_err(|error| storage_error("decode media size", error))?;
        let file_size_bytes = file_size_bytes
            .map(|value| {
                u64::try_from(value).map_err(|_| storage_error("invalid media size", value))
            })
            .transpose()?;
        let modified_at_utc: Option<String> = row
            .try_get("modified_at_utc")
            .map_err(|error| storage_error("decode media modified_at", error))?;
        let modified_at_utc = modified_at_utc.as_deref().map(parse_utc).transpose()?;
        let created_at: String = row
            .try_get("created_at")
            .map_err(|error| storage_error("decode media created_at", error))?;
        let updated_at: String = row
            .try_get("updated_at")
            .map_err(|error| storage_error("decode media updated_at", error))?;

        MediaFile::restore(
            id,
            path,
            canonical_path,
            MediaMetadata {
                title,
                artist,
                album,
                duration,
                format,
            },
            availability,
            fingerprint,
            file_size_bytes,
            modified_at_utc,
            parse_utc(&created_at)?,
            parse_utc(&updated_at)?,
        )
        .map_err(AppError::Domain)
    }
}

#[async_trait]
impl MediaRepository for SqliteMediaRepository {
    async fn list(&self) -> Result<Vec<MediaFile>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM media_files
             ORDER BY LOWER(COALESCE(NULLIF(title, ''), path)) ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| database_error("list media", error))?;

        rows.iter().map(Self::map_row).collect()
    }

    async fn get(&self, id: MediaId) -> Result<Option<MediaFile>, AppError> {
        let row = sqlx::query("SELECT * FROM media_files WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error("get media", error))?;

        row.as_ref().map(Self::map_row).transpose()
    }

    async fn get_by_canonical_path(
        &self,
        canonical_path: &str,
    ) -> Result<Option<MediaFile>, AppError> {
        let row = sqlx::query("SELECT * FROM media_files WHERE canonical_path = ?")
            .bind(canonical_path)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error("get media by canonical path", error))?;

        row.as_ref().map(Self::map_row).transpose()
    }

    async fn save(&self, media: &MediaFile) -> Result<(), AppError> {
        let duration_ms = media
            .duration()
            .map(|duration| {
                i64::try_from(duration.as_millis())
                    .map_err(|_| storage_error("media duration", "exceeds SQLite INTEGER range"))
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
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                path = excluded.path,
                canonical_path = excluded.canonical_path,
                title = excluded.title,
                artist = excluded.artist,
                album = excluded.album,
                duration_ms = excluded.duration_ms,
                format = excluded.format,
                availability = excluded.availability,
                fingerprint = excluded.fingerprint,
                file_size_bytes = excluded.file_size_bytes,
                modified_at_utc = excluded.modified_at_utc,
                updated_at = excluded.updated_at",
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
        .execute(&self.pool)
        .await
        .map_err(|error| database_error("save media", error))?;

        Ok(())
    }

    async fn delete(&self, id: MediaId) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM media_files WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(&self.pool)
            .await
            .map_err(|error| database_error("delete media reference", error))?;
        Ok(result.rows_affected() > 0)
    }

    async fn search(&self, query: &str) -> Result<Vec<MediaFile>, AppError> {
        let trimmed = query.trim();
        let pattern = format!("%{}%", escape_like(&trimmed.to_lowercase()));
        let rows = sqlx::query(
            "SELECT * FROM media_files
             WHERE ? = ''
                OR LOWER(COALESCE(title, '')) LIKE ? ESCAPE '\\'
                OR LOWER(COALESCE(artist, '')) LIKE ? ESCAPE '\\'
                OR LOWER(COALESCE(album, '')) LIKE ? ESCAPE '\\'
                OR LOWER(path) LIKE ? ESCAPE '\\'
                OR LOWER(canonical_path) LIKE ? ESCAPE '\\'
             ORDER BY LOWER(COALESCE(NULLIF(title, ''), path)) ASC, id ASC",
        )
        .bind(trimmed)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| database_error("search media", error))?;

        rows.iter().map(Self::map_row).collect()
    }
}

fn escape_like(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len());
    for character in query.chars() {
        if matches!(character, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}
