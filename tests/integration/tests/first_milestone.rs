use std::sync::Arc;

use chrono::{FixedOffset, TimeZone, Utc};
use klok_application::ports::{Clock, OccurrenceRepository, SchedulerPort};
use klok_application::testing::{FakeClock, FakeScheduler, InMemoryOccurrenceRepository};
use klok_application::{FireOccurrence, FireOutcome, ScheduleNextOccurrence};
use klok_domain::{Alarm, AlarmId, LocalTime, OccurrenceStatus, Recurrence, Weekday};

#[tokio::test]
async fn first_milestone_recurring_alarm_fires_same_occurrence_at_most_once() {
    // Wednesday 2026-12-23 09:00 in America/Sao_Paulo (UTC-03:00).
    let utc_now = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
    let offset = FixedOffset::west_opt(3 * 3_600).unwrap();
    let local_now = offset
        .with_ymd_and_hms(2026, 12, 23, 9, 0, 0)
        .single()
        .unwrap();

    let fake_clock = Arc::new(FakeClock::new(utc_now, local_now, "America/Sao_Paulo"));
    let clock: Arc<dyn Clock> = fake_clock.clone();
    let repository = Arc::new(InMemoryOccurrenceRepository::new());
    let occurrences: Arc<dyn OccurrenceRepository> = repository.clone();
    let fake_scheduler = Arc::new(FakeScheduler::new());
    let scheduler: Arc<dyn SchedulerPort> = fake_scheduler.clone();

    let alarm = Alarm::new(
        AlarmId::new(),
        "Acordar",
        LocalTime::new(7, 30, 0).unwrap(),
        "America/Sao_Paulo",
        Recurrence::weekly([Weekday::Monday, Weekday::Wednesday, Weekday::Friday]).unwrap(),
        utc_now,
    )
    .unwrap();

    let schedule_next =
        ScheduleNextOccurrence::new(clock.clone(), occurrences.clone(), scheduler.clone());

    let occurrence = schedule_next
        .execute(&alarm)
        .await
        .unwrap()
        .expect("alarm should have a next occurrence");

    // Wednesday 07:30 already passed, so the next occurrence is Friday
    // 2026-12-25 07:30 local (10:30 UTC).
    assert_eq!(
        occurrence.scheduled_at_utc(),
        Utc.with_ymd_and_hms(2026, 12, 25, 10, 30, 0).unwrap()
    );
    assert_eq!(
        occurrence
            .local_datetime()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
        "2026-12-25 07:30:00"
    );
    assert_eq!(occurrence.status(), OccurrenceStatus::Scheduled);

    // Occurrence was persisted before the scheduler was called.
    assert_eq!(repository.len(), 1);
    assert_eq!(fake_scheduler.scheduled_count(), 1);
    assert_eq!(fake_scheduler.scheduled_ids(), vec![occurrence.id()]);
    assert_eq!(
        repository
            .get(occurrence.id())
            .await
            .unwrap()
            .expect("persisted occurrence")
            .id(),
        occurrence.id()
    );

    // Re-running scheduling while the same occurrence is next is idempotent.
    let repeated = schedule_next
        .execute(&alarm)
        .await
        .unwrap()
        .expect("same occurrence");
    assert_eq!(repeated.id(), occurrence.id());
    assert_eq!(repository.len(), 1);
    assert_eq!(fake_scheduler.scheduled_count(), 1);

    // First firing triggers the occurrence once.
    let fire = FireOccurrence::new(clock, occurrences);
    let first = fire.execute(occurrence.id()).await.unwrap();
    let triggered = match first {
        FireOutcome::Triggered(triggered) => triggered,
        FireOutcome::AlreadyHandled(other) => {
            panic!("expected Triggered, got AlreadyHandled: {other:?}")
        }
    };
    assert_eq!(triggered.status(), OccurrenceStatus::Firing);
    assert_eq!(triggered.fired_at(), Some(utc_now));

    // A duplicate callback must not fire the same occurrence again.
    let second = fire.execute(occurrence.id()).await.unwrap();
    let handled = match second {
        FireOutcome::AlreadyHandled(handled) => handled,
        FireOutcome::Triggered(other) => {
            panic!("expected AlreadyHandled, got Triggered: {other:?}")
        }
    };
    assert_eq!(handled.status(), OccurrenceStatus::Firing);
    assert_eq!(handled.fired_at(), Some(utc_now));

    let stored = repository
        .get(occurrence.id())
        .await
        .unwrap()
        .expect("stored occurrence");
    assert_eq!(stored.status(), OccurrenceStatus::Firing);
    assert_eq!(stored.fired_at(), Some(utc_now));
}
