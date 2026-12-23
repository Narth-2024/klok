use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use klok_domain::{MediaAvailability, MediaFile, MediaId, MediaMetadata};

use crate::{
    AppError,
    ports::{
        AvailabilityReport, DiscoveredMediaFile, DiscoveryResult, MediaRepository, MediaScanner,
        ProbedMedia, ScanPhase, ScanProgress, ScanProgressCallback, ScanRequest, ScanSummary,
    },
};

/// Imports files/folders and refreshes the local media library incrementally.
///
/// Unchanged files (same size and modification time, already available) are
/// skipped without probing. Changed files are re-probed and updated. Files that
/// were previously indexed under a successfully scanned root but are no longer
/// present are marked `Missing` instead of being removed. Original files are
/// never deleted, moved or renamed.
#[derive(Clone)]
pub struct ScanMediaLibrary {
    media: Arc<dyn MediaRepository>,
    scanner: Arc<dyn MediaScanner>,
    clock: Arc<dyn crate::ports::Clock>,
}

impl ScanMediaLibrary {
    pub fn new(
        media: Arc<dyn MediaRepository>,
        scanner: Arc<dyn MediaScanner>,
        clock: Arc<dyn crate::ports::Clock>,
    ) -> Self {
        Self {
            media,
            scanner,
            clock,
        }
    }

    pub async fn execute(
        &self,
        request: ScanRequest,
        on_progress: ScanProgressCallback,
    ) -> Result<ScanSummary, AppError> {
        if request.roots.is_empty() {
            return Err(AppError::UnsupportedMediaFormat(
                "no files or folders were provided".to_owned(),
            ));
        }

        let started_at = self.clock.now_utc();
        let job_id = request.job_id;
        let roots_total = request.roots.len();
        let mut progress = ScanProgress {
            job_id,
            phase: ScanPhase::Discovering,
            roots_total,
            roots_completed: 0,
            total_files: None,
            processed_files: 0,
            imported: 0,
            updated: 0,
            skipped: 0,
            failed: 0,
            current_path: None,
        };
        on_progress(progress.clone());

        let mut discoveries = Vec::with_capacity(roots_total);
        for root in &request.roots {
            let discovery = self.scanner.discover(root, request.follow_symlinks).await?;
            progress.roots_completed += 1;
            progress.current_path = Some(display_path(&discovery.canonical_root));
            on_progress(progress.clone());
            discoveries.push(discovery);
        }

        let candidates = collect_candidates(&discoveries);
        let total_files = candidates.len();
        progress.phase = ScanPhase::Probing;
        progress.total_files = Some(total_files);
        progress.current_path = None;
        on_progress(progress.clone());

        let now = self.clock.now_utc();
        let mut seen_canonical = HashSet::with_capacity(candidates.len());
        let mut marked_missing = 0usize;

        for candidate in candidates {
            let canonical = display_path(&candidate.canonical_path);
            let path = display_path(&candidate.path);
            seen_canonical.insert(canonical.clone());

            let existing = self.media.get_by_canonical_path(&canonical).await?;
            match existing {
                Some(mut media) => {
                    if unchanged_available(&media, &candidate) {
                        progress.skipped += 1;
                    } else {
                        match self.scanner.probe(&candidate.path).await {
                            Ok(probed) => {
                                apply_probe(&mut media, &probed, now);
                                self.media.save(&media).await?;
                                progress.updated += 1;
                            }
                            Err(error) => {
                                media.set_availability(availability_for_error(&error), now);
                                self.media.save(&media).await?;
                                progress.failed += 1;
                            }
                        }
                    }
                }
                None => match self.scanner.probe(&candidate.path).await {
                    Ok(probed) => {
                        let mut media = MediaFile::new(
                            MediaId::new(),
                            path.clone(),
                            canonical.clone(),
                            probed.metadata,
                            Some(probed.fingerprint),
                            Some(probed.file_size_bytes),
                            probed.modified_at_utc,
                            now,
                        )?;
                        media.set_availability(MediaAvailability::Available, now);
                        self.media.save(&media).await?;
                        progress.imported += 1;
                    }
                    Err(_) => {
                        progress.failed += 1;
                    }
                },
            }

            progress.processed_files += 1;
            progress.current_path = Some(path);
            on_progress(progress.clone());
        }

        // Only mark files missing under roots whose discovery succeeded. A
        // failed root returns early above, so no entries are falsely marked.
        let all_media = self.media.list().await?;
        for mut media in all_media {
            if media.availability() != MediaAvailability::Available
                || seen_canonical.contains(media.canonical_path())
            {
                continue;
            }
            let media_path = Path::new(media.canonical_path());
            let belongs_to_scanned_root = discoveries.iter().any(|discovery| {
                discovery.complete && media_path.starts_with(&discovery.canonical_root)
            });
            if belongs_to_scanned_root {
                media.set_availability(MediaAvailability::Missing, now);
                self.media.save(&media).await?;
                marked_missing += 1;
            }
        }

        progress.phase = ScanPhase::Completed;
        progress.roots_completed = roots_total;
        progress.current_path = None;
        let imported = progress.imported;
        let updated = progress.updated;
        let skipped = progress.skipped;
        let failed = progress.failed;
        on_progress(progress);

        Ok(ScanSummary {
            job_id,
            roots_scanned: roots_total,
            discovered: total_files,
            imported,
            updated,
            skipped,
            failed,
            marked_missing,
            started_at,
            finished_at: self.clock.now_utc(),
        })
    }
}

