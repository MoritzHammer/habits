-- Motivation: Grund, Identität und Belohnung pro Habit, dazu Einträge für schlechte Tage.
CREATE TABLE habit_motivation (
    habit_id        INTEGER PRIMARY KEY REFERENCES habits(id) ON DELETE CASCADE,
    why             TEXT NOT NULL DEFAULT '',
    identity        TEXT NOT NULL DEFAULT '',
    reward          TEXT NOT NULL DEFAULT '',
    -- Belohnung nach so vielen erledigten Tagen, danach wieder von vorn.
    reward_after    INTEGER NOT NULL DEFAULT 30 CHECK (reward_after BETWEEN 1 AND 1000),
    reward_claimed  INTEGER NOT NULL DEFAULT 0,
    raise_dismissed TEXT
);

CREATE TABLE motivation_notes (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day        TEXT NOT NULL,
    text       TEXT NOT NULL,
    mood       INTEGER CHECK (mood IS NULL OR (mood BETWEEN 1 AND 5)),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_motivation_notes_user ON motivation_notes(user_id, day);
