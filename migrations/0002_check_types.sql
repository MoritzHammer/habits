-- Habit-Arten: 'check' (Ja/Nein) oder 'count' (Zahl mit Ziel und Einheit).
ALTER TABLE habits ADD COLUMN kind TEXT NOT NULL DEFAULT 'check' CHECK (kind IN ('check', 'count'));
ALTER TABLE habits ADD COLUMN target REAL NOT NULL DEFAULT 1;
ALTER TABLE habits ADD COLUMN unit TEXT NOT NULL DEFAULT '';

-- Einträge: done (erledigt), part (Zahl unter Ziel), skip (übersprungen, bricht keine Serie), none (nur Notiz).
ALTER TABLE checks ADD COLUMN status TEXT NOT NULL DEFAULT 'done' CHECK (status IN ('done', 'part', 'skip', 'none'));
ALTER TABLE checks ADD COLUMN value REAL;
ALTER TABLE checks ADD COLUMN note TEXT NOT NULL DEFAULT '';
