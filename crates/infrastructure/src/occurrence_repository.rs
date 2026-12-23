use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, SecondsFormat, Utc};
use chrono_tz::Tz;
use klok_application::AppError;
use klok_application::ports::{Clock, OccurrenceRepository};
use klok_domain::{AlarmId, AlarmOccurrence, OccurrenceId, OccurrenceStatus};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::alarm_repository::{encode_utc, parse_utc};
use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`OccurrenceRepository`].
#[derive(Clone)]
pub struct SqliteOccurrenceRepository {
    pool: SqlitePool,
    clock: Arc<dyn Clock>,
}

impl SqliteOccurrenceRepository {
    pub fn new(pool: SqlitePool, clock: Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }

    pub fn from_database(database: &SqliteDatabase, clock: Arc<dyn Clock>) -> Self {
        Self::new(database.pool().clone(), clock)
    }

    fn map_row(row: &sqlx::sqlite::SqliteRow) -> Result<AlarmOccurrence, AppError> {
        let id: String = row
            .try_get("id")
            .map_err(|error| storage_error("decode occurrence id", error))?;
        let id = OccurrenceId::from_uuid(
            Uuid::parse_str(&id).map_err(|error| storage_error("invalid occurrence id", error))?,
        );
        let alarm_id: String = row
            .try_get("alarm_id")
            .map_err(|error| storage_error("decode occurrence alarm id", error))?;
        let alarm_id = AlarmId::from_uuid(
            Uuid::parse_str(&alarm_id)
                .map_err(|error| storage_error("invalid occurrence alarm id", error))?,
        );
        let scheduled_at_utc: String = row
            .try_get("scheduled_at_utc")
            .map_err(|error| storage_error("decode occurrence schedule", error))?;
        let scheduled_at_utc = parse_utc(&scheduled_at_utc)?;
        let local_datetime: String = row
            .try_get("local_datetime")
            .map_err(|error| storage_error("decode occurrence local datetime", error))?;
        let timezone_id: String = row
            .try_get("timezone_id")
            .map_err(|error| storage_error("decode occurrence timezone", error))?;
        let timezone: Tz = timezone_id
            .parse()
            .map_err(|error| storage_error("invalid occurrence timezone", error))?;
        let local_datetime = DateTime::parse_from_rfc3339(&local_datetime)
            .map_err(|error| storage_error("invalid occurrence local datetime", error))?
            .with_timezone(&timezone);
        let status: String = row
            .try_get("status")
            .map_err(|error| storage_error("decode occurrence status", error))?;
        let status = status_from_str(&status)?;

        let fired_at: Option<String> = row
            .try_get("fired_at")
            .map_err(|error| storage_error("decode occurrence fired_at", error))?;
        let dismissed_at: Option<String> = row
            .try_get("dismissed_at")
            .map_err(|error| storage_error("decode occurrence dismissed_at", error))?;
        let snoozed_until_utc: Option<String> = row
            .try_get("snoozed_until_utc")
            .map_err(|error| storage_error("decode occurrence snooze", error))?;

        AlarmOccurrence::restore(
            id,
            alarm_id,
            scheduled_at_utc,
            local_datetime,
            status,
            parse_optional_utc(fired_at.as_deref())?,
            parse_optional_utc(dismissed_at.as_deref())?,
            parse_optional_utc(snoozed_until_utc.as_deref())?,
        )
        .map_err(AppError::Domain)
    }
}

#[async_trait]
impl OccurrenceRepository for SqliteOccurrenceRepository {
    async fn get(&self, id: OccurrenceId) -> Result<Option<AlarmOccurrence>, AppError> {
        let row = sqlx::query("SELECT * FROM alarm_occurrences WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error("get occurrence", error))?;

        row.as_ref().map(Self::map_row).transpose()
    }

    async fn save(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        let now = encode_utc(self.clock.now_utc());
        let local_datetime = occurrence
            .local_datetime()
            .to_rfc3339_opts(SecondsFormat::AutoSi, false);

        sqlx::query(
            "INSERT INTO alarm_occurrences (
                id, alarm_id, scheduled_at_utc, local_datetime, timezone_id, status,
                fired_at, dismissed_at, snoozed_until_utc, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                alarm_id = excluded.alarm_id,
                scheduled_at_utc = excluded.scheduled_at_utc,
                local_datetime = excluded.local_datetime,
                timezone_id = excluded.timezone_id,
                status = excluded.status,
                fired_at = excluded.fired_at,
                dismissed_at = excluded.dismissed_at,
                snoozed_until_utc = excluded.snoozed_until_utc,
                updated_at = excluded.updated_at",
        )
        .bind(occurrence.id().as_uuid().to_string())
        .bind(occurrence.alarm_id().as_uuid().to_string())
        .bind(encode_utc(occurrence.scheduled_at_utc()))
        .bind(local_datetime)
        .bind(occurrence.local_datetime().timezone().name())
        .bind(status_to_str(occurrence.status()))
        .bind(occurrence.fired_at().map(encode_utc))
        .bind(occurrence.dismissed_at().map(encode_utc))
        .bind(occurrence.snoozed_until_utc().map(encode_utc))
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await
        .map_err(|error| database_error("save occurrence", error))?;

        Ok(())
    }

    async fn list_by_alarm(&self, alarm_id: AlarmId) -> Result<Vec<AlarmOccurrence>, AppError> {
        let rows = sqlx::query("SELECT * FROM alarm_occurrences WHERE alarm_id = ?")
            .bind(alarm_id.as_uuid().to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error("list occurrences", error))?;

        let mut occurrences = rows
            .iter()
            .map(Self::map_row)
            .collect::<Result<Vec<_>, _>>()?;
        occurrences.sort_by_key(AlarmOccurrence::scheduled_at_utc);
        Ok(occurrences)
    }

    async fn list_active(&self) -> Result<Vec<AlarmOccurrence>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM alarm_occurrences
             WHERE status IN ('scheduled', 'firing', 'snoozed')
             ORDER BY scheduled_at_utc ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| database_error("list active occurrences", error))?;

        rows.iter().map(Self::map_row).collect()
    }

    async fn delete(&self, id: OccurrenceId) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM alarm_occurrences WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(&self.pool)
            .await
            .map_err(|error| database_error("delete occurrence", error))?;
        Ok(result.rows_affected() > 0)
    }
}

fn parse_optional_utc(value: Option<&str>) -> Result<Option<DateTime<Utc>>, AppError> {
    value.map(parse_utc).transpose()
}

fn status_to_str(status: OccurrenceStatus) -> &'static str {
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

fn status_from_str(value: &str) -> Result<OccurrenceStatus, AppError> {
    match value {
        "scheduled" => Ok(OccurrenceStatus::Scheduled),
        "firing" => Ok(OccurrenceStatus::Firing),
        "fired" => Ok(OccurrenceStatus::Fired),
        "dismissed" => Ok(OccurrenceStatus::Dismissed),
        "snoozed" => Ok(OccurrenceStatus::Snoozed),
        "missed" => Ok(OccurrenceStatus::Missed),
        "cancelled" => Ok(OccurrenceStatus::Cancelled),
        other => Err(storage_error(
            "invalid occurrence status",
            format!("unexpected value {other:?}"),
        )),
    }
}
