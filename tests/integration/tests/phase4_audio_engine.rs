use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{FixedOffset, TimeZone, Utc};
use klok_application::ports::{
    AudioOutput, AudioOutputDevice, AudioSource, Clock, MediaRepository, MediaScanner, ScanRequest,
};
use klok_application::testing::{FakeAudioFailure, FakeAudioOutput, FakeClock};
use klok_application::{
    AlarmAudioRequest, AlarmAudioService, AlarmStartStatus, AlarmStopStatus, AppError, AudioEngine,
    FallbackReason, PreviewMedia, ScanMediaLibrary,
};
use klok_domain::{
    Alarm, AlarmId, LocalTime, MediaAvailability, MediaId, OccurrenceId, Recurrence, ScanJobId,
};
use klok_infrastructure::{
    FileSystemMediaScanner, RodioAudioOutput, SUPPORTED_AUDIO_FORMATS, SqliteDatabase,
    SqliteMediaRepository, probe_audio_file,
};
use tempfile::tempdir;

fn occurrence(seed: u128) -> OccurrenceId {
    OccurrenceId::from_uuid(uuid::Uuid::from_u128(seed))
}

fn wav_bytes(seconds: f32) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 8_000;
    let samples = (SAMPLE_RATE as f32 * seconds) as u32;
    let mut data = Vec::with_capacity(samples as usize * 2);
    for index in 0..samples {
        let value = ((index as f32 * 0.02).sin() * 4_000.0) as i16;
        data.extend_from_slice(&value.to_le_bytes());
    }
    let data_len = u32::try_from(data.len()).unwrap();
    let mut bytes = Vec::with_capacity(44 + data.len());
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.extend_from_slice(&data);
    bytes
}

fn write_wav(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, wav_bytes(0.25)).unwrap();
}

fn last_handle(output: &FakeAudioOutput) -> u64 {
    output
        .successful_requests()
        .last()
        .and_then(|record| record.handle_id)
        .expect("expected a successful playback")
}

fn assert_approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "expected {expected}, got {actual}"
    );
}

