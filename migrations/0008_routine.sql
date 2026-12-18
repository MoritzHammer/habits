-- Tagesroutine: Zeitfenster pro Habit für Arbeitstage und freie Tage, Nachfass-Erinnerung.
ALTER TABLE habits ADD COLUMN work_from TEXT;
ALTER TABLE habits ADD COLUMN work_to TEXT;
ALTER TABLE habits ADD COLUMN free_from TEXT;
ALTER TABLE habits ADD COLUMN free_to TEXT;
ALTER TABLE habits ADD COLUMN nudge INTEGER NOT NULL DEFAULT 1;
-- Arbeitstage als Wochentag-Maske (Mo = 1), Standard Montag bis Freitag.
ALTER TABLE users ADD COLUMN workdays INTEGER NOT NULL DEFAULT 31;
-- Minuten nach Beginn des Zeitfensters, nach denen ein offenes Habit nachgefragt wird (0 = nie).
ALTER TABLE users ADD COLUMN nudge_minutes INTEGER NOT NULL DEFAULT 60 CHECK (nudge_minutes BETWEEN 0 AND 480);
