use std::fmt;

use serde::{Deserialize, Serialize};

/// Duration in whole milliseconds, used by timers and stopwatches.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct DurationMs(u64);

impl DurationMs {
    pub const ZERO: Self = Self(0);

    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    pub const fn from_secs(seconds: u64) -> Self {
        Self(seconds.saturating_mul(1_000))
    }

    pub const fn as_millis(self) -> u64 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub const fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    pub const fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

impl fmt::Display for DurationMs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}ms", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_seconds_to_milliseconds() {
        assert_eq!(DurationMs::from_secs(2).as_millis(), 2_000);
    }

    #[test]
    fn saturating_operations_do_not_overflow_or_go_negative() {
        assert_eq!(
            DurationMs::from_millis(1_000).saturating_sub(DurationMs::from_millis(1_500)),
            DurationMs::ZERO
        );
        assert_eq!(
            DurationMs::from_millis(u64::MAX).saturating_add(DurationMs::from_millis(1)),
            DurationMs::from_millis(u64::MAX)
        );
    }
}
