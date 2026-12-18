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
- Ohne Anmeldung erreichbar sind nur `/api/health`, `/api/widget`, `/api/hook`, `/widget/*`, `/u/<name>` (öffentliche Profile) sowie `/css/` und `/fonts/`. `/api/hook` verlangt einen persönlichen Schlüssel.
- Jeder Authelia-Benutzer bekommt automatisch eigene, getrennte Daten.

## 3. Radicale

Unter **Mehr, Kalender** die Adresse der Kalender-Sammlung eintragen, z. B. `https://radicale.example.com/moritz/habits/`, dazu Benutzer und Passwort (am besten ein eigenes App-Passwort). "Verbindung testen" prüft den Zugriff. Alternativ Vorgaben für alle per `CALDAV_URL` (mit `{user}`), `CALDAV_USER`, `CALDAV_PASSWORD`.

- Pro Habit entsteht `habit-<id>.ics` mit `RRULE` (täglich oder gewählte Tage) und Alarm zur Startzeit. Die Zeit ist eine schwebende Ortszeit, die dein Kalenderclient lokal interpretiert.
- Das Passwort liegt im Klartext in der SQLite-Datei. Nutze ein Passwort nur für diesen Kalender.
- Der Termin erscheint täglich, auch wenn das Habit schon erledigt ist.

## 4. Widgets einbetten

Unter **Mehr, Widgets einbetten** einen Schlüssel erzeugen und den iframe-Code kopieren. Embedder müssen in `WIDGET_FRAME_ANCESTORS` stehen. Ein neuer Schlüssel macht den alten ungültig.

## 5. Automationen und Webhook

Unter **Mehr, Automationen** einen Schlüssel erzeugen (wird nur einmal angezeigt, in der Datenbank liegt nur der Hash). Damit lässt sich ohne Anmeldung abhaken:

```bash
curl -X POST https://habits.example.com/api/hook \
  -H "Authorization: Bearer hbt_..." -H "Content-Type: application/json" \
  -d '{"habit":"Wasser trinken"}'
```

Felder: `habit` (Name oder Id), optional `date`, `done` (`false` macht rückgängig), `value` (Zahl-Habits), `skip`, `note`. `GET /api/hook` listet die Habits. Der Schlüssel darf nur das, nichts sonst. In Home Assistant geht das als `rest_command`, in Kurzbefehlen als "Inhalte von URL abrufen". Die Ausnahme für `/api/hook` steht in `deploy/nginx-authelia.conf`.

## 6. Pause, gemeinsame Habits, Rückblick

- **Pause und Urlaub** (Mehr): Tage in einer Pause belasten weder Serie noch Stärke. Die Radicale-Erinnerungen laufen trotzdem weiter.
- **Gemeinsame Habits:** Im Habit auf "Teilen" tippen, den Code weitergeben, die andere Person gibt ihn unter Habits, "Mit Code beitreten" ein. Jede Person führt ihre eigene Kopie, sichtbar sind nur Name, Serie, Stärke und ob heute erledigt ist. Höchstens zehn Personen. Im Dialog "Gemeinsam ansehen" gibt es die Gruppenserie (Tage in Folge, an denen alle erledigt haben) und Knöpfe zum Anfeuern (🔥 💪 👏) oder Erinnern (👋). Pro Person und Tag geht eine Nachricht, sie kommt als Hinweis in der App und, falls eingerichtet, als Push.
- **Wochenrückblick:** Erscheint in der Heute-Ansicht als Karte (einmal pro Woche) und unter Statistik.
- **Öffentliches Profil** (Mehr): Pro Person aus, bis sie es einschaltet. Die Seite `/u/<name>` zeigt nur freigegebene Habits (Freigabe im Habit-Editor) mit Serie, Stärke und Aktivität, optional Abzeichen und eine Kurzbeschreibung. Notizen, Werte, Stimmung, Erinnerungen und E-Mail sind nie sichtbar. Die Ausnahme für `/u/` und `/api/public/u/` steht in `deploy/nginx-authelia.conf`. Der Endpunkt ist auf 240 Anfragen pro Minute begrenzt.
- **Habits übernehmen:** Auf der öffentlichen Seite hat jedes freigegebene Habit einen Knopf "Übernehmen". Wer angemeldet ist, bekommt eine eigene Kopie (Titel, Symbol, Rhythmus, Ziel). Erinnerungen, Kategorie, Ziele und Ketten werden nicht kopiert. Anders als beim Code zum Beitreten bleibt keine Verbindung zum Original.
- **Tagesroutine:** Im Habit-Editor unter "Tagesroutine" ein Zeitfenster für Arbeitstage und eines für freie Tage eintragen (leer = wie am Arbeitstag). Unter Mehr legst du die Arbeitstage fest (Standard Mo bis Fr). Frei ist, was kein Arbeitstag ist, und alles während einer Pause für alle Habits (Urlaub). In der Heute-Ansicht zeigt "Tagesplan" die Habits nach Uhrzeit, überfällige in Rot. Ist ein Habit eine Stunde (einstellbar, auch aus) nach Beginn seines Fensters noch offen, kommt eine Benachrichtigung mit Knopf Erledigt. Das nutzt Web-Push (Abschnitt 7) und läuft unabhängig von den Radicale-Erinnerungen.

## 7. Benachrichtigungen (Web-Push)

Unter **Mehr, Benachrichtigungen** pro Gerät einschalten. Die App schickt die Erinnerung zur eingestellten Uhrzeit (mit Vorlauf und weiteren Zeiten) mit einem Knopf "Erledigt", nur wenn das Habit noch offen ist und keine Pause läuft. Montags ab 8 Uhr folgt der Wochenrückblick. Voraussetzung ist https. Auf dem iPhone muss die App zuerst zum Home-Bildschirm hinzugefügt werden (iOS 16.4 oder neuer).

- Der Server erzeugt beim ersten Start einen VAPID-Schlüssel in `/data/vapid.key`. Er gehört zum Daten-Volume, bitte mit sichern, sonst müssen alle Geräte neu abonnieren.
- Der Server muss die Push-Dienste der Browser (Google, Mozilla, Apple, Microsoft) per https erreichen. Abos bei anderen Hosts werden abgelehnt.
- Die Uhrzeit folgt der Zeitzone des Servers (`TZ` im Container setzen, z. B. `Europe/Berlin`).

## 8. Als App installieren

Seite im Browser öffnen, "Zum Home-Bildschirm" (iOS) bzw. "App installieren" (Android). Haptik: Android vibriert, iOS ab 17.4 gibt Taptic-Impulse.
