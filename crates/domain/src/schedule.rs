use std::collections::BTreeSet;

use chrono::{
    DateTime, Datelike, Days, Duration, LocalResult, NaiveDateTime, Offset, TimeZone, Utc,
};
use chrono_tz::Tz;

use crate::{Alarm, AlarmId, AlarmOccurrence, DomainError, LocalTime, Recurrence, Weekday};

/// Scheduling rules of an alarm, capable of calculating upcoming occurrences.
///
/// Recurring alarms are always resolved from civil local time plus an IANA
/// timezone. The DST policy is documented in ADR-009:
/// - nonexistent local time shifts forward preserving minutes (gap duration);
/// - ambiguous local time uses the first occurrence (earliest UTC instant).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmSchedule {
    alarm_id: AlarmId,
    enabled: bool,
    local_time: LocalTime,
    timezone: Tz,
    recurrence: Recurrence,
}

impl AlarmSchedule {
    pub fn from_alarm(alarm: &Alarm) -> Result<Self, DomainError> {
        let timezone = alarm
            .timezone_id()
            .parse::<Tz>()
            .map_err(|_| DomainError::InvalidTimezone(alarm.timezone_id().to_owned()))?;

        Ok(Self {
            alarm_id: alarm.id(),
            enabled: alarm.enabled(),
            local_time: alarm.local_time(),
            timezone,
            recurrence: alarm.recurrence().clone(),
        })
    }

    pub const fn alarm_id(&self) -> AlarmId {
        self.alarm_id
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    pub const fn local_time(&self) -> LocalTime {
        self.local_time
    }

    pub fn timezone_id(&self) -> String {
        self.timezone.name().to_owned()
    }

    pub fn recurrence(&self) -> &Recurrence {
        &self.recurrence
    }

    /// First occurrence strictly after `after_utc`.
    ///
    /// Disabled alarms have no next occurrence. A local time exactly equal to
    /// `after_utc` is not returned; the next future occurrence is used.
    pub fn next_occurrence_after(
        &self,
        after_utc: DateTime<Utc>,
    ) -> Result<Option<AlarmOccurrence>, DomainError> {
        if !self.enabled {
            return Ok(None);
        }

        let local_datetime = match &self.recurrence {
            Recurrence::Once { date } => self.next_once(*date, after_utc)?,
            Recurrence::Weekly { days } => self.next_weekly(days, after_utc)?,
        };

        Ok(local_datetime
            .map(|local| AlarmOccurrence::new(self.alarm_id, local.with_timezone(&Utc), local)))
    }

    /// Returns up to `limit` upcoming occurrences strictly after `after_utc`.
    pub fn next_occurrences_after(
        &self,
        after_utc: DateTime<Utc>,
        limit: usize,
    ) -> Result<Vec<AlarmOccurrence>, DomainError> {
        let mut occurrences = Vec::with_capacity(limit);
        let mut cursor = after_utc;

        while occurrences.len() < limit {
            let Some(next) = self.next_occurrence_after(cursor)? else {
                break;
            };
            cursor = next.scheduled_at_utc();
            occurrences.push(next);
        }

        Ok(occurrences)
    }

    fn next_once(
        &self,
        date: chrono::NaiveDate,
        after_utc: DateTime<Utc>,
    ) -> Result<Option<DateTime<Tz>>, DomainError> {
        let local = resolve_local_datetime(
            self.timezone,
            date.and_time(self.local_time.to_naive_time()),
        )?;
        if local.with_timezone(&Utc) > after_utc {
            Ok(Some(local))
        } else {
            Ok(None)
        }
    }

    fn next_weekly(
        &self,
        days: &BTreeSet<Weekday>,
        after_utc: DateTime<Utc>,
    ) -> Result<Option<DateTime<Tz>>, DomainError> {
        let reference_local = after_utc.with_timezone(&self.timezone);
        let start_date = reference_local.date_naive();

        // 0..=7 covers the remainder of today plus a full week. Today's
        // occurrence can be shifted forward by a DST gap and still be found,
        // and if it already passed, the same weekday next week is included.
        for offset in 0..=7_u64 {
            let Some(date) = start_date.checked_add_days(Days::new(offset)) else {
                break;
            };
            let weekday = Weekday::from(date.weekday());
            if !days.contains(&weekday) {
                continue;
            }

            let local = resolve_local_datetime(
                self.timezone,
                date.and_time(self.local_time.to_naive_time()),
            )?;
            if local.with_timezone(&Utc) > after_utc {
                return Ok(Some(local));
            }
        }

        Ok(None)
    }
}

/// Resolve a civil local datetime according to ADR-009.
fn resolve_local_datetime(timezone: Tz, local: NaiveDateTime) -> Result<DateTime<Tz>, DomainError> {
    match timezone.from_local_datetime(&local) {
        LocalResult::Single(datetime) => Ok(datetime),
        LocalResult::Ambiguous(earliest, _latest) => Ok(earliest),
        LocalResult::None => {
            // The civil time falls in a DST gap. Apply the offset in effect
            // before the transition to map the wall time to UTC; converting
            // back to the timezone shifts it forward by the gap duration while
            // preserving minute and second.
            for days_back in 1..=7_u64 {
                let Some(probe_local) = local.checked_sub_days(Days::new(days_back)) else {
                    break;
                };
                let probe = match timezone.from_local_datetime(&probe_local) {
                    LocalResult::Single(datetime) => Some(datetime),
                    LocalResult::Ambiguous(earliest, _latest) => Some(earliest),
                    LocalResult::None => None,
                };

                if let Some(probe_datetime) = probe {
                    let offset_seconds = i64::from(probe_datetime.offset().fix().local_minus_utc());
                    let shifted_utc_naive = local - Duration::seconds(offset_seconds);
                    return Ok(Utc
                        .from_utc_datetime(&shifted_utc_naive)
                        .with_timezone(&timezone));
                }
            }

            Err(DomainError::UnresolvableLocalTime)
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone};
    use chrono_tz::America::New_York;

    use super::*;

    fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, second)
            .unwrap()
    }

