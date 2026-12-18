CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    display_name TEXT,
    email TEXT,
    widget_key TEXT,
    caldav_url TEXT,
    caldav_user TEXT,
    caldav_password TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE categories (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT 'blue',
    sort INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE goals (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT 'red',
    target_date TEXT,
    archived INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE habits (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    uid TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    icon TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT 'blue',
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    goal_id INTEGER REFERENCES goals(id) ON DELETE SET NULL,
    -- daily | weekly (per_week mal pro Woche) | weekdays (feste Wochentage, Bitmaske Mo = 1)
    freq TEXT NOT NULL DEFAULT 'daily' CHECK (freq IN ('daily', 'weekly', 'weekdays')),
    per_week INTEGER NOT NULL DEFAULT 1 CHECK (per_week BETWEEN 1 AND 7),
    weekdays INTEGER NOT NULL DEFAULT 127,
    reminder_time TEXT,
    reminder_days INTEGER NOT NULL DEFAULT 127,
    start_date TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0,
    sort INTEGER NOT NULL DEFAULT 0,
    sync_status TEXT NOT NULL DEFAULT 'off',
    sync_error TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_habits_user ON habits(user_id, archived, sort);

CREATE TABLE checks (
    habit_id INTEGER NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (habit_id, day)
);
CREATE INDEX idx_checks_day ON checks(day);
