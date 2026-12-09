-- A pool collects Faz-Tokens from several users for one ULTIMATE effect.
CREATE TABLE pools (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    effect TEXT NOT NULL,
    params TEXT NOT NULL,
    target INTEGER NOT NULL,
    raised INTEGER NOT NULL DEFAULT 0,
    -- open, fired, expired or failed
    status TEXT NOT NULL DEFAULT 'open',
    created_at INTEGER NOT NULL
);

-- One row for each chip-in.
CREATE TABLE pool_shares (
    pool_id INTEGER NOT NULL,
    user_id TEXT NOT NULL,
    amount INTEGER NOT NULL
);
CREATE INDEX pool_shares_pool ON pool_shares (pool_id);
