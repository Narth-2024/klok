use std::sync::Arc;

use chrono::{DateTime, Datelike, FixedOffset, Utc};
use klok_domain::Weekday;

use crate::ports::Clock;

/// Read-only snapshot of the current time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockSnapshot {
    pub utc: DateTime<Utc>,
    pub local: DateTime<FixedOffset>,
    pub weekday: Weekday,
    pub timezone_id: String,
}

/// Use case: read the current time from the injected clock.
#[derive(Clone)]
pub struct GetClockSnapshot {
    clock: Arc<dyn Clock>,
}

impl GetClockSnapshot {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self { clock }
    }

    pub fn execute(&self) -> ClockSnapshot {
        let local = self.clock.local_now();
        ClockSnapshot {
            utc: self.clock.now_utc(),
            local,
            weekday: Weekday::from(local.weekday()),
            timezone_id: self.clock.timezone_id(),
        }
    }
}
