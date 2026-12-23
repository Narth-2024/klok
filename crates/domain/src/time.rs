use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::DomainError;

/// Civil time of day without date or timezone.
///
/// Accepted input: `HH:MM` or `HH:MM:SS`. Stored with second precision and
/// serialized canonically as `HH:MM:SS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalTime {
    hour: u8,
    minute: u8,
    second: u8,
}

impl LocalTime {
    pub fn new(hour: u8, minute: u8, second: u8) -> Result<Self, DomainError> {
        if hour > 23 || minute > 59 || second > 59 {
            return Err(DomainError::InvalidLocalTime(format!(
                "{hour:02}:{minute:02}:{second:02}"
            )));
        }
        Ok(Self {
            hour,
            minute,
            second,
        })
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        let parts: Vec<&str> = value.split(':').collect();
        if !(parts.len() == 2 || parts.len() == 3) {
            return Err(DomainError::InvalidLocalTime(value.to_owned()));
        }

        let mut numbers = [0_u8; 3];
        for (index, part) in parts.iter().enumerate() {
            if part.len() != 2 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(DomainError::InvalidLocalTime(value.to_owned()));
            }
            numbers[index] = part
                .parse()
                .map_err(|_| DomainError::InvalidLocalTime(value.to_owned()))?;
        }

        Self::new(numbers[0], numbers[1], numbers[2])
    }

    pub const fn hour(self) -> u8 {
        self.hour
    }

    pub const fn minute(self) -> u8 {
        self.minute
    }

    pub const fn second(self) -> u8 {
        self.second
    }

    pub const fn seconds_since_midnight(self) -> u32 {
        self.hour as u32 * 3_600 + self.minute as u32 * 60 + self.second as u32
    }

    pub fn to_naive_time(self) -> chrono::NaiveTime {
        chrono::NaiveTime::from_hms_opt(
            u32::from(self.hour),
            u32::from(self.minute),
            u32::from(self.second),
        )
        .expect("LocalTime invariants guarantee a valid NaiveTime")
    }
}

impl fmt::Display for LocalTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:02}:{:02}:{:02}",
            self.hour, self.minute, self.second
        )
    }
}

impl FromStr for LocalTime {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl Serialize for LocalTime {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for LocalTime {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hh_mm_and_hh_mm_ss() {
        assert_eq!(
            LocalTime::parse("07:05").unwrap(),
            LocalTime::new(7, 5, 0).unwrap()
        );
        assert_eq!(
            LocalTime::parse("23:59:59").unwrap(),
            LocalTime::new(23, 59, 59).unwrap()
        );
    }

    #[test]
    fn displays_canonical_hh_mm_ss() {
        assert_eq!(LocalTime::new(7, 5, 0).unwrap().to_string(), "07:05:00");
    }

    #[test]
    fn returns_seconds_since_midnight() {
        assert_eq!(
            LocalTime::new(1, 2, 3).unwrap().seconds_since_midnight(),
            3_723
        );
    }

    #[test]
    fn rejects_invalid_inputs() {
        for invalid in ["", "7:05", "24:00", "12:60", "12:34:60", "ab:cd", "12:3:4"] {
            assert!(
                LocalTime::parse(invalid).is_err(),
                "expected {invalid:?} to be rejected"
            );
        }
    }

    #[test]
    fn serde_round_trip_uses_canonical_format() {
        let time = LocalTime::new(18, 30, 0).unwrap();
        let json = serde_json::to_string(&time).unwrap();
        assert_eq!(json, "\"18:30:00\"");
        assert_eq!(serde_json::from_str::<LocalTime>(&json).unwrap(), time);
    }
}
