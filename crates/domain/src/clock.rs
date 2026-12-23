use crate::DurationMs;

/// Monotonic timestamp expressed in milliseconds from an arbitrary epoch.
///
/// The epoch is provided by the infrastructure adapter (on Linux, based on a
/// clock that includes suspended time). Tests use a deterministic fake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonotonicInstant(u64);

impl MonotonicInstant {
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    pub const fn as_millis(self) -> u64 {
        self.0
    }

    pub const fn elapsed_since(self, earlier: Self) -> DurationMs {
        DurationMs::from_millis(self.0.saturating_sub(earlier.0))
    }
}

/// Injectable monotonic clock used by timers and stopwatches.
pub trait MonotonicClock: Send + Sync {
    fn now(&self) -> MonotonicInstant;
}
