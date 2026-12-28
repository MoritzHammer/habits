-- Beweisfotos und Freundesgruppen (Crews).
-- Habits, bei denen ein Foto zum Erledigen gehört (photo) oder zusätzlich eine KI-Prüfung läuft (photo_ai).
CREATE TABLE habit_proof (
    habit_id INTEGER PRIMARY KEY REFERENCES habits(id) ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK (mode IN ('photo', 'photo_ai'))
);

-- Ein Foto je Habit und Tag. Nach Ablauf der Aufbewahrung wird nur `data` geleert, die Zeile bleibt
-- (Zweifel und Wertung vergangener Monate hängen daran).
CREATE TABLE proofs (
    id INTEGER PRIMARY KEY,
    habit_id INTEGER NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    mime TEXT NOT NULL,
    data BLOB,
    ai_verdict TEXT CHECK (ai_verdict IS NULL OR ai_verdict IN ('ok', 'doubtful', 'no')),
    ai_note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (habit_id, day)
);
CREATE INDEX idx_proofs_user ON proofs(user_id, created_at);

CREATE TABLE proof_flags (
    proof_id INTEGER NOT NULL REFERENCES proofs(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (proof_id, user_id)
);

CREATE TABLE crews (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    code TEXT NOT NULL UNIQUE,
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    penalty TEXT NOT NULL DEFAULT '',
    keep_days INTEGER NOT NULL DEFAULT 30 CHECK (keep_days BETWEEN 1 AND 365),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE crew_members (
    crew_id INTEGER NOT NULL REFERENCES crews(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    joined_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (crew_id, user_id)
);
CREATE INDEX idx_crew_members_user ON crew_members(user_id);

-- Wer die Strafe eines Monats schon bezahlt hat.
CREATE TABLE crew_paid (
    crew_id INTEGER NOT NULL REFERENCES crews(id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    paid_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (crew_id, month, user_id)
);
