-- Mehrere Erinnerungszeiten (kommagetrennt, HH:MM), Vorlaufzeit in Minuten, Standardzeit für neue Habits.
ALTER TABLE habits ADD COLUMN reminder_extra TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN reminder_lead INTEGER NOT NULL DEFAULT 0 CHECK (reminder_lead BETWEEN 0 AND 180);
ALTER TABLE users ADD COLUMN default_reminder_time TEXT;
ALTER TABLE users ADD COLUMN default_reminder_lead INTEGER NOT NULL DEFAULT 0 CHECK (default_reminder_lead BETWEEN 0 AND 180);
