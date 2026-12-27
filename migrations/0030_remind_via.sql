-- Zustellweg pro Habit: all (alle eingerichteten Wege), app (Push und ntfy), calendar (nur Radicale/Erinnerungen).
ALTER TABLE habits ADD COLUMN remind_via TEXT NOT NULL DEFAULT 'all' CHECK (remind_via IN ('all', 'app', 'calendar'));
