use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{FixedOffset, TimeZone, Utc};
use klok_application::ports::{
    Clock, MediaRepository, MediaScanner, PlaylistRepository, ScanPhase, ScanProgress,
    ScanProgressCallback, ScanRequest, ScanSummary,
};
use klok_application::testing::FakeClock;
use klok_application::{
    AppError, PlaylistService, RefreshMediaAvailability, RelinkMedia, ScanMediaLibrary, SearchMedia,
};
use klok_domain::{DomainError, MediaAvailability, MediaId, ScanJobId};
use klok_infrastructure::{
    FileSystemMediaScanner, SqliteDatabase, SqliteMediaRepository, SqlitePlaylistRepository,
};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tempfile::tempdir;

fn fake_clock() -> Arc<FakeClock> {
    let utc = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
    let local = utc.with_timezone(&FixedOffset::east_opt(-3 * 3_600).unwrap());
    Arc::new(FakeClock::new(utc, local, "America/Sao_Paulo"))
}

fn write_wav(path: &Path, duration_ms: u32) {
    const SAMPLE_RATE: u32 = 8_000;
    let samples = SAMPLE_RATE * duration_ms / 1_000;
    let mut data = Vec::with_capacity(samples as usize * 2);
    for index in 0..samples {
        let value = ((index as f32 * 0.01).sin() * 4_000.0) as i16;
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

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

async fn run_scan(
    scan: &ScanMediaLibrary,
    roots: Vec<PathBuf>,
    follow_symlinks: bool,
) -> (ScanSummary, Vec<ScanProgress>) {
    let job_id = ScanJobId::new();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let callback: ScanProgressCallback = Arc::new(move |progress| {
        sink.lock().expect("progress lock poisoned").push(progress);
    });
    let summary = scan
        .execute(
            ScanRequest {
                job_id,
                roots,
                follow_symlinks,
            },
            callback,
        )
        .await
        .unwrap();
    let events = events.lock().expect("progress lock poisoned").clone();
    (summary, events)
}

#[tokio::test]
async fn scan_imports_supported_audio_with_metadata_duration_and_job_progress() {
    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    write_wav(&library.join("Morning Bell.wav"), 500);
    write_wav(&library.join("nested/Evening.wav"), 1_000);
    fs::write(library.join("notes.txt"), b"not audio").unwrap();

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let scanner: Arc<dyn MediaScanner> = Arc::new(FileSystemMediaScanner::new());
    let clock = fake_clock();
    let scan = ScanMediaLibrary::new(media.clone(), scanner, clock);

    let (summary, events) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(summary.roots_scanned, 1);
    assert_eq!(summary.discovered, 2);
    assert_eq!(summary.imported, 2);
    assert_eq!(summary.updated, 0);
    assert_eq!(summary.skipped, 0);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.marked_missing, 0);

    assert!(events.len() >= 5);
    assert!(events.iter().all(|event| event.job_id == summary.job_id));
    assert_eq!(events.first().unwrap().phase, ScanPhase::Discovering);
    assert_eq!(events.last().unwrap().phase, ScanPhase::Completed);
    assert_eq!(events.last().unwrap().processed_files, 2);
    assert_eq!(events.last().unwrap().total_files, Some(2));
    assert!(events.iter().any(|event| {
        event.phase == ScanPhase::Probing && event.processed_files == 1 && event.imported == 1
    }));

    let files = media.list().await.unwrap();
    assert_eq!(files.len(), 2);
    let morning = files
        .iter()
        .find(|file| file.title() == Some("Morning Bell"))
        .expect("morning file indexed by tag/filename fallback");
    assert_eq!(
        morning.duration(),
        Some(klok_domain::DurationMs::from_millis(500))
    );
    assert_eq!(morning.format(), Some("wav"));
    assert_eq!(morning.availability(), MediaAvailability::Available);
    assert!(morning.canonical_path().ends_with("Morning Bell.wav"));
    assert_eq!(
        morning.canonical_path(),
        fs::canonicalize(library.join("Morning Bell.wav"))
            .unwrap()
            .to_string_lossy()
    );
    assert!(morning.file_size_bytes().unwrap() > 44);
    assert!(morning.fingerprint().unwrap().starts_with("sha256:"));
    assert!(morning.modified_at_utc().is_some());

    let evening = files
        .iter()
        .find(|file| file.title() == Some("Evening"))
        .expect("nested file indexed");
    assert_eq!(
        evening.duration(),
        Some(klok_domain::DurationMs::from_millis(1_000))
    );

    // Second scan is incremental: unchanged files are skipped without duplicates.
    let (second, second_events) = run_scan(&scan, vec![library.clone()], false).await;
    assert_ne!(second.job_id, summary.job_id);
    assert_eq!(second.discovered, 2);
    assert_eq!(second.imported, 0);
    assert_eq!(second.updated, 0);
    assert_eq!(second.skipped, 2);
    assert_eq!(second.failed, 0);
    assert!(
        second_events
            .iter()
            .all(|event| event.job_id == second.job_id)
    );
    assert_eq!(media.list().await.unwrap().len(), 2);

    // A direct file root imports that file; an unsupported direct file errors.
    let single = directory.path().join("single/Only.wav");
    write_wav(&single, 250);
    let (single_summary, _) = run_scan(&scan, vec![single.clone()], false).await;
    assert_eq!(single_summary.imported, 1);
    assert_eq!(media.list().await.unwrap().len(), 3);

    let unsupported = directory.path().join("memo.txt");
    fs::write(&unsupported, b"text").unwrap();
    let error = scan
        .execute(
            ScanRequest {
                job_id: ScanJobId::new(),
                roots: vec![unsupported],
                follow_symlinks: false,
            },
            Arc::new(|_| {}),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(error, AppError::UnsupportedMediaFormat(_)),
        "got {error:?}"
    );

    let missing_root = directory.path().join("does-not-exist");
    let error = scan
        .execute(
            ScanRequest {
                job_id: ScanJobId::new(),
                roots: vec![missing_root],
                follow_symlinks: false,
            },
            Arc::new(|_| {}),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::PathNotFound(_)), "got {error:?}");
}

