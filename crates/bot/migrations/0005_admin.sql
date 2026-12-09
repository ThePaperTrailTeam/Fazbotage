-- Live cost overrides from /admin cost.
CREATE TABLE cost_overrides (
    effect TEXT PRIMARY KEY,
    cost INTEGER NOT NULL
);

-- Simple settings, such as the pause flag.
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
