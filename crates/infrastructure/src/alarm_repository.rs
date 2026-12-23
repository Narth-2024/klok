use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use klok_application::AppError;
use klok_application::ports::AlarmRepository;
use klok_domain::{Alarm, AlarmId, LocalTime, Recurrence, Weekday};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::database::{SqliteDatabase, database_error, storage_error};

/// SQLite implementation of [`AlarmRepository`].
#[derive(Debug, Clone)]
pub struct SqliteAlarmRepository {
    pool: SqlitePool,
}

impl SqliteAlarmRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn from_database(database: &SqliteDatabase) -> Self {
        Self::new(database.pool().clone())
    }

    async fn days_for(&self, alarm_id: AlarmId) -> Result<BTreeSet<Weekday>, AppError> {
        let rows = sqlx::query("SELECT weekday FROM alarm_days WHERE alarm_id = ?")
            .bind(alarm_id.as_uuid().to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error("load alarm days", error))?;

        let mut days = BTreeSet::new();
        for row in rows {
            let weekday: i64 = row
                .try_get("weekday")
                .map_err(|error| storage_error("decode alarm day", error))?;
            let weekday =
                u8::try_from(weekday).map_err(|_| storage_error("decode alarm day", weekday))?;
            let weekday = Weekday::from_iso_number(weekday)
                .map_err(|error| storage_error("invalid alarm day", error))?;
            days.insert(weekday);
        }
        Ok(days)
    }

    async fn map_row(&self, row: &sqlx::sqlite::SqliteRow) -> Result<Alarm, AppError> {
        let id: String = row
            .try_get("id")
            .map_err(|error| storage_error("decode alarm id", error))?;
        let id = AlarmId::from_uuid(
            Uuid::parse_str(&id).map_err(|error| storage_error("invalid alarm id", error))?,
        );
        let days = self.days_for(id).await?;

        let title: String = row
            .try_get("title")
            .map_err(|error| storage_error("decode alarm title", error))?;
        let enabled: i64 = row
            .try_get("enabled")
            .map_err(|error| storage_error("decode alarm enabled", error))?;
        let local_time: String = row
            .try_get("local_time")
            .map_err(|error| storage_error("decode alarm local time", error))?;
        let local_time = LocalTime::parse(&local_time)
            .map_err(|error| storage_error("invalid alarm local time", error))?;
        let timezone_id: String = row
            .try_get("timezone_id")
            .map_err(|error| storage_error("decode alarm timezone", error))?;
        let recurrence_type: String = row
            .try_get("recurrence_type")
            .map_err(|error| storage_error("decode alarm recurrence type", error))?;
        let once_date: Option<String> = row
            .try_get("once_date")
            .map_err(|error| storage_error("decode alarm once date", error))?;
        let sound_id: Option<String> = row
            .try_get("sound_id")
            .map_err(|error| storage_error("decode alarm sound", error))?;
        let volume: f64 = row
            .try_get("volume")
            .map_err(|error| storage_error("decode alarm volume", error))?;
        let fade_in_ms: i64 = row
            .try_get("fade_in_ms")
            .map_err(|error| storage_error("decode alarm fade-in", error))?;
        let snooze_minutes: i64 = row
            .try_get("snooze_minutes")
            .map_err(|error| storage_error("decode alarm snooze", error))?;
        let created_at: String = row
            .try_get("created_at")
            .map_err(|error| storage_error("decode alarm created_at", error))?;
        let updated_at: String = row
            .try_get("updated_at")
            .map_err(|error| storage_error("decode alarm updated_at", error))?;

        let recurrence = match recurrence_type.as_str() {
            "once" => {
                let date = once_date.ok_or_else(|| {
                    storage_error("once alarm", "missing once_date in stored row")
                })?;
                let date = NaiveDate::parse_from_str(&date, "%Y-%m-%d")
                    .map_err(|error| storage_error("invalid once_date", error))?;
                Recurrence::once(date)
            }
            "weekly" => Recurrence::weekly(days)
                .map_err(|error| storage_error("invalid weekly recurrence", error))?,
            other => {
                return Err(storage_error(
                    "invalid recurrence type",
                    format!("unexpected value {other:?}"),
                ));
            }
        };

        let fade_in_ms = u32::try_from(fade_in_ms)
            .map_err(|_| storage_error("invalid fade_in_ms", fade_in_ms))?;
        let snooze_minutes = u32::try_from(snooze_minutes)
            .map_err(|_| storage_error("invalid snooze_minutes", snooze_minutes))?;

        Alarm::restore(
            id,
            title,
            enabled != 0,
            local_time,
            timezone_id,
            recurrence,
            sound_id,
            volume as f32,
            fade_in_ms,
            snooze_minutes,
            parse_utc(&created_at)?,
            parse_utc(&updated_at)?,
        )
        .map_err(AppError::Domain)
    }
}

