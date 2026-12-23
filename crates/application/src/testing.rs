//! Deterministic test doubles for ports.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Duration, FixedOffset, Utc};
use klok_domain::{AlarmId, AlarmOccurrence, MonotonicClock, MonotonicInstant, OccurrenceId};

use crate::{
    AppError,
    ports::{
        AudioOutput, AudioOutputDevice, AudioPlayRequest, AudioPlaybackHandle, AudioSource, Clock,
        OccurrenceRepository, SchedulerPort,
    },
};

struct FakeClockState {
    utc: DateTime<Utc>,
    local: DateTime<FixedOffset>,
    timezone_id: String,
    monotonic_ms: u64,
}

/// Clock controlled by tests. It implements both the civil `Clock` port and
/// the domain `MonotonicClock` port.
pub struct FakeClock {
    state: Mutex<FakeClockState>,
}

impl FakeClock {
    pub fn new(
        utc: DateTime<Utc>,
        local: DateTime<FixedOffset>,
        timezone_id: impl Into<String>,
    ) -> Self {
        Self {
            state: Mutex::new(FakeClockState {
                utc,
                local,
                timezone_id: timezone_id.into(),
                monotonic_ms: 0,
            }),
        }
    }

    /// Advances civil UTC/local time and monotonic time together.
    pub fn advance_seconds(&self, seconds: i64) {
        let mut state = self.state.lock().expect("fake clock lock poisoned");
        let delta = Duration::seconds(seconds);
        state.utc += delta;
        state.local += delta;
        let monotonic_delta = seconds.saturating_abs().saturating_mul(1_000);
        if seconds >= 0 {
            state.monotonic_ms = state.monotonic_ms.saturating_add(monotonic_delta as u64);
        } else {
            state.monotonic_ms = state.monotonic_ms.saturating_sub(monotonic_delta as u64);
        }
    }

    pub fn set_monotonic_ms(&self, millis: u64) {
        self.state
            .lock()
            .expect("fake clock lock poisoned")
            .monotonic_ms = millis;
    }

    pub fn advance_monotonic_ms(&self, millis: u64) {
        let mut state = self.state.lock().expect("fake clock lock poisoned");
        state.monotonic_ms = state.monotonic_ms.saturating_add(millis);
    }
}

impl Clock for FakeClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.state.lock().expect("fake clock lock poisoned").utc
    }

    fn local_now(&self) -> DateTime<FixedOffset> {
        self.state.lock().expect("fake clock lock poisoned").local
    }

    fn timezone_id(&self) -> String {
        self.state
            .lock()
            .expect("fake clock lock poisoned")
            .timezone_id
            .clone()
    }
}

impl MonotonicClock for FakeClock {
    fn now(&self) -> MonotonicInstant {
        MonotonicInstant::from_millis(
            self.state
                .lock()
                .expect("fake clock lock poisoned")
                .monotonic_ms,
        )
    }
}

/// In-memory scheduler that stores occurrences by deterministic ID.
#[derive(Default)]
pub struct FakeScheduler {
    scheduled: Mutex<BTreeMap<OccurrenceId, AlarmOccurrence>>,
}

impl FakeScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scheduled_count(&self) -> usize {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .len()
    }

    pub fn scheduled_ids(&self) -> Vec<OccurrenceId> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .keys()
            .copied()
            .collect()
    }

    pub fn scheduled(&self, id: OccurrenceId) -> Option<AlarmOccurrence> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .get(&id)
            .cloned()
    }
}

impl SchedulerPort for FakeScheduler {
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .insert(occurrence.id(), occurrence.clone());
        Ok(())
    }

    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError> {
        self.scheduled
            .lock()
            .expect("fake scheduler lock poisoned")
            .remove(&occurrence_id);
        Ok(())
    }

    fn list_registered(&self) -> Result<Vec<OccurrenceId>, AppError> {
        Ok(self.scheduled_ids())
    }
}

/// In-memory occurrence repository for deterministic tests.
#[derive(Default)]
pub struct InMemoryOccurrenceRepository {
    occurrences: Mutex<HashMap<OccurrenceId, AlarmOccurrence>>,
}

