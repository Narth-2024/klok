use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use chrono_tz::UTC;
use klok_application::ports::{AlarmRepository, Clock, OccurrenceRepository, SchedulerPort};
use klok_application::testing::{FakeAudioOutput, FakeClock, FakeScheduler};
use klok_application::{
    AlarmAudioService, AlarmStartStatus, AudioEngine, FireOccurrence, FireOutcome, ReconcileAlarms,
    RingOccurrence, RingOutcome, SchedulerBackend, trigger_at_utc,
};
use klok_domain::{
    Alarm, AlarmId, AlarmOccurrence, LocalTime, OccurrenceStatus, Recurrence, Weekday,
};
use klok_infrastructure::{SqliteAlarmRepository, SqliteDatabase, SqliteOccurrenceRepository};
use klok_platform::{ProcessScheduler, SystemdUserScheduler};
use tempfile::tempdir;
use tokio::sync::mpsc;
use tokio::time::timeout;

fn utc_2026_12_23_12() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
}

fn fake_clock(utc: DateTime<Utc>) -> Arc<FakeClock> {
    Arc::new(FakeClock::new(
        utc,
        utc.with_timezone(&FixedOffset::east_opt(0).unwrap()),
        "UTC",
    ))
}

fn weekly_wednesday_at(clock: &FakeClock, key: &str) -> Alarm {
    let mut alarm = Alarm::new(
        AlarmId::new(),
        key,
        LocalTime::new(15, 0, 0).unwrap(),
        "UTC",
        Recurrence::weekly([Weekday::Wednesday]).unwrap(),
        clock.now_utc(),
    )
    .unwrap();
    alarm.set_title(key, clock.now_utc());
    alarm
}

async fn open_repos() -> (
    SqliteDatabase,
    Arc<SqliteAlarmRepository>,
    Arc<SqliteOccurrenceRepository>,
) {
    let db = SqliteDatabase::open_in_memory().await.unwrap();
    let clock: Arc<dyn Clock> = fake_clock(utc_2026_12_23_12());
    let alarms = Arc::new(SqliteAlarmRepository::from_database(&db));
    let occurrences = Arc::new(SqliteOccurrenceRepository::from_database(&db, clock));
    (db, alarms, occurrences)
}

#[tokio::test]
async fn reconcile_registers_persists_and_is_idempotent() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let scheduler = Arc::new(FakeScheduler::new());
    let alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();

    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );
    let first = reconcile.execute().await.unwrap();
    assert!(first.all_ok());
    assert_eq!(first.scheduled.len(), 1);
    assert!(first.due.is_empty());
    assert_eq!(scheduler.scheduled_count(), 1);

    let saved = occurrences
        .list_by_alarm(alarm.id())
        .await
        .unwrap()
        .remove(0);
    assert_eq!(saved.status(), OccurrenceStatus::Scheduled);
    assert_eq!(
        saved.scheduled_at_utc(),
        Utc.with_ymd_and_hms(2026, 12, 23, 15, 0, 0).unwrap()
    );
    assert_eq!(trigger_at_utc(&saved), saved.scheduled_at_utc());
    assert_eq!(scheduler.scheduled(saved.id()), Some(saved.clone()));

    // Repeating the pass is idempotent and does not duplicate or cancel.
    let second = reconcile.execute().await.unwrap();
    assert_eq!(second.scheduled, vec![saved.id()]);
    assert!(second.cancelled.is_empty());
    assert_eq!(scheduler.scheduled_count(), 1);
}

#[tokio::test]
async fn disabling_and_editing_alarms_cancels_stale_occurrences() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let scheduler = Arc::new(FakeScheduler::new());
    let mut alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();
    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );

    reconcile.execute().await.unwrap();
    let original_id = scheduler.scheduled_ids()[0];

    // Editing the local time makes the old occurrence stale.
    alarm.set_local_time(LocalTime::new(16, 0, 0).unwrap(), clock.now_utc());
    alarms.save(&alarm).await.unwrap();
    let report = reconcile.execute().await.unwrap();
    assert_eq!(report.cancelled, vec![original_id]);
    assert_eq!(scheduler.scheduled_count(), 1);
    let new_id = scheduler.scheduled_ids()[0];
    assert_ne!(new_id, original_id);
    let old = occurrences.get(original_id).await.unwrap().unwrap();
    assert_eq!(old.status(), OccurrenceStatus::Cancelled);
    let new = occurrences.get(new_id).await.unwrap().unwrap();
    assert_eq!(
        new.scheduled_at_utc(),
        Utc.with_ymd_and_hms(2026, 12, 23, 16, 0, 0).unwrap()
    );

    // Disabling cancels the pending occurrence and removes it from scheduler.
    alarm.set_enabled(false, clock.now_utc());
    alarms.save(&alarm).await.unwrap();
    let report = reconcile.execute().await.unwrap();
    assert_eq!(report.scheduled.len(), 0);
    assert_eq!(report.cancelled, vec![new_id]);
    assert_eq!(scheduler.scheduled_count(), 0);
    assert_eq!(
        occurrences.get(new_id).await.unwrap().unwrap().status(),
        OccurrenceStatus::Cancelled
    );
}

