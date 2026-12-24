use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use klok_application::ports::{
    AlarmRepository, BackupRepository, MediaRepository, PlaylistRepository, SettingsRepository,
};
use klok_application::testing::{FakeClock, FakeScheduler};
use klok_application::{BackupService, ReconcileAlarms};
use klok_domain::{
    Alarm, AlarmId, DurationMs, LocalTime, MediaFile, MediaId, MediaMetadata, Playlist, PlaylistId,
    Recurrence, Weekday,
};
use klok_infrastructure::{
    SqliteAlarmRepository, SqliteBackupRepository, SqliteDatabase, SqliteMediaRepository,
    SqliteOccurrenceRepository, SqlitePlaylistRepository, SqliteSettingsRepository,
};
use serde_json::json;

type JsonMutation = Box<dyn Fn(&mut serde_json::Value)>;

fn utc_2026_12_23_12() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
}

fn fake_clock() -> Arc<FakeClock> {
    let utc = utc_2026_12_23_12();
    Arc::new(FakeClock::new(
        utc,
        utc.with_timezone(&FixedOffset::east_opt(-3 * 3_600).unwrap()),
        "America/Sao_Paulo",
    ))
}

fn service(db: &SqliteDatabase) -> BackupService {
    BackupService::new(
        Arc::new(SqliteAlarmRepository::from_database(db)),
        Arc::new(SqliteMediaRepository::from_database(db)),
        Arc::new(SqlitePlaylistRepository::from_database(db)),
        Arc::new(SqliteSettingsRepository::from_database(db)),
        Arc::new(SqliteBackupRepository::from_database(db)),
    )
}

fn sample_media(id: MediaId, path: &str, title: &str) -> MediaFile {
    MediaFile::new(
        id,
        path,
        path,
        MediaMetadata {
            title: Some(title.to_owned()),
            artist: Some("Klok".to_owned()),
            album: Some("Sons".to_owned()),
            duration: Some(DurationMs::from_millis(65_000)),
            format: Some("wav".to_owned()),
        },
        Some("sha256:abc123".to_owned()),
        Some(4_096),
        Some(utc_2026_12_23_12()),
        utc_2026_12_23_12(),
    )
    .unwrap()
}

fn sample_alarm(id: AlarmId, title: &str, sound_id: Option<String>) -> Alarm {
    let mut alarm = Alarm::new(
        id,
        title,
        LocalTime::new(7, 0, 0).unwrap(),
        "America/Sao_Paulo",
        Recurrence::weekly([Weekday::Monday, Weekday::Friday]).unwrap(),
        utc_2026_12_23_12(),
    )
    .unwrap();
    alarm.set_volume(0.6, utc_2026_12_23_12()).unwrap();
    alarm.set_fade_in_ms(750, utc_2026_12_23_12());
    alarm.set_snooze_minutes(12, utc_2026_12_23_12());
    alarm.set_sound(sound_id, utc_2026_12_23_12());
    alarm
}

