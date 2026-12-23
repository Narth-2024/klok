use std::collections::VecDeque;

use crate::{DomainError, OccurrenceId};

/// Default playback volume for short previews when the caller has no explicit
/// preference.
pub const DEFAULT_PREVIEW_VOLUME: f32 = 0.75;

/// Validates a linear volume in the inclusive range `0.0..=1.0`.
pub fn validate_volume(volume: f32) -> Result<(), DomainError> {
    if (0.0..=1.0).contains(&volume) {
        Ok(())
    } else {
        Err(DomainError::InvalidVolume)
    }
}

/// Result of asking to play an alarm occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmQueueDecision {
    /// No alarm is active: the caller should start this occurrence as active.
    Start,
    /// Another alarm is already active: this occurrence was appended to the queue.
    Queued,
    /// The occurrence is already the active alarm.
    AlreadyActive,
    /// The occurrence is already waiting in the queue.
    AlreadyQueued,
}

/// Pure policy for simultaneous alarms.
///
/// Klok keeps at most one audible alarm at a time. A second alarm triggered
/// while one is active is queued in arrival order instead of being mixed or
/// silently dropped. When the active alarm is dismissed, the next queued
/// occurrence can be promoted. An occurrence is never accepted twice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlarmAudioQueue {
    active: Option<OccurrenceId>,
    pending: VecDeque<OccurrenceId>,
}

impl AlarmAudioQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests playback for an occurrence, applying the single-active policy.
    pub fn request(&mut self, occurrence_id: OccurrenceId) -> AlarmQueueDecision {
        if self.active == Some(occurrence_id) {
            return AlarmQueueDecision::AlreadyActive;
        }
        if self.pending.contains(&occurrence_id) {
            return AlarmQueueDecision::AlreadyQueued;
        }
        if self.active.is_none() && self.pending.is_empty() {
            self.active = Some(occurrence_id);
            AlarmQueueDecision::Start
        } else {
            self.pending.push_back(occurrence_id);
            AlarmQueueDecision::Queued
        }
    }

    pub fn active(&self) -> Option<OccurrenceId> {
        self.active
    }

    /// Queued occurrences in playback order.
    pub fn pending(&self) -> &VecDeque<OccurrenceId> {
        &self.pending
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_none() && self.pending.is_empty()
    }

    /// Clears the active slot without changing the queue. Used by the engine
    /// when the active sound stops or fails to start.
    pub fn clear_active(&mut self) {
        self.active = None;
    }

    /// Marks `occurrence_id` as active. Returns `false` if another alarm is
    /// still active or the occurrence is waiting in the queue.
    pub fn activate(&mut self, occurrence_id: OccurrenceId) -> bool {
        if self.active.is_some() || self.pending.contains(&occurrence_id) {
            return false;
        }
        self.active = Some(occurrence_id);
        true
    }

    /// Removes and returns the next queued occurrence without activating it.
    pub fn pop_next(&mut self) -> Option<OccurrenceId> {
        self.pending.pop_front()
    }

    /// Puts an occurrence back at the front of the queue, for example when it
    /// could not start because the output device became unavailable.
    pub fn requeue_front(&mut self, occurrence_id: OccurrenceId) -> bool {
        if self.active == Some(occurrence_id) || self.pending.contains(&occurrence_id) {
            return false;
        }
        self.pending.push_front(occurrence_id);
        true
    }

    /// Removes a waiting occurrence. Returns `false` when it was not queued.
    pub fn remove_queued(&mut self, occurrence_id: OccurrenceId) -> bool {
        if let Some(index) = self
            .pending
            .iter()
            .position(|queued| *queued == occurrence_id)
        {
            self.pending.remove(index);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.active = None;
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn occurrence(seed: u128) -> OccurrenceId {
        OccurrenceId::from_uuid(uuid::Uuid::from_u128(seed))
    }

    #[test]
    fn validates_volume_bounds_including_nan() {
        assert!(validate_volume(0.0).is_ok());
        assert!(validate_volume(0.5).is_ok());
        assert!(validate_volume(1.0).is_ok());
        assert_eq!(validate_volume(-0.01), Err(DomainError::InvalidVolume));
        assert_eq!(validate_volume(1.01), Err(DomainError::InvalidVolume));
        assert_eq!(validate_volume(f32::NAN), Err(DomainError::InvalidVolume));
    }

    #[test]
    fn first_alarm_starts_and_simultaneous_ones_queue_in_order() {
        let mut queue = AlarmAudioQueue::new();
        let first = occurrence(1);
        let second = occurrence(2);
        let third = occurrence(3);

        assert_eq!(queue.request(first), AlarmQueueDecision::Start);
        assert_eq!(queue.active(), Some(first));
        assert!(queue.pending().is_empty());

        assert_eq!(queue.request(second), AlarmQueueDecision::Queued);
        assert_eq!(queue.request(third), AlarmQueueDecision::Queued);
        assert_eq!(queue.active(), Some(first));
        assert_eq!(
            queue.pending().iter().copied().collect::<Vec<_>>(),
            vec![second, third]
        );

        assert_eq!(queue.request(first), AlarmQueueDecision::AlreadyActive);
        assert_eq!(queue.request(second), AlarmQueueDecision::AlreadyQueued);
    }

    #[test]
    fn promoting_and_removing_queued_occurrences_is_deterministic() {
        let mut queue = AlarmAudioQueue::new();
        let first = occurrence(10);
        let second = occurrence(20);
        let third = occurrence(30);

        queue.request(first);
        queue.request(second);
        queue.request(third);

        assert!(queue.remove_queued(third));
        assert!(!queue.remove_queued(third));
        assert_eq!(queue.active(), Some(first));

        queue.clear_active();
        assert_eq!(queue.pop_next(), Some(second));
        assert!(queue.activate(second));
        assert!(!queue.activate(third));
        assert_eq!(queue.active(), Some(second));
        assert!(queue.pending().is_empty());
    }

    #[test]
    fn failed_promotion_can_requeue_at_front_without_duplicates() {
        let mut queue = AlarmAudioQueue::new();
        let first = occurrence(100);
        let second = occurrence(200);
        queue.request(first);
        queue.request(second);

        queue.clear_active();
        let next = queue.pop_next().unwrap();
        assert_eq!(next, second);
        assert!(queue.requeue_front(next));
        assert!(!queue.requeue_front(next));
        assert_eq!(queue.pending().front().copied(), Some(second));

        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(queue.request(third()), AlarmQueueDecision::Start);
    }

    fn third() -> OccurrenceId {
        occurrence(300)
    }
}
