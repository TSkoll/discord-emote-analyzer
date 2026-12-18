-- Per-message activity rows: tracks every included message (even ones with no emoji,
-- stickers, or reactions) so dashboards can chart message volume as context.
CREATE TABLE scan_messages (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    author_is_bot INTEGER NOT NULL DEFAULT 0,
    author_is_webhook INTEGER NOT NULL DEFAULT 0,
    message_ts INTEGER NOT NULL,
    PRIMARY KEY (scan_id, message_id)
);

CREATE INDEX idx_scan_messages_ts ON scan_messages(scan_id, message_ts);
CREATE INDEX idx_scan_messages_channel ON scan_messages(scan_id, channel_id);
CREATE INDEX idx_scan_messages_author ON scan_messages(scan_id, author_id);
