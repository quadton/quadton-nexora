-- Nexora local database, schema version 1.
-- Device-specific data (installations, executable paths, launch profiles) never leaves this file.
-- Syncable user data is mirrored to the cloud through sync_queue and identified by entity_type/entity_id.

CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- A cached account profile permits access to local data while the cloud is unavailable.
CREATE TABLE IF NOT EXISTS account_cache (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    user_id TEXT NOT NULL,
    email TEXT NOT NULL,
    display_name TEXT NOT NULL,
    cached_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS platform_accounts (
    id TEXT PRIMARY KEY,
    platform TEXT NOT NULL,
    external_account_id TEXT,
    display_name TEXT,
    connection_state TEXT NOT NULL CHECK (connection_state IN ('connected', 'expired', 'local_only', 'revoked')),
    last_synced_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (platform, external_account_id)
);

CREATE TABLE IF NOT EXISTS games (
    id TEXT PRIMARY KEY,
    canonical_title TEXT NOT NULL,
    sort_title TEXT NOT NULL,
    description TEXT,
    developer TEXT,
    publisher TEXT,
    release_date TEXT,
    genres TEXT NOT NULL DEFAULT '[]',
    cover_url TEXT,
    hero_url TEXT,
    accent_color TEXT,
    metadata_source TEXT,
    metadata_updated_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_games_sort_title ON games (sort_title);
CREATE INDEX IF NOT EXISTS idx_games_release_date ON games (release_date);

CREATE TABLE IF NOT EXISTS game_identities (
    id TEXT PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    platform TEXT NOT NULL,
    platform_game_id TEXT NOT NULL,
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (platform, platform_game_id)
);
CREATE INDEX IF NOT EXISTS idx_game_identities_game ON game_identities (game_id);

-- Verified ownership is distinct from a detected installation.
CREATE TABLE IF NOT EXISTS ownerships (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES platform_accounts (id) ON DELETE CASCADE,
    game_identity_id TEXT NOT NULL REFERENCES game_identities (id) ON DELETE CASCADE,
    verification_method TEXT NOT NULL,
    verified_at TEXT NOT NULL,
    last_synced_at TEXT NOT NULL,
    UNIQUE (account_id, game_identity_id)
);
CREATE INDEX IF NOT EXISTS idx_ownerships_identity ON ownerships (game_identity_id);

CREATE TABLE IF NOT EXISTS installations (
    id TEXT PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    platform TEXT NOT NULL,
    source_identity_id TEXT REFERENCES game_identities (id) ON DELETE SET NULL,
    install_path TEXT NOT NULL,
    executable_path TEXT,
    launch_uri TEXT,
    label TEXT NOT NULL DEFAULT 'Default',
    is_primary INTEGER NOT NULL DEFAULT 1 CHECK (is_primary IN (0, 1)),
    status TEXT NOT NULL DEFAULT 'installed' CHECK (status IN ('installed', 'missing', 'unverified')),
    detected_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    UNIQUE (platform, install_path)
);
CREATE INDEX IF NOT EXISTS idx_installations_game ON installations (game_id);

CREATE TABLE IF NOT EXISTS launch_profiles (
    id TEXT PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    installation_id TEXT REFERENCES installations (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    launch_method TEXT NOT NULL CHECK (launch_method IN ('platform_uri', 'direct_executable')),
    arguments TEXT NOT NULL DEFAULT '[]',
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at TEXT NOT NULL,
    UNIQUE (installation_id, name)
);
CREATE INDEX IF NOT EXISTS idx_launch_profiles_game ON launch_profiles (game_id);

CREATE TABLE IF NOT EXISTS collections (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    color TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS collection_items (
    collection_id TEXT NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    added_at TEXT NOT NULL,
    PRIMARY KEY (collection_id, game_id)
);

CREATE TABLE IF NOT EXISTS tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    color TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS game_tags (
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (game_id, tag_id)
);

CREATE TABLE IF NOT EXISTS favorites (
    game_id TEXT PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    added_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS play_sessions (
    id TEXT PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    installation_id TEXT REFERENCES installations (id) ON DELETE SET NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT,
    duration_seconds INTEGER CHECK (duration_seconds IS NULL OR duration_seconds >= 0),
    detection_source TEXT NOT NULL DEFAULT 'process_monitor',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'completed', 'interrupted')),
    created_at TEXT NOT NULL
);
-- One active session per game, even when the game runs several processes.
CREATE UNIQUE INDEX IF NOT EXISTS idx_one_active_session_per_game
    ON play_sessions (game_id) WHERE status = 'active';
CREATE INDEX IF NOT EXISTS idx_play_sessions_started ON play_sessions (started_at);

CREATE TABLE IF NOT EXISTS playtime_daily (
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0),
    PRIMARY KEY (game_id, day)
);
CREATE INDEX IF NOT EXISTS idx_playtime_daily_day ON playtime_daily (day);

CREATE TABLE IF NOT EXISTS backlog_entries (
    game_id TEXT PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('want_to_play', 'playing', 'paused', 'completed', 'abandoned', 'hundred_percent')),
    progress_percent INTEGER NOT NULL DEFAULT 0 CHECK (progress_percent BETWEEN 0 AND 100),
    notes TEXT,
    started_at TEXT,
    completed_at TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS backlog_history (
    id TEXT PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    from_status TEXT,
    to_status TEXT NOT NULL,
    changed_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_backlog_history_game ON backlog_history (game_id, changed_at);

CREATE TABLE IF NOT EXISTS achievements (
    id TEXT PRIMARY KEY,
    game_id TEXT REFERENCES games (id) ON DELETE CASCADE,
    platform TEXT NOT NULL,
    platform_achievement_id TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT,
    icon_url TEXT,
    is_hidden INTEGER NOT NULL DEFAULT 0 CHECK (is_hidden IN (0, 1)),
    global_percent REAL,
    UNIQUE (platform, platform_achievement_id)
);

CREATE TABLE IF NOT EXISTS user_achievements (
    achievement_id TEXT PRIMARY KEY REFERENCES achievements (id) ON DELETE CASCADE,
    unlocked_at TEXT,
    progress REAL CHECK (progress IS NULL OR (progress >= 0 AND progress <= 1))
);

CREATE TABLE IF NOT EXISTS wishlist (
    game_id TEXT NOT NULL,
    title TEXT NOT NULL,
    store_url TEXT,
    target_price_cents INTEGER CHECK (target_price_cents IS NULL OR target_price_cents >= 0),
    currency TEXT NOT NULL DEFAULT 'USD',
    notes TEXT,
    release_notify INTEGER NOT NULL DEFAULT 0 CHECK (release_notify IN (0, 1)),
    added_at TEXT NOT NULL,
    PRIMARY KEY (game_id)
);

-- Transactional outbox. Exactly one pending mutation per entity: newest local state wins.
CREATE TABLE IF NOT EXISTS sync_queue (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    operation TEXT NOT NULL CHECK (operation IN ('upsert', 'delete')),
    payload TEXT NOT NULL,
    base_version INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT,
    last_error TEXT,
    created_at TEXT NOT NULL,
    UNIQUE (entity_type, entity_id)
);

CREATE TABLE IF NOT EXISTS sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS themes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    manifest_json TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'local' CHECK (source IN ('builtin', 'local', 'community')),
    installed_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS extensions (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('theme', 'ui', 'core', 'platform')),
    manifest_json TEXT NOT NULL,
    package_path TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    installed_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS extension_permissions (
    extension_id TEXT NOT NULL REFERENCES extensions (id) ON DELETE CASCADE,
    capability TEXT NOT NULL,
    granted_at TEXT NOT NULL,
    revoked_at TEXT,
    PRIMARY KEY (extension_id, capability)
);

CREATE TABLE IF NOT EXISTS activity_events (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    payload TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_activity_events_created ON activity_events (created_at);

-- Cloud-synced profile settings are stored as one versioned JSON document.
CREATE TABLE IF NOT EXISTS profile_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    display_name TEXT NOT NULL DEFAULT 'Player',
    bio TEXT NOT NULL DEFAULT '',
    avatar_color TEXT NOT NULL DEFAULT '#60466F',
    profile_visibility TEXT NOT NULL DEFAULT 'friends' CHECK (profile_visibility IN ('private', 'friends', 'public')),
    share_playtime INTEGER NOT NULL DEFAULT 0 CHECK (share_playtime IN (0, 1)),
    share_achievements INTEGER NOT NULL DEFAULT 0 CHECK (share_achievements IN (0, 1)),
    share_activity INTEGER NOT NULL DEFAULT 0 CHECK (share_activity IN (0, 1)),
    share_collections INTEGER NOT NULL DEFAULT 0 CHECK (share_collections IN (0, 1)),
    updated_at TEXT NOT NULL
);
