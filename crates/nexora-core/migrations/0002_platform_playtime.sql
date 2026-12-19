-- Official platform-reported playtime (for example Steam GetOwnedGames playtime_forever).
-- Kept separate from detected playtime sessions so the two facts are never conflated.
CREATE TABLE IF NOT EXISTS platform_playtime (
    platform TEXT NOT NULL,
    platform_game_id TEXT NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    playtime_minutes INTEGER NOT NULL CHECK (playtime_minutes >= 0),
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (platform, platform_game_id)
);
CREATE INDEX IF NOT EXISTS idx_platform_playtime_game ON platform_playtime (game_id);
