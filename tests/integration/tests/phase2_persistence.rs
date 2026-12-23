use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, TimeZone, Utc};
use klok_application::ports::{
    AlarmRepository, OccurrenceRepository, SettingsRepository, TimerRepository, TimerSnapshot,
};
use klok_application::testing::{FakeClock, FakeScheduler};
use klok_application::{AppError, FireOccurrence, FireOutcome, ScheduleNextOccurrence};
use klok_domain::{
    Alarm, AlarmId, DurationMs, LocalTime, OccurrenceStatus, Recurrence, TimerId, TimerState,
    Weekday,
};
use klok_infrastructure::{
    SqliteAlarmRepository, SqliteDatabase, SqliteOccurrenceRepository, SqliteSettingsRepository,
    SqliteTimerRepository,
};
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use tempfile::tempdir;

fn utc_now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
}

fn fake_clock(utc: DateTime<Utc>, timezone_id: &str, offset_seconds: i32) -> Arc<FakeClock> {
    let local = utc.with_timezone(&FixedOffset::east_opt(offset_seconds).unwrap());
    Arc::new(FakeClock::new(utc, local, timezone_id))
}

fn sample_alarm() -> Alarm {
    Alarm::new(
        AlarmId::new(),
        "Acordar",
        LocalTime::new(7, 30, 0).unwrap(),
        "America/Sao_Paulo",
        Recurrence::weekly([Weekday::Monday, Weekday::Wednesday, Weekday::Friday]).unwrap(),
        utc_now(),
    )
    .unwrap()
}

async fn fetch_alarm_days(pool: &SqlitePool, alarm_id: AlarmId) -> Vec<i64> {
    sqlx::query("SELECT weekday FROM alarm_days WHERE alarm_id = ? ORDER BY weekday")
        .bind(alarm_id.to_string())
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.get::<i64, _>("weekday"))
        .collect()
}

#[tokio::test]
async fn alarm_repository_crud_replaces_repeat_days_atomically() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("nested/klok.db");
    let database = SqliteDatabase::open(&path).await.unwrap();
    let repository = SqliteAlarmRepository::from_database(&database);
    let alarm = sample_alarm();

    repository.save(&alarm).await.unwrap();
    assert_eq!(
        repository.get(alarm.id()).await.unwrap(),
        Some(alarm.clone())
    );
    assert_eq!(repository.list().await.unwrap(), vec![alarm.clone()]);
    assert_eq!(
        fetch_alarm_days(database.pool(), alarm.id()).await,
        vec![1, 3, 5]
    );

    let later = utc_now() + Duration::minutes(5);
    let mut updated = alarm.clone();
    updated.set_title("Atualizado", later);
    updated.set_enabled(false, later);
    updated.set_local_time(LocalTime::new(9, 15, 0).unwrap(), later);
    updated.set_recurrence(
        Recurrence::weekly([Weekday::Tuesday, Weekday::Thursday]).unwrap(),
        later,
    );
    updated.set_volume(0.5, later).unwrap();
    updated.set_fade_in_ms(1_500, later);
    updated.set_snooze_minutes(5, later);
    repository.save(&updated).await.unwrap();

    assert_eq!(
        repository.get(alarm.id()).await.unwrap(),
        Some(updated.clone())
    );
    assert_eq!(
        fetch_alarm_days(database.pool(), alarm.id()).await,
        vec![2, 4]
    );

    let mut once = updated.clone();
    once.set_recurrence(
        Recurrence::once(NaiveDate::from_ymd_opt(2027, 1, 10).unwrap()),
        later,
    );
    repository.save(&once).await.unwrap();
    assert_eq!(repository.get(alarm.id()).await.unwrap(), Some(once));
    assert!(
        fetch_alarm_days(database.pool(), alarm.id())
            .await
            .is_empty()
    );

    let once_date: Option<String> = sqlx::query_scalar("SELECT once_date FROM alarms WHERE id = ?")
        .bind(alarm.id().to_string())
        .fetch_one(database.pool())
        .await
        .unwrap();
    assert_eq!(once_date.as_deref(), Some("2027-01-10"));

    assert!(repository.delete(alarm.id()).await.unwrap());
    assert!(!repository.delete(alarm.id()).await.unwrap());
    assert_eq!(repository.get(alarm.id()).await.unwrap(), None);
    database.close().await;
}

