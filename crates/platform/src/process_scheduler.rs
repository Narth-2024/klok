use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use klok_application::ports::SchedulerPort;
use klok_application::{AppError, SchedulerBackend, SchedulerCapabilities, trigger_at_utc};
use klok_domain::{AlarmOccurrence, OccurrenceId};
use tokio::task::JoinHandle;

/// In-process scheduler used when no native scheduler is available.
///
/// Entries live in memory and trigger only while the Klok process is running.
/// A background worker can be spawned with [`Self::spawn_worker`]; it polls
/// wall-clock time so manual clock changes are picked up without restarting.
#[derive(Debug, Default)]
pub struct ProcessScheduler {
    entries: Mutex<BTreeMap<OccurrenceId, AlarmOccurrence>>,
}

impl ProcessScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes and returns every registered occurrence whose trigger instant
    /// is at or before `now`, ordered by trigger time.
    pub fn take_due(&self, now: DateTime<Utc>) -> Vec<AlarmOccurrence> {
        let mut entries = self
            .entries
            .lock()
            .expect("process scheduler lock poisoned");
        let due_ids: Vec<OccurrenceId> = entries
            .iter()
            .filter(|(_, occurrence)| trigger_at_utc(occurrence) <= now)
            .map(|(id, _)| *id)
            .collect();
        let mut due: Vec<AlarmOccurrence> = due_ids
            .into_iter()
            .filter_map(|id| entries.remove(&id))
            .collect();
        due.sort_by_key(|occurrence| (trigger_at_utc(occurrence), occurrence.id()));
        due
    }

    pub fn next_trigger_at(&self) -> Option<DateTime<Utc>> {
        self.entries
            .lock()
            .expect("process scheduler lock poisoned")
            .values()
            .map(trigger_at_utc)
            .min()
    }

    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .expect("process scheduler lock poisoned")
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Spawns a Tokio task that invokes `on_due` for every due occurrence.
    ///
    /// The task runs until the runtime shuts down; dropping the handle detaches
    /// it, so callers keep the handle in application state if they need to
    /// abort the worker explicitly.
    pub fn spawn_worker(
        self: &Arc<Self>,
        poll_interval: Duration,
        on_due: Arc<dyn Fn(AlarmOccurrence) + Send + Sync>,
    ) -> JoinHandle<()> {
        let scheduler = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(poll_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                for occurrence in scheduler.take_due(Utc::now()) {
                    on_due(occurrence);
                }
            }
        })
    }
}

impl SchedulerPort for ProcessScheduler {
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        self.entries
            .lock()
            .expect("process scheduler lock poisoned")
            .insert(occurrence.id(), occurrence.clone());
        Ok(())
    }

    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError> {
        self.entries
            .lock()
            .expect("process scheduler lock poisoned")
            .remove(&occurrence_id);
        Ok(())
    }

    fn list_registered(&self) -> Result<Vec<OccurrenceId>, AppError> {
        Ok(self
            .entries
            .lock()
            .expect("process scheduler lock poisoned")
            .keys()
            .copied()
            .collect())
    }

    fn backend(&self) -> SchedulerBackend {
        SchedulerBackend::ProcessFallback
    }

    fn capabilities(&self) -> SchedulerCapabilities {
        SchedulerCapabilities {
            backend: SchedulerBackend::ProcessFallback,
            native: false,
            survives_process_exit: false,
            wake_from_suspend: false,
            detail:
                "Fallback em processo: os alarmes disparam enquanto o Klok estiver em execução. \
                     Com o app fechado, o computador suspenso ou desligado não há disparo."
                    .to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use klok_domain::AlarmId;

    use super::*;

    fn occurrence(hour: u32) -> AlarmOccurrence {
        let at = Utc.with_ymd_and_hms(2026, 12, 23, hour, 0, 0).unwrap();
        AlarmOccurrence::new(AlarmId::new(), at, at.with_timezone(&chrono_tz::UTC))
    }

    #[test]
    fn take_due_removes_only_due_entries() {
        let scheduler = ProcessScheduler::new();
        let first = occurrence(10);
        let second = occurrence(12);
        scheduler.schedule(&first).unwrap();
        scheduler.schedule(&second).unwrap();

        let now = Utc.with_ymd_and_hms(2026, 12, 23, 11, 0, 0).unwrap();
        let due = scheduler.take_due(now);
        assert_eq!(due, vec![first.clone()]);
        assert_eq!(scheduler.list_registered().unwrap(), vec![second.id()]);

        let later = Utc.with_ymd_and_hms(2026, 12, 23, 13, 0, 0).unwrap();
        assert_eq!(scheduler.take_due(later), vec![second]);
    }

    #[test]
    fn cancel_ignores_absent_entries() {
        let scheduler = ProcessScheduler::new();
        let id = occurrence(10).id();
        scheduler.cancel(id).unwrap();
        assert!(scheduler.is_empty());
    }
}
