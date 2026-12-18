-- Kalender-Abos (z. B. aus Radicale): werden nur ausgewertet, nicht angezeigt.
CREATE TABLE calendar_subs (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    url       TEXT NOT NULL,
    label     TEXT NOT NULL DEFAULT '',
    synced_at TEXT,
    error     TEXT
);
CREATE INDEX calendar_subs_user ON calendar_subs(user_id);
-- Erkannte Tage: Feiertag oder Urlaub, je Abo. Nur Tag und Art, kein Termininhalt.
CREATE TABLE calendar_days (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    sub_id  INTEGER NOT NULL REFERENCES calendar_subs(id) ON DELETE CASCADE,
    day     TEXT NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('holiday', 'vacation')),
    PRIMARY KEY (sub_id, day, kind)
);
CREATE INDEX calendar_days_user ON calendar_days(user_id, day);
-- Eigene Suchwörter, kommagetrennt. NULL = Standardliste.
ALTER TABLE users ADD COLUMN cal_holiday_words TEXT;
ALTER TABLE users ADD COLUMN cal_vacation_words TEXT;
