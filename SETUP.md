# Einrichtung

## 1. Container

```bash
cp .env.example .env     # anpassen
docker compose up -d --build
```

Das Image enthält Binary und Frontend. Daten liegen in `/data/habits.sqlite` (Volume `habits_data`). Sicherung: Volume kopieren oder `sqlite3 habits.sqlite ".backup out.sqlite"`.

## 2. Reverse Proxy mit Authelia

`deploy/nginx-authelia.conf` in den Tab "Advanced" des Nginx Proxy Managers einfügen und die Authelia-URLs anpassen. Die Domain muss in Authelias `access_control.rules` und `session.cookies` stehen.

- `TRUSTED_PROXIES` auf die **/32-Adresse des Proxys** setzen. Nur von dort werden `Remote-User` und `Remote-Name` akzeptiert (fail closed). Niemals breite Netze eintragen.
- Ohne Anmeldung erreichbar sind nur `/api/health`, `/api/widget`, `/widget/*` sowie `/css/` und `/fonts/`.
- Jeder Authelia-Benutzer bekommt automatisch eigene, getrennte Daten.

## 3. Radicale

Unter **Mehr, Kalender** die Adresse der Kalender-Sammlung eintragen, z. B. `https://radicale.example.com/moritz/habits/`, dazu Benutzer und Passwort (am besten ein eigenes App-Passwort). "Verbindung testen" prüft den Zugriff. Alternativ Vorgaben für alle per `CALDAV_URL` (mit `{user}`), `CALDAV_USER`, `CALDAV_PASSWORD`.

- Pro Habit entsteht `habit-<id>.ics` mit `RRULE` (täglich oder gewählte Tage) und Alarm zur Startzeit. Die Zeit ist eine schwebende Ortszeit, die dein Kalenderclient lokal interpretiert.
- Das Passwort liegt im Klartext in der SQLite-Datei. Nutze ein Passwort nur für diesen Kalender.
- Der Termin erscheint täglich, auch wenn das Habit schon erledigt ist.

## 4. Widgets einbetten

Unter **Mehr, Widgets einbetten** einen Schlüssel erzeugen und den iframe-Code kopieren. Embedder müssen in `WIDGET_FRAME_ANCESTORS` stehen. Ein neuer Schlüssel macht den alten ungültig.

## 5. Als App installieren

Seite im Browser öffnen, "Zum Home-Bildschirm" (iOS) bzw. "App installieren" (Android). Haptik: Android vibriert, iOS ab 17.4 gibt Taptic-Impulse.
