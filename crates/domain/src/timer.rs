use crate::{DomainError, DurationMs, MonotonicClock, MonotonicInstant, TimerId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerState {
    Idle,
    Running,
    Paused,
    Completed,
    Cancelled,
}

/// Countdown timer driven by an injectable monotonic clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    id: TimerId,
    duration: DurationMs,
    state: TimerState,
    started_at: Option<MonotonicInstant>,
    paused_at: Option<MonotonicInstant>,
    remaining: DurationMs,
}

impl Timer {
    pub fn new(id: TimerId, duration: DurationMs) -> Result<Self, DomainError> {
        if duration.is_zero() {
            return Err(DomainError::InvalidDuration);
        }

        Ok(Self {
            id,
            duration,
            state: TimerState::Idle,
            started_at: None,
            paused_at: None,
            remaining: duration,
        })
    }

    pub const fn id(&self) -> TimerId {
        self.id
    }

    pub const fn duration(&self) -> DurationMs {
        self.duration
    }

    pub const fn state(&self) -> TimerState {
        self.state
    }

    pub const fn paused_at(&self) -> Option<MonotonicInstant> {
        self.paused_at
    }

    pub const fn started_at(&self) -> Option<MonotonicInstant> {
        self.started_at
    }

    /// Remaining duration as last persisted/updated in memory.
    pub const fn remaining(&self) -> DurationMs {
        self.remaining
    }

    /// Rebuild a timer from persistence with explicit invariants.
    pub fn restore(
        id: TimerId,
        duration: DurationMs,
        state: TimerState,
        started_at: Option<MonotonicInstant>,
        paused_at: Option<MonotonicInstant>,
        remaining: DurationMs,
    ) -> Result<Self, DomainError> {
        if duration.is_zero() || remaining > duration {
            return Err(DomainError::InvalidDuration);
        }

        let valid = match state {
            TimerState::Idle => {
                started_at.is_none() && paused_at.is_none() && remaining == duration
            }
            TimerState::Running => started_at.is_some() && paused_at.is_none(),
            TimerState::Paused => started_at.is_none() && paused_at.is_some(),
            TimerState::Completed => started_at.is_none() && remaining.is_zero(),
            TimerState::Cancelled => started_at.is_none() && paused_at.is_none(),
        };

        if !valid {
            return Err(DomainError::InvalidTimerData);
        }

        Ok(Self {
            id,
            duration,
            state,
            started_at,
            paused_at,
            remaining,
        })
    }

    /// Remaining duration at the current clock instant without mutating state.
    pub fn remaining_at(&self, clock: &dyn MonotonicClock) -> DurationMs {
        match (self.state, self.started_at) {
            (TimerState::Running, Some(started_at)) => self
                .remaining
                .saturating_sub(clock.now().elapsed_since(started_at)),
            _ => self.remaining,
        }
    }

    pub fn start(&mut self, clock: &dyn MonotonicClock) -> Result<(), DomainError> {
        if self.state != TimerState::Idle {
            return Err(DomainError::InvalidTimerTransition);
        }

        self.state = TimerState::Running;
        self.remaining = self.duration;
        self.started_at = Some(clock.now());
        self.paused_at = None;
        Ok(())
    }

    pub fn pause(&mut self, clock: &dyn MonotonicClock) -> Result<(), DomainError> {
        if self.state != TimerState::Running {
            return Err(DomainError::InvalidTimerTransition);
        }

        let now = clock.now();
        let remaining = self.remaining_at(clock);
        self.remaining = remaining;
        self.started_at = None;
        self.paused_at = Some(now);
        self.state = if remaining.is_zero() {
            TimerState::Completed
        } else {
            TimerState::Paused
        };
        Ok(())
    }

    pub fn resume(&mut self, clock: &dyn MonotonicClock) -> Result<(), DomainError> {
        if self.state != TimerState::Paused {
            return Err(DomainError::InvalidTimerTransition);
        }

        self.state = TimerState::Running;
        self.started_at = Some(clock.now());
        self.paused_at = None;
        Ok(())
    }

    pub fn cancel(&mut self) -> Result<(), DomainError> {
        match self.state {
            TimerState::Idle | TimerState::Running | TimerState::Paused => {
                self.state = TimerState::Cancelled;
                self.started_at = None;
                self.paused_at = None;
                Ok(())
            }
            TimerState::Completed | TimerState::Cancelled => {
                Err(DomainError::InvalidTimerTransition)
            }
        }
    }

