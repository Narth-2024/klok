use chrono::{DateTime, Utc};
use chrono_tz::Tz;

use crate::{AlarmId, DomainError, OccurrenceId};

/// Lifecycle state of a concrete alarm occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OccurrenceStatus {
    Scheduled,
    Firing,
    Fired,
    Dismissed,
    Snoozed,
    Missed,
    Cancelled,
}

/// One concrete occurrence of an alarm for a specific scheduled instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmOccurrence {
    id: OccurrenceId,
    alarm_id: AlarmId,
    scheduled_at_utc: DateTime<Utc>,
    local_datetime: DateTime<Tz>,
    status: OccurrenceStatus,
    fired_at: Option<DateTime<Utc>>,
    dismissed_at: Option<DateTime<Utc>>,
    snoozed_until_utc: Option<DateTime<Utc>>,
}

impl AlarmOccurrence {
    pub fn new(
        alarm_id: AlarmId,
        scheduled_at_utc: DateTime<Utc>,
        local_datetime: DateTime<Tz>,
    ) -> Self {
        Self {
            id: OccurrenceId::deterministic(alarm_id, scheduled_at_utc),
            alarm_id,
            scheduled_at_utc,
            local_datetime,
            status: OccurrenceStatus::Scheduled,
            fired_at: None,
            dismissed_at: None,
            snoozed_until_utc: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: OccurrenceId,
        alarm_id: AlarmId,
        scheduled_at_utc: DateTime<Utc>,
        local_datetime: DateTime<Tz>,
        status: OccurrenceStatus,
        fired_at: Option<DateTime<Utc>>,
        dismissed_at: Option<DateTime<Utc>>,
        snoozed_until_utc: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        if id != OccurrenceId::deterministic(alarm_id, scheduled_at_utc) {
            return Err(DomainError::InvalidOccurrenceData);
        }

        Ok(Self {
            id,
            alarm_id,
            scheduled_at_utc,
            local_datetime,
            status,
            fired_at,
            dismissed_at,
            snoozed_until_utc,
        })
    }

    pub const fn id(&self) -> OccurrenceId {
        self.id
    }

    pub const fn alarm_id(&self) -> AlarmId {
        self.alarm_id
    }

    pub const fn scheduled_at_utc(&self) -> DateTime<Utc> {
        self.scheduled_at_utc
    }

    pub fn local_datetime(&self) -> &DateTime<Tz> {
        &self.local_datetime
    }

    pub const fn status(&self) -> OccurrenceStatus {
        self.status
    }

    pub const fn fired_at(&self) -> Option<DateTime<Utc>> {
        self.fired_at
    }

    pub const fn dismissed_at(&self) -> Option<DateTime<Utc>> {
        self.dismissed_at
    }

    pub const fn snoozed_until_utc(&self) -> Option<DateTime<Utc>> {
        self.snoozed_until_utc
    }

    pub fn is_snooze_due(&self, now_utc: DateTime<Utc>) -> bool {
        self.status == OccurrenceStatus::Snoozed
            && self.snoozed_until_utc.is_some_and(|until| until <= now_utc)
    }

    pub fn start_firing(&mut self, now_utc: DateTime<Utc>) -> Result<(), DomainError> {
        match self.status {
            OccurrenceStatus::Scheduled => {
                self.status = OccurrenceStatus::Firing;
                self.fired_at = Some(now_utc);
                Ok(())
            }
            OccurrenceStatus::Snoozed => {
                self.status = OccurrenceStatus::Firing;
                self.fired_at = Some(now_utc);
                self.snoozed_until_utc = None;
                Ok(())
            }
            _ => Err(DomainError::InvalidOccurrenceTransition),
        }
    }

    pub fn mark_fired(&mut self) -> Result<(), DomainError> {
        match self.status {
            OccurrenceStatus::Firing => {
                self.status = OccurrenceStatus::Fired;
                Ok(())
            }
            _ => Err(DomainError::InvalidOccurrenceTransition),
        }
    }

    pub fn dismiss(&mut self, now_utc: DateTime<Utc>) -> Result<(), DomainError> {
        match self.status {
            OccurrenceStatus::Firing => {
                self.status = OccurrenceStatus::Dismissed;
                self.dismissed_at = Some(now_utc);
                self.snoozed_until_utc = None;
                Ok(())
            }
            _ => Err(DomainError::InvalidOccurrenceTransition),
        }
    }

    pub fn snooze(
        &mut self,
        until_utc: DateTime<Utc>,
        now_utc: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if until_utc <= now_utc {
            return Err(DomainError::InvalidSnooze);
        }
        match self.status {
            OccurrenceStatus::Firing => {
                self.status = OccurrenceStatus::Snoozed;
                self.snoozed_until_utc = Some(until_utc);
                Ok(())
            }
            _ => Err(DomainError::InvalidOccurrenceTransition),
        }
    }

    pub fn mark_missed(&mut self) -> Result<(), DomainError> {
        match self.status {
            OccurrenceStatus::Scheduled | OccurrenceStatus::Snoozed => {
                self.status = OccurrenceStatus::Missed;
                Ok(())
            }
            _ => Err(DomainError::InvalidOccurrenceTransition),
        }
    }

    pub fn cancel(&mut self) -> Result<(), DomainError> {
        match self.status {
            OccurrenceStatus::Scheduled | OccurrenceStatus::Snoozed => {
                self.status = OccurrenceStatus::Cancelled;
                self.snoozed_until_utc = None;
                Ok(())
            }
            _ => Err(DomainError::InvalidOccurrenceTransition),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use chrono_tz::UTC;

    use super::*;

    fn instant(hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, hour, minute, 0).unwrap()
    }

    fn occurrence() -> AlarmOccurrence {
        let scheduled = instant(12, 0);
        AlarmOccurrence::new(AlarmId::new(), scheduled, scheduled.with_timezone(&UTC))
    }

    #[test]
    fn lifecycle_scheduled_firing_snoozed_dismissed() {
        let mut occ = occurrence();
        let fired = instant(12, 0);
        let snooze_until = instant(12, 9);
        let dismissed = instant(12, 10);

        occ.start_firing(fired).unwrap();
        assert_eq!(occ.status(), OccurrenceStatus::Firing);
        assert_eq!(occ.fired_at(), Some(fired));

        occ.snooze(snooze_until, fired).unwrap();
        assert_eq!(occ.status(), OccurrenceStatus::Snoozed);
        assert_eq!(occ.snoozed_until_utc(), Some(snooze_until));
        assert!(!occ.is_snooze_due(instant(12, 8)));
        assert!(occ.is_snooze_due(snooze_until));

        occ.start_firing(snooze_until).unwrap();
        assert_eq!(occ.status(), OccurrenceStatus::Firing);
        assert_eq!(occ.snoozed_until_utc(), None);

        occ.dismiss(dismissed).unwrap();
        assert_eq!(occ.status(), OccurrenceStatus::Dismissed);
        assert_eq!(occ.dismissed_at(), Some(dismissed));
    }

    #[test]
    fn invalid_transitions_are_rejected() {
        let mut occ = occurrence();
        let now = instant(12, 0);

        assert_eq!(
            occ.dismiss(now),
            Err(DomainError::InvalidOccurrenceTransition)
        );
        occ.start_firing(now).unwrap();
        assert_eq!(
            occ.start_firing(now),
            Err(DomainError::InvalidOccurrenceTransition)
        );
        assert_eq!(
            occ.mark_missed(),
            Err(DomainError::InvalidOccurrenceTransition)
        );
        assert_eq!(occ.snooze(now, now), Err(DomainError::InvalidSnooze));
    }

    #[test]
    fn scheduled_occurrence_can_be_missed_or_cancelled() {
        let mut missed = occurrence();
        missed.mark_missed().unwrap();
        assert_eq!(missed.status(), OccurrenceStatus::Missed);

        let mut cancelled = occurrence();
        cancelled.cancel().unwrap();
        assert_eq!(cancelled.status(), OccurrenceStatus::Cancelled);
    }

    #[test]
    fn fired_occurrence_can_be_marked_fired() {
        let mut occ = occurrence();
        occ.start_firing(instant(12, 0)).unwrap();
        occ.mark_fired().unwrap();
        assert_eq!(occ.status(), OccurrenceStatus::Fired);
    }

    #[test]
    fn restore_requires_deterministic_id_and_preserves_state() {
        let mut occ = occurrence();
        occ.start_firing(instant(12, 0)).unwrap();

        let restored = AlarmOccurrence::restore(
            occ.id(),
            occ.alarm_id(),
            occ.scheduled_at_utc(),
            *occ.local_datetime(),
            occ.status(),
            occ.fired_at(),
            occ.dismissed_at(),
            occ.snoozed_until_utc(),
        )
        .unwrap();
        assert_eq!(restored, occ);

        let other_id = OccurrenceId::deterministic(AlarmId::new(), occ.scheduled_at_utc());
        let result = AlarmOccurrence::restore(
            other_id,
            occ.alarm_id(),
            occ.scheduled_at_utc(),
            *occ.local_datetime(),
            occ.status(),
            occ.fired_at(),
            occ.dismissed_at(),
            occ.snoozed_until_utc(),
        );
        assert_eq!(result, Err(DomainError::InvalidOccurrenceData));
    }
}
