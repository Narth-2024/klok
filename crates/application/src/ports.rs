use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, Utc};
use klok_domain::{
    Alarm, AlarmId, AlarmOccurrence, DurationMs, MediaAvailability, MediaFile, MediaId,
    MediaMetadata, OccurrenceId, Playlist, PlaylistId, ScanJobId, TimerId, TimerState,
};
use serde_json::Value;

use crate::AppError;
use crate::backup::BackupContent;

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

/// Port for registering and cancelling future occurrences in an external
/// scheduler (operating-system scheduler or in-process fallback).
///
/// The port only stores schedules; it never mutates occurrence state. Callers
/// must persist occurrences before calling [`Self::schedule`] so a crash can
/// always be recovered by reconciliation.
pub trait SchedulerPort: Send + Sync {
    /// Register an occurrence. Implementations must be idempotent by
    /// `occurrence.id()`.
    fn schedule(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError>;

    /// Cancel a previously registered occurrence; absent entries are ignored.
    fn cancel(&self, occurrence_id: OccurrenceId) -> Result<(), AppError>;

    /// IDs currently registered in the scheduler. Used by reconciliation to
    /// remove orphans left behind by crashes or alarm edits. Adapters that
    /// cannot enumerate registrations return an empty list.
    fn list_registered(&self) -> Result<Vec<OccurrenceId>, AppError> {
        Ok(Vec::new())
    }

    /// Which backend is active. Used for explicit reliability reporting in the
    /// UI and logs.
    fn backend(&self) -> crate::scheduler::SchedulerBackend {
        crate::scheduler::SchedulerBackend::ProcessFallback
    }

    /// Capabilities of this backend, including wake limitations.
    fn capabilities(&self) -> crate::scheduler::SchedulerCapabilities {
        crate::scheduler::SchedulerCapabilities {
            backend: self.backend(),
            native: false,
            survives_process_exit: false,
            wake_from_suspend: false,
            detail: "Scheduler em processo; requer o Klok em execução.".to_owned(),
        }
    }
}

/// Port for persisting alarm occurrences before external effects happen.
#[async_trait]
pub trait OccurrenceRepository: Send + Sync {
    async fn get(&self, id: OccurrenceId) -> Result<Option<AlarmOccurrence>, AppError>;

    /// Insert or update an occurrence keyed by its deterministic ID.
    async fn save(&self, occurrence: &AlarmOccurrence) -> Result<(), AppError>;

    /// Occurrences for an alarm ordered by scheduled UTC instant.
    async fn list_by_alarm(&self, alarm_id: AlarmId) -> Result<Vec<AlarmOccurrence>, AppError>;

    /// Occurrences that can still trigger (scheduled, firing or snoozed).
    /// Ordered by scheduled UTC instant.
    async fn list_active(&self) -> Result<Vec<AlarmOccurrence>, AppError>;

    /// Delete an occurrence. Returns whether a row existed.
    async fn delete(&self, id: OccurrenceId) -> Result<bool, AppError>;
}

/// Port for alarm CRUD. Saving an alarm atomically replaces its repeat days.
#[async_trait]
pub trait AlarmRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<Alarm>, AppError>;

    async fn get(&self, id: AlarmId) -> Result<Option<Alarm>, AppError>;

    /// Insert or update an alarm and its repeat days in one transaction.
    async fn save(&self, alarm: &Alarm) -> Result<(), AppError>;

    /// Delete an alarm, cascading repeat days and occurrences.
    async fn delete(&self, id: AlarmId) -> Result<bool, AppError>;
}

/// Port for structured application settings stored as JSON values.
#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Value>, AppError>;

    /// Insert or update a value, recording the provided UTC update instant.
    async fn set(
        &self,
        key: &str,
        value: &Value,
        updated_at: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn delete(&self, key: &str) -> Result<bool, AppError>;

    async fn list(&self) -> Result<BTreeMap<String, Value>, AppError>;
}

