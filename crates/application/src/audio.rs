use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use klok_domain::{
    Alarm, AlarmAudioQueue, AlarmQueueDecision, MediaAvailability, MediaId, OccurrenceId,
    validate_volume,
};
use tokio::sync::Mutex;

use crate::{
    AppError,
    ports::{
        AudioOutput, AudioOutputDevice, AudioPlayRequest, AudioPlaybackHandle, AudioSource,
        MediaRepository,
    },
};

/// Why an alarm session is using the embedded fallback sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackReason {
    /// No sound is configured, the referenced media is absent from the library,
    /// or the file could not be opened.
    MissingSource,
    /// The file exists but its format is unsupported or decoding failed.
    InvalidSource,
}

/// Request passed to [`AudioEngine::start_alarm`].
#[derive(Debug, Clone, PartialEq)]
pub struct AlarmAudioRequest {
    pub occurrence_id: OccurrenceId,
    /// `None` means no playable source is known; the engine will use the
    /// embedded fallback sound and report [`FallbackReason::MissingSource`].
    pub source: Option<PathBuf>,
    /// Per-alarm linear volume in `0.0..=1.0`, before master volume.
    pub volume: f32,
    pub fade_in_ms: u32,
}

/// Snapshot of the active preview session.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewState {
    pub path: PathBuf,
    pub volume: f32,
    pub fade_in_ms: u32,
}

/// Snapshot of the audible alarm session.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveAlarmState {
    pub occurrence_id: OccurrenceId,
    pub source: Option<PathBuf>,
    pub volume: f32,
    pub fade_in_ms: u32,
    pub using_fallback: bool,
    pub fallback_reason: Option<FallbackReason>,
}

/// Serializable-by-the-shell view of the audio engine state.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStateSnapshot {
    pub preview: Option<PreviewState>,
    pub active_alarm: Option<ActiveAlarmState>,
    pub queued_alarms: Vec<OccurrenceId>,
    pub master_volume: f32,
}

/// Result category of requesting alarm playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmStartStatus {
    Started,
    Queued,
    AlreadyActive,
    AlreadyQueued,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlarmStartOutcome {
    pub status: AlarmStartStatus,
    pub snapshot: AudioStateSnapshot,
}

/// Result category of stopping or cancelling an alarm occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlarmStopStatus {
    StoppedActive { started_next: Option<OccurrenceId> },
    RemovedFromQueue,
    NotFound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlarmStopOutcome {
    pub status: AlarmStopStatus,
    pub snapshot: AudioStateSnapshot,
}

struct PreviewPlayback {
    path: PathBuf,
    volume: f32,
    fade_in_ms: u32,
    handle: Arc<dyn AudioPlaybackHandle>,
}

struct ActiveAlarm {
    request: AlarmAudioRequest,
    handle: Arc<dyn AudioPlaybackHandle>,
    using_fallback: bool,
    fallback_reason: Option<FallbackReason>,
}

struct StartedAlarmPlayback {
    handle: Arc<dyn AudioPlaybackHandle>,
    using_fallback: bool,
    fallback_reason: Option<FallbackReason>,
}

struct AudioEngineState {
    queue: AlarmAudioQueue,
    pending: HashMap<OccurrenceId, AlarmAudioRequest>,
    active: Option<ActiveAlarm>,
    preview: Option<PreviewPlayback>,
    master_volume: f32,
}

/// Coordinates preview and alarm playback over one injected [`AudioOutput`].
///
/// Policy:
/// - Previews are single-session and never affect the active alarm.
/// - At most one alarm is audible at a time. Additional simultaneous alarms are
///   queued in arrival order and promoted when the active one is stopped.
/// - An alarm with no playable source, or whose file is missing/corrupt, falls
///   back to the embedded sound and reports the reason in the snapshot.
/// - A device failure is returned as a typed error and leaves the engine
///   consistent so a later attempt can retry.
#[derive(Clone)]
pub struct AudioEngine {
    output: Arc<dyn AudioOutput>,
    state: Arc<Mutex<AudioEngineState>>,
}

impl AudioEngine {
    pub fn new(output: Arc<dyn AudioOutput>) -> Self {
        Self {
            output,
            state: Arc::new(Mutex::new(AudioEngineState {
                queue: AlarmAudioQueue::new(),
                pending: HashMap::new(),
                active: None,
                preview: None,
                master_volume: 1.0,
            })),
        }
    }

    pub async fn list_output_devices(&self) -> Result<Vec<AudioOutputDevice>, AppError> {
        self.output.list_output_devices().await
    }

