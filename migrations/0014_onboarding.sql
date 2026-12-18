-- Einrichtungsassistent und Funktions-Tour (wie in der Bibliothek). NULL = noch offen.
ALTER TABLE users ADD COLUMN onboarding_done_at TEXT;
ALTER TABLE users ADD COLUMN onboarding_skipped INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN tour_done_at TEXT;

-- Bestandsnutzer mit schon vorhandenen Habits sollen den Assistenten nicht sehen.
UPDATE users
   SET onboarding_done_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
 WHERE id IN (SELECT user_id FROM habits);