impl InMemoryOccurrenceRepository {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[async_trait]
impl OccurrenceRepository for InMemoryOccurrenceRepository {
    async fn get(&self, id: OccurrenceId) -> Result<Option<AlarmOccurrence>, AppError> {
        Ok(self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .get(&id)
            .cloned())
    }

    async fn save(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError> {
        self.occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .insert(occurrence.id(), occurrence.clone());
        Ok(())
    }

    async fn list_by_alarm(&self, alarm_id: AlarmId) -> Result<Vec<AlarmOccurrence>, AppError> {
        let mut occurrences: Vec<_> = self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .values()
            .filter(|occurrence| occurrence.alarm_id() == alarm_id)
            .cloned()
            .collect();
        occurrences.sort_by_key(AlarmOccurrence::scheduled_at_utc);
        Ok(occurrences)
    }

    async fn list_active(&self) -> Result<Vec<AlarmOccurrence>, AppError> {
        let mut occurrences: Vec<_> = self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .values()
            .filter(|occurrence| {
                matches!(
                    occurrence.status(),
                    klok_domain::OccurrenceStatus::Scheduled
                        | klok_domain::OccurrenceStatus::Firing
                        | klok_domain::OccurrenceStatus::Snoozed
                )
            })
            .cloned()
            .collect();
        occurrences.sort_by_key(AlarmOccurrence::scheduled_at_utc);
        Ok(occurrences)
    }

    async fn delete(&self, id: OccurrenceId) -> Result<bool, AppError> {
        Ok(self
            .occurrences
            .lock()
            .expect("occurrence repo lock poisoned")
            .remove(&id)
            .is_some())
    }
}

/// Simulated failure for [`FakeAudioOutput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FakeAudioFailure {
    PathNotFound,
    PermissionDenied,
    UnsupportedFormat,
    Decoder,
    DeviceUnavailable,
    Playback,
}

impl FakeAudioFailure {
    fn to_error(self) -> AppError {
        match self {
            Self::PathNotFound => AppError::PathNotFound("simulated missing audio file".to_owned()),
            Self::PermissionDenied => {
                AppError::PermissionDenied("simulated unreadable audio file".to_owned())
            }
            Self::UnsupportedFormat => {
                AppError::UnsupportedMediaFormat("simulated unsupported format".to_owned())
            }
            Self::Decoder => AppError::AudioDecoder("simulated decoder failure".to_owned()),
            Self::DeviceUnavailable => {
                AppError::AudioDeviceUnavailable("simulated output device failure".to_owned())
            }
            Self::Playback => AppError::AudioPlayback("simulated playback failure".to_owned()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FakePlayRecord {
    pub source: AudioSource,
    pub volume: f32,
    pub fade_in_ms: u32,
    pub looped: bool,
    pub handle_id: Option<u64>,
}

struct FakeHandleState {
    stopped: bool,
    finished: bool,
    volume: f32,
}

struct FakeAudioState {
    requests: Vec<FakePlayRecord>,
    handles: HashMap<u64, FakeHandleState>,
    next_id: u64,
    devices: Vec<AudioOutputDevice>,
    devices_error: Option<String>,
    file_failures: VecDeque<FakeAudioFailure>,
    fallback_failures: VecDeque<FakeAudioFailure>,
}

/// Deterministic in-memory audio output for application and integration tests.
#[derive(Clone)]
pub struct FakeAudioOutput {
    state: Arc<Mutex<FakeAudioState>>,
}

impl Default for FakeAudioOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeAudioOutput {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeAudioState {
                requests: Vec::new(),
                handles: HashMap::new(),
                next_id: 1,
                devices: vec![AudioOutputDevice {
                    id: "fake:default".to_owned(),
                    name: "Fake Output".to_owned(),
                    is_default: true,
                }],
                devices_error: None,
                file_failures: VecDeque::new(),
                fallback_failures: VecDeque::new(),
            })),
        }
    }

    pub fn with_devices(devices: Vec<AudioOutputDevice>) -> Self {
        let output = Self::new();
        output
            .state
            .lock()
            .expect("fake audio lock poisoned")
            .devices = devices;
        output
    }