    /// Starts (or replaces) the single preview session. The previous preview is
    /// stopped only after the new one starts successfully, and an active alarm
    /// is never touched.
    pub async fn play_preview(
        &self,
        path: &Path,
        volume: f32,
        fade_in_ms: u32,
    ) -> Result<AudioStateSnapshot, AppError> {
        validate_volume(volume)?;
        if path.as_os_str().is_empty() {
            return Err(AppError::PathNotFound("<empty audio path>".to_owned()));
        }

        let mut state = self.state.lock().await;
        let effective_volume = volume * state.master_volume;
        let handle = self
            .output
            .play(AudioPlayRequest {
                source: AudioSource::File(path.to_path_buf()),
                volume: effective_volume,
                fade_in_ms,
                looped: false,
            })
            .await?;

        let previous = state.preview.replace(PreviewPlayback {
            path: path.to_path_buf(),
            volume,
            fade_in_ms,
            handle,
        });
        if let Some(previous) = previous {
            previous.handle.stop();
        }
        Ok(snapshot_locked(&mut state))
    }

    /// Stops only the preview. Returns the resulting state.
    pub async fn stop_preview(&self) -> AudioStateSnapshot {
        let mut state = self.state.lock().await;
        if let Some(preview) = state.preview.take() {
            preview.handle.stop();
        }
        snapshot_locked(&mut state)
    }

    /// Changes the preview volume without affecting alarms.
    pub async fn set_preview_volume(&self, volume: f32) -> Result<AudioStateSnapshot, AppError> {
        validate_volume(volume)?;
        let mut state = self.state.lock().await;
        let master_volume = state.master_volume;
        if let Some(preview) = &mut state.preview {
            preview.volume = volume;
            preview.handle.set_volume(volume * master_volume);
        }
        Ok(snapshot_locked(&mut state))
    }

    /// Changes the master volume applied to the active preview and alarm.
    /// Queued alarms pick up the new master volume when they start.
    pub async fn set_master_volume(&self, volume: f32) -> Result<AudioStateSnapshot, AppError> {
        validate_volume(volume)?;
        let mut state = self.state.lock().await;
        state.master_volume = volume;
        if let Some(preview) = &state.preview {
            preview.handle.set_volume(preview.volume * volume);
        }
        if let Some(active) = &state.active {
            active.handle.set_volume(active.request.volume * volume);
        }
        Ok(snapshot_locked(&mut state))
    }

    /// Starts an alarm or queues it behind the active alarm.
    pub async fn start_alarm(
        &self,
        request: AlarmAudioRequest,
    ) -> Result<AlarmStartOutcome, AppError> {
        validate_volume(request.volume)?;
        if let Some(path) = &request.source
            && path.as_os_str().is_empty()
        {
            return Err(AppError::PathNotFound("<empty audio path>".to_owned()));
        }

        let occurrence_id = request.occurrence_id;
        let mut state = self.state.lock().await;
        // A previous promotion can leave queued occurrences without an active
        // alarm when the device failed mid-transition. Retry the queue head
        // before accepting new work so no queued alarm is stranded.
        if state.queue.active().is_none() && !state.queue.pending().is_empty() {
            if state.queue.pending().front() == Some(&occurrence_id) {
                state.pending.insert(occurrence_id, request.clone());
            }
            let promoted = promote_next(&self.output, &mut state).await?;
            if promoted == Some(occurrence_id) {
                return Ok(AlarmStartOutcome {
                    status: AlarmStartStatus::Started,
                    snapshot: snapshot_locked(&mut state),
                });
            }
        }
        let decision = state.queue.request(occurrence_id);
        match decision {
            AlarmQueueDecision::AlreadyActive => Ok(AlarmStartOutcome {
                status: AlarmStartStatus::AlreadyActive,
                snapshot: snapshot_locked(&mut state),
            }),
            AlarmQueueDecision::AlreadyQueued => Ok(AlarmStartOutcome {
                status: AlarmStartStatus::AlreadyQueued,
                snapshot: snapshot_locked(&mut state),
            }),
            AlarmQueueDecision::Queued => {
                state.pending.insert(occurrence_id, request);
                Ok(AlarmStartOutcome {
                    status: AlarmStartStatus::Queued,
                    snapshot: snapshot_locked(&mut state),
                })
            }
            AlarmQueueDecision::Start => {
                match start_alarm_playback(&self.output, &request, state.master_volume).await {
                    Ok(started) => {
                        state.active = Some(ActiveAlarm {
                            request,
                            handle: started.handle,
                            using_fallback: started.using_fallback,
                            fallback_reason: started.fallback_reason,
                        });
                        Ok(AlarmStartOutcome {
                            status: AlarmStartStatus::Started,
                            snapshot: snapshot_locked(&mut state),
                        })
                    }
                    Err(error) => {
                        state.queue.clear_active();
                        Err(error)
                    }
                }
            }
        }
    }