#[tokio::test]
async fn incremental_scan_updates_changed_files_and_marks_removed_files_missing() {
    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    let first = library.join("a.wav");
    let second = library.join("b.wav");
    write_wav(&first, 500);
    write_wav(&second, 500);

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let scanner: Arc<dyn MediaScanner> = Arc::new(FileSystemMediaScanner::new());
    let clock = fake_clock();
    let scan = ScanMediaLibrary::new(media.clone(), scanner, clock);

    let (initial, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(initial.imported, 2);

    // Change file size/content so the incremental comparison detects it.
    write_wav(&first, 1_000);
    let (changed, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(changed.imported, 0);
    assert_eq!(changed.updated, 1);
    assert_eq!(changed.skipped, 1);
    assert_eq!(changed.marked_missing, 0);

    let files = media.list().await.unwrap();
    let a = files
        .iter()
        .find(|file| file.path().ends_with("a.wav"))
        .unwrap();
    assert_eq!(
        a.duration(),
        Some(klok_domain::DurationMs::from_millis(1_000))
    );

    // Removing an original file never deletes the library reference; it is
    // marked missing instead.
    fs::remove_file(&second).unwrap();
    let (missing, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(missing.marked_missing, 1);
    assert_eq!(missing.skipped, 1);
    assert_eq!(missing.imported, 0);
    let files = media.list().await.unwrap();
    assert_eq!(files.len(), 2);
    let b = files
        .iter()
        .find(|file| file.path().ends_with("b.wav"))
        .unwrap();
    assert_eq!(b.availability(), MediaAvailability::Missing);

    // Recreating the file lets the next incremental scan make it available again.
    write_wav(&second, 500);
    let (returned, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(returned.updated, 1);
    assert_eq!(returned.marked_missing, 0);
    let files = media.list().await.unwrap();
    let b = files
        .iter()
        .find(|file| file.path().ends_with("b.wav"))
        .unwrap();
    assert_eq!(b.availability(), MediaAvailability::Available);

    let report = RefreshMediaAvailability::new(
        media.clone(),
        Arc::new(FileSystemMediaScanner::new()),
        fake_clock(),
    )
    .execute()
    .await
    .unwrap();
    assert_eq!(report.checked, 2);
    assert_eq!(report.available, 2);
    assert_eq!(report.missing, 0);
    assert_eq!(report.changed, 0);
}

#[tokio::test]
async fn relink_updates_reference_without_touching_original_files() {
    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    write_wav(&library.join("old.wav"), 500);
    write_wav(&directory.path().join("other/second.wav"), 500);

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let scanner: Arc<dyn MediaScanner> = Arc::new(FileSystemMediaScanner::new());
    let clock = fake_clock();
    let scan = ScanMediaLibrary::new(media.clone(), scanner.clone(), clock.clone());

    let (_, _) = run_scan(
        &scan,
        vec![library.clone(), directory.path().join("other")],
        false,
    )
    .await;
    let files = media.list().await.unwrap();
    assert_eq!(files.len(), 2);
    let old = files
        .iter()
        .find(|file| file.title() == Some("old"))
        .unwrap()
        .clone();
    let other = files
        .iter()
        .find(|file| file.title() == Some("second"))
        .unwrap()
        .clone();
    let original_fingerprint = old.fingerprint().unwrap().to_owned();

    // Simulate the user moving the file outside the scanned folder.
    let relocated = directory.path().join("relocated/renamed.wav");
    fs::create_dir_all(relocated.parent().unwrap()).unwrap();
    fs::rename(library.join("old.wav"), &relocated).unwrap();
    fs::remove_dir(&library).unwrap();

    let refresh = RefreshMediaAvailability::new(media.clone(), scanner.clone(), clock.clone());
    let report = refresh.execute().await.unwrap();
    assert_eq!(report.missing, 1);
    assert_eq!(report.changed, 1);
    assert_eq!(
        media.get(old.id()).await.unwrap().unwrap().availability(),
        MediaAvailability::Missing
    );

    let relink = RelinkMedia::new(media.clone(), scanner.clone(), clock.clone());
    let relinked = relink.execute(old.id(), &relocated).await.unwrap();
    assert_eq!(relinked.id(), old.id());
    assert_eq!(
        relinked.canonical_path(),
        fs::canonicalize(&relocated).unwrap().to_string_lossy()
    );
    assert_eq!(relinked.title(), Some("renamed"));
    assert_eq!(relinked.availability(), MediaAvailability::Available);
    assert_eq!(relinked.fingerprint(), Some(original_fingerprint.as_str()));
    assert!(relocated.exists());

    // Relinking to a path already owned by another media entry is rejected.
    let error = relink
        .execute(old.id(), directory.path().join("other/second.wav"))
        .await
        .unwrap_err();
    assert!(
        matches!(error, AppError::MediaAlreadyExists(_)),
        "got {error:?}"
    );
    assert_eq!(
        media.get(old.id()).await.unwrap().unwrap().canonical_path(),
        relinked.canonical_path()
    );

    // Missing new path and unknown media id are typed errors.
    let error = relink
        .execute(old.id(), directory.path().join("missing.wav"))
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::PathNotFound(_)), "got {error:?}");
    let error = relink
        .execute(MediaId::new(), &relocated)
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::MediaNotFound(_)), "got {error:?}");

    // Deleting the library reference never deletes the file on disk.
    assert!(media.delete(old.id()).await.unwrap());
    assert!(!media.delete(old.id()).await.unwrap());
    assert!(relocated.exists());
    assert_eq!(media.get(other.id()).await.unwrap(), Some(other));
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_are_not_followed_by_default_and_loops_terminate() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    let external = directory.path().join("external");
    write_wav(&library.join("Direct.wav"), 500);
    write_wav(&external.join("Linked.wav"), 500);

    symlink(&external, library.join("linked-dir")).unwrap();
    symlink(external.join("Linked.wav"), library.join("alias.wav")).unwrap();
    symlink(&library, library.join("loop")).unwrap();

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let scanner: Arc<dyn MediaScanner> = Arc::new(FileSystemMediaScanner::new());
    let scan = ScanMediaLibrary::new(media.clone(), scanner, fake_clock());

    let (without_links, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(without_links.discovered, 1);
    assert_eq!(without_links.imported, 1);
    assert_eq!(media.list().await.unwrap()[0].title(), Some("Direct"));

    // Follow symlinks: the aliased file is deduplicated by canonical path and
    // the directory loop terminates.
    let (with_links, _) = run_scan(&scan, vec![library.clone()], true).await;
    assert_eq!(with_links.discovered, 2);
    assert_eq!(with_links.imported, 1);
    assert_eq!(with_links.skipped, 1);
    assert_eq!(media.list().await.unwrap().len(), 2);

    // Scanning without following again does not mark the externally located
    // linked file as missing because it is outside the scanned root.
    let (again, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(again.marked_missing, 0);
    assert!(
        media
            .list()
            .await
            .unwrap()
            .iter()
            .all(|file| file.availability() == MediaAvailability::Available)
    );
}

#[tokio::test]
async fn search_and_playlists_manage_references_without_deleting_files() {
    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    write_wav(&library.join("Morning Bell.wav"), 500);
    write_wav(&library.join("Night.wav"), 500);
    write_wav(&library.join("100%_test.wav"), 500);

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let playlist_repo = Arc::new(SqlitePlaylistRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let playlists: Arc<dyn PlaylistRepository> = playlist_repo.clone();
    let clock = fake_clock();
    let scan = ScanMediaLibrary::new(
        media.clone(),
        Arc::new(FileSystemMediaScanner::new()),
        clock.clone(),
    );
    let (summary, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(summary.imported, 3);

    let search = SearchMedia::new(media.clone());
    let morning = search.execute("  MORNING ").await.unwrap();
    assert_eq!(morning.len(), 1);
    assert_eq!(morning[0].title(), Some("Morning Bell"));
    let night = search.execute("night").await.unwrap();
    assert_eq!(night.len(), 1);
    assert_eq!(night[0].title(), Some("Night"));
    let all = search.execute("").await.unwrap();
    assert_eq!(all.len(), 3);
    // LIKE wildcards are escaped and matched literally.
    assert_eq!(search.execute("%").await.unwrap().len(), 1);
    assert_eq!(search.execute("100%_test").await.unwrap().len(), 1);
    assert_eq!(search.execute("no-such-track").await.unwrap().len(), 0);

    let service = PlaylistService::new(playlists.clone(), media.clone(), clock.clone());
    let mut playlist = service.create("  Foco  ").await.unwrap();
    assert_eq!(playlist.name(), "Foco");
    playlist = service
        .add_item(playlist.id(), morning[0].id())
        .await
        .unwrap();
    playlist = service
        .add_item(playlist.id(), night[0].id())
        .await
        .unwrap();
    assert_eq!(playlist.items(), &[morning[0].id(), night[0].id()]);

    let duplicate = service
        .add_item(playlist.id(), morning[0].id())
        .await
        .unwrap_err();
    assert!(matches!(
        duplicate,
        AppError::Domain(DomainError::DuplicatePlaylistItem)
    ));
    let unknown_media = service
        .add_item(playlist.id(), MediaId::new())
        .await
        .unwrap_err();
    assert!(matches!(unknown_media, AppError::MediaNotFound(_)));

    playlist = service
        .reorder(playlist.id(), vec![night[0].id(), morning[0].id()])
        .await
        .unwrap();
    assert_eq!(playlist.items(), &[night[0].id(), morning[0].id()]);

    // Invalid reorder fails without changing stored order.
    let error = service
        .reorder(playlist.id(), vec![night[0].id()])
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AppError::Domain(DomainError::InvalidPlaylistOrder)
    ));
    assert_eq!(
        playlists.get(playlist.id()).await.unwrap().unwrap().items(),
        &[night[0].id(), morning[0].id()]
    );

    playlist = service.rename(playlist.id(), "Trabalho").await.unwrap();
    assert_eq!(playlist.name(), "Trabalho");
    playlist = service
        .remove_item(playlist.id(), night[0].id())
        .await
        .unwrap();
    assert_eq!(playlist.items(), &[morning[0].id()]);
    assert_eq!(service.list().await.unwrap(), vec![playlist.clone()]);

    // Repository save remains atomic if an item insertion fails.
    sqlx::query(
        "CREATE TRIGGER fail_playlist_item BEFORE INSERT ON playlist_items
         WHEN NEW.position = 1
         BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
    )
    .execute(database.pool())
    .await
    .unwrap();
    let mut broken = playlist.clone();
    broken.add_item(night[0].id(), clock.now_utc()).unwrap();
    let error = playlists.save(&broken).await.unwrap_err();
    assert!(matches!(error, AppError::Database(_)), "got {error:?}");
    assert_eq!(
        playlists.get(playlist.id()).await.unwrap().unwrap(),
        playlist
    );
    sqlx::query("DROP TRIGGER fail_playlist_item")
        .execute(database.pool())
        .await
        .unwrap();

    // Deleting a playlist removes only its rows, never media or files.
    assert!(service.delete(playlist.id()).await.unwrap());
    assert!(!service.delete(playlist.id()).await.unwrap());
    assert!(matches!(
        service.rename(playlist.id(), "x").await,
        Err(AppError::PlaylistNotFound(_))
    ));
    assert_eq!(media.list().await.unwrap().len(), 3);
    assert!(library.join("Morning Bell.wav").exists());
    assert!(library.join("Night.wav").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn unreadable_files_and_incomplete_roots_are_reported_without_false_missing() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempdir().unwrap();
    let library = directory.path().join("library");
    let nested = library.join("locked");
    let secret = nested.join("Secret.wav");
    write_wav(&library.join("Open.wav"), 500);
    write_wav(&secret, 500);

    let database = SqliteDatabase::open_in_memory().await.unwrap();
    let media_repo = Arc::new(SqliteMediaRepository::from_database(&database));
    let media: Arc<dyn MediaRepository> = media_repo.clone();
    let scanner: Arc<dyn MediaScanner> = Arc::new(FileSystemMediaScanner::new());
    let clock = fake_clock();
    let scan = ScanMediaLibrary::new(media.clone(), scanner.clone(), clock.clone());
    let (initial, _) = run_scan(&scan, vec![library.clone()], false).await;
    assert_eq!(initial.imported, 2);

    let old_secret_permissions = fs::metadata(&secret).unwrap().permissions();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    let still_readable_as_admin = fs::File::open(&secret).is_ok();

    if !still_readable_as_admin {
        let refresh = RefreshMediaAvailability::new(media.clone(), scanner.clone(), clock.clone());
        let report = refresh.execute().await.unwrap();
        assert_eq!(report.unreadable, 1);
        assert_eq!(report.changed, 1);
        let secret_media = media
            .list()
            .await
            .unwrap()
            .into_iter()
            .find(|file| file.title() == Some("Secret"))
            .unwrap();
        assert_eq!(secret_media.availability(), MediaAvailability::Unreadable);

        // Rescanning cannot mark an unreadable file as available without probing.
        let (rescan, _) = run_scan(&scan, vec![library.clone()], false).await;
        assert_eq!(rescan.failed, 1);
        let secret_media = media.get(secret_media.id()).await.unwrap().unwrap();
        assert_eq!(secret_media.availability(), MediaAvailability::Unreadable);
    }
    fs::set_permissions(&secret, old_secret_permissions).unwrap();
    let refreshed = RefreshMediaAvailability::new(media.clone(), scanner.clone(), clock.clone())
        .execute()
        .await
        .unwrap();
    assert_eq!(refreshed.available, 2);
    assert_eq!(refreshed.missing, 0);

    // Locking a nested directory makes discovery incomplete; previously
    // indexed files inside it must not be flagged missing.
    let old_dir_permissions = fs::metadata(&nested).unwrap().permissions();
    fs::set_permissions(&nested, fs::Permissions::from_mode(0o000)).unwrap();
    let can_still_list = fs::read_dir(&nested).is_ok();
    if !can_still_list {
        let (partial, _) = run_scan(&scan, vec![library.clone()], false).await;
        assert_eq!(partial.marked_missing, 0);
        let secret_media = media
            .list()
            .await
            .unwrap()
            .into_iter()
            .find(|file| file.title() == Some("Secret"))
            .unwrap();
        assert_eq!(secret_media.availability(), MediaAvailability::Available);

        let error = scan
            .execute(
                ScanRequest {
                    job_id: ScanJobId::new(),
                    roots: vec![nested.clone()],
                    follow_symlinks: false,
                },
                Arc::new(|_| {}),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(error, AppError::PermissionDenied(_)),
            "got {error:?}"
        );
    }
    fs::set_permissions(&nested, old_dir_permissions).unwrap();
}

#[tokio::test]
async fn schema_upgrade_from_v2_adds_media_scan_columns_and_unique_path() {
    let directory = tempdir().unwrap();
    let database_path = directory.path().join("upgrade-v3.db");
    let v2_migrations = directory.path().join("migrations_v2");
    fs::create_dir(&v2_migrations).unwrap();
    let root_migrations = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    for name in ["0001_core_schema.sql", "0002_query_indexes.sql"] {
        fs::copy(root_migrations.join(name), v2_migrations.join(name)).unwrap();
    }

    let options = SqliteConnectOptions::new()
        .filename(&database_path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let migrator_v2 = sqlx::migrate::Migrator::new(v2_migrations).await.unwrap();
    migrator_v2.run(&pool).await.unwrap();

    sqlx::query(
        "INSERT INTO media_files (
            id, path, canonical_path, title, availability, created_at, updated_at
        ) VALUES (?, ?, ?, ?, 'available', ?, ?)",
    )
    .bind(MediaId::new().to_string())
    .bind("/music/old.mp3")
    .bind("/music/old.mp3")
    .bind("Legacy")
    .bind("2026-12-23T12:00:00Z")
    .bind("2026-12-23T12:00:00Z")
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let database = SqliteDatabase::open(&database_path).await.unwrap();
    let media = SqliteMediaRepository::from_database(&database);
    let files = media.list().await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].title(), Some("Legacy"));
    assert_eq!(files[0].file_size_bytes(), None);
    assert_eq!(files[0].modified_at_utc(), None);

    let applied: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1")
            .fetch_one(database.pool())
            .await
            .unwrap();
    assert_eq!(applied, 3);
    let unique_index: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master
         WHERE type = 'index' AND name = 'idx_media_canonical_path_unique'",
    )
    .fetch_one(database.pool())
    .await
    .unwrap();
    assert_eq!(unique_index, 1);
    database.close().await;
}
