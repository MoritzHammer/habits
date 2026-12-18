-- Priorität: must (auf jeden Fall), should (sollte), nice (wäre schön). Nur must und should zählen in Serien.
ALTER TABLE habits ADD COLUMN priority TEXT NOT NULL DEFAULT 'must' CHECK (priority IN ('must', 'should', 'nice'));