#[tokio::test]
async fn preview_stop_volume_fade_and_master_are_independent_from_active_alarm() {
    let output = Arc::new(FakeAudioOutput::new());
    let engine = Arc::new(AudioEngine::new(output.clone()));
    let preview_path = PathBuf::from("/music/preview.wav");
    let alarm_path = PathBuf::from("/music/alarm.wav");
    let alarm_id = occurrence(1);

    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: alarm_id,
            source: Some(alarm_path.clone()),
            volume: 0.4,
            fade_in_ms: 125,
        })
        .await
        .unwrap();
    assert_eq!(started.status, AlarmStartStatus::Started);
    let alarm = started.snapshot.active_alarm.as_ref().unwrap();
    assert_eq!(alarm.occurrence_id, alarm_id);
    assert_eq!(alarm.source.as_deref(), Some(alarm_path.as_path()));
    assert_eq!(alarm.fade_in_ms, 125);
    assert!(!alarm.using_fallback);
    assert_eq!(alarm.fallback_reason, None);
    let alarm_handle = last_handle(&output);
    assert_eq!(output.handle_volume(alarm_handle), Some(0.4));

    let alarm_request = output.successful_requests().pop().unwrap();
    assert_eq!(alarm_request.source, AudioSource::File(alarm_path.clone()));
    assert!(alarm_request.looped);
    assert_eq!(alarm_request.fade_in_ms, 125);
    assert_approx(alarm_request.volume, 0.4);

    // Preview is a separate handle with its own single-shot, fade-in config.
    let previewed = engine.play_preview(&preview_path, 0.8, 50).await.unwrap();
    assert_eq!(previewed.preview.as_ref().unwrap().path, preview_path);
    assert_eq!(previewed.preview.as_ref().unwrap().fade_in_ms, 50);
    assert_eq!(
        previewed.active_alarm.as_ref().unwrap().occurrence_id,
        alarm_id
    );
    let preview_request = output
        .successful_requests()
        .into_iter()
        .find(|record| record.source == AudioSource::File(preview_path.clone()))
        .unwrap();
    assert!(!preview_request.looped);
    assert_eq!(preview_request.fade_in_ms, 50);
    assert_approx(preview_request.volume, 0.8);
    let preview_handle = preview_request.handle_id.unwrap();
    assert_eq!(output.handle_volume(preview_handle), Some(0.8));

    // Volume changes are per-session; master volume scales both.
    let state = engine.set_preview_volume(0.6).await.unwrap();
    assert_approx(state.preview.as_ref().unwrap().volume, 0.6);
    assert_approx(output.handle_volume(preview_handle).unwrap(), 0.6);
    assert_approx(output.handle_volume(alarm_handle).unwrap(), 0.4);

    let state = engine.set_master_volume(0.5).await.unwrap();
    assert_approx(state.master_volume, 0.5);
    assert_approx(output.handle_volume(preview_handle).unwrap(), 0.3);
    assert_approx(output.handle_volume(alarm_handle).unwrap(), 0.2);

    assert!(engine.set_alarm_volume(alarm_id, 0.25).await.unwrap());
    assert!(!engine.set_alarm_volume(occurrence(99), 0.25).await.unwrap());
    assert_approx(output.handle_volume(alarm_handle).unwrap(), 0.125);
    assert!(!engine.set_alarm_volume(alarm_id, 1.5).await.is_ok());

    // Stopping the preview does not silence the alarm.
    let state = engine.stop_preview().await;
    assert!(state.preview.is_none());
    assert!(output.handle_stopped(preview_handle).unwrap());
    assert!(!output.handle_stopped(alarm_handle).unwrap());
    assert_eq!(state.active_alarm.as_ref().unwrap().occurrence_id, alarm_id);
    assert!(output.handle_volume(alarm_handle).is_some());

    // A failed preview leaves the previous preview and alarm untouched.
    engine.play_preview(&preview_path, 0.5, 0).await.unwrap();
    let second_preview_handle = last_handle(&output);
    output.fail_next_file([FakeAudioFailure::PathNotFound]);
    let error = engine
        .play_preview(Path::new("/music/missing.wav"), 0.5, 0)
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::PathNotFound(_)), "got {error:?}");
    let state = engine.snapshot().await;
    assert_eq!(
        state.preview.as_ref().unwrap().path,
        PathBuf::from("/music/preview.wav")
    );
    assert!(!output.handle_stopped(second_preview_handle).unwrap());
    assert_eq!(state.active_alarm.as_ref().unwrap().occurrence_id, alarm_id);

    // A playback handle that finishes naturally is cleared from the snapshot.
    output.finish_handle(second_preview_handle);
    assert!(engine.snapshot().await.preview.is_none());

    // Starting a new preview replaces and stops the old one. Stopping the
    // alarm then leaves the preview playing.
    engine.play_preview(&preview_path, 0.5, 0).await.unwrap();
    let old_preview = last_handle(&output);
    engine.play_preview(&preview_path, 0.5, 0).await.unwrap();
    let active_preview = last_handle(&output);
    assert!(output.handle_stopped(old_preview).unwrap());
    assert!(!output.handle_stopped(active_preview).unwrap());

    let stop = engine.stop_alarm(alarm_id).await.unwrap();
    assert!(matches!(
        stop.status,
        AlarmStopStatus::StoppedActive { started_next: None }
    ));
    assert!(stop.snapshot.active_alarm.is_none());
    assert!(stop.snapshot.preview.is_some());
    assert!(output.handle_stopped(alarm_handle).unwrap());
    assert!(!output.handle_stopped(active_preview).unwrap());
    assert!(!output.handle_stopped(second_preview_handle).unwrap());
}