    pub fn restart(&mut self, clock: &dyn MonotonicClock) -> Result<(), DomainError> {
        self.state = TimerState::Running;
        self.remaining = self.duration;
        self.started_at = Some(clock.now());
        self.paused_at = None;
        Ok(())
    }

    /// Reconcile state with the clock, transitioning Running -> Completed when
    /// the remaining duration reaches zero. Returns the updated state.
    pub fn refresh(&mut self, clock: &dyn MonotonicClock) -> TimerState {
        if self.state == TimerState::Running && self.remaining_at(clock).is_zero() {
            self.remaining = DurationMs::ZERO;
            self.state = TimerState::Completed;
            self.started_at = None;
        }
        self.state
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

    fn timer(seconds: u64) -> Timer {
        Timer::new(TimerId::new(), DurationMs::from_secs(seconds)).unwrap()
    }

    #[test]
    fn rejects_zero_duration() {
        let result = Timer::new(TimerId::new(), DurationMs::ZERO);
        assert_eq!(result, Err(DomainError::InvalidDuration));
    }

    #[test]
    fn start_pause_resume_and_complete() {
        let clock = TestClock::new(1_000);
        let mut timer = timer(10);

        timer.start(&clock).unwrap();
        assert_eq!(timer.state(), TimerState::Running);
        assert_eq!(timer.remaining_at(&clock), DurationMs::from_secs(10));

        clock.set(4_000);
        timer.pause(&clock).unwrap();
        assert_eq!(timer.state(), TimerState::Paused);
        assert_eq!(timer.remaining_at(&clock), DurationMs::from_secs(7));

        clock.set(10_000);
        timer.resume(&clock).unwrap();
        assert_eq!(timer.remaining_at(&clock), DurationMs::from_secs(7));

        clock.set(17_000);
        assert_eq!(timer.refresh(&clock), TimerState::Completed);
        assert_eq!(timer.remaining_at(&clock), DurationMs::ZERO);
    }

    #[test]
    fn pause_after_deadline_marks_completed() {
        let clock = TestClock::new(0);
        let mut timer = timer(5);
        timer.start(&clock).unwrap();

        clock.set(8_000);
        timer.pause(&clock).unwrap();

        assert_eq!(timer.state(), TimerState::Completed);
        assert_eq!(timer.remaining_at(&clock), DurationMs::ZERO);
    }

    #[test]
    fn cancel_rejects_completed_and_allows_restart() {
        let clock = TestClock::new(0);
        let mut timer = timer(5);
        timer.start(&clock).unwrap();
        timer.cancel().unwrap();
        assert_eq!(timer.state(), TimerState::Cancelled);
        assert_eq!(timer.cancel(), Err(DomainError::InvalidTimerTransition));

        timer.restart(&clock).unwrap();
        assert_eq!(timer.state(), TimerState::Running);
        assert_eq!(timer.remaining_at(&clock), DurationMs::from_secs(5));
    }

    #[test]
    fn invalid_state_transitions_are_rejected() {
        let clock = TestClock::new(0);
        let mut timer = timer(5);

        assert_eq!(
            timer.pause(&clock),
            Err(DomainError::InvalidTimerTransition)
        );
        assert_eq!(
            timer.resume(&clock),
            Err(DomainError::InvalidTimerTransition)
        );
        timer.start(&clock).unwrap();
        assert_eq!(
            timer.start(&clock),
            Err(DomainError::InvalidTimerTransition)
        );
    }

    #[test]
    fn restore_rehydrates_valid_state_and_rejects_inconsistent_data() {
        let clock = TestClock::new(1_000);
        let mut timer = timer(10);
        timer.start(&clock).unwrap();
        clock.set(4_000);
        timer.pause(&clock).unwrap();

        let restored = Timer::restore(
            timer.id(),
            timer.duration(),
            timer.state(),
            timer.started_at(),
            timer.paused_at(),
            timer.remaining(),
        )
        .unwrap();
        assert_eq!(restored, timer);
        assert_eq!(restored.remaining(), DurationMs::from_secs(7));

        assert_eq!(
            Timer::restore(
                TimerId::new(),
                DurationMs::from_secs(10),
                TimerState::Running,
                None,
                None,
                DurationMs::from_secs(10),
            ),
            Err(DomainError::InvalidTimerData)
        );
        assert_eq!(
            Timer::restore(
                TimerId::new(),
                DurationMs::from_secs(10),
                TimerState::Paused,
                None,
                Some(MonotonicInstant::from_millis(4_000)),
                DurationMs::from_secs(11),
            ),
            Err(DomainError::InvalidDuration)
        );
    }
}
