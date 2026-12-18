-- Frei definierbare Tagestypen (Arbeitstag, Homeoffice, Wochenende, ...) pro Person.
-- weekdays: Wochentag-Maske (Mo = 1). Jeder Wochentag gehört zu genau einem Typ.
-- cal_words: Suchwörter, kommagetrennt. Ganztägige Kalender-Termine mit einem Wort machen den Tag zu diesem Typ.
CREATE TABLE day_types (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT 'blue',
    weekdays INTEGER NOT NULL DEFAULT 0,
    cal_words TEXT,
    sort INTEGER NOT NULL DEFAULT 0,
    -- 1 = Tage dieses Typs pausieren alle Habits (zum Beispiel Krank), nur für einzelne Tage oder Kalender-Termine
    pauses INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX day_types_user ON day_types(user_id, sort);

-- Zeitfenster eines Habits pro Tagestyp. Gibt es keine Fenster, gilt das Habit an jedem Tag.
CREATE TABLE habit_windows (
    habit_id INTEGER NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    day_type_id INTEGER NOT NULL REFERENCES day_types(id) ON DELETE CASCADE,
    from_time TEXT NOT NULL,
    to_time TEXT,
    PRIMARY KEY (habit_id, day_type_id)
);

-- Welcher Tagestyp für Feiertage aus dem Kalender gilt.
ALTER TABLE users ADD COLUMN holiday_type_id INTEGER;

-- Bestehende Einstellungen übernehmen: Arbeitstag und Frei.
INSERT INTO day_types (user_id, name, color, weekdays, sort) SELECT id, 'Arbeitstag', 'blue', workdays & 127, 0 FROM users;
INSERT INTO day_types (user_id, name, color, weekdays, sort) SELECT id, 'Frei', 'yellow', 127 & ~workdays, 1 FROM users;
INSERT INTO day_types (user_id, name, color, weekdays, sort, pauses) SELECT id, 'Krank', 'red', 0, 2, 1 FROM users;
UPDATE users SET holiday_type_id = (SELECT id FROM day_types t WHERE t.user_id = users.id AND t.name = 'Frei');

INSERT INTO habit_windows (habit_id, day_type_id, from_time, to_time)
SELECT h.id, t.id, h.work_from, h.work_to FROM habits h JOIN day_types t ON t.user_id = h.user_id AND t.name = 'Arbeitstag' WHERE h.work_from IS NOT NULL;
INSERT INTO habit_windows (habit_id, day_type_id, from_time, to_time)
SELECT h.id, t.id, h.free_from, h.free_to FROM habits h JOIN day_types t ON t.user_id = h.user_id AND t.name = 'Frei' WHERE h.free_from IS NOT NULL;

ALTER TABLE habits DROP COLUMN work_from;
ALTER TABLE habits DROP COLUMN work_to;
ALTER TABLE habits DROP COLUMN free_from;
ALTER TABLE habits DROP COLUMN free_to;

-- calendar_days kennt jetzt auch 'type:<id>'. SQLite kann die CHECK-Regel nicht ändern, also neu aufbauen.
CREATE TABLE calendar_days_new (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    sub_id  INTEGER NOT NULL REFERENCES calendar_subs(id) ON DELETE CASCADE,
    day     TEXT NOT NULL,
    kind    TEXT NOT NULL,
    PRIMARY KEY (sub_id, day, kind)
);
INSERT INTO calendar_days_new (user_id, sub_id, day, kind) SELECT user_id, sub_id, day, kind FROM calendar_days;
DROP TABLE calendar_days;
ALTER TABLE calendar_days_new RENAME TO calendar_days;
CREATE INDEX calendar_days_user ON calendar_days(user_id, day);

-- Art eines Kalender-Abos: auto (Termine am Titel erkennen), holiday (jeder ganztägige Termin ist ein Feiertag), vacation (jeder ist Urlaub).
ALTER TABLE calendar_subs ADD COLUMN mode TEXT NOT NULL DEFAULT 'auto';

-- Tagestyp für einen einzelnen Tag überschreiben (spontan Homeoffice, krank ...).
CREATE TABLE day_overrides (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    day_type_id INTEGER NOT NULL REFERENCES day_types(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, day)
);
