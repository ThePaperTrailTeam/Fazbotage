-- One row for each sabotage request, whatever its result.
CREATE TABLE sabotages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL,
    effect TEXT NOT NULL,
    params TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX sabotages_user ON sabotages (user_id);
