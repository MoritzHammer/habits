-- Zuordnung Apple-Health-Trainingsart (z. B. "Traditional Strength Training") zu einem Habit.
CREATE TABLE workout_maps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    workout_type TEXT NOT NULL,
    habit_id INTEGER NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    UNIQUE (user_id, workout_type)
);
