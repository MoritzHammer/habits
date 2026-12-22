-- Kleine Merkzettel des Servers (z. B. wann zuletzt gesichert wurde). Schlüssel: last_backup, last_export:<user_id>.
CREATE TABLE app_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
