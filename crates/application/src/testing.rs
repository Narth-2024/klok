//! Deterministic test doubles for ports.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Duration, FixedOffset, Utc};
use klok_domain::{AlarmId, AlarmOccurrence, MonotonicClock, MonotonicInstant, OccurrenceId};

use crate::{
    AppError,
    ports::{Clock, OccurrenceRepository, SchedulerPort},
};

struct FakeClockState {
    utc: DateTime<Utc>,
    local: DateTime<FixedOffset>,
    timezone_id: String,
    monotonic_ms: u64,
}

/// Clock controlled by tests. It implements both the civil `Clock` port and
/// the domain `MonotonicClock` port.
pub struct FakeClock {
    state: Mutex<FakeClockState>,
}

impl FakeClock {
    pub fn new(
        utc: DateTime<Utc>,
        local: DateTime<FixedOffset>,
        timezone_id: impl Into<String>,
    ) -> Self {
        Self {
            state: Mutex::new(FakeClockState {
                utc,
                local,
                timezone_id: timezone_id.into(),
                monotonic_ms: 0,
            }),
        }
    }

    /// Advances civil UTC/local time and monotonic time together.
    pub fn advance_seconds(&self, seconds: i64) {
        let mut state = self.state.lock().expect("fake clock lock poisoned");
        let delta = Duration::seconds(seconds);
        state.utc += delta;
        state.local += delta;
        let monotonic_delta = seconds.saturating_abs().saturating_mul(1_000);
        if seconds >= 0 {
            state.monotonic_ms = state.monotonic_ms.saturating_add(monotonic_delta as u64);
        } else {
            state.monotonic_ms = state.monotonic_ms.saturating_sub(monotonic_delta as u64);
        }
    }

    pub fn set_monotonic_ms(&self, millis: u64) {
        self.state
            .lock()
            .expect("fake clock lock poisoned")
            .monotonic_ms = millis;
    }

    pub fn advance_monotonic_ms(&self, millis: u64) {
        let mut state = self.state.lock().expect("fake clock lock poisoned");
        state.monotonic_ms = state.monotonic_ms.saturating_add(millis);
    }
}

impl Clock for FakeClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.state.lock().expect("fake clock lock poisoned").utc
    }

    fn local_now(&self) -> DateTime<FixedOffset> {
        self.state.lock().expect("fake clock lock poisoned").local
    }

    fn timezone_id(&self) -> String {
        self.state
            .lock()
            .expect("fake clock lock poisoned")
            .timezone_id
            .clone()
    }
}

impl MonotonicClock for FakeClock {
    fn now(&self) -> MonotonicInstant {
        MonotonicInstant::from_millis(
            self.state
                .lock()
                .expect("fake clock lock poisoned")
                .monotonic_ms,
        )
    }
}

/// In-memory scheduler that stores occurrences by deterministic ID.
#[derive(Default)]
pub struct FakeScheduler {
    scheduled: Mutex<BTreeMap<OccurrenceId, AlarmOccurrence>>,
}

impl FakeScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scheduled_count(&self) -> usize {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .len()
    }

    pub fn scheduled_ids(&self) -> Vec<OccurrenceId> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .keys()
            .copied()
            .collect()
    }
}

impl SchedulerPort for FakeScheduler {
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .insert(occurrence.id(), occurrence.clone());
        Ok(())
    }

    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .remove(&occurrence_id);
        Ok(())
    }
}

/// In-memory occurrence repository for deterministic tests.
#[derive(Default)]
pub struct InMemoryOccurrenceRepository {
    occurrences: Mutex<HashMap<OccurrenceId, AlarmOccurrence>>,
}

impl InMemoryOccurrenceRepository {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[async_trait]
impl OccurrenceRepository for InMemoryOccurrenceRepository {
    async fn get(&self, id: OccurrenceId) -> Result<Option<AlarmOccurrence>, AppError> {
        Ok(self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .get(&id)
            .cloned())
    }

    async fn save(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        self.occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .insert(occurrence.id(), occurrence.clone());
        Ok(())
    }

    async fn list_by_alarm(&self, alarm_id: AlarmId) -> Result<Vec<AlarmOccurrence>, AppError> {
        let mut occurrences: Vec<_> = self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .values()
            .filter(|occurrence| occurrence.alarm_id() == alarm_id)
            .cloned()
            .collect();
        occurrences.sort_by_key(AlarmOccurrence::scheduled_at_utc);
        Ok(occurrences)
    }

    async fn delete(&self, id: OccurrenceId) -> Result<bool, AppError> {
        Ok(self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .remove(&id)
            .is_some())
    }
}