    fn schedule(
        local_time: LocalTime,
        timezone_id: &str,
        recurrence: Recurrence,
        enabled: bool,
    ) -> AlarmSchedule {
        let alarm = Alarm::new(
            AlarmId::new(),
            "Teste",
            local_time,
            timezone_id,
            recurrence,
            utc(2026, 12, 23, 12, 0, 0),
        )
        .unwrap();
        let mut schedule = AlarmSchedule::from_alarm(&alarm).unwrap();
        schedule.enabled = enabled;
        schedule
    }

    #[test]
    fn weekly_alarm_returns_next_matching_weekday() {
        let schedule = schedule(
            LocalTime::new(7, 30, 0).unwrap(),
            "America/Sao_Paulo",
            Recurrence::weekly([Weekday::Monday, Weekday::Wednesday, Weekday::Friday]).unwrap(),
            true,
        );

        // Wednesday 2026-12-23 09:00 local (12:00 UTC); 07:30 already passed.
        let next = schedule
            .next_occurrence_after(utc(2026, 12, 23, 12, 0, 0))
            .unwrap()
            .unwrap();

        assert_eq!(next.scheduled_at_utc(), utc(2026, 12, 25, 10, 30, 0));
        assert_eq!(
            next.local_datetime()
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
            "2026-12-25 07:30:00"
        );
    }

    #[test]
    fn once_alarm_in_the_past_has_no_next_occurrence() {
        let schedule = schedule(
            LocalTime::new(8, 0, 0).unwrap(),
            "UTC",
            Recurrence::once(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()),
            true,
        );

        let next = schedule
            .next_occurrence_after(utc(2026, 12, 23, 8, 0, 0))
            .unwrap();

        assert_eq!(next, None);
    }