/// Persistable state of a timer session.
///
/// The in-process domain `Timer` uses a monotonic clock for edge-case-free
/// countdowns. Persistence stores the remaining time plus wall-clock metadata
/// so a later process can decide whether to resume, complete or tick again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerSnapshot {
    pub id: TimerId,
    pub duration: DurationMs,
    pub state: TimerState,
    pub remaining: DurationMs,
    pub started_at_utc: Option<DateTime<Utc>>,
    pub paused_at_utc: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

/// Port for persisting timer session state.
#[async_trait]
pub trait TimerRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<TimerSnapshot>, AppError>;

    async fn get(&self, id: TimerId) -> Result<Option<TimerSnapshot>, AppError>;

    async fn save(&self, timer: &TimerSnapshot) -> Result<(), AppError>;

    async fn delete(&self, id: TimerId) -> Result<bool, AppError>;
}

/// Output device that can receive an audio stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputDevice {
    /// Stable platform identifier when the backend exposes one.
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Source for one audio playback request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioSource {
    File(PathBuf),
    /// Sound embedded in the binary, used when an alarm source is missing or
    /// cannot be decoded.
    Fallback,
}

/// Parameters for starting one independent audio playback.
///
/// Each playback owns its own volume and fade-in so previews and alarms can be
/// controlled without affecting one another.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioPlayRequest {
    pub source: AudioSource,
    /// Effective linear volume in `0.0..=1.0` (already combined with any
    /// master volume by the caller).
    pub volume: f32,
    pub fade_in_ms: u32,
    pub looped: bool,
}

/// Handle to an active audio playback. Dropping the handle may release the
/// playback; callers must call `stop` to guarantee silence.
pub trait AudioPlaybackHandle: Send + Sync {
    /// Stops this playback without affecting other handles on the same output.
    fn stop(&self);

    /// Changes the volume of this playback only.
    fn set_volume(&self, volume: f32);

    /// Whether the source has finished or was stopped.
    fn is_finished(&self) -> bool;
}

/// Port for audio output devices and file playback.
///
/// Implementations must stream audio without loading whole files into memory
/// and must run blocking device/decoder work off the UI thread. A failure to
/// open a device or decode a file must return a typed [`AppError`].
#[async_trait]
pub trait AudioOutput: Send + Sync {
    /// Lists available output devices. An empty list is valid when the system
    /// has no audio output.
    async fn list_output_devices(&self) -> Result<Vec<AudioOutputDevice>, AppError>;

    /// Starts an independent playback stream and returns its control handle.
    ///
    /// `AudioSource::File` errors must be reported before any handle is
    /// returned; `AudioSource::Fallback` uses the embedded free-of-rights
    /// alarm sound.
    async fn play(
        &self,
        request: AudioPlayRequest,
    ) -> Result<Arc<dyn AudioPlaybackHandle>, AppError>;
}

/// One audio file found by a scanner inside a requested root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredMediaFile {
    /// Path as encountered during traversal (may go through an allowed symlink).
    pub path: PathBuf,
    /// Canonical absolute path used as the unique library key.
    pub canonical_path: PathBuf,
    pub file_size_bytes: u64,
    pub modified_at_utc: Option<DateTime<Utc>>,
}

/// Result of discovering supported audio files under one root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryResult {
    /// Canonicalized root (directory or single file) used for missing-file detection.
    pub canonical_root: PathBuf,
    /// Supported audio files in deterministic order, deduplicated by canonical path.
    pub files: Vec<DiscoveredMediaFile>,
    /// False when a nested directory could not be read. Incomplete roots are
    /// not used for missing-file detection to avoid false positives.
    pub complete: bool,
}

/// Metadata, duration, fingerprint and filesystem snapshot produced by probing
/// a single audio file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedMedia {
    pub canonical_path: PathBuf,
    pub metadata: MediaMetadata,
    pub fingerprint: String,
    pub file_size_bytes: u64,
    pub modified_at_utc: Option<DateTime<Utc>>,
}

