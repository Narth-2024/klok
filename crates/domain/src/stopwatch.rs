use crate::{DomainError, DurationMs, MonotonicClock, MonotonicInstant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopwatchState {
    Idle,
    Running,
    Paused,
}

/// Stopwatch with accumulated time, split laps and injectable monotonic clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopwatch {
    state: StopwatchState,
    started_at: Option<MonotonicInstant>,
    accumulated: DurationMs,
    last_lap_total: DurationMs,
    laps: Vec<DurationMs>,
}

impl Stopwatch {
    pub fn new() -> Self {
        Self {
            state: StopwatchState::Idle,
            started_at: None,
            accumulated: DurationMs::ZERO,
            last_lap_total: DurationMs::ZERO,
            laps: Vec::new(),
        }
    }

    pub const fn state(&self) -> StopwatchState {
        self.state
    }

    /// Total elapsed time at the current clock instant.
    pub fn elapsed(&self, clock: &dyn MonotonicClock) -> DurationMs {
        match (self.state, self.started_at) {
            (StopwatchState::Running, Some(started_at)) => self
                .accumulated
                .saturating_add(clock.now().elapsed_since(started_at)),
            _ => self.accumulated,
        }
    }

    /// Starts from idle or resumes from paused.
    pub fn start(&mut self, clock: &dyn MonotonicClock) -> Result<(), DomainError> {
        if self.state == StopwatchState::Running {
            return Err(DomainError::InvalidStopwatchTransition);
        }

        self.state = StopwatchState::Running;
        self.started_at = Some(clock.now());
        Ok(())
    }

    /// Stops/pauses a running stopwatch, preserving accumulated time.
    pub fn stop(&mut self, clock: &dyn MonotonicClock) -> Result<(), DomainError> {
        if self.state != StopwatchState::Running {
            return Err(DomainError::InvalidStopwatchTransition);
        }

        self.accumulated = self.elapsed(clock);
        self.started_at = None;
        self.state = StopwatchState::Paused;
        Ok(())
    }

    /// Resets elapsed time and laps.
    pub fn reset(&mut self) {
        self.state = StopwatchState::Idle;
        self.started_at = None;
        self.accumulated = DurationMs::ZERO;
        self.last_lap_total = DurationMs::ZERO;
        self.laps.clear();
    }

    /// Records a lap while running and returns that lap's split duration.
    pub fn lap(&mut self, clock: &dyn MonotonicClock) -> Result<DurationMs, DomainError> {
        if self.state != StopwatchState::Running {
            return Err(DomainError::InvalidStopwatchTransition);
        }

        let total = self.elapsed(clock);
        let split = total.saturating_sub(self.last_lap_total);
        self.last_lap_total = total;
        self.laps.push(split);
        Ok(split)
    }

    /// Split durations recorded by `lap`, in order.
    pub fn laps(&self) -> &[DurationMs] {
        &self.laps
    }

    /// Elapsed time in the current (not yet closed) lap.
    pub fn current_lap_elapsed(&self, clock: &dyn MonotonicClock) -> DurationMs {
        self.elapsed(clock).saturating_sub(self.last_lap_total)
    }
}

impl Default for Stopwatch {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    struct TestClock(AtomicU64);

    impl TestClock {
        fn new(millis: u64) -> Self {
            Self(AtomicU64::new(millis))
        }

        fn set(&self, millis: u64) {
            self.0.store(millis, Ordering::SeqCst);
        }
    }

    impl MonotonicClock for TestClock {
        fn now(&self) -> MonotonicInstant {
            MonotonicInstant::from_millis(self.0.load(Ordering::SeqCst))
        }
    }

    #[test]
    fn start_lap_stop_resume_and_reset() {
        let clock = TestClock::new(1_000);
        let mut stopwatch = Stopwatch::new();

        stopwatch.start(&clock).unwrap();
        clock.set(4_000);
        assert_eq!(stopwatch.elapsed(&clock), DurationMs::from_secs(3));

        assert_eq!(stopwatch.lap(&clock).unwrap(), DurationMs::from_secs(3));
        clock.set(7_500);
        assert_eq!(
            stopwatch.lap(&clock).unwrap(),
            DurationMs::from_millis(3_500)
        );
        assert_eq!(stopwatch.current_lap_elapsed(&clock), DurationMs::ZERO);

        stopwatch.stop(&clock).unwrap();
        assert_eq!(stopwatch.state(), StopwatchState::Paused);
        assert_eq!(stopwatch.elapsed(&clock), DurationMs::from_millis(6_500));

        clock.set(20_000);
        stopwatch.start(&clock).unwrap();
        clock.set(21_000);
        assert_eq!(stopwatch.elapsed(&clock), DurationMs::from_millis(7_500));

        stopwatch.reset();
        assert_eq!(stopwatch.state(), StopwatchState::Idle);
        assert_eq!(stopwatch.elapsed(&clock), DurationMs::ZERO);
        assert!(stopwatch.laps().is_empty());
    }

    #[test]
    fn invalid_operations_are_rejected() {
        let clock = TestClock::new(0);
        let mut stopwatch = Stopwatch::new();

        assert_eq!(
            stopwatch.stop(&clock),
            Err(DomainError::InvalidStopwatchTransition)
        );
        assert_eq!(
            stopwatch.lap(&clock),
            Err(DomainError::InvalidStopwatchTransition)
        );
        stopwatch.start(&clock).unwrap();
        assert_eq!(
            stopwatch.start(&clock),
            Err(DomainError::InvalidStopwatchTransition)
        );
    }
}