#[tokio::test]
async fn alarm_save_rolls_back_alarm_and_days_on_database_failure() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(database.pool())
        .await
        .unwrap();
    assert_eq!(foreign_keys, 1);

    let repository = SqliteAlarmRepository::from_database(&database);
    let alarm = sample_alarm();
    repository.save(&alarm).await.unwrap();

    // Force a failure after the alarm row and day DELETE have run inside the
    // transaction, then verify the original aggregate is restored.
    sqlx::query(
        "CREATE TRIGGER fail_sunday BEFORE INSERT ON alarm_days
         WHEN NEW.weekday = 7
         BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
    )
    .execute(database.pool())
    .await
    .unwrap();

    let later = utc_now() + Duration::minutes(5);
    let mut changed = alarm.clone();
    changed.set_title("Não deve persistir", later);
    changed.set_recurrence(
        Recurrence::weekly([Weekday::Sunday, Weekday::Monday]).unwrap(),
        later,
    );

    let error = repository.save(&changed).await.unwrap_err();
    assert!(matches!(error, AppError::Database(_)), "got {error:?}");
    assert_eq!(
        repository.get(alarm.id()).await.unwrap(),
        Some(alarm.clone())
    );
    assert_eq!(
        fetch_alarm_days(database.pool(), alarm.id()).await,
        vec![1, 3, 5]
    );

    // FK violation for a missing sound also fails without partial writes.
    let mut missing_sound = alarm.clone();
    missing_sound.set_sound(Some("missing-media".to_owned()), later);
    let error = repository.save(&missing_sound).await.unwrap_err();
    assert!(matches!(error, AppError::Database(_)), "got {error:?}");
    assert_eq!(repository.get(alarm.id()).await.unwrap(), Some(alarm));
}

#[tokio::test]
async fn occurrence_repository_and_use_cases_are_idempotent_and_preserve_state() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let alarms = SqliteAlarmRepository::from_database(&database);
    let alarm = sample_alarm();
    alarms.save(&alarm).await.unwrap();

    let clock = fake_clock(utc_now(), "America/Sao_Paulo", -3 * 3_600);
    let occurrences = Arc::new(SqliteOccurrenceRepository::from_database(
        &database,
        clock.clone(),
    ));
    let occurrence_port: Arc<dyn OccurrenceRepository> = occurrences.clone();
    let scheduler = Arc::new(FakeScheduler::new());
    let schedule_next =
        ScheduleNextOccurrence::new(clock.clone(), occurrence_port.clone(), scheduler.clone());

    let occurrence = schedule_next
        .execute(&alarm)
        .await
        .unwrap()
        .expect("next occurrence");
    assert_eq!(
        occurrence.scheduled_at_utc(),
        Utc.with_ymd_and_hms(2026, 12, 25, 10, 30, 0).unwrap()
    );
    assert_eq!(
        occurrences.get(occurrence.id()).await.unwrap(),
        Some(occurrence.clone())
    );
    assert_eq!(scheduler.scheduled_count(), 1);

    let repeated = schedule_next
        .execute(&alarm)
        .await
        .unwrap()
        .expect("same occurrence");
    assert_eq!(repeated, occurrence);
    assert_eq!(
        occurrences.list_by_alarm(alarm.id()).await.unwrap().len(),
        1
    );

    let fire = FireOccurrence::new(clock.clone(), occurrence_port.clone());
    let first = fire.execute(occurrence.id()).await.unwrap();
    let triggered = match first {
        FireOutcome::Triggered(triggered) => triggered,
        FireOutcome::AlreadyHandled(other) => panic!("expected Triggered, got {other:?}"),
    };
    assert_eq!(triggered.status(), OccurrenceStatus::Firing);
    assert_eq!(triggered.fired_at(), Some(utc_now()));

    let duplicate = fire.execute(occurrence.id()).await.unwrap();
    assert!(matches!(duplicate, FireOutcome::AlreadyHandled(_)));
    let stored = occurrences.get(occurrence.id()).await.unwrap().unwrap();
    assert_eq!(stored, triggered);

    let snooze_until = utc_now() + Duration::minutes(9);
    let mut snoozed = stored.clone();
    snoozed.snooze(snooze_until, utc_now()).unwrap();
    occurrences.save(&snoozed).await.unwrap();
    assert_eq!(
        occurrences.get(occurrence.id()).await.unwrap(),
        Some(snoozed.clone())
    );

    let distinct = alarm
        .next_occurrence_after(occurrence.scheduled_at_utc())
        .unwrap()
        .expect("a second future occurrence");
    assert_ne!(distinct.id(), occurrence.id());
    occurrences.save(&distinct).await.unwrap();

    let listed = occurrences.list_by_alarm(alarm.id()).await.unwrap();
    assert_eq!(listed, vec![snoozed, distinct.clone()]);

    assert!(occurrences.delete(occurrence.id()).await.unwrap());
    assert!(!occurrences.delete(occurrence.id()).await.unwrap());
    assert_eq!(occurrences.get(occurrence.id()).await.unwrap(), None);
    assert_eq!(
        occurrences.get(distinct.id()).await.unwrap(),
        Some(distinct)
    );
}

