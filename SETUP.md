# Einrichtung

## 1. Container

```bash
cp .env.example .env     # anpassen
docker compose up -d
```

Das Image kommt fertig gebaut aus `ghcr.io/moritzhammer/habits` (wird bei jedem Release gebaut, das Paket muss in GitHub auf öffentlich stehen). Das gilt auch für Portainer-Stacks, dort wird nichts mehr gebaut. Lokal selbst bauen:

```bash
docker compose -f docker-compose.yml -f docker-compose.build.yml up -d --build
```

Das Image enthält Binary und Frontend. Daten liegen in `/data/habits.sqlite` (Volume `habits_data`). Sicherung: Volume kopieren oder `sqlite3 habits.sqlite ".backup out.sqlite"`.

## 2. Reverse Proxy mit Authelia

`deploy/nginx-authelia.conf` in den Tab "Advanced" des Nginx Proxy Managers einfügen und die Authelia-URLs anpassen. Die Domain muss in Authelias `access_control.rules` und `session.cookies` stehen.

- `TRUSTED_PROXIES` auf die **/32-Adresse des Proxys** setzen. Nur von dort werden `Remote-User` und `Remote-Name` akzeptiert (fail closed). Niemals breite Netze eintragen.
- Ohne Anmeldung erreichbar sind nur `/api/health`, `/api/widget`, `/api/hook`, `/widget/*`, `/u/<name>` (öffentliche Profile), `/api/ntfy/done/*` sowie `/css/` und `/fonts/`. `/api/hook` verlangt einen persönlichen Schlüssel.
- Jeder Authelia-Benutzer bekommt automatisch eigene, getrennte Daten.

### Anmeldung, Abmelden, Fehlerseiten

Die Anmeldung übernimmt Authelia. Die App zeigt oben rechts den angemeldeten Namen (führt zu Mehr, Konto) und dort den Knopf **Abmelden**.

- **Abmelden** geht zu Authelias Logout-Adresse mit Rücksprung auf die App. Ohne Einstellung wird sie aus der Domain abgeleitet (`habits.example.com` führt zu `https://auth.example.com/logout?rd=...`). Liegt Authelia anderswo, `LOGOUT_URL` setzen, z. B. `https://auth.example.com/logout`. Authelia muss die App-Domain als Rücksprungziel erlauben.
- **Sitzung abgelaufen** während der Nutzung: Die App lädt einmal neu (der Proxy leitet zur Anmeldung). Klappt das nicht, erscheint oben ein Banner "Neu anmelden".
- **Beim Start** prüft die App zuerst, wer angemeldet ist. Bei 401 oder 403 zeigt sie eine eigene Seite statt leerer Ansichten. Offline öffnet sie weiter mit dem Cache.
- **403 "Zugriff nur über den Reverse Proxy erlaubt"** heißt: Die Anfrage kam nicht von einer Adresse in `TRUSTED_PROXIES`. Die Adresse steht im Log (`docker logs habits`, Zeile "request from untrusted address rejected" mit `ip=`). Genau diese /32-Adresse eintragen, nicht das ganze Netz. Wer die App direkt über Port oder IP aufruft, bekommt ebenfalls 403.
- **401 "Kein Benutzer-Header"** heißt: Der Proxy sendet `Remote-User` nicht. In `deploy/nginx-authelia.conf` die `auth_request_set`- und `proxy_set_header`-Zeilen prüfen.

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

## 9. Benachrichtigungen mit ntfy (selbst gehostet)

