-- Pausen und Urlaub: Tage, die weder Serie noch Stärke belasten. habit_id NULL = alle Habits.
CREATE TABLE pauses (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    habit_id INTEGER REFERENCES habits(id) ON DELETE CASCADE,
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_pauses_user ON pauses(user_id);

-- Zugangsschlüssel für Automationen (Home Assistant, Kurzbefehle). Nur der Hash wird gespeichert.
CREATE TABLE api_tokens (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_used TEXT
);

-- Habit-Ketten (danach) und gemeinsame Habits (gleicher Code in den Kopien der Mitglieder).
ALTER TABLE habits ADD COLUMN after_id INTEGER REFERENCES habits(id) ON DELETE SET NULL;
ALTER TABLE habits ADD COLUMN share_code TEXT;
CREATE INDEX idx_habits_share ON habits(share_code);

-- Stimmung und Energie pro Tag (1 bis 5).
CREATE TABLE moods (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    mood INTEGER CHECK (mood BETWEEN 1 AND 5),
    energy INTEGER CHECK (energy BETWEEN 1 AND 5),
    PRIMARY KEY (user_id, day)
);

-- Freigeschaltete Erfolge. seen = 0 bis die App die Meldung gezeigt hat.
CREATE TABLE achievements (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    unlocked_at TEXT NOT NULL DEFAULT (datetime('now')),
    seen INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, key)
);
