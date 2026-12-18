-- ntfy als weiterer Benachrichtigungsweg: Thema pro Person (leer = aus).
ALTER TABLE users ADD COLUMN ntfy_topic TEXT;
