-- One row for each run. An open run has no end time.
CREATE TABLE runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER
);

-- Game events during a run: wipe, battle_won, shield_used.
CREATE TABLE run_events (
    run_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX run_events_run ON run_events (run_id);

ALTER TABLE sabotages ADD COLUMN run_id INTEGER;
ALTER TABLE sabotages ADD COLUMN cost INTEGER NOT NULL DEFAULT 0;
