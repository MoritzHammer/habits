-- Verbrauchte Einmal-Links der ntfy-Aktion "Erledigt" (nur der Hash der Signatur, keine Daten).
CREATE TABLE ntfy_used (
    sig     TEXT PRIMARY KEY,
    used_at TEXT NOT NULL DEFAULT (datetime('now'))
);