#[tokio::test]
async fn simultaneous_alarms_queue_in_order_and_promote_on_stop() {
    let output = Arc::new(FakeAudioOutput::new());
    let engine = Arc::new(AudioEngine::new(output.clone()));
    let first = occurrence(10);
    let second = occurrence(20);
    let third = occurrence(30);
    let path_a = PathBuf::from("/music/a.wav");
    let path_b = PathBuf::from("/music/b.wav");
    let path_c = PathBuf::from("/music/c.wav");

    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: first,
            source: Some(path_a.clone()),
            volume: 0.3,
            fade_in_ms: 100,
        })
        .await
        .unwrap();
    assert_eq!(started.status, AlarmStartStatus::Started);

    let queued = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: second,
            source: Some(path_b.clone()),
            volume: 0.6,
            fade_in_ms: 200,
        })
        .await
        .unwrap();
    assert_eq!(queued.status, AlarmStartStatus::Queued);
    assert_eq!(queued.snapshot.queued_alarms, vec![second]);

    let queued = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: third,
            source: Some(path_c.clone()),
            volume: 0.7,
            fade_in_ms: 300,
        })
        .await
        .unwrap();
    assert_eq!(queued.status, AlarmStartStatus::Queued);
    assert_eq!(queued.snapshot.queued_alarms, vec![second, third]);

    // Duplicate requests are idempotent and do not start extra streams.
    let duplicate = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: first,
            source: Some(path_a.clone()),
            volume: 0.9,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    assert_eq!(duplicate.status, AlarmStartStatus::AlreadyActive);
    let duplicate = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: second,
            source: Some(path_b.clone()),
            volume: 0.9,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    assert_eq!(duplicate.status, AlarmStartStatus::AlreadyQueued);
    assert_eq!(output.successful_requests().len(), 1);

    // Changing the volume of a queued alarm applies when it is promoted.
    assert!(engine.set_alarm_volume(second, 0.25).await.unwrap());
    assert!(engine.set_alarm_volume(third, 0.15).await.unwrap());

    // Removing a queued occurrence leaves the active alarm untouched.
    let removed = engine.stop_alarm(third).await.unwrap();
    assert_eq!(removed.status, AlarmStopStatus::RemovedFromQueue);
    assert_eq!(removed.snapshot.queued_alarms, vec![second]);
    assert_eq!(
        removed
            .snapshot
            .active_alarm
            .as_ref()
            .unwrap()
            .occurrence_id,
        first
    );
    assert_eq!(output.successful_requests().len(), 1);

    // Stopping the active alarm promotes the next queued alarm with its own
    // source, volume and fade-in.
    let first_handle = last_handle(&output);
    let stopped = engine.stop_alarm(first).await.unwrap();
    assert_eq!(
        stopped.status,
        AlarmStopStatus::StoppedActive {
            started_next: Some(second)
        }
    );
    assert!(output.handle_stopped(first_handle).unwrap());
    assert!(stopped.snapshot.queued_alarms.is_empty());
    let active = stopped.snapshot.active_alarm.as_ref().unwrap();
    assert_eq!(active.occurrence_id, second);
    assert_eq!(active.source.as_deref(), Some(path_b.as_path()));
    assert_approx(active.volume, 0.25);
    assert_eq!(active.fade_in_ms, 200);
    let second_request = output.successful_requests().pop().unwrap();
    assert_eq!(second_request.source, AudioSource::File(path_b));
    assert_approx(second_request.volume, 0.25);
    assert_eq!(second_request.fade_in_ms, 200);
    assert!(second_request.looped);

    // Stopping an unknown occurrence is reported without changing state.
    let not_found = engine.stop_alarm(occurrence(404)).await.unwrap();
    assert_eq!(not_found.status, AlarmStopStatus::NotFound);
    assert_eq!(
        not_found
            .snapshot
            .active_alarm
            .as_ref()
            .unwrap()
            .occurrence_id,
        second
    );

    // stop_all_alarms clears both active and queued sessions.
    engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: third,
            source: None,
            volume: 0.5,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    let second_handle = last_handle(&output);
    let state = engine.stop_all_alarms().await;
    assert!(state.active_alarm.is_none());
    assert!(state.queued_alarms.is_empty());
    assert!(output.handle_stopped(second_handle).unwrap());
}