/// Port for enumerating and probing local audio files. Implementations must not
/// move, rename or delete files. Work that can be slow must run off the UI
/// thread (the infrastructure adapter uses `spawn_blocking`).
#[async_trait]
pub trait MediaScanner: Send + Sync {
    /// Discover supported audio files under `root`. Symlinked directories are
    /// only followed recursively when `follow_symlinks` is true.
    async fn discover(
        &self,
        root: &Path,
        follow_symlinks: bool,
    ) -> Result<DiscoveryResult, AppError>;

    /// Normalize `path`, read metadata/duration and compute a content fingerprint.
    async fn probe(&self, path: &Path) -> Result<ProbedMedia, AppError>;

    /// Check whether an indexed path currently exists and is readable.
    async fn check_availability(&self, path: &Path) -> MediaAvailability;
}

/// Port for media library CRUD and search. Deleting a media row removes only
/// Klok's reference; original files are never touched.
#[async_trait]
pub trait MediaRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<MediaFile>, AppError>;

    async fn get(&self, id: MediaId) -> Result<Option<MediaFile>, AppError>;

    async fn get_by_canonical_path(
        &self,
        canonical_path: &str,
    ) -> Result<Option<MediaFile>, AppError>;

    /// Insert or update a media reference. Canonical paths are unique.
    async fn save(&self, media: &MediaFile) -> Result<(), AppError>;

    /// Delete only the library reference; the original audio file is untouched.
    async fn delete(&self, id: MediaId) -> Result<bool, AppError>;

    /// Case-insensitive search over title, artist, album and path. Empty query
    /// returns the whole library.
    async fn search(&self, query: &str) -> Result<Vec<MediaFile>, AppError>;
}

/// Port for playlist CRUD. Saving a playlist atomically replaces its ordered
/// items in one transaction.
#[async_trait]
pub trait PlaylistRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<Playlist>, AppError>;

    async fn get(&self, id: PlaylistId) -> Result<Option<Playlist>, AppError>;

    async fn save(&self, playlist: &Playlist) -> Result<(), AppError>;

    /// Delete only the playlist metadata; media references stay in the library.
    async fn delete(&self, id: PlaylistId) -> Result<bool, AppError>;
}

/// Phase of a media scan job reported through [`ScanProgress`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPhase {
    Discovering,
    Probing,
    Completed,
}

/// Progress snapshot for one scan/import job. Callers correlate events by
/// `job_id` and can forward them to the UI without blocking the scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanProgress {
    pub job_id: ScanJobId,
    pub phase: ScanPhase,
    pub roots_total: usize,
    pub roots_completed: usize,
    /// Known after discovery; `None` while still enumerating roots.
    pub total_files: Option<usize>,
    pub processed_files: usize,
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub current_path: Option<String>,
}

/// Request to import/refresh files or directories into the media library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRequest {
    pub job_id: ScanJobId,
    pub roots: Vec<PathBuf>,
    /// Recursively follow symlinked directories/files. Defaults to false.
    pub follow_symlinks: bool,
}

/// Callback invoked synchronously for each progress event of a scan job.
pub type ScanProgressCallback = Arc<dyn Fn(ScanProgress) + Send + Sync>;

/// Result summary of a media scan job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanSummary {
    pub job_id: ScanJobId,
    pub roots_scanned: usize,
    pub discovered: usize,
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub marked_missing: usize,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
}

/// Result summary of an availability refresh pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AvailabilityReport {
    pub checked: usize,
    pub available: usize,
    pub missing: usize,
    pub unreadable: usize,
    pub changed: usize,
}

/// Port for atomically replacing all backed-up entities during an import.
///
/// Implementations must validate nothing (the application layer already did)
/// and apply the whole replacement in one transaction so a failed import never
/// leaves the database partially overwritten.
#[async_trait]
pub trait BackupRepository: Send + Sync {
    async fn replace_all(&self, content: &BackupContent) -> Result<(), AppError>;
}
