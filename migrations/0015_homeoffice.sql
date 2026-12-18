-- Homeoffice als eigener Tagestyp neben Arbeitstag (Büro) und frei.
-- homeoffice_days: Wochentag-Maske (Mo = 1), Teilmenge der Arbeitstage, an denen du im Homeoffice bist.
ALTER TABLE users ADD COLUMN homeoffice_days INTEGER NOT NULL DEFAULT 0;
-- Eigene Suchwörter für Homeoffice-Tage im Kalender-Abo, kommagetrennt. NULL = Standardliste.
ALTER TABLE users ADD COLUMN cal_home_words TEXT;
-- Zeitfenster pro Habit für Homeoffice-Tage.
ALTER TABLE habits ADD COLUMN home_from TEXT;
ALTER TABLE habits ADD COLUMN home_to TEXT;

-- calendar_days kennt jetzt auch die Art "home". SQLite kann die CHECK-Regel nicht ändern, also neu aufbauen.
CREATE TABLE calendar_days_new (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    sub_id  INTEGER NOT NULL REFERENCES calendar_subs(id) ON DELETE CASCADE,
    day     TEXT NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('holiday', 'vacation', 'home')),
    PRIMARY KEY (sub_id, day, kind)
);
INSERT INTO calendar_days_new (user_id, sub_id, day, kind) SELECT user_id, sub_id, day, kind FROM calendar_days;
DROP TABLE calendar_days;
ALTER TABLE calendar_days_new RENAME TO calendar_days;
CREATE INDEX calendar_days_user ON calendar_days(user_id, day);
