-- Gruppen: Anfeuern zwischen Mitgliedern eines gemeinsamen Habits (Einladungscode).
CREATE TABLE cheers (
    id INTEGER PRIMARY KEY,
    code TEXT NOT NULL,
    from_user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    day TEXT NOT NULL,
    seen INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (code, from_user, to_user, day)
);
CREATE INDEX idx_cheers_to ON cheers(to_user, seen);