    /// Stops an alarm occurrence.
    ///
    /// Stopping the active alarm promotes the next queued alarm, if any. If
    /// `occurrence_id` is waiting in the queue, only that queued entry is
    /// removed. Unknown occurrences are reported as `NotFound`.
    pub async fn stop_alarm(
        &self,
        occurrence_id: OccurrenceId,
    ) -> Result<AlarmStopOutcome, AppError> {
        let mut state = self.state.lock().await;
        if state.queue.active() == Some(occurrence_id) {
            if let Some(active) = state.active.take() {
                active.handle.stop();
            }
            state.queue.clear_active();
            let started_next = promote_next(&self.output, &mut state).await?;
            let snapshot = snapshot_locked(&mut state);
            return Ok(AlarmStopOutcome {
                status: AlarmStopStatus::StoppedActive { started_next },
                snapshot,
            });
        }

        if state.queue.remove_queued(occurrence_id) {
            state.pending.remove(&occurrence_id);
            return Ok(AlarmStopOutcome {
                status: AlarmStopStatus::RemovedFromQueue,
                snapshot: snapshot_locked(&mut state),
            });
        }

        Ok(AlarmStopOutcome {
            status: AlarmStopStatus::NotFound,
            snapshot: snapshot_locked(&mut state),
        })
    }

    /// Stops and clears every alarm session, including queued occurrences.
    pub async fn stop_all_alarms(&self) -> AudioStateSnapshot {
        let mut state = self.state.lock().await;
        if let Some(active) = state.active.take() {
            active.handle.stop();
        }
        state.queue.clear();
        state.pending.clear();
        snapshot_locked(&mut state)
    }

