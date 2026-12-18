-- Überziele messbar machen: Einheit, Startwert, Zielwert, Startdatum.
-- Das Zieldatum (target_date) existiert schon. Fortschritt wird über Messwerte erfasst.
ALTER TABLE goals ADD COLUMN unit TEXT NOT NULL DEFAULT '';
ALTER TABLE goals ADD COLUMN start_value REAL;
ALTER TABLE goals ADD COLUMN target_value REAL;
ALTER TABLE goals ADD COLUMN start_date TEXT;

CREATE TABLE goal_values (
    goal_id INTEGER NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    value REAL NOT NULL,
    PRIMARY KEY (goal_id, day)
);

-- Monats- und Jahresziele: N Erledigungen (eines Habits oder aller) pro Zeitraum.
-- period_key NULL: gilt für jeden Monat bzw. jedes Jahr, sonst nur für "2026-12" bzw. "2026".
CREATE TABLE period_goals (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    habit_id INTEGER REFERENCES habits(id) ON DELETE CASCADE,
    period TEXT NOT NULL CHECK (period IN ('month', 'year')),
    period_key TEXT,
    target INTEGER NOT NULL CHECK (target >= 1 AND target <= 10000),
    title TEXT NOT NULL DEFAULT ''
);
