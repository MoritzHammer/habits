-- Verknüpfung mit der Bibliothek (library): gelesene Seiten haken Habits ab.
-- Der Schlüssel (wgt_...) liegt verschlüsselt in der Datenbank, nie im Klartext.
CREATE TABLE library_links (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    base_url TEXT NOT NULL,
    widget_key TEXT NOT NULL,
    synced_at TEXT,
    error TEXT,
    -- Seiten, die heute gelesen wurden (aus dem Zuwachs von seiten_monat oder seiten_heute)
    pages_today INTEGER NOT NULL DEFAULT 0,
    last_day TEXT,
    last_month_pages INTEGER,
    book TEXT
);

-- Welche Habits die Bibliothek abhakt. min_pages: ab so vielen Seiten gilt ein Ja/Nein-Habit als erledigt.
CREATE TABLE library_habits (
    habit_id INTEGER PRIMARY KEY REFERENCES habits(id) ON DELETE CASCADE,
    min_pages INTEGER NOT NULL DEFAULT 1
);
