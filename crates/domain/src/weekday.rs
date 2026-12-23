use chrono::Weekday as ChronoWeekday;
use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Days of the week, ordered from Monday (1) to Sunday (7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    /// ISO 8601 weekday number: Monday = 1, Sunday = 7.
    pub const fn iso_number(self) -> u8 {
        match self {
            Weekday::Monday => 1,
            Weekday::Tuesday => 2,
            Weekday::Wednesday => 3,
            Weekday::Thursday => 4,
            Weekday::Friday => 5,
            Weekday::Saturday => 6,
            Weekday::Sunday => 7,
        }
    }

    pub fn from_iso_number(value: u8) -> Result<Self, DomainError> {
        match value {
            1 => Ok(Weekday::Monday),
            2 => Ok(Weekday::Tuesday),
            3 => Ok(Weekday::Wednesday),
            4 => Ok(Weekday::Thursday),
            5 => Ok(Weekday::Friday),
            6 => Ok(Weekday::Saturday),
            7 => Ok(Weekday::Sunday),
            other => Err(DomainError::InvalidWeekday(other)),
        }
    }
}

impl TryFrom<u8> for Weekday {
    type Error = DomainError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::from_iso_number(value)
    }
}

impl From<Weekday> for ChronoWeekday {
    fn from(value: Weekday) -> Self {
        match value {
            Weekday::Monday => ChronoWeekday::Mon,
            Weekday::Tuesday => ChronoWeekday::Tue,
            Weekday::Wednesday => ChronoWeekday::Wed,
            Weekday::Thursday => ChronoWeekday::Thu,
            Weekday::Friday => ChronoWeekday::Fri,
            Weekday::Saturday => ChronoWeekday::Sat,
            Weekday::Sunday => ChronoWeekday::Sun,
        }
    }
}

impl From<ChronoWeekday> for Weekday {
    fn from(value: ChronoWeekday) -> Self {
        match value {
            ChronoWeekday::Mon => Weekday::Monday,
            ChronoWeekday::Tue => Weekday::Tuesday,
            ChronoWeekday::Wed => Weekday::Wednesday,
            ChronoWeekday::Thu => Weekday::Thursday,
            ChronoWeekday::Fri => Weekday::Friday,
            ChronoWeekday::Sat => Weekday::Saturday,
            ChronoWeekday::Sun => Weekday::Sunday,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_number_round_trips_for_every_day() {
        for day in Weekday::ALL {
            assert_eq!(Weekday::from_iso_number(day.iso_number()), Ok(day));
        }
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert_eq!(
            Weekday::from_iso_number(0),
            Err(DomainError::InvalidWeekday(0))
        );
        assert_eq!(
            Weekday::from_iso_number(8),
            Err(DomainError::InvalidWeekday(8))
        );
    }

    #[test]
    fn converts_to_and_from_chrono_weekday() {
        for day in Weekday::ALL {
            let chrono_day: ChronoWeekday = day.into();
            assert_eq!(Weekday::from(chrono_day), day);
        }
    }
}