#[tokio::test]
async fn occurrence_roundtrips_dst_local_datetime_and_cascades_on_alarm_delete() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let alarms = SqliteAlarmRepository::from_database(&database);
    let alarm = Alarm::new(
        AlarmId::new(),
        "DST",
        LocalTime::new(2, 30, 0).unwrap(),
        "America/New_York",
        Recurrence::weekly([Weekday::Sunday]).unwrap(),
        Utc.with_ymd_and_hms(2027, 3, 13, 12, 0, 0).unwrap(),
    )
    .unwrap();
    alarms.save(&alarm).await.unwrap();

    let clock = fake_clock(
        Utc.with_ymd_and_hms(2027, 3, 13, 12, 0, 0).unwrap(),
        "America/New_York",
        -5 * 3_600,
    );
    let occurrences = SqliteOccurrenceRepository::from_database(&database, clock);
    let occurrence = alarm
        .next_occurrence_after(Utc.with_ymd_and_hms(2027, 3, 13, 12, 0, 0).unwrap())
        .unwrap()
        .unwrap();
    occurrences.save(&occurrence).await.unwrap();

    let loaded = occurrences.get(occurrence.id()).await.unwrap().unwrap();
    assert_eq!(loaded, occurrence);
    assert_eq!(
        loaded
            .local_datetime()
            .format("%Y-%m-%d %H:%M:%S %:z")
            .to_string(),
        "2027-03-14 03:30:00 -04:00"
    );

    assert!(alarms.delete(alarm.id()).await.unwrap());
    assert_eq!(occurrences.get(occurrence.id()).await.unwrap(), None);
}

#[tokio::test]
async fn settings_repository_roundtrips_json_and_updates() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let settings = SqliteSettingsRepository::from_database(&database);
    assert_eq!(settings.get("ui.theme").await.unwrap(), None);

    let first_time = utc_now();
    let first_value = json!({"mode": "dark", "contrast": true, "scale": 1.25});
    settings
        .set("ui.theme", &first_value, first_time)
        .await
        .unwrap();
    assert_eq!(
        settings.get("ui.theme").await.unwrap(),
        Some(first_value.clone())
    );

    let second_time = first_time + Duration::seconds(30);
    let second_value = json!(["compact", 2]);
    settings
        .set("ui.theme", &second_value, second_time)
        .await
        .unwrap();
    settings
        .set("audio.output", &json!("default"), second_time)
        .await
        .unwrap();

    let all = settings.list().await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all.get("ui.theme"), Some(&second_value));
    assert_eq!(all.get("audio.output"), Some(&json!("default")));

    let stored_time: String =
        sqlx::query_scalar("SELECT updated_at FROM app_settings WHERE key = 'ui.theme'")
            .fetch_one(database.pool())
            .await
            .unwrap();
    assert_eq!(stored_time, "2026-12-23T12:00:30Z");

    assert!(settings.delete("ui.theme").await.unwrap());
    assert!(!settings.delete("ui.theme").await.unwrap());
    assert_eq!(settings.get("ui.theme").await.unwrap(), None);
}

