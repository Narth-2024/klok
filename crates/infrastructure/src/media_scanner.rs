use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use klok_application::AppError;
use klok_application::ports::{DiscoveredMediaFile, DiscoveryResult, MediaScanner, ProbedMedia};
use klok_domain::{DurationMs, MediaAvailability, MediaMetadata};
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use sha2::{Digest, Sha256};

/// Filesystem-backed [`MediaScanner`] for local WAV, MP3, FLAC and OGG files.
///
/// All blocking filesystem and metadata work runs inside `spawn_blocking`, so
/// scanning and probing never block the async runtime or the UI thread. The
/// scanner is read-only: it never moves, renames or deletes user files.
#[derive(Debug, Default, Clone, Copy)]
pub struct FileSystemMediaScanner;

impl FileSystemMediaScanner {
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MediaScanner for FileSystemMediaScanner {
    async fn discover(
        &self,
        root: &Path,
        follow_symlinks: bool,
    ) -> Result<DiscoveryResult, AppError> {
        let root = root.to_path_buf();
        tokio::task::spawn_blocking(move || discover_blocking(&root, follow_symlinks))
            .await
            .map_err(|error| AppError::Storage(format!("media discovery task failed: {error}")))?
    }

    async fn probe(&self, path: &Path) -> Result<ProbedMedia, AppError> {
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || probe_blocking(&path))
            .await
            .map_err(|error| AppError::Storage(format!("media probe task failed: {error}")))?
    }

    async fn check_availability(&self, path: &Path) -> MediaAvailability {
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || check_availability_blocking(&path))
            .await
            .unwrap_or(MediaAvailability::Unreadable)
    }
}

fn discover_blocking(root: &Path, follow_symlinks: bool) -> Result<DiscoveryResult, AppError> {
    let root_metadata = fs::metadata(root).map_err(|error| map_io_error(root, error))?;
    let canonical_root = fs::canonicalize(root).map_err(|error| map_io_error(root, error))?;

    if root_metadata.is_file() {
        if supported_format(&canonical_root).is_none() {
            return Err(AppError::UnsupportedMediaFormat(display_path(
                &canonical_root,
            )));
        }
        let file = discovered_file(root, &canonical_root)?;
        return Ok(DiscoveryResult {
            canonical_root,
            files: vec![file],
            complete: true,
        });
    }

    if !root_metadata.is_dir() {
        return Err(AppError::UnsupportedMediaFormat(display_path(root)));
    }

    let mut visited_directories = HashSet::new();
    visited_directories.insert(canonical_root.clone());
    let mut pending = vec![canonical_root.clone()];
    let mut files: BTreeMap<String, DiscoveredMediaFile> = BTreeMap::new();
    let mut complete = true;

    while let Some(directory) = pending.pop() {
        let is_root = directory == canonical_root;
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if is_root => return Err(map_io_error(&directory, error)),
            // A nested directory that cannot be listed is skipped instead of
            // aborting the whole scan; the root is marked incomplete so its
            // entries are not falsely flagged as missing.
            Err(_) => {
                complete = false;
                continue;
            }
        };

        let mut entry_paths = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => entry_paths.push(entry.path()),
                Err(error) if is_root => return Err(map_io_error(&directory, error)),
                Err(_) => {
                    complete = false;
                    continue;
                }
            }
        }
        entry_paths.sort();

        for entry_path in entry_paths {
            let link_metadata = match fs::symlink_metadata(&entry_path) {
                Ok(metadata) => metadata,
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            let file_type = link_metadata.file_type();
            let is_symlink = file_type.is_symlink();
            if is_symlink && !follow_symlinks {
                continue;
            }

            let resolved_metadata = if is_symlink {
                match fs::metadata(&entry_path) {
                    Ok(metadata) => metadata,
                    Err(_) => continue,
                }
            } else {
                link_metadata
            };

            if resolved_metadata.is_dir() {
                let Ok(canonical_dir) = fs::canonicalize(&entry_path) else {
                    complete = false;
                    continue;
                };
                if visited_directories.insert(canonical_dir.clone()) {
                    pending.push(canonical_dir);
                }
            } else if resolved_metadata.is_file() {
                if supported_format(&entry_path).is_none()
                    && supported_format(
                        &fs::canonicalize(&entry_path).unwrap_or_else(|_| entry_path.clone()),
                    )
                    .is_none()
                {
                    continue;
                }
                let Ok(canonical_file) = fs::canonicalize(&entry_path) else {
                    complete = false;
                    continue;
                };
                let Ok(file) = discovered_file(&entry_path, &canonical_file) else {
                    complete = false;
                    continue;
                };
                files
                    .entry(display_path(&file.canonical_path))
                    .or_insert(file);
            }
        }
    }

    Ok(DiscoveryResult {
        canonical_root,
        files: files.into_values().collect(),
        complete,
    })
}