#[tokio::test]
async fn export_import_round_trip_replaces_data_and_reconciles() {
    let source = SqliteDatabase::open_in_memory().await.unwrap();
    let media_id = MediaId::new();
    let media = sample_media(media_id, "/music/bell.wav", "Bell");
    let alarm_id = AlarmId::new();
    let alarm = sample_alarm(alarm_id, "  Acordar  ", Some(media_id.to_string()));
    let once_id = AlarmId::new();
    let mut once = Alarm::new(
        once_id,
        "Consulta",
        LocalTime::new(14, 30, 0).unwrap(),
        "UTC",
        Recurrence::once(chrono::NaiveDate::from_ymd_opt(2027, 1, 5).unwrap()),
        utc_2026_12_23_12(),
    )
    .unwrap();
    once.set_enabled(false, utc_2026_12_23_12());

    let playlist_id = PlaylistId::new();
    let mut playlist = Playlist::new(playlist_id, "Foco", utc_2026_12_23_12()).unwrap();
    playlist.add_item(media_id, utc_2026_12_23_12()).unwrap();

    let source_service = service(&source);
    let source_alarms = SqliteAlarmRepository::from_database(&source);
    let source_media = SqliteMediaRepository::from_database(&source);
    let source_playlists = SqlitePlaylistRepository::from_database(&source);
    let source_settings = SqliteSettingsRepository::from_database(&source);
    source_media.save(&media).await.unwrap();
    source_alarms.save(&alarm).await.unwrap();
    source_alarms.save(&once).await.unwrap();
    source_playlists.save(&playlist).await.unwrap();
    source_settings
        .set("clock.use24Hour", &json!(false), utc_2026_12_23_12())
        .await
        .unwrap();
    source_settings
        .set("audio.masterVolume", &json!(0.4), utc_2026_12_23_12())
        .await
        .unwrap();
    // Unknown legacy keys are ignored by export so the file remains importable.
    source_settings
        .set("legacy.unknown", &json!("x"), utc_2026_12_23_12())
        .await
        .unwrap();

    let document = source_service
        .export(utc_2026_12_23_12(), "1.0.0")
        .await
        .unwrap();
    assert_eq!(document.format, "klok-backup");
    assert_eq!(document.version, 1);
    assert_eq!(document.alarms.len(), 2);
    assert_eq!(document.media.len(), 1);
    assert_eq!(document.playlists.len(), 1);
    assert!(!document.settings.contains_key("legacy.unknown"));

    let encoded = source_service
        .export_json(utc_2026_12_23_12(), "1.0.0")
        .await
        .unwrap();
    assert!(encoded.contains("\"format\": \"klok-backup\""));
    let parsed: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["media"][0]["durationMs"], 65_000);
    assert!(parsed["media"][0].get("audioBytes").is_none());
    let preview = BackupService::preview(&encoded).unwrap();
    assert_eq!(preview.alarms, 2);
    assert_eq!(preview.media, 1);
    assert_eq!(preview.playlists, 1);
    assert_eq!(preview.settings, 2);

    let target = SqliteDatabase::open_in_memory().await.unwrap();
    let target_service = service(&target);
    let target_alarms = SqliteAlarmRepository::from_database(&target);
    let target_media = SqliteMediaRepository::from_database(&target);
    let target_playlists = SqlitePlaylistRepository::from_database(&target);
    let target_settings = SqliteSettingsRepository::from_database(&target);

    // Pre-existing data must be replaced, not merged.
    let old_media = sample_media(MediaId::new(), "/music/old.wav", "Old");
    target_media.save(&old_media).await.unwrap();
    let old_alarm = sample_alarm(AlarmId::new(), "Antigo", None);
    target_alarms.save(&old_alarm).await.unwrap();
    target_settings
        .set("clock.showDate", &json!(false), utc_2026_12_23_12())
        .await
        .unwrap();

    let summary = target_service.import_json(&encoded).await.unwrap();
    assert_eq!(summary.alarms, 2);
    assert_eq!(summary.media, 1);
    assert_eq!(summary.playlists, 1);

    let alarms = target_alarms.list().await.unwrap();
    assert_eq!(alarms.len(), 2);
    assert!(alarms.iter().all(|item| item.id() != old_alarm.id()));
    let restored_alarm = alarms.iter().find(|item| item.id() == alarm_id).unwrap();
    assert_eq!(restored_alarm, &alarm);
    assert_eq!(
        restored_alarm.sound_id(),
        Some(media_id.to_string().as_str())
    );
    let restored_once = alarms.iter().find(|item| item.id() == once_id).unwrap();
    assert_eq!(restored_once, &once);
    assert!(!restored_once.enabled());

    let media_list = target_media.list().await.unwrap();
    assert_eq!(media_list, vec![media.clone()]);
    let playlists = target_playlists.list().await.unwrap();
    assert_eq!(playlists, vec![playlist.clone()]);

    let settings = target_settings.list().await.unwrap();
    let expected_settings: BTreeMap<String, serde_json::Value> = BTreeMap::from([
        ("clock.use24Hour".to_owned(), json!(false)),
        ("audio.masterVolume".to_owned(), json!(0.4)),
    ]);
    assert_eq!(settings, expected_settings);
    assert!(!settings.contains_key("clock.showDate"));

    // Reconcile after import recreates occurrences for enabled alarms only.
    let clock = fake_clock();
    let occurrences = Arc::new(SqliteOccurrenceRepository::from_database(
        &target,
        clock.clone(),
    ));
    let scheduler = Arc::new(FakeScheduler::new());
    let reconcile = ReconcileAlarms::new(
        clock,
        Arc::new(SqliteAlarmRepository::from_database(&target)),
        occurrences,
        scheduler.clone(),
    );
    let report = reconcile.execute().await.unwrap();
    assert_eq!(report.scheduled.len(), 1);
    assert_eq!(scheduler.scheduled_count(), 1);
    let scheduled = scheduler.scheduled(report.scheduled[0]).unwrap();
    assert_eq!(scheduled.alarm_id(), alarm_id);
    assert_eq!(
        scheduled.scheduled_at_utc(),
        Utc.with_ymd_and_hms(2026, 12, 25, 10, 0, 0).unwrap()
    );
}

