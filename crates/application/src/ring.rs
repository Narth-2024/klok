use std::sync::Arc;

use klok_domain::{AlarmOccurrence, OccurrenceId, OccurrenceStatus};

use crate::{
    AlarmAudioService, AlarmStartOutcome, AppError, FireOccurrence, FireOutcome,
    ports::{AlarmRepository, Clock, OccurrenceRepository},
};

/// Result of a headless/scheduler ring attempt for one occurrence.
#[derive(Debug, Clone, PartialEq)]
pub enum RingOutcome {
    /// The occurrence transitioned to `Firing` and audio was started.
    Started {
        occurrence: AlarmOccurrence,
        audio: AlarmStartOutcome,
    },
    /// The occurrence was already firing (for example after a restart); audio
    /// was ensured without transitioning state again.
    AlreadyFiring {
        occurrence: AlarmOccurrence,
        audio: AlarmStartOutcome,
    },
    /// The occurrence was already dismissed, missed, cancelled or not yet due.
    AlreadyHandled(AlarmOccurrence),
    /// The occurrence belonged to a disabled alarm and was cancelled.
    Cancelled(AlarmOccurrence),
}

/// Validates one persisted occurrence and triggers it once.
///
/// This use case has no UI dependency so the headless `klok --ring` path can
/// persist state and start playback before any window exists. It is
/// idempotent: repeated calls while firing only ensure the audio session is
/// active, and calls for handled occurrences have no side effects.
#[derive(Clone)]
pub struct RingOccurrence {
    clock: Arc<dyn Clock>,
    alarms: Arc<dyn AlarmRepository>,
    occurrences: Arc<dyn OccurrenceRepository>,
    fire: FireOccurrence,
    audio: AlarmAudioService,
}

impl RingOccurrence {
    pub fn new(
        clock: Arc<dyn Clock>,
        alarms: Arc<dyn AlarmRepository>,
        occurrences: Arc<dyn OccurrenceRepository>,
        audio: AlarmAudioService,
    ) -> Self {
        let fire = FireOccurrence::new(clock.clone(), occurrences.clone());
        Self {
            clock,
            alarms,
            occurrences,
            fire,
            audio,
        }
    }

    pub async fn execute(&self, occurrence_id: OccurrenceId) -> Result<RingOutcome, AppError> {
        let mut occurrence = self
            .occurrences
            .get(occurrence_id)
            .await?
            .ok_or(AppError::OccurrenceNotFound(occurrence_id))?;
        let alarm_id = occurrence.alarm_id();
        let alarm = self
            .alarms
            .get(alarm_id)
            .await?
            .ok_or(AppError::AlarmNotFound(alarm_id))?;

        if !alarm.enabled() {
            return match occurrence.status() {
                OccurrenceStatus::Scheduled | OccurrenceStatus::Snoozed => {
                    occurrence.cancel()?;
                    self.occurrences.save(&occurrence).await?;
                    Ok(RingOutcome::Cancelled(occurrence))
                }
                _ => Ok(RingOutcome::AlreadyHandled(occurrence)),
            };
        }

        let now = self.clock.now_utc();
        let is_due = match occurrence.status() {
            OccurrenceStatus::Scheduled => occurrence.scheduled_at_utc() <= now,
            OccurrenceStatus::Snoozed => occurrence.is_snooze_due(now),
            OccurrenceStatus::Firing => true,
            _ => false,
        };
        if !is_due {
            return Ok(RingOutcome::AlreadyHandled(occurrence));
        }

        match self.fire.execute(occurrence_id).await? {
            FireOutcome::Triggered(occurrence) => {
                let audio = self.audio.start_for_alarm(occurrence.id(), &alarm).await?;
                Ok(RingOutcome::Started { occurrence, audio })
            }
            FireOutcome::AlreadyHandled(occurrence) => {
                if occurrence.status() == OccurrenceStatus::Firing {
                    let audio = self.audio.start_for_alarm(occurrence.id(), &alarm).await?;
                    Ok(RingOutcome::AlreadyFiring { occurrence, audio })
                } else {
                    Ok(RingOutcome::AlreadyHandled(occurrence))
                }
            }
        }
    }

    /// Returns the wall-clock instant at which a stored occurrence can be
    /// considered due. Exposed for shell tickers without duplicating domain
    /// snooze rules.
    pub fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
        self.clock.now_utc()
    }
}
