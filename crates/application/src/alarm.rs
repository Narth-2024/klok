use std::sync::Arc;

use klok_domain::{Alarm, AlarmOccurrence, OccurrenceId, OccurrenceStatus};

use crate::{
    AppError,
    ports::{Clock, OccurrenceRepository, SchedulerPort},
};

/// Computes and registers the next occurrence of an enabled alarm.
///
/// The occurrence is persisted before the scheduler is called. Repeating the
/// use case for the same occurrence ID is idempotent.
#[derive(Clone)]
pub struct ScheduleNextOccurrence {
    clock: Arc<dyn Clock>,
    occurrences: Arc<dyn OccurrenceRepository>,
    scheduler: Arc<dyn SchedulerPort>,
}

impl ScheduleNextOccurrence {
    pub fn new(
        clock: Arc<dyn Clock>,
        occurrences: Arc<dyn OccurrenceRepository>,
        scheduler: Arc<dyn SchedulerPort>,
    ) -> Self {
        Self {
            clock,
            occurrences,
            scheduler,
        }
    }

    pub async fn execute(&self, alarm: &Alarm) -> Result<Option<AlarmOccurrence>, AppError> {
        let Some(occurrence) = alarm.next_occurrence_after(self.clock.now_utc())? else {
            return Ok(None);
        };

        if let Some(existing) = self.occurrences.get(occurrence.id()).await? {
            self.scheduler.schedule(&existing)?;
            return Ok(Some(existing));
        }

        self.occurrences.save(&occurrence).await?;
        self.scheduler.schedule(&occurrence)?;
        Ok(Some(occurrence))
    }
}

/// Result of an attempt to fire an occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FireOutcome {
    Triggered(AlarmOccurrence),
    AlreadyHandled(AlarmOccurrence),
}

/// Fires an occurrence at most once, including after snooze.
///
/// A second call for the same occurrence while it is already firing,
/// dismissed, missed or cancelled returns `AlreadyHandled` without changing
/// state or causing a second trigger.
#[derive(Clone)]
pub struct FireOccurrence {
    clock: Arc<dyn Clock>,
    occurrences: Arc<dyn OccurrenceRepository>,
}

impl FireOccurrence {
    pub fn new(clock: Arc<dyn Clock>, occurrences: Arc<dyn OccurrenceRepository>) -> Self {
        Self { clock, occurrences }
    }

    pub async fn execute(&self, occurrence_id: OccurrenceId) -> Result<FireOutcome, AppError> {
        let mut occurrence = self
            .occurrences
            .get(occurrence_id)
            .await?
            .ok_or(AppError::OccurrenceNotFound(occurrence_id))?;
        let now = self.clock.now_utc();

        let should_fire = match occurrence.status() {
            OccurrenceStatus::Scheduled => true,
            OccurrenceStatus::Snoozed => occurrence.is_snooze_due(now),
            _ => false,
        };

        if !should_fire {
            return Ok(FireOutcome::AlreadyHandled(occurrence));
        }

        occurrence.start_firing(now)?;
        self.occurrences.save(&occurrence).await?;
        Ok(FireOutcome::Triggered(occurrence))
    }
}