    /// Changes the volume of the active or queued alarm occurrence. Returns
    /// `false` when the occurrence is not currently held by the engine.
    pub async fn set_alarm_volume(
        &self,
        occurrence_id: OccurrenceId,
        volume: f32,
    ) -> Result<bool, AppError> {
        validate_volume(volume)?;
        let mut state = self.state.lock().await;
        let master_volume = state.master_volume;
        if let Some(active) = &mut state.active
            && active.request.occurrence_id == occurrence_id
        {
            active.request.volume = volume;
            active.handle.set_volume(volume * master_volume);
            return Ok(true);
        }
        if let Some(request) = state.pending.get_mut(&occurrence_id) {
            request.volume = volume;
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn snapshot(&self) -> AudioStateSnapshot {
        let mut state = self.state.lock().await;
        snapshot_locked(&mut state)
    }
}

async fn start_alarm_playback(
    output: &Arc<dyn AudioOutput>,
    request: &AlarmAudioRequest,
    master_volume: f32,
) -> Result<StartedAlarmPlayback, AppError> {
    let effective_volume = request.volume * master_volume;
    match &request.source {
        Some(path) => {
            let file_request = AudioPlayRequest {
                source: AudioSource::File(path.clone()),
                volume: effective_volume,
                fade_in_ms: request.fade_in_ms,
                looped: true,
            };
            match output.play(file_request).await {
                Ok(handle) => Ok(StartedAlarmPlayback {
                    handle,
                    using_fallback: false,
                    fallback_reason: None,
                }),
                Err(error) if should_fallback(&error) => {
                    let fallback_reason = fallback_reason_for_error(&error);
                    let handle = output
                        .play(AudioPlayRequest {
                            source: AudioSource::Fallback,
                            volume: effective_volume,
                            fade_in_ms: request.fade_in_ms,
                            looped: true,
                        })
                        .await?;
                    Ok(StartedAlarmPlayback {
                        handle,
                        using_fallback: true,
                        fallback_reason: Some(fallback_reason),
                    })
                }
                Err(error) => Err(error),
            }
        }
        None => {
            let handle = output
                .play(AudioPlayRequest {
                    source: AudioSource::Fallback,
                    volume: effective_volume,
                    fade_in_ms: request.fade_in_ms,
                    looped: true,
                })
                .await?;
            Ok(StartedAlarmPlayback {
                handle,
                using_fallback: true,
                fallback_reason: Some(FallbackReason::MissingSource),
            })
        }
    }
}

async fn promote_next(
    output: &Arc<dyn AudioOutput>,
    state: &mut AudioEngineState,
) -> Result<Option<OccurrenceId>, AppError> {
    while let Some(next_id) = state.queue.pop_next() {
        let Some(request) = state.pending.remove(&next_id) else {
            continue;
        };
        if !state.queue.activate(next_id) {
            continue;
        }
        match start_alarm_playback(output, &request, state.master_volume).await {
            Ok(started) => {
                state.active = Some(ActiveAlarm {
                    request,
                    handle: started.handle,
                    using_fallback: started.using_fallback,
                    fallback_reason: started.fallback_reason,
                });
                return Ok(Some(next_id));
            }
            Err(error) => {
                state.queue.clear_active();
                state.pending.insert(next_id, request);
                state.queue.requeue_front(next_id);
                return Err(error);
            }
        }
    }
    Ok(None)
}

fn should_fallback(error: &AppError) -> bool {
    matches!(
        error,
        AppError::PathNotFound(_)
            | AppError::PermissionDenied(_)
            | AppError::UnsupportedMediaFormat(_)
            | AppError::AudioDecoder(_)
    )
}

fn fallback_reason_for_error(error: &AppError) -> FallbackReason {
    match error {
        AppError::PathNotFound(_) | AppError::PermissionDenied(_) => FallbackReason::MissingSource,
        _ => FallbackReason::InvalidSource,
    }
}

fn snapshot_locked(state: &mut AudioEngineState) -> AudioStateSnapshot {
    let preview_finished = state
        .preview
        .as_ref()
        .is_some_and(|preview| preview.handle.is_finished());
    if preview_finished {
        state.preview = None;
    }

    let preview = state.preview.as_ref().map(|preview| PreviewState {
        path: preview.path.clone(),
        volume: preview.volume,
        fade_in_ms: preview.fade_in_ms,
    });
    let active_alarm = state.active.as_ref().map(|active| ActiveAlarmState {
        occurrence_id: active.request.occurrence_id,
        source: active.request.source.clone(),
        volume: active.request.volume,
        fade_in_ms: active.request.fade_in_ms,
        using_fallback: active.using_fallback,
        fallback_reason: active.fallback_reason,
    });
    AudioStateSnapshot {
        preview,
        active_alarm,
        queued_alarms: state.queue.pending().iter().copied().collect(),
        master_volume: state.master_volume,
    }
}

/// Resolves an alarm's stored `sound_id` against the media library and starts
/// playback with the alarm's volume and fade-in.
///
/// Missing, removed or unreadable media is not an error: the engine plays the
/// embedded fallback and exposes the warning in the returned snapshot.
#[derive(Clone)]
pub struct AlarmAudioService {
    engine: Arc<AudioEngine>,
    media: Arc<dyn MediaRepository>,
}

impl AlarmAudioService {
    pub fn new(engine: Arc<AudioEngine>, media: Arc<dyn MediaRepository>) -> Self {
        Self { engine, media }
    }

    pub async fn start_for_alarm(
        &self,
        occurrence_id: OccurrenceId,
        alarm: &Alarm,
    ) -> Result<AlarmStartOutcome, AppError> {
        let source = self.resolve_source(alarm).await?;
        self.engine
            .start_alarm(AlarmAudioRequest {
                occurrence_id,
                source,
                volume: alarm.volume(),
                fade_in_ms: alarm.fade_in_ms(),
            })
            .await
    }

    async fn resolve_source(&self, alarm: &Alarm) -> Result<Option<PathBuf>, AppError> {
        let Some(sound_id) = alarm.sound_id() else {
            return Ok(None);
        };
        let Ok(media_id) = MediaId::parse(sound_id) else {
            return Ok(None);
        };
        let Some(media) = self.media.get(media_id).await? else {
            return Ok(None);
        };
        if media.availability() != MediaAvailability::Available {
            return Ok(None);
        }
        Ok(Some(PathBuf::from(media.path())))
    }
}

/// Previews an indexed library track without touching the active alarm or the
/// alarm configuration. Errors for missing/unreadable media instead of falling
/// back so the library UI can show the actual problem.
#[derive(Clone)]
pub struct PreviewMedia {
    engine: Arc<AudioEngine>,
    media: Arc<dyn MediaRepository>,
}

impl PreviewMedia {
    pub fn new(engine: Arc<AudioEngine>, media: Arc<dyn MediaRepository>) -> Self {
        Self { engine, media }
    }

    pub async fn execute(
        &self,
        media_id: MediaId,
        volume: f32,
        fade_in_ms: u32,
    ) -> Result<AudioStateSnapshot, AppError> {
        let media = self
            .media
            .get(media_id)
            .await?
            .ok_or(AppError::MediaNotFound(media_id))?;
        match media.availability() {
            MediaAvailability::Available => {}
            MediaAvailability::Missing => {
                return Err(AppError::PathNotFound(media.path().to_owned()));
            }
            MediaAvailability::Unreadable => {
                return Err(AppError::PermissionDenied(media.path().to_owned()));
            }
        }
        self.engine
            .play_preview(Path::new(media.path()), volume, fade_in_ms)
            .await
    }
}