#[tokio::test]
async fn missing_and_invalid_alarm_sources_use_fallback_with_warnings() {
    let output = Arc::new(FakeAudioOutput::new());
    let engine = Arc::new(AudioEngine::new(output.clone()));
    let source = PathBuf::from("/music/gone.wav");

    // Missing file: file attempt fails, fallback starts with the same fade and
    // volume and the snapshot communicates the warning.
    output.fail_next_file([FakeAudioFailure::PathNotFound]);
    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(1),
            source: Some(source.clone()),
            volume: 0.5,
            fade_in_ms: 300,
        })
        .await
        .unwrap();
    let active = started.snapshot.active_alarm.as_ref().unwrap();
    assert!(active.using_fallback);
    assert_eq!(active.fallback_reason, Some(FallbackReason::MissingSource));
    assert_eq!(active.source.as_deref(), Some(source.as_path()));
    let requests = output.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].handle_id.is_none());
    assert_eq!(requests[1].source, AudioSource::Fallback);
    assert!(requests[1].looped);
    assert_eq!(requests[1].fade_in_ms, 300);
    assert_approx(requests[1].volume, 0.5);

    // Corrupt/unsupported file: fallback is marked as an invalid source.
    engine.stop_all_alarms().await;
    output.fail_next_file([FakeAudioFailure::Decoder]);
    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(2),
            source: Some(source.clone()),
            volume: 0.4,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    let active = started.snapshot.active_alarm.as_ref().unwrap();
    assert!(active.using_fallback);
    assert_eq!(active.fallback_reason, Some(FallbackReason::InvalidSource));

    engine.stop_all_alarms().await;
    output.fail_next_file([FakeAudioFailure::PermissionDenied]);
    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(3),
            source: Some(source.clone()),
            volume: 0.4,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    assert_eq!(
        started
            .snapshot
            .active_alarm
            .as_ref()
            .unwrap()
            .fallback_reason,
        Some(FallbackReason::MissingSource)
    );

    engine.stop_all_alarms().await;
    output.fail_next_file([FakeAudioFailure::UnsupportedFormat]);
    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(4),
            source: Some(source),
            volume: 0.4,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    assert_eq!(
        started
            .snapshot
            .active_alarm
            .as_ref()
            .unwrap()
            .fallback_reason,
        Some(FallbackReason::InvalidSource)
    );

    // No source configured: fallback starts directly without a file attempt.
    engine.stop_all_alarms().await;
    let before = output.requests().len();
    let started = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(5),
            source: None,
            volume: 0.2,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    let active = started.snapshot.active_alarm.as_ref().unwrap();
    assert!(active.using_fallback);
    assert_eq!(active.source, None);
    assert_eq!(active.fallback_reason, Some(FallbackReason::MissingSource));
    let requests = output.requests();
    assert_eq!(requests.len(), before + 1);
    assert_eq!(requests.last().unwrap().source, AudioSource::Fallback);
}

