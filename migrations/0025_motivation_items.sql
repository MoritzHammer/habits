-- Eigene Zitate und Dinge, auf die man stolz ist.
CREATE TABLE motivation_items (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('quote', 'proud')),
    text       TEXT NOT NULL,
    source     TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_motivation_items_user ON motivation_items(user_id, kind);
