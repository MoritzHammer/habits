-- Nachgetragene Summen: "so oft habe ich das im Zeitraum gemacht", ohne erfundene Einzeltage.
-- Sie zählen in Statistik-Summen und Monats-/Jahreszielen, nicht in Serien und Heatmap.
CREATE TABLE habit_backfills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    habit_id INTEGER NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    from_day TEXT NOT NULL,
    to_day TEXT NOT NULL,
    count INTEGER NOT NULL CHECK (count > 0),
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX idx_backfills_habit ON habit_backfills(habit_id, to_day);