#[tokio::test]
async fn device_and_fallback_failures_are_typed_and_leave_engine_recoverable() {
    let output = Arc::new(FakeAudioOutput::new());
    let engine = Arc::new(AudioEngine::new(output.clone()));

    // Device failure when trying a file must not silently fall back.
    output.fail_next_file([FakeAudioFailure::DeviceUnavailable]);
    let error = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(1),
            source: Some(PathBuf::from("/music/a.wav")),
            volume: 0.5,
            fade_in_ms: 0,
        })
        .await
        .unwrap_err();
    assert!(
        matches!(error, AppError::AudioDeviceUnavailable(_)),
        "got {error:?}"
    );
    let snapshot = engine.snapshot().await;
    assert!(snapshot.active_alarm.is_none());
    assert!(snapshot.queued_alarms.is_empty());
    assert_eq!(output.requests().len(), 1);

    // Failure of the fallback itself is propagated and does not leave a ghost
    // active alarm.
    output.fail_next_file([FakeAudioFailure::PathNotFound]);
    output.fail_next_fallback([FakeAudioFailure::DeviceUnavailable]);
    let error = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(2),
            source: Some(PathBuf::from("/music/gone.wav")),
            volume: 0.5,
            fade_in_ms: 0,
        })
        .await
        .unwrap_err();
    assert!(
        matches!(error, AppError::AudioDeviceUnavailable(_)),
        "got {error:?}"
    );
    assert!(engine.snapshot().await.active_alarm.is_none());

    // Validation errors happen before touching the output.
    let before = output.requests().len();
    let error = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(3),
            source: None,
            volume: 1.2,
            fade_in_ms: 0,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AppError::Domain(klok_domain::DomainError::InvalidVolume)
    ));
    let error = engine
        .play_preview(Path::new("/music/a.wav"), f32::NAN, 0)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AppError::Domain(klok_domain::DomainError::InvalidVolume)
    ));
    assert_eq!(output.requests().len(), before);

    // A failed promotion keeps the queued alarm and retries on the next call.
    engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(10),
            source: Some(PathBuf::from("/music/a.wav")),
            volume: 0.5,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(11),
            source: Some(PathBuf::from("/music/b.wav")),
            volume: 0.5,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    output.fail_next_file([FakeAudioFailure::DeviceUnavailable]);
    let error = engine.stop_alarm(occurrence(10)).await.unwrap_err();
    assert!(
        matches!(error, AppError::AudioDeviceUnavailable(_)),
        "got {error:?}"
    );
    let snapshot = engine.snapshot().await;
    assert!(snapshot.active_alarm.is_none());
    assert_eq!(snapshot.queued_alarms, vec![occurrence(11)]);

    let retried = engine
        .start_alarm(AlarmAudioRequest {
            occurrence_id: occurrence(11),
            source: Some(PathBuf::from("/music/b.wav")),
            volume: 0.5,
            fade_in_ms: 0,
        })
        .await
        .unwrap();
    assert_eq!(retried.status, AlarmStartStatus::Started);
    assert_eq!(
        retried
            .snapshot
            .active_alarm
            .as_ref()
            .unwrap()
            .occurrence_id,
        occurrence(11)
    );
    assert!(retried.snapshot.queued_alarms.is_empty());

    // Device listing failures and devices are exposed through the engine.
    output.fail_device_enumeration("no backend");
    let error = engine.list_output_devices().await.unwrap_err();
    assert!(
        matches!(error, AppError::AudioDeviceUnavailable(_)),
        "got {error:?}"
    );
    let devices_output = Arc::new(FakeAudioOutput::with_devices(vec![AudioOutputDevice {
        id: "fake:speakers".to_owned(),
        name: "Speakers".to_owned(),
        is_default: true,
    }]));
    let devices_engine = AudioEngine::new(devices_output);
    let devices = devices_engine.list_output_devices().await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Speakers");
}

