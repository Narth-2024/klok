use chrono::{DateTime, Utc};

use crate::{DomainError, MediaId, PlaylistId};

/// A local playlist. Items are media IDs in playback order; deleting a playlist
/// only removes Klok metadata, never the referenced audio files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    id: PlaylistId,
    name: String,
    items: Vec<MediaId>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl Playlist {
    pub fn new(
        id: PlaylistId,
        name: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(id, name, Vec::new(), now, now)
    }

    pub fn restore(
        id: PlaylistId,
        name: impl Into<String>,
        items: Vec<MediaId>,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(DomainError::EmptyPlaylistName);
        }
        ensure_unique(&items)?;
        Ok(Self {
            id,
            name: name.trim().to_owned(),
            items,
            created_at,
            updated_at,
        })
    }

    pub const fn id(&self) -> PlaylistId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn items(&self) -> &[MediaId] {
        &self.items
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub const fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    pub fn rename(
        &mut self,
        name: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(DomainError::EmptyPlaylistName);
        }
        self.name = name.trim().to_owned();
        self.updated_at = now;
        Ok(())
    }

    pub fn add_item(&mut self, media_id: MediaId, now: DateTime<Utc>) -> Result<(), DomainError> {
        if self.items.contains(&media_id) {
            return Err(DomainError::DuplicatePlaylistItem);
        }
        self.items.push(media_id);
        self.updated_at = now;
        Ok(())
    }

    pub fn remove_item(&mut self, media_id: MediaId, now: DateTime<Utc>) -> bool {
        let Some(position) = self.items.iter().position(|item| *item == media_id) else {
            return false;
        };
        self.items.remove(position);
        self.updated_at = now;
        true
    }

    pub fn reorder(&mut self, items: Vec<MediaId>, now: DateTime<Utc>) -> Result<(), DomainError> {
        let mut before = self.items.clone();
        let mut after = items.clone();
        before.sort();
        after.sort();
        if before != after {
            return Err(DomainError::InvalidPlaylistOrder);
        }
        self.items = items;
        self.updated_at = now;
        Ok(())
    }
}

fn ensure_unique(items: &[MediaId]) -> Result<(), DomainError> {
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    for item in items {
        if !seen.insert(*item) {
            return Err(DomainError::DuplicatePlaylistItem);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
    }

    #[test]
    fn playlist_manages_items_and_rejects_duplicates() {
        let mut playlist = Playlist::new(PlaylistId::new(), "  Foco  ", now()).unwrap();
        assert_eq!(playlist.name(), "Foco");
        let first = MediaId::new();
        let second = MediaId::new();
        let later = now() + chrono::Duration::minutes(1);

        playlist.add_item(first, later).unwrap();
        playlist.add_item(second, later).unwrap();
        assert_eq!(
            playlist.add_item(first, later),
            Err(DomainError::DuplicatePlaylistItem)
        );
        assert_eq!(playlist.items(), &[first, second]);

        playlist.reorder(vec![second, first], later).unwrap();
        assert_eq!(playlist.items(), &[second, first]);
        assert_eq!(
            playlist.reorder(vec![second], later),
            Err(DomainError::InvalidPlaylistOrder)
        );

        assert!(playlist.remove_item(first, later));
        assert!(!playlist.remove_item(first, later));
        assert_eq!(playlist.items(), &[second]);
    }

    #[test]
    fn playlist_rejects_empty_name_and_restore_duplicates() {
        assert_eq!(
            Playlist::new(PlaylistId::new(), "   ", now()),
            Err(DomainError::EmptyPlaylistName)
        );
        let id = MediaId::new();
        assert_eq!(
            Playlist::restore(PlaylistId::new(), "x", vec![id, id], now(), now()),
            Err(DomainError::DuplicatePlaylistItem)
        );
    }
}
