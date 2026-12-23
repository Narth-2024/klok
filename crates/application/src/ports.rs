use chrono::{DateTime, FixedOffset, Utc};

/// Port for reading civil and absolute time.
///
/// Infrastructure provides the real implementation; tests provide deterministic
/// fakes so no sleep or real waiting is required.
pub trait Clock: Send + Sync {
    /// Current instant in UTC.
    fn now_utc(&self) -> DateTime<Utc>;

    /// Current civil time with the local UTC offset.
    fn local_now(&self) -> DateTime<FixedOffset>;

    /// IANA timezone identifier when the platform can resolve it.
    fn timezone_id(&self) -> String;
}