#[tokio::test]
async fn alarm_and_preview_services_resolve_media_references_and_report_missing_files() {
    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    let track_path = library.join("Wake.wav");
    write_wav(&track_path);

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let scanner: Arc<dyn MediaScanner> = Arc::new(FileSystemMediaScanner::new());
    let clock = Arc::new(FakeClock::new(
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
            .unwrap()
            .with_timezone(&FixedOffset::east_opt(0).unwrap()),
        "UTC",
    ));
    let scan = ScanMediaLibrary::new(media.clone(), scanner.clone(), clock.clone());
    let summary = scan
        .execute(
            ScanRequest {
                job_id: ScanJobId::new(),
                roots: vec![library.clone()],
                follow_symlinks: false,
            },
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
    assert_eq!(summary.imported, 1);
    let track = media.list().await.unwrap().into_iter().next().unwrap();
    let track_id = track.id();

    let mut alarm = Alarm::new(
        AlarmId::new(),
        "Acordar",
        LocalTime::new(7, 30, 0).unwrap(),
        "UTC",
        Recurrence::weekly([klok_domain::Weekday::Wednesday]).unwrap(),
        clock.now_utc(),
    )
    .unwrap();
    alarm.set_volume(0.4, clock.now_utc()).unwrap();
    alarm.set_fade_in_ms(500, clock.now_utc());
    alarm.set_sound(Some(track_id.to_string()), clock.now_utc());

    let output = Arc::new(FakeAudioOutput::new());
    let engine = Arc::new(AudioEngine::new(output.clone()));
    let alarm_service = AlarmAudioService::new(engine.clone(), media.clone());

    let started = alarm_service
        .start_for_alarm(occurrence(1), &alarm)
        .await
        .unwrap();
    assert_eq!(started.status, AlarmStartStatus::Started);
    let active = started.snapshot.active_alarm.as_ref().unwrap();
    assert!(!active.using_fallback);
    assert_eq!(
        active.source.as_deref(),
        Some(track.canonical_path().as_ref())
    );
    assert_approx(active.volume, 0.4);
    assert_eq!(active.fade_in_ms, 500);
    let request = output.successful_requests().pop().unwrap();
    assert_eq!(
        request.source,
        AudioSource::File(PathBuf::from(track.canonical_path()))
    );
    assert_approx(request.volume, 0.4);
    assert_eq!(request.fade_in_ms, 500);
    assert!(request.looped);

    // PreviewMedia plays the same library entry without changing alarm config.
    let preview = PreviewMedia::new(engine.clone(), media.clone());
    let preview_state = preview.execute(track_id, 0.7, 25).await.unwrap();
    assert_eq!(
        preview_state.preview.as_ref().unwrap().path,
        PathBuf::from(track.canonical_path())
    );
    assert_eq!(
        preview_state.active_alarm.as_ref().unwrap().occurrence_id,
        occurrence(1)
    );
    let preview_request = output.successful_requests().pop().unwrap();
    assert_eq!(
        preview_request.source,
        AudioSource::File(PathBuf::from(track.canonical_path()))
    );
    assert!(!preview_request.looped);
    assert_approx(preview_request.volume, 0.7);
    assert_eq!(preview_request.fade_in_ms, 25);
    let expected_sound_id = track_id.to_string();
    assert_eq!(alarm.sound_id(), Some(expected_sound_id.as_str()));

    // Removing the file and rescanning marks the reference missing. The alarm
    // now falls back with a warning instead of failing; preview reports the
    // real missing-file error.
    fs::remove_file(&track_path).unwrap();
    scan.execute(
        ScanRequest {
            job_id: ScanJobId::new(),
            roots: vec![library.clone()],
            follow_symlinks: false,
        },
        Arc::new(|_| {}),
    )
    .await
    .unwrap();
    let missing = media.get(track_id).await.unwrap().unwrap();
    assert_eq!(missing.availability(), MediaAvailability::Missing);

    engine.stop_all_alarms().await;
    let fallback = alarm_service
        .start_for_alarm(occurrence(2), &alarm)
        .await
        .unwrap();
    let active = fallback.snapshot.active_alarm.as_ref().unwrap();
    assert!(active.using_fallback);
    assert_eq!(active.fallback_reason, Some(FallbackReason::MissingSource));
    assert_eq!(active.source, None);

    let error = preview.execute(track_id, 0.7, 0).await.unwrap_err();
    assert!(matches!(error, AppError::PathNotFound(_)), "got {error:?}");
    let error = preview.execute(MediaId::new(), 0.7, 0).await.unwrap_err();
    assert!(matches!(error, AppError::MediaNotFound(_)), "got {error:?}");

    // Invalid or unknown sound references are treated as no source in the
    // alarm path (fallback + warning).
    engine.stop_all_alarms().await;
    let mut broken_alarm = alarm.clone();
    broken_alarm.set_sound(Some("not-a-media-id".to_owned()), clock.now_utc());
    let fallback = alarm_service
        .start_for_alarm(occurrence(3), &broken_alarm)
        .await
        .unwrap();
    assert_eq!(
        fallback
            .snapshot
            .active_alarm
            .as_ref()
            .unwrap()
            .fallback_reason,
        Some(FallbackReason::MissingSource)
    );
    engine.stop_all_alarms().await;
}

#[tokio::test]
async fn rodio_decoder_confirms_wav_mp3_flac_ogg_and_embedded_fallback() {
    assert_eq!(SUPPORTED_AUDIO_FORMATS, &["wav", "mp3", "flac", "ogg"]);
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/audio");
    for extension in SUPPORTED_AUDIO_FORMATS {
        let path = fixtures.join(format!("tone.{extension}"));
        let info = probe_audio_file(&path)
            .unwrap_or_else(|error| panic!("failed to decode {}: {error:?}", path.display()));
        assert_eq!(info.channels, 1, "{extension}");
        assert_eq!(info.sample_rate, 22_050, "{extension}");
        assert!(
            info.total_duration_ms.is_some_and(|ms| ms >= 200),
            "{extension}: {info:?}"
        );
    }

    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/infrastructure/assets/fallback-alarm.wav");
    let info = probe_audio_file(&fallback).unwrap();
    assert_eq!(info.channels, 1);
    assert_eq!(info.sample_rate, 22_050);
    assert!(info.total_duration_ms.is_some_and(|ms| ms >= 1_500));

    // Corrupt, missing and non-file paths return typed errors.
    let directory = tempdir().unwrap();
    let corrupt = directory.path().join("corrupt.wav");
    fs::write(&corrupt, b"this is not a wave file").unwrap();
    let error = probe_audio_file(&corrupt).unwrap_err();
    assert!(matches!(error, AppError::AudioDecoder(_)), "got {error:?}");

    let missing = directory.path().join("missing.wav");
    let error = probe_audio_file(&missing).unwrap_err();
    assert!(matches!(error, AppError::PathNotFound(_)), "got {error:?}");

    let error = probe_audio_file(directory.path()).unwrap_err();
    assert!(
        matches!(error, AppError::UnsupportedMediaFormat(_)),
        "got {error:?}"
    );
}

#[tokio::test]
async fn rodio_adapter_reports_decoder_and_missing_file_errors_without_a_device() {
    let output = RodioAudioOutput::new();
    let directory = tempdir().unwrap();

    let missing = directory.path().join("missing.mp3");
    let error = output
        .play(klok_application::ports::AudioPlayRequest {
            source: AudioSource::File(missing),
            volume: 0.5,
            fade_in_ms: 0,
            looped: false,
        })
        .await
        .err()
        .expect("missing file should fail");
    assert!(matches!(error, AppError::PathNotFound(_)), "got {error:?}");

    let corrupt = directory.path().join("corrupt.flac");
    fs::write(&corrupt, b"not a flac stream").unwrap();
    let error = output
        .play(klok_application::ports::AudioPlayRequest {
            source: AudioSource::File(corrupt),
            volume: 0.5,
            fade_in_ms: 0,
            looped: true,
        })
        .await
        .err()
        .expect("corrupt file should fail");
    assert!(matches!(error, AppError::AudioDecoder(_)), "got {error:?}");

    let error = output
        .play(klok_application::ports::AudioPlayRequest {
            source: AudioSource::Fallback,
            volume: 1.5,
            fade_in_ms: 0,
            looped: true,
        })
        .await
        .err()
        .expect("invalid volume should fail");
    assert!(matches!(
        error,
        AppError::Domain(klok_domain::DomainError::InvalidVolume)
    ));
}