#[tokio::test]
async fn import_rejects_invalid_backups_without_changing_data() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let alarms = SqliteAlarmRepository::from_database(&database);
    let media = SqliteMediaRepository::from_database(&database);
    let settings = SqliteSettingsRepository::from_database(&database);
    let backup_service = service(&database);

    let media_id = MediaId::new();
    let alarm_id = AlarmId::new();
    let current_media = sample_media(media_id, "/music/keep.wav", "Keep");
    let current_alarm = sample_alarm(alarm_id, "Manter", Some(media_id.to_string()));
    media.save(&current_media).await.unwrap();
    alarms.save(&current_alarm).await.unwrap();
    settings
        .set("clock.showSeconds", &json!(true), utc_2026_12_23_12())
        .await
        .unwrap();

    // Build a valid baseline document and mutate it per case.
    let baseline = service(&database)
        .export_json(utc_2026_12_23_12(), "1.0.0")
        .await
        .unwrap();
    let baseline_value: serde_json::Value = serde_json::from_str(&baseline).unwrap();

    let mut cases: Vec<(&str, String)> = vec![
        ("not-json", "{ definitely not json".to_owned()),
        (
            "wrong-format",
            serde_json::to_string(&{
                let mut value = baseline_value.clone();
                value["format"] = json!("other-backup");
                value
            })
            .unwrap(),
        ),
        (
            "future-version",
            serde_json::to_string(&{
                let mut value = baseline_value.clone();
                value["version"] = json!(99);
                value
            })
            .unwrap(),
        ),
    ];

    let mutations: Vec<(&str, JsonMutation)> = vec![
        (
            "duplicate-alarm-id",
            Box::new(|value| {
                let first = value["alarms"][0].clone();
                value["alarms"].as_array_mut().unwrap().push(first);
            }),
        ),
        (
            "invalid-alarm-volume",
            Box::new(|value| value["alarms"][0]["volume"] = json!(1.5)),
        ),
        (
            "invalid-fade-in",
            Box::new(|value| value["alarms"][0]["fadeInMs"] = json!(60_001)),
        ),
        (
            "invalid-snooze",
            Box::new(|value| value["alarms"][0]["snoozeMinutes"] = json!(241)),
        ),
        (
            "invalid-timezone",
            Box::new(|value| value["alarms"][0]["timezoneId"] = json!("Mars/Olympus")),
        ),
        (
            "invalid-local-time",
            Box::new(|value| value["alarms"][0]["localTime"] = json!("25:99")),
        ),
        (
            "invalid-recurrence",
            Box::new(|value| {
                value["alarms"][0]["recurrence"] = json!({"type": "weekly", "days": []})
            }),
        ),
        (
            "invalid-recurrence-day",
            Box::new(|value| {
                value["alarms"][0]["recurrence"] = json!({"type": "weekly", "days": [8]})
            }),
        ),
        (
            "duplicate-media-id",
            Box::new(|value| {
                let first = value["media"][0].clone();
                value["media"].as_array_mut().unwrap().push(first);
            }),
        ),
        (
            "duplicate-canonical-path",
            Box::new(|value| {
                let mut second = value["media"][0].clone();
                second["id"] = json!(MediaId::new().to_string());
                value["media"].as_array_mut().unwrap().push(second);
            }),
        ),
        (
            "invalid-media-availability",
            Box::new(|value| value["media"][0]["availability"] = json!("exploded")),
        ),
        (
            "empty-media-path",
            Box::new(|value| value["media"][0]["path"] = json!("")),
        ),
        (
            "playlist-missing-media",
            Box::new(|value| {
                value["playlists"] = json!([{
                    "id": PlaylistId::new().to_string(),
                    "name": "Foco",
                    "items": [MediaId::new().to_string()],
                    "createdAt": "2026-12-23T12:00:00Z",
                    "updatedAt": "2026-12-23T12:00:00Z"
                }]);
            }),
        ),
        (
            "playlist-duplicate-item",
            Box::new(|value| {
                let id = value["media"][0]["id"].clone();
                value["playlists"] = json!([{
                    "id": PlaylistId::new().to_string(),
                    "name": "Foco",
                    "items": [id.clone(), id],
                    "createdAt": "2026-12-23T12:00:00Z",
                    "updatedAt": "2026-12-23T12:00:00Z"
                }]);
            }),
        ),
        (
            "unknown-setting",
            Box::new(|value| value["settings"]["unknown.key"] = json!(true)),
        ),
        (
            "invalid-setting-value",
            Box::new(|value| value["settings"]["timer.maxActive"] = json!(99)),
        ),
    ];

    for (name, mutate) in mutations {
        let mut value = baseline_value.clone();
        mutate(&mut value);
        cases.push((name, serde_json::to_string(&value).unwrap()));
    }

    for (name, payload) in cases {
        let preview = BackupService::preview(&payload);
        assert!(preview.is_err(), "preview should reject case {name}");
        let result = backup_service.import_json(&payload).await;
        assert!(result.is_err(), "import should reject case {name}");

        // The existing database must be untouched after every rejected import.
        assert_eq!(alarms.list().await.unwrap(), vec![current_alarm.clone()]);
        assert_eq!(media.list().await.unwrap(), vec![current_media.clone()]);
        let stored = settings.list().await.unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored.get("clock.showSeconds"), Some(&json!(true)));
    }
}

