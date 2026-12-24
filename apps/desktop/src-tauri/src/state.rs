use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex as StdMutex};

use klok_application::ports::{AudioOutput, Clock, SchedulerPort, SettingsRepository};
use klok_application::{AlarmAudioService, AppError, AudioEngine, ReconcileAlarms, RingOccurrence};
use klok_domain::Stopwatch;
use klok_infrastructure::{
    RodioAudioOutput, SqliteAlarmRepository, SqliteBackupRepository, SqliteDatabase,
    SqliteMediaRepository, SqliteOccurrenceRepository, SqlitePlaylistRepository,
    SqliteSettingsRepository, SqliteTimerRepository, SystemMonotonicClock,
};
use klok_platform::{ProcessScheduler, SchedulerRuntime};
use tokio::sync::Mutex;

/// Shared application state managed by Tauri.
pub struct AppState {
    pub clock: Arc<dyn Clock>,
    pub data_dir: PathBuf,
    pub database: SqliteDatabase,
    pub alarms: Arc<SqliteAlarmRepository>,
    pub occurrences: Arc<SqliteOccurrenceRepository>,
    pub settings: Arc<SqliteSettingsRepository>,
    pub media: Arc<SqliteMediaRepository>,
    pub playlists: Arc<SqlitePlaylistRepository>,
    pub timers: Arc<SqliteTimerRepository>,
    pub backup: Arc<SqliteBackupRepository>,
    pub monotonic_clock: Arc<SystemMonotonicClock>,
    pub stopwatch: StdMutex<Stopwatch>,
    pub audio_engine: Arc<AudioEngine>,
    pub audio_service: AlarmAudioService,
    pub scheduler: Arc<dyn SchedulerPort>,
    pub process_fallback: Option<Arc<ProcessScheduler>>,
    pub reconcile: Arc<ReconcileAlarms>,
    pub ring: Arc<RingOccurrence>,
    /// Serializes reconcile, ring and alarm mutation operations so persisted
    /// occurrences and scheduler registrations never race.
    pub operation_lock: Mutex<()>,
    /// Serializes timer persistence, completion detection and alert audio.
    pub timer_lock: Mutex<()>,
    pub close_to_tray: AtomicBool,
}

impl AppState {
    pub async fn open(
        clock: Arc<dyn Clock>,
        data_dir: &Path,
        executable: &Path,
    ) -> Result<Self, AppError> {
        std::fs::create_dir_all(data_dir).map_err(|error| {
            AppError::Storage(format!(
                "failed to create data directory {}: {error}",
                data_dir.display()
            ))
        })?;
        let database = SqliteDatabase::open(Self::database_path(data_dir)).await?;
        let alarms = Arc::new(SqliteAlarmRepository::from_database(&database));
        let occurrences = Arc::new(SqliteOccurrenceRepository::from_database(
            &database,
            clock.clone(),
        ));
        let settings = Arc::new(SqliteSettingsRepository::from_database(&database));
        let media = Arc::new(SqliteMediaRepository::from_database(&database));
        let playlists = Arc::new(SqlitePlaylistRepository::from_database(&database));
        let timers = Arc::new(SqliteTimerRepository::from_database(&database));
        let backup = Arc::new(SqliteBackupRepository::from_database(&database));

        let output: Arc<dyn AudioOutput> = Arc::new(RodioAudioOutput::new());
        let audio_engine = Arc::new(AudioEngine::new(output));
        let audio_service = AlarmAudioService::new(audio_engine.clone(), media.clone());

        let SchedulerRuntime {
            scheduler,
            process_fallback,
        } = klok_platform::create_scheduler(executable);

        let reconcile = Arc::new(ReconcileAlarms::new(
            clock.clone(),
            alarms.clone(),
            occurrences.clone(),
            scheduler.clone(),
        ));
        let ring = Arc::new(RingOccurrence::new(
            clock.clone(),
            alarms.clone(),
            occurrences.clone(),
            audio_service.clone(),
        ));

        let close_to_tray = settings
            .get("behavior.closeToTray")
            .await
            .ok()
            .flatten()
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let master_volume = settings
            .get("audio.masterVolume")
            .await
            .ok()
            .flatten()
            .and_then(|value| value.as_f64())
            .map(|value| value as f32)
            .filter(|value| (0.0..=1.0).contains(value))
            .unwrap_or(1.0);
        audio_engine
            .set_master_volume(master_volume)
            .await
            .map_err(|error| AppError::Storage(error.to_string()))?;

        Ok(Self {
            clock,
            data_dir: data_dir.to_path_buf(),
            database,
            alarms,
            occurrences,
            settings,
            media,
            playlists,
            timers,
            backup,
            monotonic_clock: Arc::new(SystemMonotonicClock::new()),
            stopwatch: StdMutex::new(Stopwatch::new()),
            audio_engine,
            audio_service,
            scheduler,
            process_fallback,
            reconcile,
            ring,
            operation_lock: Mutex::new(()),
            timer_lock: Mutex::new(()),
            close_to_tray: AtomicBool::new(close_to_tray),
        })
    }

    pub fn database_path(data_dir: &Path) -> PathBuf {
        data_dir.join("klok.sqlite3")
    }
}

/// Resolves the same per-user data directory used by the Tauri shell without
/// requiring a running app instance. Used by the headless `--ring` path.
pub fn default_data_dir() -> PathBuf {
    let identifier = "com.klok.desktop";
    if cfg!(target_os = "windows") {
        if let Some(base) = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))
        {
            return PathBuf::from(base).join(identifier);
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(identifier);
        }
    } else {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            let path = PathBuf::from(xdg);
            if path.is_absolute() {
                return path.join(identifier);
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join(identifier);
        }
    }
    std::env::temp_dir().join(identifier)
}
