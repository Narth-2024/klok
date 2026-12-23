use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use klok_application::AppError;
use klok_application::ports::SettingsRepository;
use serde_json::Value;
use sqlx::{Row, SqlitePool};

use crate::alarm_repository::encode_utc;
use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`SettingsRepository`].
#[derive(Debug, Clone)]
pub struct SqliteSettingsRepository {
    pool: SqlitePool,
}

impl SqliteSettingsRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn from_database(database: &SqliteDatabase) -> Self {
        Self::new(database.pool().clone())
    }

    fn decode_json(encoded: &str) -> Result<Value, AppError> {
        serde_json::from_str(encoded).map_err(|error| storage_error("invalid stored JSON", error))
    }
}

#[async_trait]
impl SettingsRepository for SqliteSettingsRepository {
    async fn get(&self, key: &str) -> Result<Option<Value>, AppError> {
        let encoded: Option<String> =
            sqlx::query_scalar("SELECT value_json FROM app_settings WHERE key = ?")
                .bind(key)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| database_error("get setting", error))?;

        encoded.as_deref().map(Self::decode_json).transpose()
    }

    async fn set(
        &self,
        key: &str,
        value: &Value,
        updated_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let encoded = serde_json::to_string(value)
            .map_err(|error| storage_error("serialize setting", error))?;

        sqlx::query(
            "INSERT INTO app_settings (key, value_json, updated_at) VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(encoded)
        .bind(encode_utc(updated_at))
        .execute(&self.pool)
        .await
        .map_err(|error| database_error("save setting", error))?;

        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM app_settings WHERE key = ?")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|error| database_error("delete setting", error))?;
        Ok(result.rows_affected() > 0)
    }

    async fn list(&self) -> Result<BTreeMap<String, Value>, AppError> {
        let rows = sqlx::query("SELECT key, value_json FROM app_settings ORDER BY key ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error("list settings", error))?;

        let mut settings = BTreeMap::new();
        for row in rows {
            let key: String = row
                .try_get("key")
                .map_err(|error| storage_error("decode setting key", error))?;
            let encoded: String = row
                .try_get("value_json")
                .map_err(|error| storage_error("decode setting value", error))?;
            settings.insert(key, Self::decode_json(&encoded)?);
        }
        Ok(settings)
    }
}