#[tokio::test]
async fn import_clears_dangling_alarm_sound_references() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let backup_service = service(&database);
    let alarm_id = AlarmId::new();
    let mut document = backup_service
        .export(utc_2026_12_23_12(), "1.0.0")
        .await
        .unwrap();
    let missing_media = MediaId::new();
    document.alarms.push(klok_application::backup::BackupAlarm {
        id: alarm_id.to_string(),
        title: "Sem som".to_owned(),
        enabled: true,
        local_time: "08:00:00".to_owned(),
        timezone_id: "UTC".to_owned(),
        recurrence: klok_application::backup::BackupRecurrence::Weekly { days: vec![1] },
        sound_id: Some(missing_media.to_string()),
        volume: 0.75,
        fade_in_ms: 0,
        snooze_minutes: 9,
        created_at: utc_2026_12_23_12(),
        updated_at: utc_2026_12_23_12(),
    });
    let encoded = serde_json::to_string(&document).unwrap();
    backup_service.import_json(&encoded).await.unwrap();

    let alarms = SqliteAlarmRepository::from_database(&database)
        .list()
        .await
        .unwrap();
    assert_eq!(alarms.len(), 1);
    assert_eq!(alarms[0].id(), alarm_id);
    assert_eq!(alarms[0].sound_id(), None);
    assert_eq!(alarms[0].recurrence().days().unwrap().len(), 1);
}

#[tokio::test]
async fn repository_transaction_rolls_back_on_constraint_failure() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = SqliteMediaRepository::from_database(&database);
    let old_media = sample_media(MediaId::new(), "/music/old.wav", "Old");
    media_repo.save(&old_media).await.unwrap();

    let valid_media = sample_media(MediaId::new(), "/music/new.wav", "New");
    // Playlist item references a media ID absent from content, violating the
    // foreign key partway through the replacement.
    let broken_playlist = Playlist::restore(
        PlaylistId::new(),
        "Quebrada",
        vec![MediaId::new()],
        utc_2026_12_23_12(),
        utc_2026_12_23_12(),
    )
    .unwrap();
    let content = klok_application::BackupContent {
        alarms: Vec::new(),
        media: vec![valid_media],
        playlists: vec![broken_playlist],
        settings: BTreeMap::new(),
    };
    let store = SqliteBackupRepository::from_database(&database);
    assert!(store.replace_all(&content).await.is_err());

    // Old data survives because the transaction rolled back.
    assert_eq!(media_repo.list().await.unwrap(), vec![old_media]);
}

#[tokio::test]
async fn export_does_not_include_transient_timers_or_occurrences() {
    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let json_text = service(&database)
        .export_json(utc_2026_12_23_12(), "1.0.0")
        .await
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    let object = value.as_object().unwrap();
    assert!(object.contains_key("alarms"));
    assert!(object.contains_key("media"));
    assert!(object.contains_key("playlists"));
    assert!(object.contains_key("settings"));
    assert!(!object.contains_key("timers"));
    assert!(!object.contains_key("occurrences"));
    assert!(!object.contains_key("stopwatch"));
}
