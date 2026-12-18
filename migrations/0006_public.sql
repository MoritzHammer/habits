-- Öffentliche Ansicht pro Person: alles ist opt-in.
ALTER TABLE users ADD COLUMN public_profile INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN public_bio TEXT NOT NULL DEFAULT '';
ALTER TABLE users ADD COLUMN public_badges INTEGER NOT NULL DEFAULT 1;
ALTER TABLE habits ADD COLUMN is_public INTEGER NOT NULL DEFAULT 0;
