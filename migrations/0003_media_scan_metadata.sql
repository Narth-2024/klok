-- Phase 3 media library support: filesystem snapshot for incremental scans,
-- unique canonical path per indexed file and availability search indexes.

ALTER TABLE media_files ADD COLUMN file_size_bytes INTEGER
  CHECK (file_size_bytes IS NULL OR file_size_bytes >= 0);
ALTER TABLE media_files ADD COLUMN modified_at_utc TEXT;

DROP INDEX IF EXISTS idx_media_canonical_path;
CREATE UNIQUE INDEX idx_media_canonical_path_unique ON media_files(canonical_path);
CREATE INDEX idx_media_availability ON media_files(availability);
CREATE INDEX idx_media_title ON media_files(title);
CREATE INDEX idx_playlists_name ON playlists(name);
