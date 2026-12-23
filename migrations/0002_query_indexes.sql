-- Query indexes for Phase 2 repositories and upcoming scheduler/media phases.

CREATE INDEX idx_alarms_enabled ON alarms(enabled);
CREATE INDEX idx_occurrences_schedule ON alarm_occurrences(scheduled_at_utc);
CREATE INDEX idx_occurrences_alarm_status ON alarm_occurrences(alarm_id, status);
CREATE INDEX idx_media_canonical_path ON media_files(canonical_path);
CREATE INDEX idx_event_log_occurred_at ON event_log(occurred_at);
CREATE INDEX idx_timer_sessions_updated_at ON timer_sessions(updated_at);
CREATE INDEX idx_playlist_items_media ON playlist_items(media_id);