    #[test]
    fn strict_boundary_moves_to_the_next_occurrence() {
        let schedule = schedule(
            LocalTime::new(7, 0, 0).unwrap(),
            "UTC",
            Recurrence::weekly([Weekday::Monday]).unwrap(),
            true,
        );
        // 2026-12-21 is a Monday.
        let exactly_at_occurrence = utc(2026, 12, 21, 7, 0, 0);

        let next = schedule
            .next_occurrence_after(exactly_at_occurrence)
            .unwrap()
            .unwrap();

        assert_eq!(next.scheduled_at_utc(), utc(2026, 12, 28, 7, 0, 0));
    }

    #[test]
    fn disabled_alarm_has_no_next_occurrence() {
        let schedule = schedule(
            LocalTime::new(7, 0, 0).unwrap(),
            "UTC",
            Recurrence::weekly([Weekday::Monday]).unwrap(),
            false,
        );

        assert_eq!(
            schedule
                .next_occurrence_after(utc(2026, 12, 23, 12, 0, 0))
                .unwrap(),
            None
        );
    }

    #[test]
    fn nonexistent_dst_time_shifts_forward_preserving_minutes() {
        let schedule = schedule(
            LocalTime::new(2, 30, 0).unwrap(),
            "America/New_York",
            Recurrence::weekly([Weekday::Sunday]).unwrap(),
            true,
        );
        // Saturday before US spring-forward (2027-03-14 02:00 -> 03:00).
        let after = utc(2027, 3, 13, 12, 0, 0);

        let next = schedule.next_occurrence_after(after).unwrap().unwrap();

        assert_eq!(next.scheduled_at_utc(), utc(2027, 3, 14, 7, 30, 0));
        assert_eq!(
            next.local_datetime()
                .format("%Y-%m-%d %H:%M:%S %:z")
                .to_string(),
            "2027-03-14 03:30:00 -04:00"
        );
    }

    #[test]
    fn ambiguous_dst_time_uses_first_occurrence() {
        let schedule = schedule(
            LocalTime::new(1, 30, 0).unwrap(),
            "America/New_York",
            Recurrence::weekly([Weekday::Sunday]).unwrap(),
            true,
        );
        // Saturday before US fall-back (2027-11-07 02:00 -> 01:00).
        let after = utc(2027, 11, 6, 12, 0, 0);

        let next = schedule.next_occurrence_after(after).unwrap().unwrap();

        assert_eq!(next.scheduled_at_utc(), utc(2027, 11, 7, 5, 30, 0));
        assert_eq!(
            next.local_datetime()
                .format("%Y-%m-%d %H:%M:%S %:z")
                .to_string(),
            "2027-11-07 01:30:00 -04:00"
        );
        assert_eq!(
            New_York
                .from_local_datetime(
                    &chrono::NaiveDate::from_ymd_opt(2027, 11, 7)
                        .unwrap()
                        .and_hms_opt(1, 30, 0)
                        .unwrap()
                )
                .earliest()
                .unwrap()
                .with_timezone(&Utc),
            utc(2027, 11, 7, 5, 30, 0)
        );
    }

    #[test]
    fn next_occurrences_cross_year() {
        let schedule = schedule(
            LocalTime::new(23, 30, 0).unwrap(),
            "America/Sao_Paulo",
            Recurrence::weekly([Weekday::Wednesday]).unwrap(),
            true,
        );

        let occurrences = schedule
            .next_occurrences_after(utc(2026, 12, 23, 12, 0, 0), 3)
            .unwrap();

        assert_eq!(occurrences.len(), 3);
        assert_eq!(
            occurrences[0].scheduled_at_utc(),
            utc(2026, 12, 24, 2, 30, 0)
        );
        assert_eq!(
            occurrences[1].scheduled_at_utc(),
            utc(2026, 12, 31, 2, 30, 0)
        );
        assert_eq!(occurrences[2].scheduled_at_utc(), utc(2027, 1, 7, 2, 30, 0));
    }
}