    /// Queues failures for the next file playbacks. `Fallback` failures are
    /// queued separately through [`Self::fail_next_fallback`].
    pub fn fail_next_file(&self, failures: impl IntoIterator<Item = FakeAudioFailure>) {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .file_failures
            .extend(failures);
    }

    pub fn fail_next_fallback(&self, failures: impl IntoIterator<Item = FakeAudioFailure>) {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .fallback_failures
            .extend(failures);
    }

    pub fn fail_device_enumeration(&self, message: impl Into<String>) {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .devices_error = Some(message.into());
    }

    pub fn requests(&self) -> Vec<FakePlayRecord> {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .requests
            .clone()
    }

    pub fn successful_requests(&self) -> Vec<FakePlayRecord> {
        self.requests()
            .into_iter()
            .filter(|record| record.handle_id.is_some())
            .collect()
    }

    pub fn handle_stopped(&self, handle_id: u64) -> Option<bool> {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .handles
            .get(&handle_id)
            .map(|handle| handle.stopped)
    }

    pub fn handle_finished(&self, handle_id: u64) -> Option<bool> {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .handles
            .get(&handle_id)
            .map(|handle| handle.finished)
    }

    pub fn finish_handle(&self, handle_id: u64) {
        if let Some(handle) = self
            .state
            .lock()
            .expect("fake audio lock poisoned")
            .handles
            .get_mut(&handle_id)
        {
            handle.finished = true;
        }
    }

    pub fn handle_volume(&self, handle_id: u64) -> Option<f32> {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .handles
            .get(&handle_id)
            .map(|handle| handle.volume)
    }
}

struct FakeAudioHandle {
    id: u64,
    state: Arc<Mutex<FakeAudioState>>,
}

impl AudioPlaybackHandle for FakeAudioHandle {
    fn stop(&self) {
        let mut state = self.state.lock().expect("fake audio lock poisoned");
        if let Some(handle) = state.handles.get_mut(&self.id) {
            handle.stopped = true;
            handle.finished = true;
        }
    }

    fn set_volume(&self, volume: f32) {
        let mut state = self.state.lock().expect("fake audio lock poisoned");
        if let Some(handle) = state.handles.get_mut(&self.id) {
            handle.volume = volume;
        }
    }

    fn is_finished(&self) -> bool {
        self.state
            .lock()
            .expect("fake audio lock poisoned")
            .handles
            .get(&self.id)
            .is_none_or(|handle| handle.finished)
    }
}

#[async_trait]
impl AudioOutput for FakeAudioOutput {
    async fn list_output_devices(&self) -> Result<Vec<AudioOutputDevice>, AppError> {
        let state = self.state.lock().expect("fake audio lock poisoned");
        if let Some(message) = &state.devices_error {
            return Err(AppError::AudioDeviceUnavailable(message.clone()));
        }
        Ok(state.devices.clone())
    }

    async fn play(
        &self,
        request: AudioPlayRequest,
    ) -> Result<Arc<dyn AudioPlaybackHandle>, AppError> {
        let mut state = self.state.lock().expect("fake audio lock poisoned");
        let failure = match request.source {
            AudioSource::File(_) => state.file_failures.pop_front(),
            AudioSource::Fallback => state.fallback_failures.pop_front(),
        };
        if let Some(failure) = failure {
            state.requests.push(FakePlayRecord {
                source: request.source,
                volume: request.volume,
                fade_in_ms: request.fade_in_ms,
                looped: request.looped,
                handle_id: None,
            });
            return Err(failure.to_error());
        }

        let id = state.next_id;
        state.next_id += 1;
        state.handles.insert(
            id,
            FakeHandleState {
                stopped: false,
                finished: false,
                volume: request.volume,
            },
        );
        state.requests.push(FakePlayRecord {
            source: request.source,
            volume: request.volume,
            fade_in_ms: request.fade_in_ms,
            looped: request.looped,
            handle_id: Some(id),
        });
        Ok(Arc::new(FakeAudioHandle {
            id,
            state: self.state.clone(),
        }))
    }
}
