use async_trait::async_trait;
use klok_application::AppError;
use klok_application::ports::PlaylistRepository;
use klok_domain::{MediaId, Playlist, PlaylistId};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::alarm_repository::{encode_utc, parse_utc};
use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`PlaylistRepository`].
#[derive(Debug, Clone)]
pub struct SqlitePlaylistRepository {
    pool: SqlitePool,
}

impl SqlitePlaylistRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn from_database(database: &SqliteDatabase) -> Self {
        Self::new(database.pool().clone())
    }

    async fn items_for(&self, playlist_id: PlaylistId) -> Result<Vec<MediaId>, AppError> {
        let rows = sqlx::query(
            "SELECT media_id FROM playlist_items WHERE playlist_id = ? ORDER BY position ASC",
        )
        .bind(playlist_id.as_uuid().to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(|error| database_error("load playlist items", error))?;

        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let media_id: String = row
                .try_get("media_id")
                .map_err(|error| storage_error("decode playlist media id", error))?;
            let media_id = MediaId::from_uuid(
                Uuid::parse_str(&media_id)
                    .map_err(|error| storage_error("invalid playlist media id", error))?,
            );
            items.push(media_id);
        }
        Ok(items)
    }

    async fn map_row(&self, row: &sqlx::sqlite::SqliteRow) -> Result<Playlist, AppError> {
        let id: String = row
            .try_get("id")
            .map_err(|error| storage_error("decode playlist id", error))?;
        let id = PlaylistId::from_uuid(
            Uuid::parse_str(&id).map_err(|error| storage_error("invalid playlist id", error))?,
        );
        let name: String = row
            .try_get("name")
            .map_err(|error| storage_error("decode playlist name", error))?;
        let created_at: String = row
            .try_get("created_at")
            .map_err(|error| storage_error("decode playlist created_at", error))?;
        let updated_at: String = row
            .try_get("updated_at")
            .map_err(|error| storage_error("decode playlist updated_at", error))?;
        let items = self.items_for(id).await?;

        Playlist::restore(
            id,
            name,
            items,
            parse_utc(&created_at)?,
            parse_utc(&updated_at)?,
        )
        .map_err(AppError::Domain)
    }
}

#[async_trait]
impl PlaylistRepository for SqlitePlaylistRepository {
    async fn list(&self) -> Result<Vec<Playlist>, AppError> {
        let rows = sqlx::query("SELECT * FROM playlists ORDER BY LOWER(name) ASC, id ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error("list playlists", error))?;

        let mut playlists = Vec::with_capacity(rows.len());
        for row in &rows {
            playlists.push(self.map_row(row).await?);
        }
        Ok(playlists)
    }

    async fn get(&self, id: PlaylistId) -> Result<Option<Playlist>, AppError> {
        let row = sqlx::query("SELECT * FROM playlists WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error("get playlist", error))?;

        match row {
            Some(row) => self.map_row(&row).await.map(Some),
            None => Ok(None),
        }
    }

    async fn save(&self, playlist: &Playlist) -> Result<(), AppError> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error("begin playlist save", error))?;

        sqlx::query(
            "INSERT INTO playlists (id, name, created_at, updated_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                updated_at = excluded.updated_at",
        )
        .bind(playlist.id().as_uuid().to_string())
        .bind(playlist.name())
        .bind(encode_utc(playlist.created_at()))
        .bind(encode_utc(playlist.updated_at()))
        .execute(&mut *transaction)
        .await
        .map_err(|error| database_error("save playlist", error))?;

        sqlx::query("DELETE FROM playlist_items WHERE playlist_id = ?")
            .bind(playlist.id().as_uuid().to_string())
            .execute(&mut *transaction)
            .await
            .map_err(|error| database_error("replace playlist items", error))?;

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
            .map_err(|error| database_error("save playlist item", error))?;
        }

        transaction
            .commit()
            .await
            .map_err(|error| database_error("commit playlist save", error))?;
        Ok(())
    }

    async fn delete(&self, id: PlaylistId) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM playlists WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(&self.pool)
            .await
            .map_err(|error| database_error("delete playlist", error))?;
        Ok(result.rows_affected() > 0)
    }
}
