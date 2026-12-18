-- Gruppen: wer die Gruppe gestartet hat, darf sie verwalten (Mitglieder entfernen, Code erneuern).
CREATE TABLE habit_groups (
    code TEXT PRIMARY KEY,
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
-- Bestehende Gruppen: das älteste Habit mit dem Code gehört dem Ersteller.
INSERT INTO habit_groups (code, owner_id)
SELECT h.share_code, h.user_id FROM habits h
WHERE h.share_code IS NOT NULL AND h.id = (SELECT MIN(x.id) FROM habits x WHERE x.share_code = h.share_code);
