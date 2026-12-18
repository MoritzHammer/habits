-- Radicale-Darstellung: Termine (VEVENT) oder Erinnerungen (VTODO, Apple Erinnerungen), und die Farbe der eigenen Sammlung.
ALTER TABLE users ADD COLUMN caldav_mode TEXT NOT NULL DEFAULT 'event';
ALTER TABLE users ADD COLUMN caldav_color TEXT NOT NULL DEFAULT '#144DB3';