[ntfy](https://ntfy.sh) ist ein einfacher Benachrichtigungsdienst. Die App schickt Erinnerungen, die Nachfrage der Tagesroutine, Anfeuern aus Gruppen und den Wochenrückblick zusätzlich an ein ntfy-Thema. Auf dem Handy erscheinen sie in der ntfy-App (Android, iOS) mit einem Knopf "Erledigt". Das geht auch ohne Browser und ohne https auf dem Gerät und ist unabhängig von Web-Push.

So bleibt es sicher: Du betreibst den ntfy-Server selbst und sperrst ihn standardmäßig. Die App darf nur schreiben, jede Person nur ihr eigenes Thema lesen. In den Nachrichten steht kein Zugangsschlüssel.

### 9.1 ntfy-Server starten

Portainer, Stack `ntfy` anlegen:

1. In Portainer unter **Stacks, Add stack** einen Stack namens `ntfy` erstellen. Entweder **Web editor** und den Inhalt von `deploy/ntfy/docker-compose.yml` einfügen, oder **Repository** mit diesem Repo und dem Compose-Pfad `deploy/ntfy/docker-compose.yml`. Beides geht, weil die ntfy-Konfiguration komplett in Umgebungsvariablen steckt und keine Datei neben dem Stack nötig ist.
2. Unter **Environment variables** setzen:
   - `NTFY_BASE_URL=https://ntfy.example.com` (deine öffentliche ntfy-Adresse)
   - `HABITS_NETWORK=<Netzname>` (das Docker-Netz, in dem der habits-Container hängt, in Portainer unter **Networks** nachsehen, bei einem Stack meist `<stackname>_default`)
   - nur für iPhones zusätzlich `NTFY_UPSTREAM_BASE_URL=https://ntfy.sh`
3. **Deploy the stack** drücken. Läuft eine ältere ntfy-Version mit `server.yml`, entfällt die Datei, die Werte stehen jetzt in den Variablen.

Auf der Kommandozeile geht es genauso: `cd deploy/ntfy && docker compose up -d` mit den Variablen in einer `.env`.

Die Konfiguration sperrt alles (`NTFY_AUTH_DEFAULT_ACCESS=deny-all`), schaltet Selbstregistrierung ab und erlaubt keine Anhänge.

### 9.2 Benutzer und Zugriffsrechte

In Portainer öffnest du dafür die Konsole des Containers: **Containers, ntfy, Console, Command `/bin/sh`, Connect**. Dort statt `docker exec -it ntfy ` direkt `ntfy ...` eingeben (also z. B. `ntfy user add habits`). Die Befehle unten sind in der `docker exec`-Form angegeben und laufen auch auf dem Server per SSH.

Es gibt zwei Arten von Benutzern. Die App braucht einen, der nur schreiben darf. Jede Person, die Nachrichten empfängt, braucht einen eigenen, der nur ihr Thema lesen darf.

```bash
# Verwaltung (einmalig, merk dir das Passwort)
docker exec -it ntfy ntfy user add --role=admin admin

# Benutzer für die App: darf auf alle Themen habits-* nur schreiben
docker exec -it ntfy ntfy user add habits
docker exec -it ntfy ntfy access habits 'habits-*' write-only
docker exec -it ntfy ntfy token add habits          # gibt tk_... aus, das ist NTFY_TOKEN

# Eine Person, die empfangen soll (Thema selbst wählen: habits- plus langer Zufallsteil)
docker exec -it ntfy ntfy user add moritz
docker exec -it ntfy ntfy access moritz habits-moritz-9f3a7c21d4e8b650 read-only
```

Das Thema ist nicht das Geheimnis, die Zugriffsrechte sind es. Trotzdem ein langes, zufälliges Thema nehmen (die App erzeugt unter Mehr einen Vorschlag). Weitere Personen bekommen je einen eigenen Benutzer und ein eigenes Thema. Rechte prüfen mit `docker exec ntfy ntfy access`.

### 9.3 Reverse Proxy

- Eigener Proxy Host, z. B. `ntfy.example.com`, Ziel `ntfy:80` (oder `127.0.0.1:8087`), **Websockets Support** an, SSL-Zertifikat anfordern, https erzwingen. Die Inhalte für das Tab "Advanced" stehen in `deploy/ntfy/nginx-ntfy.conf`.
- Dieser Host liegt **nicht** hinter Authelia. Die ntfy-Apps können keine Authelia-Anmeldung durchlaufen. Er ist durch ntfy selbst geschützt: alles gesperrt, Anmeldung nötig, Rechte pro Thema. Deshalb ist `NTFY_AUTH_DEFAULT_ACCESS=deny-all` Pflicht. Prüfen: `curl -i https://ntfy.example.com/habits-test/json` muss mit 401 oder 403 antworten.
- Den Port von ntfy nicht ins Internet freigeben, nur der Proxy spricht mit ihm.

### 9.4 Mit der App verbinden

1. Im habits-Stack in Portainer (**Stacks, habits, Environment variables**) setzen und mit **Update the stack** neu starten:
   - `NTFY_URL=http://ntfy:80` (interne Adresse, bleibt im Docker-Netz)
   - `NTFY_TOKEN=tk_...` (der Token des Benutzers `habits`, nur als Secret oder Umgebungsvariable des Stacks, nie ins Repo)
   - `PUBLIC_URL=https://habits.example.com` (für den Knopf "Erledigt" und den Link in der Nachricht)
2. Im habits-Reverse-Proxy die Ausnahme für `/api/ntfy/done/` ergänzen (steht in `deploy/nginx-authelia.conf`). Der Knopf "Erledigt" ruft diese Adresse vom Handy aus auf. Der Link ist für genau ein Habit und einen Tag signiert und gilt höchstens zwei Tage, mehr kann er nicht. Der Schlüssel dafür liegt in `/data/ntfy.key` und gehört mit zum Backup. Wird er gelöscht, funktionieren nur bereits verschickte Knöpfe nicht mehr.
3. In der App unter **Mehr, Benachrichtigungen, ntfy** das Thema eintragen (Vorschlag erzeugen, dasselbe Thema wie in 9.2) und **Testnachricht** senden.
4. In der ntfy-App: Server `https://ntfy.example.com` hinzufügen (Anmelden mit dem Benutzer aus 9.2), dann das Thema abonnieren. Auf Android die Option "Sofort zustellen" aktivieren, damit sie auch bei gesperrtem Gerät sofort ankommen.

Wenn etwas nicht ankommt: `docker logs habits` zeigt "ntfy abgelehnt" mit dem Statuscode (401/403 = Token oder Rechte falsch, 404 = falsche Adresse). Wer `NTFY_URL` leer lässt, schaltet ntfy komplett ab, Web-Push läuft unabhängig davon weiter.
