use std::sync::Arc;

use klok_domain::{MediaId, Playlist, PlaylistId};

use crate::{
    AppError,
    ports::{Clock, MediaRepository, PlaylistRepository},
};

/// Application use cases for local playlists. Playlist operations only touch
/// Klok's database references; media files are never deleted or moved.
#[derive(Clone)]
pub struct PlaylistService {
    playlists: Arc<dyn PlaylistRepository>,
    media: Arc<dyn MediaRepository>,
    clock: Arc<dyn Clock>,
}

impl PlaylistService {
    pub fn new(
        playlists: Arc<dyn PlaylistRepository>,
        media: Arc<dyn MediaRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            playlists,
            media,
            clock,
        }
    }

    pub async fn list(&self) -> Result<Vec<Playlist>, AppError> {
        self.playlists.list().await
    }

    pub async fn create(&self, name: impl Into<String>) -> Result<Playlist, AppError> {
        let playlist = Playlist::new(PlaylistId::new(), name, self.clock.now_utc())?;
        self.playlists.save(&playlist).await?;
        Ok(playlist)
    }

    pub async fn rename(
        &self,
        id: PlaylistId,
        name: impl Into<String>,
    ) -> Result<Playlist, AppError> {
        let mut playlist = self.load(id).await?;
        playlist.rename(name, self.clock.now_utc())?;
        self.playlists.save(&playlist).await?;
        Ok(playlist)
    }

    pub async fn delete(&self, id: PlaylistId) -> Result<bool, AppError> {
        self.playlists.delete(id).await
    }

    pub async fn add_item(&self, id: PlaylistId, media_id: MediaId) -> Result<Playlist, AppError> {
        if self.media.get(media_id).await?.is_none() {
            return Err(AppError::MediaNotFound(media_id));
        }
        let mut playlist = self.load(id).await?;
        playlist.add_item(media_id, self.clock.now_utc())?;
        self.playlists.save(&playlist).await?;
        Ok(playlist)
    }

    pub async fn remove_item(
        &self,
        id: PlaylistId,
        media_id: MediaId,
    ) -> Result<Playlist, AppError> {
        let mut playlist = self.load(id).await?;
        playlist.remove_item(media_id, self.clock.now_utc());
        self.playlists.save(&playlist).await?;
        Ok(playlist)
    }

    pub async fn reorder(&self, id: PlaylistId, items: Vec<MediaId>) -> Result<Playlist, AppError> {
        let mut playlist = self.load(id).await?;
        playlist.reorder(items, self.clock.now_utc())?;
        self.playlists.save(&playlist).await?;
        Ok(playlist)
    }

    async fn load(&self, id: PlaylistId) -> Result<Playlist, AppError> {
        self.playlists
            .get(id)
            .await?
            .ok_or(AppError::PlaylistNotFound(id))
    }
}