/// Search the media library by title, artist, album or path.
#[derive(Clone)]
pub struct SearchMedia {
    media: Arc<dyn MediaRepository>,
}

impl SearchMedia {
    pub fn new(media: Arc<dyn MediaRepository>) -> Self {
        Self { media }
    }

    pub async fn execute(&self, query: &str) -> Result<Vec<MediaFile>, AppError> {
        self.media.search(query.trim()).await
    }
}

/// Re-checks every indexed file and updates availability (`Available`,
/// `Missing`, `Unreadable`) without deleting library references.
#[derive(Clone)]
pub struct RefreshMediaAvailability {
    media: Arc<dyn MediaRepository>,
    scanner: Arc<dyn MediaScanner>,
    clock: Arc<dyn crate::ports::Clock>,
}

impl RefreshMediaAvailability {
    pub fn new(
        media: Arc<dyn MediaRepository>,
        scanner: Arc<dyn MediaScanner>,
        clock: Arc<dyn crate::ports::Clock>,
    ) -> Self {
        Self {
            media,
            scanner,
            clock,
        }
    }

    pub async fn execute(&self) -> Result<AvailabilityReport, AppError> {
        let now = self.clock.now_utc();
        let mut report = AvailabilityReport::default();

        for mut media in self.media.list().await? {
            let availability = self
                .scanner
                .check_availability(Path::new(media.path()))
                .await;
            report.checked += 1;
            match availability {
                MediaAvailability::Available => report.available += 1,
                MediaAvailability::Missing => report.missing += 1,
                MediaAvailability::Unreadable => report.unreadable += 1,
            }
            if media.availability() != availability {
                media.set_availability(availability, now);
                self.media.save(&media).await?;
                report.changed += 1;
            }
        }

        Ok(report)
    }
}

/// Relinks a library entry to a new path chosen by the user. The original file
/// is not moved or deleted; only the stored reference is updated.
#[derive(Clone)]
pub struct RelinkMedia {
    media: Arc<dyn MediaRepository>,
    scanner: Arc<dyn MediaScanner>,
    clock: Arc<dyn crate::ports::Clock>,
}

impl RelinkMedia {
    pub fn new(
        media: Arc<dyn MediaRepository>,
        scanner: Arc<dyn MediaScanner>,
        clock: Arc<dyn crate::ports::Clock>,
    ) -> Self {
        Self {
            media,
            scanner,
            clock,
        }
    }

    pub async fn execute(
        &self,
        media_id: MediaId,
        new_path: impl AsRef<Path>,
    ) -> Result<MediaFile, AppError> {
        let mut media = self
            .media
            .get(media_id)
            .await?
            .ok_or(AppError::MediaNotFound(media_id))?;
        let new_path = new_path.as_ref();
        let probe = self.scanner.probe(new_path).await?;
        let canonical = display_path(&probe.canonical_path);

        if let Some(existing) = self.media.get_by_canonical_path(&canonical).await?
            && existing.id() != media.id()
        {
            return Err(AppError::MediaAlreadyExists(canonical));
        }

        let path = canonical.clone();
        let now = self.clock.now_utc();
        media.relink(
            path,
            canonical,
            probe.metadata,
            Some(probe.fingerprint),
            Some(probe.file_size_bytes),
            probe.modified_at_utc,
            now,
        )?;
        self.media.save(&media).await?;
        Ok(media)
    }
}

fn collect_candidates(discoveries: &[DiscoveryResult]) -> Vec<DiscoveredMediaFile> {
    let mut unique: BTreeMap<String, DiscoveredMediaFile> = BTreeMap::new();
    for discovery in discoveries {
        for file in &discovery.files {
            let canonical = display_path(&file.canonical_path);
            unique.entry(canonical).or_insert_with(|| file.clone());
        }
    }
    unique.into_values().collect()
}

fn unchanged_available(media: &MediaFile, candidate: &DiscoveredMediaFile) -> bool {
    media.file_size_bytes() == Some(candidate.file_size_bytes)
        && media.modified_at_utc() == candidate.modified_at_utc
        && media.availability() == MediaAvailability::Available
}

fn apply_probe(media: &mut MediaFile, probed: &ProbedMedia, now: chrono::DateTime<chrono::Utc>) {
    media.refresh_probe(
        MediaMetadata {
            title: probed.metadata.title.clone(),
            artist: probed.metadata.artist.clone(),
            album: probed.metadata.album.clone(),
            duration: probed.metadata.duration,
            format: probed.metadata.format.clone(),
        },
        Some(probed.fingerprint.clone()),
        Some(probed.file_size_bytes),
        probed.modified_at_utc,
        now,
    );
}

fn availability_for_error(error: &AppError) -> MediaAvailability {
    match error {
        AppError::PathNotFound(_) => MediaAvailability::Missing,
        _ => MediaAvailability::Unreadable,
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
