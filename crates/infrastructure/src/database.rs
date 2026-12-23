use std::path::Path;
use std::time::Duration;

use klok_application::AppError;
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

/// Local SQLite database with embedded migrations and per-connection pragmas.
#[derive(Debug, Clone)]
pub struct SqliteDatabase {
    pool: SqlitePool,
}

impl SqliteDatabase {
    /// Open (or create) a database file, verify integrity and run migrations.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                AppError::Database(format!(
                    "failed to create database directory {}: {error}",
                    parent.display()
                ))
            })?;
        }

        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .map_err(|error| classify_open_error("open database", error))?;

        Self::initialize(pool).await
    }

    /// Open an isolated in-memory database for tests and ephemeral tools.
    pub async fn open_in_memory() -> Result<Self, AppError> {
        let options = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|error| {
                AppError::Database(format!("failed to open in-memory database: {error}"))
            })?;

        Self::initialize(pool).await
    }

    async fn initialize(pool: SqlitePool) -> Result<Self, AppError> {
        let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&pool)
            .await
            .map_err(|error| {
                AppError::DatabaseCorrupted(format!("integrity check failed: {error}"))
            })?;

        if integrity != "ok" {
            pool.close().await;
            return Err(AppError::DatabaseCorrupted(integrity));
        }

        if let Err(error) = MIGRATOR.run(&pool).await {
            pool.close().await;
            return Err(AppError::Migration(error.to_string()));
        }

        // Touch schema metadata after migrations so SQLite/SQLx refresh cached
        // statement column metadata on the pooled connection. Without this the
        // first `SELECT *` on a table altered by a migration can be prepared
        // with stale column metadata by SQLx's SQLite driver.
        if let Err(error) = sqlx::query_scalar::<_, i64>("PRAGMA schema_version")
            .fetch_one(&pool)
            .await
        {
            pool.close().await;
            return Err(AppError::Database(format!(
                "failed to refresh schema after migrations: {error}"
            )));
        }

        Ok(Self { pool })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

fn classify_open_error(context: &str, error: sqlx::Error) -> AppError {
    let message = error.to_string();
    let lower = message.to_ascii_lowercase();
    if lower.contains("not a database")
        || lower.contains("malformed")
        || lower.contains("corrupt")
        || lower.contains("encrypted")
    {
        AppError::DatabaseCorrupted(format!("{context}: {message}"))
    } else {
        AppError::Database(format!("{context}: {message}"))
    }
}

pub(crate) fn database_error(context: &str, error: impl std::fmt::Display) -> AppError {
    AppError::Database(format!("{context}: {error}"))
}

pub(crate) fn storage_error(context: &str, error: impl std::fmt::Display) -> AppError {
    AppError::Storage(format!("{context}: {error}"))
}
