-- Wie schwer es gefallen ist (1 bis 5), optional pro Tag und Habit.
ALTER TABLE checks ADD COLUMN effort INTEGER CHECK (effort IS NULL OR (effort BETWEEN 1 AND 5));
