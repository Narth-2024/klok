use chrono::{DateTime, Utc};

use crate::{DomainError, DurationMs, MediaId};

/// Availability of an indexed media file on the local filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaAvailability {
    Available,
    Missing,
    Unreadable,
}

impl MediaAvailability {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Missing => "missing",
            Self::Unreadable => "unreadable",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "available" => Ok(Self::Available),
            "missing" => Ok(Self::Missing),
            "unreadable" => Ok(Self::Unreadable),
            _ => Err(DomainError::InvalidMediaData),
        }
    }
}

/// Extracted audio metadata. Every field is optional because local files may
/// have incomplete or absent tags.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<DurationMs>,
    /// Normalized lowercase container format (for example `wav`, `mp3`, `flac`, `ogg`).
    pub format: Option<String>,
}

/// An indexed local audio file. Klok only stores references and metadata; it
/// never stores audio bytes in the database and never owns the original file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFile {
    id: MediaId,
    path: String,
    canonical_path: String,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<DurationMs>,
    format: Option<String>,
    availability: MediaAvailability,
    fingerprint: Option<String>,
    file_size_bytes: Option<u64>,
    modified_at_utc: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl MediaFile {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: MediaId,
        path: impl Into<String>,
        canonical_path: impl Into<String>,
        metadata: MediaMetadata,
        fingerprint: Option<String>,
        file_size_bytes: Option<u64>,
        modified_at_utc: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(
            id,
            path,
            canonical_path,
            metadata,
            MediaAvailability::Available,
            fingerprint,
            file_size_bytes,
            modified_at_utc,
            now,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: MediaId,
        path: impl Into<String>,
        canonical_path: impl Into<String>,
        metadata: MediaMetadata,
        availability: MediaAvailability,
        fingerprint: Option<String>,
        file_size_bytes: Option<u64>,
        modified_at_utc: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let path = path.into();
        let canonical_path = canonical_path.into();
        if path.is_empty() || canonical_path.is_empty() {
            return Err(DomainError::InvalidMediaData);
        }

        Ok(Self {
            id,
            path,
            canonical_path,
            title: normalize_tag(metadata.title),
            artist: normalize_tag(metadata.artist),
            album: normalize_tag(metadata.album),
            duration: metadata.duration,
            format: normalize_format(metadata.format),
            availability,
            fingerprint,
            file_size_bytes,
            modified_at_utc,
            created_at,
            updated_at,
        })
    }

    pub const fn id(&self) -> MediaId {
        self.id
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn canonical_path(&self) -> &str {
        &self.canonical_path
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn artist(&self) -> Option<&str> {
        self.artist.as_deref()
    }

    pub fn album(&self) -> Option<&str> {
        self.album.as_deref()
    }

    pub const fn duration(&self) -> Option<DurationMs> {
        self.duration
    }

    pub fn format(&self) -> Option<&str> {
        self.format.as_deref()
    }

    pub const fn availability(&self) -> MediaAvailability {
        self.availability
    }

    pub fn fingerprint(&self) -> Option<&str> {
        self.fingerprint.as_deref()
    }

    pub const fn file_size_bytes(&self) -> Option<u64> {
        self.file_size_bytes
    }

    pub const fn modified_at_utc(&self) -> Option<DateTime<Utc>> {
        self.modified_at_utc
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub const fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    /// Build domain metadata from the stored fields.
    pub fn metadata(&self) -> MediaMetadata {
        MediaMetadata {
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            duration: self.duration,
            format: self.format.clone(),
        }
    }

    /// Update availability without changing metadata or the original path.
    pub fn set_availability(&mut self, availability: MediaAvailability, now: DateTime<Utc>) {
        if self.availability != availability {
            self.availability = availability;
            self.updated_at = now;
        }
    }

    /// Refresh metadata and filesystem snapshot after probing the same file.
    #[allow(clippy::too_many_arguments)]
    pub fn refresh_probe(
        &mut self,
        metadata: MediaMetadata,
        fingerprint: Option<String>,
        file_size_bytes: Option<u64>,
        modified_at_utc: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) {
        self.title = normalize_tag(metadata.title);
        self.artist = normalize_tag(metadata.artist);
        self.album = normalize_tag(metadata.album);
        self.duration = metadata.duration;
        self.format = normalize_format(metadata.format);
        self.fingerprint = fingerprint;
        self.file_size_bytes = file_size_bytes;
        self.modified_at_utc = modified_at_utc;
        self.availability = MediaAvailability::Available;
        self.updated_at = now;
    }

    /// Point this library entry at a new path after the user explicitly relinks
    /// a moved/renamed file. No filesystem operation is performed here.
    #[allow(clippy::too_many_arguments)]
    pub fn relink(
        &mut self,
        path: impl Into<String>,
        canonical_path: impl Into<String>,
        metadata: MediaMetadata,
        fingerprint: Option<String>,
        file_size_bytes: Option<u64>,
        modified_at_utc: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let path = path.into();
        let canonical_path = canonical_path.into();
        if path.is_empty() || canonical_path.is_empty() {
            return Err(DomainError::InvalidMediaData);
        }
        self.path = path;
        self.canonical_path = canonical_path;
        self.refresh_probe(metadata, fingerprint, file_size_bytes, modified_at_utc, now);
        Ok(())
    }
}

fn normalize_tag(value: Option<String>) -> Option<String> {
    value
        .map(|tag| tag.trim().to_owned())
        .filter(|tag| !tag.is_empty())
}

fn normalize_format(value: Option<String>) -> Option<String> {
    value
        .map(|format| format.trim().to_ascii_lowercase())
        .filter(|format| !format.is_empty())
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
    }

    fn metadata() -> MediaMetadata {
        MediaMetadata {
            title: Some("  Morning Bell  ".to_owned()),
            artist: Some("Klok".to_owned()),
            album: None,
            duration: Some(DurationMs::from_secs(2)),
            format: Some("WAV".to_owned()),
        }
    }

    #[test]
    fn new_normalizes_tags_and_rejects_empty_paths() {
        let media = MediaFile::new(
            MediaId::new(),
            "/music/a.wav",
            "/music/a.wav",
            metadata(),
            Some("abc".to_owned()),
            Some(1234),
            Some(now()),
            now(),
        )
        .unwrap();
        assert_eq!(media.title(), Some("Morning Bell"));
        assert_eq!(media.format(), Some("wav"));
        assert_eq!(media.availability(), MediaAvailability::Available);

        assert_eq!(
            MediaFile::new(
                MediaId::new(),
                "",
                "/music/a.wav",
                metadata(),
                None,
                None,
                None,
                now(),
            ),
            Err(DomainError::InvalidMediaData)
        );
    }

    #[test]
    fn availability_changes_only_bump_timestamp_when_changed() {
        let mut media = MediaFile::new(
            MediaId::new(),
            "/music/a.wav",
            "/music/a.wav",
            metadata(),
            None,
            None,
            None,
            now(),
        )
        .unwrap();
        let later = now() + chrono::Duration::minutes(1);
        media.set_availability(MediaAvailability::Available, later);
        assert_eq!(media.updated_at(), now());
        media.set_availability(MediaAvailability::Missing, later);
        assert_eq!(media.availability(), MediaAvailability::Missing);
        assert_eq!(media.updated_at(), later);
    }

    #[test]
    fn relink_updates_reference_and_marks_available() {
        let mut media = MediaFile::new(
            MediaId::new(),
            "/old/a.wav",
            "/old/a.wav",
            metadata(),
            None,
            Some(10),
            Some(now()),
            now(),
        )
        .unwrap();
        let later = now() + chrono::Duration::minutes(5);
        media.set_availability(MediaAvailability::Missing, later);
        media
            .relink(
                "/new/a.wav",
                "/new/a.wav",
                MediaMetadata {
                    title: Some("Relinked".to_owned()),
                    ..metadata()
                },
                Some("new".to_owned()),
                Some(20),
                Some(later),
                later,
            )
            .unwrap();
        assert_eq!(media.path(), "/new/a.wav");
        assert_eq!(media.canonical_path(), "/new/a.wav");
        assert_eq!(media.title(), Some("Relinked"));
        assert_eq!(media.availability(), MediaAvailability::Available);
        assert_eq!(media.updated_at(), later);
    }

    #[test]
    fn availability_roundtrips_text() {
        for availability in [
            MediaAvailability::Available,
            MediaAvailability::Missing,
            MediaAvailability::Unreadable,
        ] {
            assert_eq!(
                MediaAvailability::parse(availability.as_str()).unwrap(),
                availability
            );
        }
        assert_eq!(
            MediaAvailability::parse("unknown"),
            Err(DomainError::InvalidMediaData)
        );
    }
}
