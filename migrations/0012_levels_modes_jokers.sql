-- Joker-Tage (Opt-in): Überspringen kostet einen Joker, pro Habit und Monat gibt es so viele. 0 = aus, dann ist Überspringen unbegrenzt.
ALTER TABLE users ADD COLUMN jokers_per_month INTEGER NOT NULL DEFAULT 0 CHECK (jokers_per_month BETWEEN 0 AND 10);
-- Habits abbauen: 'build' (aufbauen) oder 'quit' (abbauen). Bei Zahl-Habits ist das Ziel dann eine Obergrenze.
ALTER TABLE habits ADD COLUMN mode TEXT NOT NULL DEFAULT 'build' CHECK (mode IN ('build', 'quit'));
-- Minimalversion: Text bei Ja/Nein-Habits, Mindestwert bei Zahl-Habits. Zählt als erledigt, wird aber markiert.
ALTER TABLE habits ADD COLUMN minimal TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN minimal_target REAL;
ALTER TABLE checks ADD COLUMN level TEXT NOT NULL DEFAULT 'full' CHECK (level IN ('full', 'min'));