#[tokio::test]
async fn reconcile_removes_orphans_and_recovers_after_boot() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let scheduler = Arc::new(FakeScheduler::new());
    let orphan_at = Utc.with_ymd_and_hms(2026, 12, 24, 9, 0, 0).unwrap();
    let orphan = AlarmOccurrence::new(AlarmId::new(), orphan_at, orphan_at.with_timezone(&UTC));
    scheduler.schedule(&orphan).unwrap();

    let alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();
    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );
    let report = reconcile.execute().await.unwrap();
    assert!(report.cancelled.contains(&orphan.id()));
    assert_eq!(scheduler.scheduled_count(), 1);
    assert!(scheduler.scheduled(orphan.id()).is_none());

    // Simulate a process restart: a fresh scheduler starts empty, reconcile
    // restores registrations from persisted occurrences.
    let fresh_scheduler = Arc::new(FakeScheduler::new());
    let restarted = ReconcileAlarms::new(clock, alarms, occurrences, fresh_scheduler.clone());
    let report = restarted.execute().await.unwrap();
    assert_eq!(report.scheduled.len(), 1);
    assert_eq!(fresh_scheduler.scheduled_count(), 1);
}

#[tokio::test]
async fn suspend_jump_returns_due_occurrence_and_schedules_next() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let scheduler = Arc::new(FakeScheduler::new());
    let alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();
    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );
    let first = reconcile.execute().await.unwrap();
    let due_id = first.scheduled[0];

    // Resume four hours later: 15:00 occurrence is due and next week is armed.
    clock.advance_seconds(4 * 3600);
    let report = reconcile.execute().await.unwrap();
    assert_eq!(report.due.len(), 1);
    assert_eq!(report.due[0].id(), due_id);
    assert_eq!(report.scheduled.len(), 1);
    assert_ne!(report.scheduled[0], due_id);
    assert!(report.cancelled.contains(&due_id));
    assert_eq!(scheduler.scheduled_count(), 1);
    let next = occurrences.get(report.scheduled[0]).await.unwrap().unwrap();
    assert_eq!(
        next.scheduled_at_utc(),
        Utc.with_ymd_and_hms(2026, 12, 30, 15, 0, 0).unwrap()
    );

    // Firing is idempotent even if reconciliation returns the occurrence again.
    let fire = FireOccurrence::new(clock.clone(), occurrences.clone());
    let outcome = fire.execute(due_id).await.unwrap();
    assert!(matches!(outcome, FireOutcome::Triggered(_)));
    let outcome = fire.execute(due_id).await.unwrap();
    assert!(matches!(outcome, FireOutcome::AlreadyHandled(_)));

    // A still-firing occurrence is surfaced by reconciliation after a crash.
    let report = reconcile.execute().await.unwrap();
    assert!(report.due.iter().any(|occ| occ.id() == due_id));
}

#[tokio::test]
async fn snooze_uses_snoozed_until_as_trigger_and_survives_reconcile() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let scheduler = Arc::new(FakeScheduler::new());
    let alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();
    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );
    let occurrence_id = reconcile.execute().await.unwrap().scheduled[0];

    // Move to the scheduled instant and start firing.
    clock.advance_seconds(3 * 3600);
    let fire = FireOccurrence::new(clock.clone(), occurrences.clone());
    assert!(matches!(
        fire.execute(occurrence_id).await.unwrap(),
        FireOutcome::Triggered(_)
    ));
    let mut occurrence = occurrences.get(occurrence_id).await.unwrap().unwrap();
    let snoozed_until = Utc.with_ymd_and_hms(2026, 12, 23, 15, 9, 0).unwrap();
    occurrence.snooze(snoozed_until, clock.now_utc()).unwrap();
    occurrences.save(&occurrence).await.unwrap();

    clock.advance_seconds(60); // 15:01
    let report = reconcile.execute().await.unwrap();
    assert_eq!(trigger_at_utc(&occurrence), snoozed_until);
    assert!(report.scheduled.contains(&occurrence_id));
    assert!(scheduler.scheduled(occurrence_id).is_some());

    // At 15:09 the snoozed occurrence is due again.
    clock.advance_seconds(9 * 60);
    let report = reconcile.execute().await.unwrap();
    assert!(report.due.iter().any(|occ| occ.id() == occurrence_id));
    assert!(matches!(
        fire.execute(occurrence_id).await.unwrap(),
        FireOutcome::Triggered(_)
    ));
}

#[tokio::test]
async fn process_scheduler_worker_fires_due_occurrence() {
    let scheduler = Arc::new(ProcessScheduler::new());
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let handle = scheduler.spawn_worker(
        Duration::from_millis(10),
        Arc::new(move |occurrence| {
            let _ = sender.send(occurrence.id());
        }),
    );

    let trigger = Utc::now() + chrono::Duration::milliseconds(80);
    let occurrence = AlarmOccurrence::new(AlarmId::new(), trigger, trigger.with_timezone(&UTC));
    scheduler.schedule(&occurrence).unwrap();

    let fired_id = timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("worker did not fire in time")
        .expect("worker channel closed");
    assert_eq!(fired_id, occurrence.id());
    assert!(scheduler.is_empty());
    handle.abort();
}