#[async_trait]
impl AlarmRepository for SqliteAlarmRepository {
    async fn list(&self) -> Result<Vec<Alarm>, AppError> {
        let rows = sqlx::query("SELECT * FROM alarms ORDER BY created_at ASC, id ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error("list alarms", error))?;

        let mut alarms = Vec::with_capacity(rows.len());
        for row in &rows {
            alarms.push(self.map_row(row).await?);
        }
        Ok(alarms)
    }

    async fn get(&self, id: AlarmId) -> Result<Option<Alarm>, AppError> {
        let row = sqlx::query("SELECT * FROM alarms WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error("get alarm", error))?;

        match row {
            Some(row) => self.map_row(&row).await.map(Some),
            None => Ok(None),
        }
    }

    async fn save(&self, alarm: &Alarm) -> Result<(), AppError> {
        let (recurrence_type, once_date) = match alarm.recurrence() {
            Recurrence::Once { date } => ("once", Some(date.format("%Y-%m-%d").to_string())),
            Recurrence::Weekly { .. } => ("weekly", None),
        };

        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error("begin alarm save", error))?;

        sqlx::query(
            "INSERT INTO alarms (
                id, title, enabled, local_time, timezone_id, recurrence_type, once_date,
                sound_id, volume, fade_in_ms, snooze_minutes, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                enabled = excluded.enabled,
                local_time = excluded.local_time,
                timezone_id = excluded.timezone_id,
                recurrence_type = excluded.recurrence_type,
                once_date = excluded.once_date,
                sound_id = excluded.sound_id,
                volume = excluded.volume,
                fade_in_ms = excluded.fade_in_ms,
                snooze_minutes = excluded.snooze_minutes,
                updated_at = excluded.updated_at",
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
        .map_err(|error| database_error("save alarm", error))?;

        sqlx::query("DELETE FROM alarm_days WHERE alarm_id = ?")
            .bind(alarm.id().as_uuid().to_string())
            .execute(&mut *transaction)
            .await
            .map_err(|error| database_error("replace alarm days", error))?;

        if let Some(days) = alarm.recurrence().days() {
            for day in days {
                sqlx::query("INSERT INTO alarm_days (alarm_id, weekday) VALUES (?, ?)")
                    .bind(alarm.id().as_uuid().to_string())
                    .bind(i64::from(day.iso_number()))
                    .execute(&mut *transaction)
                    .await
                    .map_err(|error| database_error("save alarm day", error))?;
            }
        }

        transaction
            .commit()
            .await
            .map_err(|error| database_error("commit alarm save", error))?;
        Ok(())
    }

    async fn delete(&self, id: AlarmId) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM alarms WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(&self.pool)
            .await
            .map_err(|error| database_error("delete alarm", error))?;
        Ok(result.rows_affected() > 0)
    }
}

pub(crate) fn encode_utc(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

pub(crate) fn parse_utc(value: &str) -> Result<DateTime<Utc>, AppError> {
    DateTime::parse_from_rfc3339(value)
        .map(|parsed| parsed.with_timezone(&Utc))
        .map_err(|error| storage_error("invalid UTC timestamp", error))
}
