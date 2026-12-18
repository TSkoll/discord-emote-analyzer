-- Discord Emote Analyzer schema

CREATE TABLE users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL,
    global_name TEXT,
    avatar TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE guilds (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    icon TEXT,
    bot_installed INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL
);

CREATE TABLE sessions (
    id_hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    csrf_token TEXT NOT NULL,
    access_token_enc TEXT NOT NULL,
    refresh_token_enc TEXT,
    token_expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX idx_sessions_user ON sessions(user_id);
CREATE INDEX idx_sessions_expires ON sessions(expires_at);

CREATE TABLE oauth_states (
    state_hash TEXT PRIMARY KEY,
    code_verifier_enc TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE TABLE user_guild_memberships (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    guild_id TEXT NOT NULL,
    refreshed_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, guild_id)
);

CREATE INDEX idx_memberships_guild ON user_guild_memberships(guild_id);

CREATE TABLE membership_syncs (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    refreshed_at INTEGER NOT NULL
);

CREATE TABLE scans (
    id TEXT PRIMARY KEY,
    guild_id TEXT NOT NULL REFERENCES guilds(id),
    guild_name TEXT NOT NULL,
    guild_icon TEXT,
    created_by_user_id TEXT NOT NULL REFERENCES users(id),
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'completed', 'failed', 'cancelled', 'interrupted')),
    cutoff_at INTEGER NOT NULL,
    date_from INTEGER,
    date_to INTEGER,
    include_threads INTEGER NOT NULL DEFAULT 1,
    channel_ids_json TEXT,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    finished_at INTEGER,
    error TEXT,
    channels_total INTEGER NOT NULL DEFAULT 0,
    channels_done INTEGER NOT NULL DEFAULT 0,
    channels_skipped INTEGER NOT NULL DEFAULT 0,
    channels_failed INTEGER NOT NULL DEFAULT 0,
    messages_scanned INTEGER NOT NULL DEFAULT 0,
    messages_included INTEGER NOT NULL DEFAULT 0,
    emoji_occurrences INTEGER NOT NULL DEFAULT 0,
    reaction_adds INTEGER NOT NULL DEFAULT 0,
    stickers_sent INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_scans_guild_status ON scans(guild_id, status);
CREATE INDEX idx_scans_status ON scans(status);
CREATE INDEX idx_scans_finished ON scans(finished_at);

CREATE TABLE scan_channels (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    parent_id TEXT,
    parent_name TEXT,
    is_thread INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'done', 'skipped', 'failed')),
    skip_reason TEXT,
    cursor_before TEXT,
    messages_scanned INTEGER NOT NULL DEFAULT 0,
    messages_included INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    started_at INTEGER,
    finished_at INTEGER,
    PRIMARY KEY (scan_id, channel_id)
);

CREATE INDEX idx_scan_channels_status ON scan_channels(scan_id, status);

CREATE TABLE scan_warnings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    channel_id TEXT,
    code TEXT NOT NULL,
    message TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_scan_warnings_scan ON scan_warnings(scan_id);

CREATE TABLE scan_users (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL,
    username TEXT NOT NULL,
    global_name TEXT,
    avatar TEXT,
    is_bot INTEGER NOT NULL DEFAULT 0,
    is_webhook INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (scan_id, user_id)
);

CREATE TABLE scan_emojis (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    emoji_key TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('custom', 'unicode')),
    custom_emoji_id TEXT,
    name TEXT,
    display TEXT NOT NULL,
    animated INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL CHECK (source IN ('guild', 'external', 'unicode')),
    in_guild INTEGER NOT NULL DEFAULT 0,
    available INTEGER,
    PRIMARY KEY (scan_id, emoji_key)
);

CREATE TABLE scan_stickers (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    sticker_id TEXT NOT NULL,
    name TEXT NOT NULL,
    format_type INTEGER NOT NULL DEFAULT 1,
    source TEXT NOT NULL CHECK (source IN ('guild', 'other')),
    in_guild INTEGER NOT NULL DEFAULT 0,
    description TEXT,
    available INTEGER,
    PRIMARY KEY (scan_id, sticker_id)
);

CREATE TABLE message_emoji_usage (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    author_is_bot INTEGER NOT NULL DEFAULT 0,
    author_is_webhook INTEGER NOT NULL DEFAULT 0,
    message_ts INTEGER NOT NULL,
    emoji_key TEXT NOT NULL,
    occurrences INTEGER NOT NULL,
    PRIMARY KEY (scan_id, message_id, emoji_key)
);

CREATE INDEX idx_meu_scan_ts ON message_emoji_usage(scan_id, message_ts);
CREATE INDEX idx_meu_scan_channel ON message_emoji_usage(scan_id, channel_id);
CREATE INDEX idx_meu_scan_author ON message_emoji_usage(scan_id, author_id);
CREATE INDEX idx_meu_scan_emoji ON message_emoji_usage(scan_id, emoji_key);

CREATE TABLE sticker_usage (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    author_is_bot INTEGER NOT NULL DEFAULT 0,
    author_is_webhook INTEGER NOT NULL DEFAULT 0,
    message_ts INTEGER NOT NULL,
    sticker_id TEXT NOT NULL,
    occurrences INTEGER NOT NULL,
    PRIMARY KEY (scan_id, message_id, sticker_id)
);

CREATE INDEX idx_sticker_scan_ts ON sticker_usage(scan_id, message_ts);
CREATE INDEX idx_sticker_scan_channel ON sticker_usage(scan_id, channel_id);
CREATE INDEX idx_sticker_scan_author ON sticker_usage(scan_id, author_id);
CREATE INDEX idx_sticker_scan_sticker ON sticker_usage(scan_id, sticker_id);

CREATE TABLE reaction_usage (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    message_author_id TEXT NOT NULL,
    message_ts INTEGER NOT NULL,
    emoji_key TEXT NOT NULL,
    total_count INTEGER NOT NULL DEFAULT 0,
    normal_count INTEGER NOT NULL DEFAULT 0,
    burst_count INTEGER NOT NULL DEFAULT 0,
    reactors_complete INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (scan_id, message_id, emoji_key)
);

CREATE INDEX idx_reaction_usage_scan_ts ON reaction_usage(scan_id, message_ts);
CREATE INDEX idx_reaction_usage_scan_channel ON reaction_usage(scan_id, channel_id);

CREATE TABLE reaction_reactors (
    scan_id TEXT NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    reactor_id TEXT NOT NULL,
    reactor_is_bot INTEGER NOT NULL DEFAULT 0,
    reactor_is_webhook INTEGER NOT NULL DEFAULT 0,
    message_ts INTEGER NOT NULL,
    emoji_key TEXT NOT NULL,
    reaction_type INTEGER NOT NULL CHECK (reaction_type IN (0, 1)),
    PRIMARY KEY (scan_id, message_id, emoji_key, reaction_type, reactor_id)
);

CREATE INDEX idx_reactors_scan_ts ON reaction_reactors(scan_id, message_ts);
CREATE INDEX idx_reactors_scan_channel ON reaction_reactors(scan_id, channel_id);
CREATE INDEX idx_reactors_scan_reactor ON reaction_reactors(scan_id, reactor_id);
CREATE INDEX idx_reactors_scan_emoji ON reaction_reactors(scan_id, emoji_key);