fn discovered_file(path: &Path, canonical_path: &Path) -> Result<DiscoveredMediaFile, AppError> {
    let metadata =
        fs::metadata(canonical_path).map_err(|error| map_io_error(canonical_path, error))?;
    let modified_at_utc = metadata.modified().ok().map(DateTime::<Utc>::from);
    Ok(DiscoveredMediaFile {
        path: path.to_path_buf(),
        canonical_path: canonical_path.to_path_buf(),
        file_size_bytes: metadata.len(),
        modified_at_utc,
    })
}

fn probe_blocking(path: &Path) -> Result<ProbedMedia, AppError> {
    let canonical_path = fs::canonicalize(path).map_err(|error| map_io_error(path, error))?;
    let format = supported_format(path)
        .or_else(|| supported_format(&canonical_path))
        .ok_or_else(|| AppError::UnsupportedMediaFormat(display_path(path)))?;

    let metadata =
        fs::metadata(&canonical_path).map_err(|error| map_io_error(&canonical_path, error))?;
    if !metadata.is_file() {
        return Err(AppError::UnsupportedMediaFormat(display_path(
            &canonical_path,
        )));
    }
    // Open eagerly so permission errors are reported with a typed error instead
    // of being hidden inside the metadata parser error.
    File::open(&canonical_path).map_err(|error| map_io_error(&canonical_path, error))?;

    let tagged = lofty::read_from_path(&canonical_path).map_err(|error| {
        AppError::MediaProbe(format!("{}: {error}", display_path(&canonical_path)))
    })?;

    let duration_ms = u64::try_from(tagged.properties().duration().as_millis()).unwrap_or(u64::MAX);
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let title = tag
        .and_then(|tag| tag.title())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            path.file_stem()
                .or_else(|| canonical_path.file_stem())
                .map(|stem| stem.to_string_lossy().trim().to_owned())
                .filter(|stem| !stem.is_empty())
        });
    let artist = tag
        .and_then(|tag| tag.artist())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let album = tag
        .and_then(|tag| tag.album())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());

    let fingerprint = fingerprint_file(&canonical_path)?;
    let modified_at_utc = metadata.modified().ok().map(DateTime::<Utc>::from);

    Ok(ProbedMedia {
        canonical_path,
        metadata: MediaMetadata {
            title,
            artist,
            album,
            duration: Some(DurationMs::from_millis(duration_ms)),
            format: Some(format.to_owned()),
        },
        fingerprint,
        file_size_bytes: metadata.len(),
        modified_at_utc,
    })
}

fn fingerprint_file(path: &Path) -> Result<String, AppError> {
    let mut file = File::open(path).map_err(|error| map_io_error(path, error))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| map_io_error(path, error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut encoded = String::with_capacity(7 + digest.len() * 2);
    encoded.push_str("sha256:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(encoded, "{byte:02x}");
    }
    Ok(encoded)
}

fn check_availability_blocking(path: &Path) -> MediaAvailability {
    match fs::metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => MediaAvailability::Missing,
        Err(_) => MediaAvailability::Unreadable,
        Ok(metadata) if !metadata.is_file() => MediaAvailability::Unreadable,
        Ok(_) => match File::open(path) {
            Ok(_) => MediaAvailability::Available,
            Err(error) if error.kind() == io::ErrorKind::NotFound => MediaAvailability::Missing,
            Err(_) => MediaAvailability::Unreadable,
        },
    }
}

fn supported_format(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "wav" => Some("wav"),
        "mp3" => Some("mp3"),
        "flac" => Some("flac"),
        "ogg" | "oga" => Some("ogg"),
        _ => None,
    }
}

fn map_io_error(path: &Path, error: io::Error) -> AppError {
    let display = display_path(path);
    match error.kind() {
        io::ErrorKind::NotFound => AppError::PathNotFound(display),
        io::ErrorKind::PermissionDenied => AppError::PermissionDenied(display),
        _ => AppError::Storage(format!("{display}: {error}")),
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
