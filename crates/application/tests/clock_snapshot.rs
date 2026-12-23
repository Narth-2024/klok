use std::sync::Arc;

use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use klok_application::clock::GetClockSnapshot;
use klok_application::ports::Clock;
use klok_domain::Weekday;

struct FixedClock {
    utc: DateTime<Utc>,
    local: DateTime<FixedOffset>,
    timezone_id: &'static str,
}

impl Clock for FixedClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.utc
    }

    fn local_now(&self) -> DateTime<FixedOffset> {
        self.local
    }

    fn timezone_id(&self) -> String {
        self.timezone_id.to_owned()
    }
}

#[test]
fn snapshot_uses_the_injected_clock_without_real_time() {
    let utc = Utc.with_ymd_and_hms(2026, 12, 23, 15, 0, 0).unwrap();
    let offset = FixedOffset::west_opt(3 * 3_600).unwrap();
    let local = offset
        .with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
        .single()
        .unwrap();
    let clock = FixedClock {
        utc,
        local,
        timezone_id: "America/Sao_Paulo",
    };

    let snapshot = GetClockSnapshot::new(Arc::new(clock)).execute();

    assert_eq!(snapshot.utc, utc);
    assert_eq!(snapshot.local, local);
    assert_eq!(snapshot.weekday, Weekday::Wednesday);
    assert_eq!(snapshot.timezone_id, "America/Sao_Paulo");
}
