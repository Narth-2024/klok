use std::collections::BTreeSet;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::{AlarmId, AlarmOccurrence, AlarmSchedule, DomainError, LocalTime, Weekday};

pub const DEFAULT_VOLUME: f32 = 0.75;
pub const DEFAULT_SNOOZE_MINUTES: u32 = 9;
pub const DEFAULT_FADE_IN_MS: u32 = 0;

/// How an alarm repeats. Recurring alarms are always anchored to civil local
/// time plus a reference timezone, never to `now + 24h`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Recurrence {
    Once { date: NaiveDate },
    Weekly { days: BTreeSet<Weekday> },
}

impl Recurrence {
    pub fn once(date: NaiveDate) -> Self {
        Self::Once { date }
    }

    pub fn weekly(days: impl IntoIterator<Item = Weekday>) -> Result<Self, DomainError> {
        let days: BTreeSet<Weekday> = days.into_iter().collect();
        if days.is_empty() {
            return Err(DomainError::EmptyRecurrence);
        }
        Ok(Self::Weekly { days })
    }

    pub fn days(&self) -> Option<&BTreeSet<Weekday>> {
        match self {
            Self::Once { .. } => None,
            Self::Weekly { days } => Some(days),
        }
    }
}

/// Alarm aggregate root.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Alarm {
    id: AlarmId,
    title: String,
    enabled: bool,
    local_time: LocalTime,
    timezone_id: String,
    recurrence: Recurrence,
    sound_id: Option<String>,
    volume: f32,
    fade_in_ms: u32,
    snooze_minutes: u32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl Alarm {
    pub fn new(
        id: AlarmId,
        title: impl Into<String>,
        local_time: LocalTime,
        timezone_id: impl Into<String>,
        recurrence: Recurrence,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let timezone_id = timezone_id.into();
        validate_timezone(&timezone_id)?;
        Ok(Self {
            id,
            title: title.into().trim().to_owned(),
            enabled: true,
            local_time,
            timezone_id,
            recurrence,
            sound_id: None,
            volume: DEFAULT_VOLUME,
            fade_in_ms: DEFAULT_FADE_IN_MS,
            snooze_minutes: DEFAULT_SNOOZE_MINUTES,
            created_at,
            updated_at: created_at,
        })
    }

    /// Rebuild an alarm from persistence without changing its timestamps.
    ///
    /// Validates the same invariants as construction. Used by repository
    /// adapters; callers must treat the arguments as untrusted stored data.
    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: AlarmId,
        title: impl Into<String>,
        enabled: bool,
        local_time: LocalTime,
        timezone_id: impl Into<String>,
        recurrence: Recurrence,
        sound_id: Option<String>,
        volume: f32,
        fade_in_ms: u32,
        snooze_minutes: u32,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let timezone_id = timezone_id.into();
        validate_timezone(&timezone_id)?;
        validate_volume(volume)?;
        if matches!(&recurrence, Recurrence::Weekly { days } if days.is_empty()) {
            return Err(DomainError::EmptyRecurrence);
        }
        Ok(Self {
            id,
            title: title.into().trim().to_owned(),
            enabled,
            local_time,
            timezone_id,
            recurrence,
            sound_id,
            volume,
            fade_in_ms,
            snooze_minutes,
            created_at,
            updated_at,
        })
    }

    pub const fn id(&self) -> AlarmId {
        self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    pub const fn local_time(&self) -> LocalTime {
        self.local_time
    }

    pub fn timezone_id(&self) -> &str {
        &self.timezone_id
    }

    pub fn recurrence(&self) -> &Recurrence {
        &self.recurrence
    }

    pub fn sound_id(&self) -> Option<&str> {
        self.sound_id.as_deref()
    }

    pub const fn volume(&self) -> f32 {
        self.volume
    }

    pub const fn fade_in_ms(&self) -> u32 {
        self.fade_in_ms
    }

    pub const fn snooze_minutes(&self) -> u32 {
        self.snooze_minutes
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub const fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    pub fn schedule(&self) -> Result<AlarmSchedule, DomainError> {
        AlarmSchedule::from_alarm(self)
    }

    /// First occurrence strictly after `after_utc`, or `None` when disabled or
    /// when a single occurrence has already passed.
    pub fn next_occurrence_after(
        &self,
        after_utc: DateTime<Utc>,
    ) -> Result<Option<AlarmOccurrence>, DomainError> {
        self.schedule()?.next_occurrence_after(after_utc)
    }

    pub fn next_occurrences_after(
        &self,
        after_utc: DateTime<Utc>,
        limit: usize,
    ) -> Result<Vec<AlarmOccurrence>, DomainError> {
        self.schedule()?.next_occurrences_after(after_utc, limit)
    }

    pub fn set_title(&mut self, title: impl Into<String>, now: DateTime<Utc>) {
        self.title = title.into().trim().to_owned();
        self.touch(now);
    }

    pub fn set_enabled(&mut self, enabled: bool, now: DateTime<Utc>) {
        self.enabled = enabled;
        self.touch(now);
    }

    pub fn set_local_time(&mut self, local_time: LocalTime, now: DateTime<Utc>) {
        self.local_time = local_time;
        self.touch(now);
    }

    pub fn set_timezone(
        &mut self,
        timezone_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        validate_timezone(timezone_id)?;
        self.timezone_id = timezone_id.to_owned();
        self.touch(now);
        Ok(())
    }

    pub fn set_recurrence(&mut self, recurrence: Recurrence, now: DateTime<Utc>) {
        self.recurrence = recurrence;
        self.touch(now);
    }

    pub fn set_sound(&mut self, sound_id: Option<String>, now: DateTime<Utc>) {
        self.sound_id = sound_id;
        self.touch(now);
    }

    pub fn set_volume(&mut self, volume: f32, now: DateTime<Utc>) -> Result<(), DomainError> {
        validate_volume(volume)?;
        self.volume = volume;
        self.touch(now);
        Ok(())
    }

    pub fn set_fade_in_ms(&mut self, fade_in_ms: u32, now: DateTime<Utc>) {
        self.fade_in_ms = fade_in_ms;
        self.touch(now);
    }

    pub fn set_snooze_minutes(&mut self, snooze_minutes: u32, now: DateTime<Utc>) {
        self.snooze_minutes = snooze_minutes;
        self.touch(now);
    }

    fn touch(&mut self, now: DateTime<Utc>) {
        self.updated_at = now;
    }
}

fn validate_timezone(timezone_id: &str) -> Result<(), DomainError> {
    timezone_id
        .parse::<Tz>()
        .map(|_| ())
        .map_err(|_| DomainError::InvalidTimezone(timezone_id.to_owned()))
}

fn validate_volume(volume: f32) -> Result<(), DomainError> {
    if (0.0..=1.0).contains(&volume) {
        Ok(())
    } else {
        Err(DomainError::InvalidVolume)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
    }

    fn valid_alarm() -> Alarm {
        Alarm::new(
            AlarmId::new(),
            "  Acordar  ",
            LocalTime::new(6, 30, 0).unwrap(),
            "America/Sao_Paulo",
            Recurrence::weekly([Weekday::Monday, Weekday::Friday]).unwrap(),
            now(),
        )
        .unwrap()
    }

    #[test]
    fn creates_alarm_with_documented_defaults() {
        let alarm = valid_alarm();

        assert_eq!(alarm.title(), "Acordar");
        assert!(alarm.enabled());
        assert_eq!(alarm.volume(), DEFAULT_VOLUME);
        assert_eq!(alarm.fade_in_ms(), DEFAULT_FADE_IN_MS);
        assert_eq!(alarm.snooze_minutes(), DEFAULT_SNOOZE_MINUTES);
        assert_eq!(alarm.sound_id(), None);
        assert_eq!(alarm.created_at(), alarm.updated_at());
    }

    #[test]
    fn weekly_recurrence_requires_at_least_one_day() {
        let result = Recurrence::weekly([]);

        assert_eq!(result, Err(DomainError::EmptyRecurrence));
    }

    #[test]
    fn weekly_recurrence_deduplicates_days() {
        let recurrence =
            Recurrence::weekly([Weekday::Monday, Weekday::Monday, Weekday::Friday]).unwrap();

        let days = recurrence.days().unwrap();
        assert_eq!(days.len(), 2);
        assert!(days.contains(&Weekday::Monday));
        assert!(days.contains(&Weekday::Friday));
    }

    #[test]
    fn rejects_invalid_timezone() {
        let result = Alarm::new(
            AlarmId::new(),
            "Teste",
            LocalTime::new(8, 0, 0).unwrap(),
            "Mars/Olympus_Mons",
            Recurrence::once(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()),
            now(),
        );

        assert_eq!(
            result,
            Err(DomainError::InvalidTimezone("Mars/Olympus_Mons".to_owned()))
        );
    }

    #[test]
    fn validates_volume_bounds() {
        let mut alarm = valid_alarm();
        assert!(alarm.set_volume(0.0, now()).is_ok());
        assert!(alarm.set_volume(1.0, now()).is_ok());
        assert_eq!(
            alarm.set_volume(1.5, now()),
            Err(DomainError::InvalidVolume)
        );
        assert_eq!(
            alarm.set_volume(f32::NAN, now()),
            Err(DomainError::InvalidVolume)
        );
        assert_eq!(alarm.volume(), 1.0);
    }

    #[test]
    fn mutations_update_timestamp() {
        let mut alarm = valid_alarm();
        let later = now() + chrono::Duration::minutes(5);

        alarm.set_enabled(false, later);

        assert!(!alarm.enabled());
        assert_eq!(alarm.created_at(), now());
        assert_eq!(alarm.updated_at(), later);
    }

    #[test]
    fn restore_preserves_fields_and_validates_invariants() {
        let mut alarm = valid_alarm();
        let later = now() + chrono::Duration::minutes(5);
        alarm.set_title("Restaurado", later);
        alarm.set_enabled(false, later);
        alarm.set_sound(Some("sound-1".to_owned()), later);
        alarm.set_volume(0.4, later).unwrap();
        alarm.set_fade_in_ms(750, later);
        alarm.set_snooze_minutes(12, later);

        let restored = Alarm::restore(
            alarm.id(),
            alarm.title(),
            alarm.enabled(),
            alarm.local_time(),
            alarm.timezone_id(),
            alarm.recurrence().clone(),
            alarm.sound_id().map(str::to_owned),
            alarm.volume(),
            alarm.fade_in_ms(),
            alarm.snooze_minutes(),
            alarm.created_at(),
            alarm.updated_at(),
        )
        .unwrap();

        assert_eq!(restored, alarm);
        assert_eq!(
            Alarm::restore(
                alarm.id(),
                alarm.title(),
                alarm.enabled(),
                alarm.local_time(),
                alarm.timezone_id(),
                alarm.recurrence().clone(),
                None,
                1.5,
                alarm.fade_in_ms(),
                alarm.snooze_minutes(),
                alarm.created_at(),
                alarm.updated_at(),
            ),
            Err(DomainError::InvalidVolume)
        );
    }
}