#[tokio::test]
async fn timer_repository_roundtrips_valid_snapshots_and_rejects_invalid_ones() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let timers = SqliteTimerRepository::from_database(&database);
    let id = TimerId::new();
    let started = utc_now();
    let running = TimerSnapshot {
        id,
        duration: DurationMs::from_secs(60),
        state: TimerState::Running,
        remaining: DurationMs::from_secs(45),
        started_at_utc: Some(started),
        paused_at_utc: None,
        updated_at: started,
    };

    timers.save(&running).await.unwrap();
    assert_eq!(timers.get(id).await.unwrap(), Some(running.clone()));

    let paused_at = started + Duration::seconds(15);
    let paused = TimerSnapshot {
        state: TimerState::Paused,
        remaining: DurationMs::from_secs(45),
        started_at_utc: None,
        paused_at_utc: Some(paused_at),
        updated_at: paused_at,
        ..running.clone()
    };
    timers.save(&paused).await.unwrap();
    assert_eq!(timers.get(id).await.unwrap(), Some(paused.clone()));
    assert_eq!(timers.list().await.unwrap().len(), 1);

    let invalid = TimerSnapshot {
        state: TimerState::Running,
        started_at_utc: None,
        ..running.clone()
    };
    assert!(matches!(
        timers.save(&invalid).await,
        Err(AppError::Domain(klok_domain::DomainError::InvalidTimerData))
    ));
    assert_eq!(timers.get(id).await.unwrap(), Some(paused));

    assert!(timers.delete(id).await.unwrap());
    assert!(!timers.delete(id).await.unwrap());
}

#[tokio::test]
async fn schema_upgrade_from_v1_preserves_data_and_applies_indexes() {
    let directory = tempdir().unwrap();
    let database_path = directory.path().join("upgrade.db");
    let v1_migrations = directory.path().join("migrations_v1");
    std::fs::create_dir(&v1_migrations).unwrap();
    let root_migrations = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    std::fs::copy(
        root_migrations.join("0001_core_schema.sql"),
        v1_migrations.join("0001_core_schema.sql"),
    )
    .unwrap();

    let options = SqliteConnectOptions::new()
        .filename(&database_path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let migrator_v1 = sqlx::migrate::Migrator::new(v1_migrations).await.unwrap();
    migrator_v1.run(&pool).await.unwrap();

    let alarm = sample_alarm();
    let repository_v1 = SqliteAlarmRepository::new(pool.clone());
    repository_v1.save(&alarm).await.unwrap();

    let index_before: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master
         WHERE type = 'index' AND name = 'idx_occurrences_schedule'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(index_before, 0);
    pool.close().await;

    // Opening through SqliteDatabase verifies integrity and applies migration 2.
    let database = SqliteDatabase::open(&database_path).await.unwrap();
    let repository_v2 = SqliteAlarmRepository::from_database(&database);
    assert_eq!(
        repository_v2.get(alarm.id()).await.unwrap(),
        Some(alarm.clone())
    );
    assert_eq!(
        fetch_alarm_days(database.pool(), alarm.id()).await,
        vec![1, 3, 5]
    );

    let index_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master
         WHERE type = 'index' AND name = 'idx_occurrences_schedule'",
    )
    .fetch_one(database.pool())
    .await
    .unwrap();
    assert_eq!(index_after, 1);

    let applied: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1")
            .fetch_one(database.pool())
            .await
            .unwrap();
    assert_eq!(applied, 2);
    database.close().await;

    // Reopening a migrated database is idempotent and keeps the data.
    let reopened = SqliteDatabase::open(&database_path).await.unwrap();
    let repository_reopened = SqliteAlarmRepository::from_database(&reopened);
    assert_eq!(
        repository_reopened.get(alarm.id()).await.unwrap(),
        Some(alarm)
    );
    reopened.close().await;
}

#[tokio::test]
async fn corrupted_database_is_reported_as_typed_error() {
    let directory = tempdir().unwrap();
    let database_path = directory.path().join("corrupted.db");
    std::fs::write(
        &database_path,
        b"this is definitely not a SQLite database file",
    )
    .unwrap();

    let result = SqliteDatabase::open(&database_path).await;
    let error = match result {
        Ok(_) => panic!("corrupted database should not open successfully"),
        Err(error) => error,
    };
    assert!(
        matches!(error, AppError::DatabaseCorrupted(_)),
        "expected DatabaseCorrupted, got {error:?}"
    );
}