#[tokio::test]
async fn systemd_backend_reconciles_units_with_fake_systemctl() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let temp = tempdir().unwrap();
    let scheduler = Arc::new(SystemdUserScheduler::with_commands(
        temp.path().join("systemd/user"),
        Path::new("true"),
        Path::new("/opt/Klok/klok"),
    ));
    assert_eq!(scheduler.backend(), SchedulerBackend::LinuxSystemdUser);
    assert!(scheduler.capabilities().native);
    assert!(!scheduler.capabilities().wake_from_suspend);

    let mut alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();
    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );
    let report = reconcile.execute().await.unwrap();
    assert!(report.all_ok());
    assert_eq!(report.scheduled.len(), 1);
    assert_eq!(scheduler.list_registered().unwrap(), report.scheduled);

    let unit_dir = temp.path().join("systemd/user");
    let timer_file = unit_dir.join(format!("klok-alarm-{}.timer", report.scheduled[0]));
    let service_file = unit_dir.join(format!("klok-alarm-{}.service", report.scheduled[0]));
    assert!(timer_file.is_file());
    let service = std::fs::read_to_string(&service_file).unwrap();
    assert!(service.contains("--ring"));
    let timer = std::fs::read_to_string(&timer_file).unwrap();
    assert!(timer.contains("OnCalendar=2026-12-23 15:00:00 UTC"));
    assert!(timer.contains("Persistent=true"));

    alarm.set_enabled(false, clock.now_utc());
    alarms.save(&alarm).await.unwrap();
    let report = reconcile.execute().await.unwrap();
    assert_eq!(report.scheduled.len(), 0);
    assert!(!timer_file.exists());
    assert!(!service_file.exists());
}

#[tokio::test]
async fn ring_occurrence_is_idempotent_and_skips_disabled_alarms() {
    let (_db, alarms, occurrences) = open_repos().await;
    let clock = fake_clock(utc_2026_12_23_12());
    let scheduler = Arc::new(FakeScheduler::new());
    let mut alarm = weekly_wednesday_at(&clock, "Acordar");
    alarms.save(&alarm).await.unwrap();
    let reconcile = ReconcileAlarms::new(
        clock.clone(),
        alarms.clone(),
        occurrences.clone(),
        scheduler.clone(),
    );
    let occurrence_id = reconcile.execute().await.unwrap().scheduled[0];

    let output = FakeAudioOutput::new();
    let engine = Arc::new(AudioEngine::new(Arc::new(output.clone())));
    let audio = AlarmAudioService::new(
        engine.clone(),
        Arc::new(klok_infrastructure::SqliteMediaRepository::from_database(
            &_db,
        )),
    );
    let ring = RingOccurrence::new(clock.clone(), alarms.clone(), occurrences.clone(), audio);

    // Ringing before the scheduled instant does nothing.
    assert!(matches!(
        ring.execute(occurrence_id).await.unwrap(),
        RingOutcome::AlreadyHandled(_)
    ));
    assert!(output.requests().is_empty());

    clock.advance_seconds(3 * 3600);
    let outcome = ring.execute(occurrence_id).await.unwrap();
    match outcome {
        RingOutcome::Started { occurrence, audio } => {
            assert_eq!(occurrence.status(), OccurrenceStatus::Firing);
            assert_eq!(audio.status, AlarmStartStatus::Started);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(output.requests().len(), 1);
    assert!(engine.snapshot().await.active_alarm.is_some());

    // A second call ensures audio without creating a new playback or changing state.
    let outcome = ring.execute(occurrence_id).await.unwrap();
    match outcome {
        RingOutcome::AlreadyFiring { audio, .. } => {
            assert_eq!(audio.status, AlarmStartStatus::AlreadyActive);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(output.requests().len(), 1);

    // After dismissing, repeated calls are inert.
    let mut occurrence = occurrences.get(occurrence_id).await.unwrap().unwrap();
    occurrence.dismiss(clock.now_utc()).unwrap();
    occurrences.save(&occurrence).await.unwrap();
    engine.stop_all_alarms().await;
    assert!(matches!(
        ring.execute(occurrence_id).await.unwrap(),
        RingOutcome::AlreadyHandled(_)
    ));
    assert_eq!(output.requests().len(), 1);
    assert!(engine.snapshot().await.active_alarm.is_none());

    // A stale ring for a disabled alarm cancels the pending occurrence.
    let report = reconcile.execute().await.unwrap();
    let pending_id = report.scheduled[0];
    alarm.set_enabled(false, clock.now_utc());
    alarms.save(&alarm).await.unwrap();
    let outcome = ring.execute(pending_id).await.unwrap();
    assert!(matches!(outcome, RingOutcome::Cancelled(_)));
    assert_eq!(
        occurrences.get(pending_id).await.unwrap().unwrap().status(),
        OccurrenceStatus::Cancelled
    );
    assert_eq!(output.requests().len(), 1);
}
