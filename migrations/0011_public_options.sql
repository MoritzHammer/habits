-- Feiner einstellbar, was öffentlich ist.
-- Profil (Bitmaske): 1 Level, 2 Kennzahlen, 4 Aktivitätsraster, 8 echter Name, 16 Habits zum Übernehmen.
ALTER TABLE users ADD COLUMN public_opts INTEGER NOT NULL DEFAULT 30;
-- Je Habit (Bitmaske): 1 Serie, 2 Stärke, 4 Aktivität der letzten 12 Wochen, 8 Übernehmen erlaubt.
ALTER TABLE habits ADD COLUMN public_fields INTEGER NOT NULL DEFAULT 15;
