use async_trait::async_trait;
use klok_application::AppError;
use klok_application::ports::{TimerRepository, TimerSnapshot};
use klok_domain::{DomainError, DurationMs, TimerId, TimerState};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::alarm_repository::{encode_utc, parse_utc};
use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`TimerRepository`].
#[derive(Debug, Clone)]
pub struct SqliteTimerRepository {
    pool: SqlitePool,
}

impl SqliteTimerRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn from_database(database: &SqliteDatabase) -> Self {
        Self::new(database.pool().clone())
    }

    fn map_row(row: &sqlx::sqlite::SqliteRow) -> Result<TimerSnapshot, AppError> {
        let id: String = row
            .try_get("id")
            .map_err(|error| storage_error("decode timer id", error))?;
        let id = TimerId::from_uuid(
            Uuid::parse_str(&id).map_err(|error| storage_error("invalid timer id", error))?,
        );
        let duration_ms: i64 = row
            .try_get("duration_ms")
            .map_err(|error| storage_error("decode timer duration", error))?;
        let duration_ms = u64::try_from(duration_ms)
            .map_err(|_| storage_error("invalid timer duration", duration_ms))?;
        let state: String = row
            .try_get("state")
            .map_err(|error| storage_error("decode timer state", error))?;
        let state = state_from_str(&state)?;
        let started_at: Option<String> = row
            .try_get("started_at")
            .map_err(|error| storage_error("decode timer started_at", error))?;
        let paused_at: Option<String> = row
            .try_get("paused_at")
            .map_err(|error| storage_error("decode timer paused_at", error))?;
        let remaining_ms: i64 = row
            .try_get("remaining_ms")
            .map_err(|error| storage_error("decode timer remaining", error))?;
        let remaining_ms = u64::try_from(remaining_ms)
            .map_err(|_| storage_error("invalid timer remaining", remaining_ms))?;
        let updated_at: String = row
            .try_get("updated_at")
            .map_err(|error| storage_error("decode timer updated_at", error))?;

        Ok(TimerSnapshot {
            id,
            duration: DurationMs::from_millis(duration_ms),
            state,
            remaining: DurationMs::from_millis(remaining_ms),
            started_at_utc: started_at.as_deref().map(parse_utc).transpose()?,
            paused_at_utc: paused_at.as_deref().map(parse_utc).transpose()?,
            updated_at: parse_utc(&updated_at)?,
        })
    }
}

fn validate_snapshot(timer: &TimerSnapshot) -> Result<(), AppError> {
    if timer.duration.is_zero() || timer.remaining > timer.duration {
        return Err(DomainError::InvalidDuration.into());
    }

    let valid = match timer.state {
        TimerState::Idle => {
            timer.started_at_utc.is_none()
                && timer.paused_at_utc.is_none()
                && timer.remaining == timer.duration
        }
        TimerState::Running => timer.started_at_utc.is_some() && timer.paused_at_utc.is_none(),
        TimerState::Paused => timer.started_at_utc.is_none() && timer.paused_at_utc.is_some(),
        TimerState::Completed => timer.started_at_utc.is_none() && timer.remaining.is_zero(),
        TimerState::Cancelled => timer.started_at_utc.is_none() && timer.paused_at_utc.is_none(),
    };

    if !valid {
        return Err(DomainError::InvalidTimerData.into());
    }
    Ok(())
}

#[async_trait]
impl TimerRepository for SqliteTimerRepository {
    async fn list(&self) -> Result<Vec<TimerSnapshot>, AppError> {
        let rows = sqlx::query("SELECT * FROM timer_sessions")
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error("list timers", error))?;

        let mut timers = rows
            .iter()
            .map(Self::map_row)
            .collect::<Result<Vec<_>, _>>()?;
        timers.sort_by_key(|timer| timer.updated_at);
        Ok(timers)
    }

    async fn get(&self, id: TimerId) -> Result<Option<TimerSnapshot>, AppError> {
        let row = sqlx::query("SELECT * FROM timer_sessions WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error("get timer", error))?;

        row.as_ref().map(Self::map_row).transpose()
    }

    async fn save(&self, timer: &TimerSnapshot) -> Result<(), AppError> {
        validate_snapshot(timer)?;
        let duration_ms = i64::try_from(timer.duration.as_millis())
            .map_err(|_| storage_error("timer duration", "exceeds SQLite INTEGER range"))?;
        let remaining_ms = i64::try_from(timer.remaining.as_millis())
            .map_err(|_| storage_error("timer remaining", "exceeds SQLite INTEGER range"))?;

        sqlx::query(
            "INSERT INTO timer_sessions (
                id, duration_ms, state, started_at, paused_at, remaining_ms, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                duration_ms = excluded.duration_ms,
                state = excluded.state,
                started_at = excluded.started_at,
                paused_at = excluded.paused_at,
                remaining_ms = excluded.remaining_ms,
                updated_at = excluded.updated_at",
        )
        .bind(timer.id.as_uuid().to_string())
        .bind(duration_ms)
        .bind(state_to_str(timer.state))
        .bind(timer.started_at_utc.map(encode_utc))
        .bind(timer.paused_at_utc.map(encode_utc))
        .bind(remaining_ms)
        .bind(encode_utc(timer.updated_at))
        .execute(&self.pool)
        .await
        .map_err(|error| database_error("save timer", error))?;

        Ok(())
    }

    async fn delete(&self, id: TimerId) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM timer_sessions WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(&self.pool)
            .await
            .map_err(|error| database_error("delete timer", error))?;
        Ok(result.rows_affected() > 0)
    }
}

fn state_to_str(state: TimerState) -> &'static str {
    match state {
        TimerState::Idle => "idle",
        TimerState::Running => "running",
        TimerState::Paused => "paused",
        TimerState::Completed => "completed",
        TimerState::Cancelled => "cancelled",
    }
}

fn state_from_str(value: &str) -> Result<TimerState, AppError> {
    match value {
        "idle" => Ok(TimerState::Idle),
        "running" => Ok(TimerState::Running),
        "paused" => Ok(TimerState::Paused),
        "completed" => Ok(TimerState::Completed),
        "cancelled" => Ok(TimerState::Cancelled),
        other => Err(storage_error(
            "invalid timer state",
            format!("unexpected value {other:?}"),
        )),
    }
}
