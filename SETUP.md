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

Das Image enthält Binary und Frontend. Daten liegen in `/data/habits.sqlite` (Volume `habits_data`). Sicherung: siehe Abschnitt 20.

## 2. Reverse Proxy mit Authelia

`deploy/nginx-authelia.conf` in den Tab "Advanced" des Nginx Proxy Managers einfügen und die Authelia-URLs anpassen. Die Domain muss in Authelias `access_control.rules` und `session.cookies` stehen.

- `TRUSTED_PROXIES` auf die **/32-Adresse des Proxys** setzen. Nur von dort werden `Remote-User` und `Remote-Name` akzeptiert (fail closed). Niemals breite Netze eintragen.
- Ohne Anmeldung erreichbar sind nur `/api/health`, `/api/widget`, `/api/hook`, `/widget/*`, `/u/<name>` (öffentliche Profile), `/start` und `/api/public/users` (öffentliche Übersicht), `/` (angemeldet die App, sonst die Übersicht), `/api/ntfy/done/*` sowie `/css/` und `/fonts/`. `/api/hook` verlangt einen persönlichen Schlüssel.
- Jeder Authelia-Benutzer bekommt automatisch eigene, getrennte Daten.
- **HSTS** setzt der Reverse Proxy, nicht die App: im Proxy `Strict-Transport-Security: max-age=31536000; includeSubDomains` für die Domain ausliefern (Nginx: `add_header Strict-Transport-Security "max-age=31536000; includeSubDomains" always;`).
- Läuft der Proxy auf demselben Host, `HABITS_BIND_ADDR=127.0.0.1` setzen, damit der Container nur lokal erreichbar ist und nicht auf allen Schnittstellen lauscht.
- Schreibende Anfragen aus dem Browser werden abgelehnt, wenn `Sec-Fetch-Site: cross-site` gemeldet wird oder die `Origin` nicht zum Host passt. Der Proxy muss dafür den `Host`-Header durchreichen (oder `X-Forwarded-Host` setzen). Anfragen ohne diese Header (curl, Skripte) bleiben erlaubt.
- Die Zähler für öffentliche Profile und den ntfy-Knopf laufen getrennt je Endpunkt und je Client-IP. Die Client-IP kommt aus `X-Forwarded-For`, wenn die Anfrage von einem Eintrag in `TRUSTED_PROXIES` kommt, sonst ist es die Adresse der Verbindung.

### Anmeldung, Abmelden, Fehlerseiten

Die Anmeldung übernimmt Authelia. Die App zeigt oben rechts den angemeldeten Namen (führt zu Mehr, Konto) und dort den Knopf **Abmelden**. Darunter löscht **Konto und alle Daten löschen** alles, was die Person auf diesem Server hat (nach Eingabe des Benutzernamens, endgültig, auch die Erinnerungen in Radicale). Gruppen bleiben für die anderen bestehen. Der Authelia-Login bleibt: Wer die App danach wieder öffnet, bekommt ein neues leeres Konto, den Login entfernt die Server-Verwaltung.

- **Abmelden** geht zu Authelias Logout-Adresse mit Rücksprung auf die App. Ohne Einstellung (oder mit der Beispieladresse `auth.example.com`, die ignoriert wird) wird sie aus der Domain abgeleitet (`habits.example.com` führt zu `https://auth.example.com/logout?rd=...`). Liegt Authelia anderswo, `LOGOUT_URL` setzen, z. B. `https://auth.example.com/logout`. Authelia muss die App-Domain als Rücksprungziel erlauben.
- **Sitzung abgelaufen** während der Nutzung: Die App lädt einmal neu (der Proxy leitet zur Anmeldung). Klappt das nicht, erscheint oben ein Banner "Neu anmelden".
- **Beim Start** prüft die App zuerst, wer angemeldet ist. Bei 401 oder 403 zeigt sie eine eigene Seite statt leerer Ansichten. Offline öffnet sie weiter mit dem Cache.
- **403 "Zugriff nur über den Reverse Proxy erlaubt"** heißt: Die Anfrage kam nicht von einer Adresse in `TRUSTED_PROXIES`. Die Adresse steht im Log (`docker logs habits`, Zeile "request from untrusted address rejected" mit `ip=`). Genau diese /32-Adresse eintragen, nicht das ganze Netz. Wer die App direkt über Port oder IP aufruft, bekommt ebenfalls 403.
- **401 "Kein Benutzer-Header"** heißt: Der Proxy sendet `Remote-User` nicht. In `deploy/nginx-authelia.conf` die `auth_request_set`- und `proxy_set_header`-Zeilen prüfen.

## 3. Radicale

Unter **Mehr, Kalender** die Adresse der Kalender-Sammlung eintragen, z. B. `https://radicale.example.com/moritz/habits/`, dazu Benutzer und Passwort (am besten ein eigenes App-Passwort). "Verbindung testen" prüft den Zugriff. Alternativ Vorgaben für alle per `CALDAV_URL` (mit `{user}`), `CALDAV_USER`, `CALDAV_PASSWORD`.

**Schutz vor Abrufen interner Adressen (SSRF):** Adressen, die der Server im Auftrag von Nutzern abruft (Radicale, Kalender-Abos, Bibliothek), werden vor dem Abruf geprüft. Abgelehnt werden Loopback (`127.0.0.0/8`, `::1`, `localhost`), unspezifizierte, Link-Local- (`169.254.0.0/16` mit den Cloud-Metadaten, `fe80::/10`), Multicast- und Broadcast-Adressen, auch als IPv4-mapped IPv6. Private Netze (`10.x`, `172.16.x`, `192.168.x`, `fd00::/8`) bleiben erlaubt. Weiterleitungen werden höchstens dreimal und mit derselben Prüfung verfolgt. Der Host aus `CALDAV_URL` und `NTFY_URL` ist immer erlaubt. Liegt Radicale oder die Bibliothek auf `localhost` des Servers (oder ist eine andere gesperrte Adresse nötig), den Host in `OUTBOUND_ALLOW` eintragen: kommagetrennte Hostnamen, IP-Adressen oder CIDR-Bereiche, z. B. `OUTBOUND_ALLOW=radicale,127.0.0.1,10.0.0.0/8`. Die Fehlermeldungen in der App nennen keine internen Adressen und keine Antworten des Servers.

- Pro Habit entsteht `habit-<id>.ics` mit `RRULE` (täglich oder gewählte Tage) und Alarm zur Startzeit. Die Zeit ist eine schwebende Ortszeit, die dein Kalenderclient lokal interpretiert.
- Das Radicale-Passwort und die Adressen deiner Kalender-Abos (die oft einen geheimen Schlüssel enthalten) liegen verschlüsselt (AES-256-GCM) in der SQLite-Datei. Der Schlüssel steht nicht in der Datenbank, sondern in der Umgebungsvariable `SECRET_KEY` (mindestens 16 Zeichen, am besten zufällig, als Secret hinterlegen) oder, wenn die nicht gesetzt ist, in der Datei `/data/secret.key` (wird beim ersten Start erzeugt, Rechte 0600). Ein Backup der Datenbank allein verrät die Geheimnisse damit nicht. Sichere den Schlüssel getrennt vom Datenbank-Backup und verliere ihn nicht, sonst musst du Passwort und Abos neu eintragen. Bestehende Klartext-Einträge werden beim ersten Start mit dieser Version automatisch verschlüsselt. Nutze trotzdem ein Passwort nur für diesen Kalender.
- Der Termin erscheint täglich, auch wenn das Habit schon erledigt ist.

**Habits in der iOS-App Erinnerungen abhaken:** Erinnerungen funktionieren nur über ein CalDAV-Konto, ein Kalender-Abo (Webcal-Link) ist schreibgeschützt und meldet nichts zurück.

1. In habits unter **Mehr, Kalender** die Darstellung auf **Erinnerungen** stellen und **Eigene Sammlung anlegen** wählen (es entsteht `habits-erinnerungen`). "Erinnerungen neu schreiben" legt alle Habits mit Uhrzeit dort an.
2. Auf dem iPhone: **Einstellungen, Kalender, Accounts, Account hinzufügen, Andere, CalDAV-Account hinzufügen**. Server ist die Radicale-Adresse (z. B. `radicale.example.com`), dazu Benutzer und Passwort. Bei "Erinnerungen" den Schalter für das Konto einschalten.
3. In der App Erinnerungen erscheint die Liste "Habits". Haken setzen, und habits trägt das Habit beim nächsten Abgleich (höchstens fünf Minuten) für den Tag als erledigt ein. Das geht nur als "erledigt", bei Zahl-Habits ohne Wert.
4. **Mehr, Kalender, "Prüfen, was ankommt"** zeigt, ob Radicale erreichbar ist, ob die Sammlung Erinnerungen annimmt und pro Habit, warum eine Aufgabe da ist oder fehlt (zum Beispiel nicht fällig, pausiert, schon erledigt).

Für jedes Habit mit Uhrzeit legt habits **eine Aufgabe pro Tag** an, für heute und die nächsten drei Tage. Erledigte, pausierte und nicht fällige Tage (Tagestyp, Urlaub, Krank) bekommen keine Aufgabe, bestehende verschwinden beim nächsten Abgleich. Im Habit-Editor wählst du unter "Wie erinnern?", welcher Weg gilt: alle, nur Erinnerungen (Radicale) oder nur Push und ntfy, damit nichts doppelt klingelt.

Läuft die Synchronisierung der Erinnerungen nicht, in iOS unter Accounts, Abruf, die Option **Push** oder einen kurzen Abrufintervall wählen. Der Abgleich ist nur in diese Richtung, ein im Browser abgehaktes Habit wird in Erinnerungen nicht erledigt.
- **Darstellung** (Mehr, Kalender, "Darstellung in Radicale"): **Termine** schreibt pro Habit einen kurzen Eintrag (5 Minuten, "frei" statt "beschäftigt", Symbol des Habits im Titel, weitere Uhrzeiten als zusätzliche Alarme im selben Eintrag). **Erinnerungen** schreibt stattdessen ein Erinnerungs-Objekt (VTODO) mit Fälligkeit und Alarm, das in Apple Erinnerungen erscheint. Es gibt eine Aufgabe pro Tag, nicht eine Wiederholung. Hakst du sie dort ab, hakt habits das Habit für den Tag ab (Abgleich alle fünf Minuten, nur in diese Richtung). Der Rückweg ist nicht gegen echtes Apple Erinnerungen getestet.
- **Eigene Sammlung:** "Eigene Sammlung anlegen" erzeugt neben dem eingetragenen Kalender eine neue Sammlung "Habits" in der gewählten Farbe (`habits-termine` oder `habits-erinnerungen`, passend zur Darstellung), stellt die Adresse darauf um, entfernt die alten Einträge im bisherigen Kalender und schreibt alles neu. Für Apple Erinnerungen ist eine eigene Sammlung nötig, weil Apple Kalender und Erinnerungslisten nach Art der Sammlung trennt. Das Konto braucht dafür das Recht, Sammlungen anzulegen.

## 4. Widgets einbetten

Unter **Mehr, Widgets einbetten** einen Schlüssel erzeugen und den iframe-Code kopieren. Embedder müssen in `WIDGET_FRAME_ANCESTORS` stehen. Ein neuer Schlüssel macht den alten ungültig.

## 5. Automationen und Webhook

Unter **Mehr, Automationen** einen Schlüssel erzeugen (wird nur einmal angezeigt, in der Datenbank liegt nur der Hash). Damit lässt sich ohne Anmeldung abhaken:

```bash
curl -X POST https://habits.example.com/api/hook \
  -H "Authorization: Bearer hbt_..." -H "Content-Type: application/json" \
  -d '{"habit":"Wasser trinken"}'
```

Felder: `habit` (Name oder Id), optional `date`, `done` (`false` macht rückgängig), `value` (Zahl-Habits, setzt den Tageswert), `increment` (Zahl-Habits, addiert zum Tageswert: `true` ist +1, eine Zahl addiert diese), `skip`, `note`. `GET /api/hook` listet die Habits. Der Schlüssel darf nur das, nichts sonst. In Home Assistant geht das als `rest_command`, in Kurzbefehlen als "Inhalte von URL abrufen". Die Ausnahme für `/api/hook` steht in `deploy/nginx-authelia.conf`.

## 6. Pause, gemeinsame Habits, Rückblick

- **Pause und Urlaub** (Mehr): Tage in einer Pause belasten weder Serie noch Stärke. Die Radicale-Erinnerungen laufen trotzdem weiter.
- **Gemeinsame Habits:** Im Habit auf "Teilen" tippen, den Code weitergeben, die andere Person gibt ihn unter Habits, "Mit Code beitreten" ein. Jede Person führt ihre eigene Kopie, sichtbar sind nur Name, Serie, Stärke und ob heute erledigt ist. Höchstens zehn Personen. Im Dialog "Gemeinsam ansehen" gibt es die Gruppenserie (Tage in Folge, an denen alle erledigt haben) und Knöpfe zum Anfeuern (🔥 💪 👏) oder Erinnern (👋). Pro Person und Tag geht eine Nachricht, sie kommt als Hinweis in der App und, falls eingerichtet, als Push.
- **Wochenrückblick:** Erscheint in der Heute-Ansicht als Karte (einmal pro Woche) und unter Statistik.
- **Öffentliches Profil** (Mehr): Pro Person aus, bis sie es einschaltet. Die Seite `/u/<name>` zeigt nur freigegebene Habits (Freigabe im Habit-Editor) mit Serie, Stärke und Aktivität, optional Abzeichen und eine Kurzbeschreibung. Notizen, Werte, Stimmung, Erinnerungen und E-Mail sind nie sichtbar. Die Ausnahme für `/u/` und `/api/public/u/` steht in `deploy/nginx-authelia.conf`. Der Endpunkt ist auf 240 Anfragen pro Minute begrenzt.
- **Öffentliche Übersicht:** Die Startseite `/` zeigt Personen, die nicht angemeldet sind, eine Übersicht mit dem 3x3-Raster: Man wählt eine Person und sieht ihre freigegebenen Habits (`/u/<name>`). Aufgelistet wird nur, wer das öffentliche Profil eingeschaltet **und** unter Einstellungen "In der Übersicht auflisten" aktiviert hat (ab Werk aus, bestehende Profile tauchen also nicht plötzlich auf). Angemeldete bekommen auf `/` die App. `/start` zeigt die Übersicht immer, `/app` führt über Authelia zur App. Dafür braucht der Proxy die optionale Anmeldung für `/` aus `deploy/nginx-authelia.conf` (`auth_request` mit `error_page 401 = @habits_public`). Ohne diese Anpassung bleibt alles wie bisher geschützt.
- **Gruppen verwalten:** Wer eine Gruppe erstellt hat, sieht im Gruppenkasten den Knopf "Verwalten": Mitglieder mit Serie, Quote und Erledigt-Status, das gemeinsame Ziel, Mitglieder entfernen (sie behalten ihr eigenes Habit, ohne Verbindung) und den Code erneuern (der alte Code gilt danach nicht mehr). Ist der Ersteller nicht mehr dabei, übernimmt das dienstälteste Mitglied.
- **Habits übernehmen:** Auf der öffentlichen Seite hat jedes freigegebene Habit einen Knopf "Übernehmen". Wer angemeldet ist, bekommt eine eigene Kopie (Titel, Symbol, Rhythmus, Ziel). Erinnerungen, Kategorie, Ziele und Ketten werden nicht kopiert. Anders als beim Code zum Beitreten bleibt keine Verbindung zum Original.
- **Suche und Tastenkürzel:** Die Suche (Seitenleiste am Desktop, Suchsymbol oben und die Seite Suche am Handy) findet Habits, Ziele, Kategorien, Seiten und Einstellungen und springt direkt zum Treffer. Mit `/` oder Strg+K ist sie sofort offen. Tastenkürzel: `g` dann `t`, `h`, `g`, `s`, `e` springt zu Heute, Habits, Gruppen, Statistik, Einstellungen. `n` neues Habit, `m` Seitenleiste, `d` Tag oder Nacht, Pfeile links und rechts wechseln den Tag, `?` zeigt alle. Die Kürzel wirken nicht in Eingabefeldern und bei offenem Fenster. Einstellungen gibt es auch als Eintrag in der Seitenleiste.
- **Tagestypen und Tagesroutine:** Unter Einstellungen, Benachrichtigungen, Tagestypen legst du frei fest, welche Arten von Tagen es gibt (ab Werk Arbeitstag Mo bis Fr und Frei Sa und So, dazu zum Beispiel Homeoffice oder Dienstreise). Jeder Wochentag gehört zu genau einem Typ, eine Monatsansicht zeigt für jeden Tag den Typ nach den aktuellen Einstellungen. Ein Typ kann Suchwörter haben: Ein ganztägiger Termin in einem Kalender-Abo mit so einem Wort im Titel macht den Tag zu diesem Typ. Feiertage zählen als der Typ, den du dafür wählst. **Einzelne Tage** änderst du auf Heute (Knopf "Tagestyp") oder per Tipp auf einen Tag im Monatskalender, zum Beispiel spontan Homeoffice. Der Typ "Krank" (ab Werk vorhanden, Schalter "Pausiert die Habits") pausiert alle Habits an diesem Tag wie Urlaub: Serie und Stärke bleiben. Im Habit-Editor trägst du Zeitfenster pro Tagestyp ein. **Ist nur für manche Tagestypen eine Zeit eingetragen, ist das Habit nur an diesen Tagen dran, und die Erinnerung (Push, ntfy, Radicale) kommt auch nur dann.** Ganz ohne Zeiten gilt das Habit jeden Tag. Achtung bei Updates: Die bisherigen Arbeitstage und freien Tage werden als Typen Arbeitstag und Frei übernommen, ebenso die Zeitfenster. Habits, die bisher nur ein Arbeitstag-Fenster hatten und am Wochenende erschienen, erscheinen dort nicht mehr: Dafür bei Frei eine Zeit eintragen. Urlaub (Pause für alle Habits) geht immer vor. In der Heute-Ansicht zeigt "Tagesplan" die Habits nach Uhrzeit, überfällige in Rot. Ist ein Habit eine Stunde (einstellbar, auch aus) nach Beginn seines Fensters noch offen, kommt eine Benachrichtigung mit Knopf Erledigt. Das nutzt Web-Push (Abschnitt 7) und läuft unabhängig von den Radicale-Erinnerungen.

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

Tipp bei vielen Docker-Netzen: Jeder Stack bekommt ein eigenes Netz, und Docker vergibt dafür der Reihe nach Subnetze. Sind die 172er-Bereiche aufgebraucht, nimmt es 192.168.x.x und kann sich mit deinem Heimnetz (z. B. 192.168.178.x) überschneiden. Der Server ist dann aus dem LAN nicht mehr erreichbar. Die ntfy-Vorlage legt deshalb kein eigenes Netz an, sondern nutzt nur das gemeinsame. Vorbeugen lässt sich in `/etc/docker/daemon.json` (danach `systemctl restart docker`):

```json
{ "default-address-pools": [ { "base": "10.200.0.0/16", "size": 24 } ] }
```

Ist es schon passiert: Stack löschen (`docker rm ntfy`), unbenutzte Netze entfernen (`docker network prune`).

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
2. Im habits-Reverse-Proxy die Ausnahme für `/api/ntfy/done/` ergänzen (steht in `deploy/nginx-authelia.conf`). Der Knopf "Erledigt" ruft diese Adresse vom Handy aus auf. Der Link ist für genau ein Habit und einen Tag signiert, gilt höchstens zwei Tage und nur einmal: Jede Nachricht trägt einen eigenen Link, der nach dem ersten Tipp verbraucht ist (ein zweiter Tipp zeigt "Der Link wurde schon benutzt"). Der Schlüssel dafür liegt in `/data/ntfy.key` und gehört mit zum Backup. Wird er gelöscht, funktionieren nur bereits verschickte Knöpfe nicht mehr.
3. In der App unter **Mehr, Benachrichtigungen, ntfy** das Thema eintragen (Vorschlag erzeugen, dasselbe Thema wie in 9.2) und **Testnachricht** senden.
4. In der ntfy-App: Server `https://ntfy.example.com` hinzufügen (Anmelden mit dem Benutzer aus 9.2), dann das Thema abonnieren. Auf Android die Option "Sofort zustellen" aktivieren, damit sie auch bei gesperrtem Gerät sofort ankommen.

Wenn etwas nicht ankommt: `docker logs habits` zeigt "ntfy abgelehnt" mit dem Statuscode (401/403 = Token oder Rechte falsch, 404 = falsche Adresse). Wer `NTFY_URL` leer lässt, schaltet ntfy komplett ab, Web-Push läuft unabhängig davon weiter.

## 10. Kalender-Abos: Feiertage und Urlaub erkennen

Unter **Mehr, Kalender, Kalender-Abos** lassen sich Kalender abonnieren, zum Beispiel ein Feiertags- oder Urlaubskalender aus Radicale oder eine öffentliche `.ics`-Adresse. Die Termine werden nur gelesen und **nicht angezeigt**. Gespeichert wird je Tag nur die Art (Feiertag oder Urlaub), nie der Titel.

- **Erkennung:** am Titel des Termins, ohne Groß- und Kleinschreibung. Standard für Feiertage: Feiertag, Neujahr, Karfreitag, Ostermontag, Pfingstmontag, Weihnachtsfeiertag und weitere. Für Urlaub: Urlaub, Ferien, Vacation, Out of Office, Abwesenheit, Brückentag. Eigene Suchwörter stehen unter **Suchwörter anpassen**. Urlaub zählt nur bei Terminen über ganze Tage.
- **Eigener Feiertagskalender:** Beim Abonnieren wählst du die Art "Feiertagskalender" (oder "Urlaubskalender"). Dann zählt jeder ganztägige Termin dieses Kalenders, egal wie er heißt, zum Beispiel eine öffentliche .ics-Adresse deines Bundeslands. Die Art lässt sich später pro Abo ändern.
- **Wirkung:** Ein Urlaubstag pausiert alle Habits (Serie und Stärke bleiben) und zeigt im Tagesplan "Urlaub". Ein Feiertag zählt als der Tagestyp, den du dafür wählst. Eigene Tagestypen erkennt ein Abo an ihren Suchwörtern (Tagestypen).
- **Radicale:** **Aus Radicale wählen** listet die Kalender des Kontos, das unter Kalender (Radicale) eingetragen ist. Die Zugangsdaten gehen nur an denselben Server, nie an fremde Adressen.
- **Abgleich:** beim Abonnieren, alle sechs Stunden im Hintergrund und über **Jetzt abgleichen**. Unterstützt werden einfache Wiederholungen (täglich, wöchentlich, monatlich, jährlich mit COUNT und UNTIL). BYDAY und Ausnahmen werden nicht ausgewertet. Höchstens 10 Abos je Person, 4 MB je Kalender.

### 10.1 Was öffentlich ist, feiner einstellen

Das öffentliche Profil ist weiter opt-in. Unter **Einstellungen, Öffentlich** schaltest du einzeln: echter Name (sonst nur der Benutzername), Kennzahlen, Aktivitätsraster, Level, Abzeichen und ob sich Habits übernehmen lassen. Pro Habit stellst du im Editor ein, ob Serie, Stärke, Aktivität und Übernehmen sichtbar sind. Was ausgeschaltet ist, verlässt den Server nicht (es fehlt in der Antwort von `/api/public/u/<name>`).

## 11. Kurzbefehle (iPhone): Habits sehen und eintragen, auch per Siri

Ein Kurzbefehl bleibt angemeldet, weil er einen persönlichen Schlüssel statt der Authelia-Anmeldung benutzt. Der Schlüssel darf nur Habits listen und Einträge schreiben.

**Vorbereitung**
1. In der App unter **Einstellungen, Daten, Automationen** einen Schlüssel erzeugen (Name z. B. "iPhone Kurzbefehle") und sofort kopieren. Er wird nur einmal gezeigt.
2. Die Ausnahme für `/api/hook` im Reverse Proxy muss aktiv sein (steht in `deploy/nginx-authelia.conf`, gilt auch für `/api/hook/all`).
3. Den Schlüssel nur im Kurzbefehl auf dem Gerät speichern. Den Kurzbefehl nicht teilen oder per iCloud-Link veröffentlichen, solange der Schlüssel darin steht.

**Kurzbefehl "Habit eintragen"** (Aktionen in dieser Reihenfolge, `https://habits.example.com` durch deine Adresse ersetzen)
1. **Text**: dein Schlüssel `hbt_...`. Danach **Zu Variable hinzufügen**, Name `Schluessel`.
2. **Inhalte von URL abrufen**: URL `https://habits.example.com/api/hook?open=true`, Methode GET, Header `Authorization` mit dem Wert `Bearer ` gefolgt von der Variable `Schluessel`.
3. **Wert für Schlüssel abrufen**: `habits` aus dem Ergebnis.
4. **Für jedes Element** in dieser Liste: **Wert für Schlüssel abrufen** `title`, dann **Zu Variable hinzufügen** `Titel`. Ende der Schleife.
5. **Aus Liste auswählen** mit der Variable `Titel`. Es erscheinen immer nur die heute offenen Habits, die Liste ist also dynamisch.
6. **Inhalte von URL abrufen**: URL `https://habits.example.com/api/hook`, Methode POST, Header wie oben, Anfragetext JSON mit dem Feld `habit` (Text, Wert: das gewählte Element).
7. **Wert für Schlüssel abrufen** `streak` und `open_today`, dann **Mitteilung anzeigen**, z. B. "Erledigt. Serie: [streak], noch offen: [open_today]".

Für Zahl-Habits mit festem Schritt (ein Glas Wasser) reicht ein Kurzbefehl mit einer Aktion: **Inhalte von URL abrufen**, POST auf `https://habits.example.com/api/hook`, Anfragetext JSON mit `habit` (Text, Name des Habits) und `increment` (Boolean, an). Jeder Tipp erhöht den Tageswert um 1, auch aus einem Kurzbefehle-Widget auf dem Homescreen. Soll der Wert frei eingegeben werden (Seiten) vor Schritt 6 **Nach Eingabe fragen** (Zahl) einfügen und im JSON zusätzlich `value` mit der Zahl senden. `"done": false` macht einen Eintrag rückgängig, `"skip": true` überspringt.

**Apps bremsen, bis ein Habit erledigt ist (Versuch).** iOS erlaubt keiner App, andere Apps nach eigener Bedingung zu sperren (das kann nur eine native App mit Apples Screen-Time-Recht). Als Bremse geht eine Kurzbefehle-Automation, die beim Öffnen einer App kurz bei Habits nachfragt. Sie ist mit Selbstdisziplin verbunden: Du kannst sie jederzeit ausschalten oder per "Trotzdem öffnen" überspringen. Pro App einmal anlegen, zum Beispiel für Instagram und das Habit "Gym":
1. **Kurzbefehle, Automation, Neue Automation, App.** Bei "Öffnet" die App wählen, dann **Sofort ausführen** einstellen (ab iOS 15.4; empfohlen iOS 17 oder neuer) und **Neuer leerer Automation**.
2. **Text** mit deinem Schlüssel `hbt_...`, dann **Zu Variable hinzufügen** `Schluessel`.
3. **Inhalte von URL abrufen**: `https://habits.example.com/api/hook?habit=Gym&open=true`, GET, Header `Authorization` mit `Bearer ` und der Variable `Schluessel`. `habit` nimmt Name oder Id. Fehlt das Habit, antwortet der Server mit 404, der Kurzbefehl bricht dann ab.
4. **Wert für Schlüssel abrufen** `open`. Das ist 1, solange das Habit heute noch offen ist (auch an Tagen, an denen es nicht fällig ist, ist es 0).
5. **Wenn** (Zahl) ist größer als 0:
   - **Mitteilung anzeigen** "Erst Gym, dann Instagram."
   - **URL öffnen** `https://habits.example.com/` bringt dich zu Habits.
   - Wer einen Notausgang will, setzt vor "URL öffnen" **Warten** 10 Sekunden und **Aus Menü auswählen** mit "Zu Habits" (öffnet die URL) und "Trotzdem öffnen" (tut nichts, die App bleibt offen).
   - **Andernfalls**: nichts tun, die App öffnet normal.
Das Habit wird nicht verändert. Der Schlüssel liegt im Kurzbefehl auf dem Gerät. Die Automation läuft nur auf diesem iPhone. Ungetestet auf dem Gerät: Ob iOS beim Start einer App kurz ein Banner oder die App selbst zeigt, bevor die Abfrage greift, hängt von der iOS-Version ab.

**Siri:** Der Kurzbefehl heißt wie der Sprachbefehl. "Hey Siri, Habit eintragen" öffnet die Auswahl. Für einen Befehl mit Namen ersetze die Schritte 2 bis 5 durch **Text diktieren** und sende das Diktat als `habit`: "Hey Siri, Meditieren eintragen" funktioniert, wenn der Befehl "Habit sprechen" heißt und den Namen abfragt. Der Server findet das Habit auch bei ungenauem Namen, solange der Treffer eindeutig ist ("Wasser" findet "Wasser trinken").

**Kurzbefehl "Alles erledigt":** nur Schritt 1 und dann **Inhalte von URL abrufen** mit POST auf `https://habits.example.com/api/hook/all`. Das hakt alle heute offenen Habits ohne Zahl ab.

**Benachrichtigungen:** Kurzbefehle können selbst keine Push-Nachrichten empfangen. Dafür gibt es Web-Push (Abschnitt 7) und ntfy mit dem Knopf "Erledigt" (Abschnitt 9). Als Erinnerung geht außerdem eine **Automation** in der Kurzbefehle-App: Zeit des Tages, dann **Kurzbefehl ausführen** (Habit eintragen), auf "Vor Ausführen fragen" gestellt. Dann erscheint zur Wunschzeit eine iOS-Mitteilung, ein Tipp öffnet die Auswahl.

**Hinweis zur Datei:** Eine fertige `.shortcut`-Datei liegt nicht bei. iOS importiert nur signierte Kurzbefehle, und der Schlüssel gehört nicht in eine geteilte Datei. Die Schritte oben sind in wenigen Minuten gebaut.

### 11.1 iPhone-Widget zum Erhöhen (Scriptable)

Ein echtes Widget mit Tipp-Aktion braucht auf dem iPhone entweder eine eigene native App oder die kostenlose App **Scriptable**. Die App liefert das Skript dafür aus, es braucht keinen Entwickler-Account und keinen Mac.

1. **Scriptable** aus dem App Store installieren.
2. Auf dem iPhone `https://habits.example.com/widget/habits-widget.js` öffnen, den Text kopieren, in Scriptable ein neues Skript anlegen, einfügen und **Habits** nennen. Die Adresse ist ohne Anmeldung erreichbar (Ausnahme `/widget/` im Proxy), das Skript enthält keinen Schlüssel.
3. Das Skript einmal in Scriptable starten. Es fragt nach der Adresse und dem Schlüssel aus Abschnitt 11 und legt beides im iOS-Schlüsselbund ab. Danach zeigt ein Start in der App die offenen Habits zur Auswahl, ein Tipp erhöht das gewählte (Zahl +1, Ja/Nein wird erledigt).
4. Homescreen lange drücken, Widget **Scriptable** hinzufügen, dann Widget bearbeiten: Skript **Habits** wählen und bei **Parameter** den Namen eines Habits eintragen (zum Beispiel `Wasser`). Dieses Widget zeigt genau das Habit, ein Tipp erhöht es. Ohne Parameter zeigt das Widget die Liste des Tages, ein Tipp auf eine Zeile erhöht dieses Habit. Mit dem Parameter `auswahl` zeigt das Widget einen großen Knopf, der beim Tippen eine Liste aller Habits öffnet, aus der du eins wählst (Zahl-Habits auch, wenn sie heute schon Einträge haben). Auch ein Tipp neben die Zeilen der Liste öffnet diese Auswahl. Pro Habit lässt sich ein eigenes Widget anlegen.

**Grenze:** Scriptable kennt für den Widget-Parameter nur Freitext, keine Auswahlliste im Bearbeiten-Dialog. Eine echte Auswahl dort (iOS 17 App Intents) braucht eine native App. Die Liste beim Tippen ist der Ersatz.

Hinweise: iOS lädt Widgets selten neu (etwa alle 15 Minuten), der neue Stand erscheint also nicht sofort. Ein Tipp öffnet kurz Scriptable, trägt ein und meldet es als Mitteilung. Die Aktionen bleiben beim Schlüssel mit seinen engen Rechten (nur Habits listen und eintragen).

## 12. Joker-Tage, Abbauen und Minimalversion

- **Joker-Tage (Opt-in):** Einstellungen, Benachrichtigungen, Joker-Tage. Aus ist der Standard, dann ist Überspringen unbegrenzt. Mit 1 bis 5 Jokern kostet jeder übersprungene Tag einen Joker pro Habit und Monat. Sind sie verbraucht, lehnt der Server das Überspringen ab. Pausen und Urlaub kosten keine Joker.
- **Abbauen:** Im Habit-Editor Richtung "Abbauen". Du hakst ab, wenn du es heute geschafft hast, die Serie zählt "durchgehalten". Bei Zahl-Habits ist das Ziel eine Obergrenze (0 bis Ziel zählt als geschafft). Ein Tag ohne Eintrag zählt als nicht geschafft, es gibt keinen automatischen Erfolg.
- **Minimalversion:** Ja/Nein-Habits bekommen einen Text ("Nur 5 Minuten"), Zahl-Habits einen Mindestwert. Das Menü des Habits (langer Druck) bietet "Nur Minimalversion". Sie zählt als erledigt, hält die Serie und wird als "Minimalversion" markiert.
- **Rückblick:** Statistik, Rückblick: Woche, Monat oder Jahr mit Blättern. `GET /api/review?period=month&at=2026-12-01`.

## 13. Ziele, Monatsziele und Jahresziele

- **Überziel mit Fortschritt** (Habits, Ziele): Name, optional Frist, dazu Einheit, Startwert und Zielwert, zum Beispiel Abnehmen von 90 auf 85 kg bis Sommer. Messwerte trägst du im Ziel ein (ein Wert pro Tag). Der Balken zeigt den Weg von Start zu Ziel, der Strich darin den Sollwert nach Zeitplan zwischen Startdatum und Frist. "Im Plan" heißt: höchstens 5 Prozentpunkte dahinter. Die Richtung ergibt sich aus Start und Ziel, abnehmen und aufbauen gehen beide.
- **Monats- und Jahresziele** (Habits): Anzahl Erledigungen pro Monat oder Jahr für ein Habit oder für alle zusammen, dauerhaft oder nur für den aktuellen Zeitraum. Heute zeigt sie samt Zeitplan und Rest.
- Auf der Heute-Seite erscheinen Monats- und Jahresziele sowie messbare Überziele in der Seitenspalte.

## 14. Darstellung: Menüleiste, Hintergrund, Breite

Unter **Mehr, Darstellung** (Desktop auch in der Seitenleiste): Modus Tag und Nacht, Breite (Schmal, Mittel, Breit, Voll), die Menüleiste (Seitenleiste links oder rechts, ein oder aus) und der Hintergrund. Die Hintergründe (Verläufe, Muster, Szenen, Stärke, Mustergröße) stammen 1:1 aus der Bibliothek. Alles ist nur auf diesem Gerät gespeichert und kostet keine Serveranfrage. Die Dateien liegen im Repository (`web/js/bg-patterns.js`) und werden mit der App ausgeliefert, damit sie ohne Fremdserver, offline und mit der strengen Inhaltsrichtlinie funktionieren. Ein gemeinsames Nachladen aus der Bibliothek wäre nur über deren Domain möglich und würde die App von ihr abhängig machen.

## 15. Einrichtung und Funktions-Tour

Neue Nutzer sehen beim ersten Start einen Einrichtungsassistenten, aufgebaut wie in der Bibliothek: Willkommen, Darstellung (Modus, Breite, Menüleiste, Hintergrund), erste Habits (Vorschläge zum Anhaken), Erinnerungen (Standardzeit, optional für die neuen Habits), öffentliche Seite (standardmäßig aus) und ein Monatsziel. Jeder Schritt ist überspringbar und speichert beim Weitergehen.

- **Später** merkt sich nur der Browser, frühestens bis morgen. **Nicht mehr anzeigen** gilt serverseitig auf allen Geräten. Wer mitten drin aufhört, sieht auf Heute einen Hinweis zum Fortsetzen.
- Nutzer, die schon Habits haben (auch beim Update von einer älteren Version), sehen den Assistenten nicht.
- Unter **Mehr, Einrichtung und Tour** startest du ihn jederzeit neu und kannst das Anbieten abschalten. Die **Tour** hebt Elemente der echten Oberfläche hervor (Heute, Ziele, Gruppen, Statistik, Einstellungen), startet nie von selbst und endet mit Beenden oder Esc.
- Der Fortschritt liegt in der Datenbank (`onboarding_done_at`, `onboarding_skipped`, `tour_done_at`), nichts davon verlässt den Server.

## 16. Bibliothek verknüpfen: Lesen-Habit abhaken lassen

Die App kann deine [Bibliothek](https://github.com/MoritzHammer/library) (library) abfragen und ein Lesen-Habit abhaken, sobald du dort gelesen hast. Die Bibliothek wird nur gelesen und nicht verändert, es ist keine Änderung an ihr nötig.

1. In der Bibliothek einen **Widget-Schlüssel** anlegen (Einstellungen, Widgets, beginnt mit `wgt_`).
2. In Habits unter Einstellungen, Daten, **Bibliothek verknüpfen**: Adresse der Bibliothek (zum Beispiel `https://library.example.org`) und den Schlüssel eintragen. Der Schlüssel wird verschlüsselt gespeichert (Abschnitt Geheimnisse) und nur an diese Adresse geschickt. Er gehört nie ins Repository.
3. Unten die Habits wählen, die abgehakt werden sollen. Bei einem Ja/Nein-Habit stellst du ein, ab wie vielen Seiten es als erledigt gilt (Standard 1). Ein Zahl-Habit (zum Beispiel "Seiten lesen", Ziel 20) bekommt die gelesenen Seiten als Wert.

Der Abgleich läuft alle fünf Minuten und mit "Jetzt abgleichen". Die Bibliothek nennt die Seiten dieses Monats. Die App rechnet daraus den Zuwachs seit dem letzten Abgleich und zählt ihn zum heutigen Tag. Nach dem ersten Verbinden gilt der aktuelle Stand als Ausgangspunkt, vorher Gelesenes hakt also nichts ab. Es wird nie etwas zurückgenommen: Von Hand Abgehaktes oder Übersprungenes bleibt, und ein Zahlwert wird nie kleiner.

**Optional und genauer:** Liefert die Bibliothek in `/api/widget` zusätzlich das Feld `seiten_heute` (Seiten heute, aus den Lesesitzungen des Tages), nutzt die App es direkt und rechnet nicht mehr über den Monatswert. Das ist eine kleine Änderung in der Bibliothek (die Zahl `pages_today` gibt es dort intern schon), die App funktioniert auch ohne.

## 17. Timer, Zusammenhänge und Import

- **Timer** (eigener Tab): Habit wählen, Starten, später Stoppen. Bei Zahl-Habits in Minuten oder Stunden (Einheit `min`, `Min`, `h`, `Std`) wird die gemessene Zeit zum heutigen Wert addiert, ein Ja/Nein-Habit wird beim Stoppen abgehakt. Der Lauf überlebt Neuladen und Tabwechsel (er wird im Browser gemerkt, nicht auf dem Server).
- **Zusammenhänge:** In der Übersicht zeigt eine Karte bis zu drei Habits mit dem größten Unterschied bei Stimmung oder Energie an Tagen mit und ohne das Habit (je mindestens drei Tage). Das ist ein Zusammenhang, keine Ursache. Mehr steht in der Statistik.
- **Import aus Loop Habit Tracker:** Einstellungen, Daten, Importieren. Gewählt wird die Datei `Checkmarks.csv` aus dem Loop-Export (Menü, Export als CSV). Jede Spalte wird ein Habit, Einträge mit 1 oder 2 zählen als erledigt, 3 als übersprungen. Zahl-Werte aus Loop werden als erledigt übernommen. Der eigene CSV-Export dieser App lässt sich ebenfalls wieder einlesen. Vorhandene Habits gleichen Namens bleiben, ihre Einträge werden ergänzt. Habo exportiert ein anderes Format, das ist noch nicht eingebaut: eine Beispieldatei genügt, dann kommt ein Import dazu.

## 18. Home Assistant und Apple Health

Beides nutzt denselben persönlichen Schlüssel wie die Kurzbefehle (Abschnitt 11) und die Ausnahme für `/api/hook` im Proxy. Der Schlüssel gehört in die `secrets.yaml` von Home Assistant bzw. in den Kurzbefehl auf deinem Gerät, nie ins Repository.

**Home Assistant: Sensor hakt ab**
```yaml
# configuration.yaml
rest_command:
  habit_check:
    url: "https://habits.example.com/api/hook"
    method: POST
    headers:
      Authorization: !secret habits_bearer   # "Bearer hbt_..."
      Content-Type: application/json
    payload: '{"habit": "{{ habit }}"{% if value is defined %}, "value": {{ value }}{% endif %}}'
automation:
  - alias: Habit Fenster zu gelüftet
    trigger:
      - platform: state
        entity_id: binary_sensor.fenster_bad
        to: "off"
    action:
      - service: rest_command.habit_check
        data:
          habit: "Lüften"
```
Zahl-Habits bekommen `value` (zum Beispiel Schritte aus einem Sensor). Der Wert ersetzt den Tageswert.

**Home Assistant: offene Habits anzeigen**
```yaml
sensor:
  - platform: rest
    name: Habits offen
    resource: "https://habits.example.com/api/hook?open=true"
    headers:
      Authorization: !secret habits_bearer
    value_template: "{{ value_json.open_today }}"
    json_attributes: [habits]
    scan_interval: 600
```

**Apple Health per Kurzbefehl** (Schritte, Training, Schlaf): **Gesundheitsproben finden** (Typ Schritte, Datum heute), **Statistik berechnen** (Summe), dann **Inhalte von URL abrufen** mit POST auf `https://habits.example.com/api/hook`, Header wie in Abschnitt 11 und JSON `{"habit": "Schritte", "value": <Summe>}`. Als **Automation** in der Kurzbefehle-App (Zeit des Tages, zum Beispiel 21:00, "Vor Ausführen fragen" aus) läuft das jeden Abend. Das Habit sollte ein Zahl-Habit mit passendem Ziel sein. Für ein Training reicht ein Ja/Nein-Habit und der Aufruf ohne `value`.

## 19. Apple Health hochladen: Krafttraining und andere Workouts

Ein Kurzbefehl liest Trainings aus Apple Health und lädt sie gesammelt hoch (`POST /api/hook/import`, mit dem Schlüssel aus Abschnitt 11, Ausnahme im Proxy steht in `deploy/nginx-authelia.conf`). Der Server ordnet jedes Training über eine **Zuordnung** einem Habit zu und setzt den Tag, auch rückwirkend (zum Beispiel "dieses Jahr"). Mehrere Trainings am selben Tag zählen als ein Tag. Ein erneuter Upload ändert nichts: Ein vorhandener Haken bleibt, ein vorhandener Wert wird nur größer, nie kleiner, übersprungene Tage bleiben übersprungen.

**Zuordnung:** Einstellungen, Daten, **Apple Health**. Trainingsart eintragen oder aus der Liste wählen (zum Beispiel `Traditional Strength Training`, auf einem deutschen iPhone `Traditionelles Krafttraining` oder `Funktionelles Krafttraining`), Habit wählen, Zuordnen. Groß- und Kleinschreibung ist egal. Welche Namen dein iPhone liefert, siehst du nach dem ersten Lauf: Die Antwort des Servers nennt alle Arten ohne Zuordnung (`unmapped`), die kannst du dann eintragen und den Kurzbefehl noch einmal laufen lassen.
- Ja/Nein-Habit (Gym): der Tag wird abgehakt.
- Zahl-Habit in Minuten oder Stunden (Laufen, 30 Min): die Dauer aller Trainings des Tages wird als Wert gesetzt.
- Zahl-Habit mit anderer Einheit: der Tag wird abgehakt (Ziel erreicht), außer der Kurzbefehl schickt `value`.

**Format:** `{"items": [{"type": "Traditional Strength Training", "date": "2026-03-02", "duration": "55 min"}]}`. `date` im Format JJJJ-MM-TT (eine Uhrzeit dahinter wird ignoriert). `duration` ist eine Zahl in Minuten oder ein Text wie `55 min`, `1 hr 5 min`, `1 Std. 5 Min.`, `1:05:30`. Statt `type` geht auch `habit` (Name oder Id), `value` schickt einen fertigen Wert (Schritte). Höchstens 3000 Einträge pro Aufruf.

**Notiz und Anstrengung (Krafttraining):** Optional pro Training `energy` (aktive kcal), `heart_rate` (Durchschnittspuls) und `effort` (Apples Trainings-Anstrengung 1 bis 10, wird auf 1 bis 5 umgerechnet; fehlt sie, schätzt der Server sie aus dem Puls). Der Server schreibt daraus in die Notiz des Tages zum Beispiel `Health: 52 Min, Anstrengung 3/5, Puls 128, 310 kcal` und setzt die Anstrengung des Habits. Eine eigene Notiz oder bereits gesetzte Anstrengung wird nie überschrieben, nur frühere `Health:`-Notizen werden aktualisiert.

**Schritte und andere Werte, dynamisch:** Mit `"auto_create": true` neben `items` legt der Server für einen unbekannten `habit`-Namen mit `value` selbst ein Zahl-Habit an (`unit`, `target` optional), zum Beispiel `{"habit": "Schritte", "date": "2026-03-02", "value": 9500, "unit": "Schritte", "target": 8000}`. Dieselbe Form geht für Stehstunden, Aktivitätsminuten, Trainingsminuten, Schlaf und alles, was Apple Health als Tagessumme liefert. Die Antwort nennt die neu angelegten Habits unter `created`. Pro Tag und Habit zählen mehrere Werte als Summe, ein vorhandener Wert wird nur größer. Die Antwort: `written` (Tage gesetzt), `unchanged`, `habits`, `unmapped`, `missing`.

**Test ohne Kurzbefehl** (Schlüssel nur im Terminal, nicht ins Repository):
```
curl -X POST https://habits.example.com/api/hook/import \
  -H "Authorization: Bearer $HABITS_KEY" -H "Content-Type: application/json" \
  -d '{"items":[{"type":"Traditional Strength Training","date":"2026-03-02","duration":"55 min"}]}'
```

**Kurzbefehl "Health hochladen"** (Aktionen in dieser Reihenfolge, `https://habits.example.com` ersetzen; die Aktionsnamen unterscheiden sich leicht je nach iOS-Version und Sprache):
1. **Text**: dein Schlüssel `hbt_...`, danach **Zu Variable hinzufügen** `Schluessel`. Den Kurzbefehl nicht teilen, solange der Schlüssel darin steht.
2. **Nach Eingabe fragen** (Zahl): "Wie viele Tage zurück?", Standard 30 (für das ganze Jahr 365). Danach **Datum anpassen**: Aktuelles Datum minus diese Zahl Tage, **Zu Variable hinzufügen** `Start`.
3. **Gesundheitsproben suchen** (Find Health Samples): Typ **Trainings** (Workouts), Startdatum ist nach `Start`, Sortierung Startdatum.
4. **Für jedes Element** in den gefundenen Proben:
   - **Details der Gesundheitsprobe abrufen**: **Trainingsart** (Workout Type), **Zu Variable hinzufügen** `Art`.
   - **Details der Gesundheitsprobe abrufen**: **Dauer**, **Zu Variable hinzufügen** `Dauer`.
   - **Details der Gesundheitsprobe abrufen**: **Startdatum**, **Datum formatieren** (eigenes Format `yyyy-MM-dd`), **Zu Variable hinzufügen** `Tag`.
   - **Wörterbuch** mit drei Textfeldern: `type` = `Art`, `date` = `Tag`, `duration` = `Dauer`. Danach **Zu Variable hinzufügen** `Eintraege`.
   - Ende der Schleife.
5. **Inhalte von URL abrufen**: URL `https://habits.example.com/api/hook/import`, Methode **POST**, Header `Authorization` = `Bearer ` plus Variable `Schluessel`, Anfragetext **JSON** mit dem Feld `items` vom Typ **Liste** und der Variable `Eintraege` als Wert.
6. **Wert für Schlüssel abrufen** `written` und `unmapped`, dann **Mitteilung anzeigen**: "Tage gesetzt: [written]. Ohne Zuordnung: [unmapped]".

Als **Automation** (Kurzbefehle-App, Zeit des Tages, "Vor Ausführen fragen" aus) läuft das jeden Abend mit 3 Tagen zurück. Für den Rückblick auf das ganze Jahr den Kurzbefehl einmal von Hand mit 365 starten.

**Kurzbefehl-Erweiterung für 20 Uhr (Schritte, Notiz, Anstrengung):**
- In Schritt 4 im Wörterbuch zusätzlich `energy` (Detail **Aktive Energie**), `heart_rate` (**Durchschnittliche Herzfrequenz**) und, ab iOS 18, `effort` (**Trainings-Anstrengung**) einfügen. Fehlt ein Detail, lässt man das Feld weg.
- Nach der Trainingsschleife für Schritte: **Gesundheitsproben suchen** (Typ **Schritte**, Startdatum heute), **Statistik berechnen** (Summe) und **Wörterbuch** `habit` = `Schritte`, `date` = heute (`yyyy-MM-dd`), `value` = Summe, `unit` = `Schritte`, `target` = `8000`. Das zu `Eintraege` hinzufügen. Für weitere Werte (Stehstunden, Trainingsminuten, Bewegungsminuten) denselben Block mit anderem Typ und Namen wiederholen.
- In Schritt 5 im JSON zusätzlich `auto_create` = `true` (Typ Boolean).
- **Automation:** Kurzbefehle, Automation, **Tageszeit** 20:00, täglich, Kurzbefehl "Health hochladen", **Vor Ausführen fragen** aus, Mitteilung bei Ausführung aus. iOS startet sie nur bei entsperrtem Gerät zuverlässig; sonst läuft sie beim Entsperren nach.

**Hinweis zur Datei:** Eine fertige `.shortcut`-Datei liegt nicht bei: iOS importiert nur signierte Kurzbefehle, der Schlüssel gehört nicht in eine geteilte Datei, und ein ungetesteter Kurzbefehl würde beim Import still falsch gebaut. Auf einem Mac lässt sich ein selbst gebauter Kurzbefehl mit `shortcuts sign --mode anyone -i in.shortcut -o out.shortcut` zum Teilen signieren (ohne Schlüssel darin, den trägt jede Person nach dem Import selbst ein).

## 20. Sicherung und Wiederherstellung

Gesichert werden muss alles in `/data`: die Datenbank `habits.sqlite` und die Schlüsseldateien `secret.key` (verschlüsselt Radicale-Passwort und Kalender-Abos, entfällt bei gesetzter Umgebungsvariable `SECRET_KEY`) und `ntfy.key` (signiert die Knöpfe in ntfy). Die Datenbank im WAL-Modus nie einfach mit `cp` kopieren, das kann eine kaputte Sicherung ergeben. `sqlite3 .backup` ist dagegen auch bei laufender App konsistent.

Anzeige in der App: Mit `BACKUP_DIR` (Ordner der Cron-Sicherungen, im Container nur lesend eingebunden, z. B. `/srv/backups/habits:/backups:ro` mit `BACKUP_DIR=/backups`) zeigt Mehr, Datenpflege, Überblick das Alter der neuesten `.sqlite`-Datei und warnt, wenn die letzte Sicherung älter als 7 Tage ist. Ohne die Variable zählt nur der Download der SQLite-Sicherung in der App.

Eingebaute Hilfe: Export unter Mehr liefert deine eigenen Habits als Datei. Das ist kein Ersatz für die Server-Sicherung, weil Gruppen, Schlüssel und andere Konten fehlen.

### 20.1 Täglich per Cron

`deploy/backup/backup.sh` auf den Docker-Host legen und ausführbar machen. Es startet einen kurzen Alpine-Container mit `sqlite3`, schreibt `habits-<Zeitstempel>.sqlite`, prüft sie mit `PRAGMA integrity_check` und löscht Sicherungen, die älter als 30 Tage sind.

```bash
sudo install -m 755 deploy/backup/backup.sh /usr/local/bin/habits-backup
# crontab -e (als Nutzer mit Docker-Rechten): täglich um 03:15
15 3 * * * BACKUP_DIR=/srv/backups/habits /usr/local/bin/habits-backup >> /var/log/habits-backup.log 2>&1
```

Einstellbar über Umgebungsvariablen: `HABITS_VOLUME` (Standard `habits_data`, bei Compose-Projekten oft `<projekt>_habits_data`, `docker volume ls` zeigt es), `BACKUP_DIR`, `KEEP_DAYS`.

Die Schlüsseldateien landen im selben Ordner. Das hebt den Schutz auf, den die Verschlüsselung bietet. Kopiere deshalb den Ordner (Datenbank) und die Schlüssel an getrennte Orte, zum Beispiel Datenbank auf das NAS und Schlüssel in den Passwortmanager. Mit `SECRET_KEY` in Portainer-Secrets entfallen die Dateien fast ganz.

### 20.2 Wiederherstellungsprobe

Eine Sicherung zählt erst, wenn man sie gelesen hat. Einmal im Quartal:

```bash
deploy/backup/restore-check.sh /srv/backups/habits/habits-2026-12-20_031500.sqlite
```

Das Skript öffnet die Datei nur lesend und zeigt Integritätsprüfung, Zahl der Nutzer, Habits und Einträge sowie den neuesten Eintrag. Passt der neueste Eintrag zu gestern oder heute, ist die Sicherung gut.

### 20.3 Wiederherstellen

```bash
docker compose stop habits
# Volume-Namen mit `docker volume ls` prüfen. Beispiel für /srv/backups/habits und habits_data:
docker run --rm -v habits_data:/data -v /srv/backups/habits:/b:ro alpine:3 sh -c '
  rm -f /data/habits.sqlite-wal /data/habits.sqlite-shm
  cp /b/habits-2026-12-20_031500.sqlite /data/habits.sqlite
  cp /b/secret.key-2026-12-20_031500 /data/secret.key   # nur wenn du keinen SECRET_KEY setzt
  cp /b/ntfy.key-2026-12-20_031500 /data/ntfy.key'
docker compose start habits
```

Die alten `-wal`- und `-shm`-Dateien müssen vorher weg, sonst mischt SQLite sie in die wiederhergestellte Datei. Fehlen die Schlüssel, startet die App trotzdem: ntfy-Knöpfe in alten Nachrichten gehen dann nicht mehr, und Radicale-Passwort und Kalender-Abos müssen neu eingetragen werden.

## 21. Datenpflege

Unter Mehr, Datenpflege (`#/daten`) gibt es fünf Reiter:

- **Überblick:** Zahl der Habits, Einträge und Notizen, Größe der Datenbank (nur Admins), Alter des letzten Exports und der letzten Sicherung samt Warnung.
- **Einträge:** Suche über Zeitraum, Habit, Status und Notiztext. Mehrere Einträge lassen sich gesammelt löschen, auf einen Status setzen, um Tage verschieben (z. B. nach einem Zeitzonenfehler) oder von Notizen befreien.
- **Dubletten:** Habits mit gleichem Namen, und zwei beliebige Habits lassen sich zusammenführen. Am selben Tag gewinnt der bessere Status, Notizen werden verbunden, Pausen und Nachträge wandern mit. Gemeinsame Habits aus Gruppen sind ausgenommen.
- **Aufräumen:** Lange archivierte Habits, nie benutzte Habits (werden archiviert), leere Kategorien und Ziele, ungenutzte Schlüssel, alte Push-Protokolle. Jede Aktion prüft der Server vor dem Löschen noch einmal.
- **Status:** Zustand von Radicale (Fehler je Habit), Kalender-Abos, Bibliothek, ntfy und Web-Push. Adressen der Abos werden nie angezeigt.

Der Import zeigt vor dem Schreiben eine Vorschau (neue Habits, neue, überschriebene und gleiche Einträge).

## 22. Öffentliche Demo

Mit `AUTH_MODE=demo` läuft eine Demo, die jeder ohne Konto ausprobieren kann. Sie gehört in einen **eigenen Container** (`docker-compose.demo.yml`), nie in die echte Instanz.

- Jeder Besucher bekommt per Cookie ein eigenes Konto mit sechs Beispiel-Habits und gut vier Monaten Verlauf. Besucher sehen einander nicht.
- Die Konten werden nach `DEMO_TTL_HOURS` (Standard 6) automatisch gelöscht, `DEMO_MAX_USERS` (Standard 300) begrenzt die Zahl, und pro Adresse gibt es nur eine begrenzte Zahl neuer Sitzungen.
- Der Knopf "Neu starten" im gelben Hinweis löscht das Konto und beginnt mit frischen Daten.
- Gesperrt (403): Kalender-Zugang (Radicale), ntfy, Push, Bibliothek, Kalender-Abos, Tokens und Hooks, Import, Sicherung, Konto löschen, öffentliche Profile, Gruppen. `CALDAV_*`, `NTFY_*`, `ADMIN_USERS` und `BACKUP_DIR` werden im Demo-Modus gar nicht gelesen, die Hintergrunddienste (Erinnerungen, Abos, Bibliothek, CalDAV-Abgleich) laufen nicht.
- Die Daten liegen im Arbeitsspeicher (`tmpfs`). Ein Neustart des Containers leert die Demo.

Proxy: ein eigener Host (z. B. `demo.habits.example.com`) auf `habits-demo:8080`, **ohne Authelia**, mit "Websockets" aus und HTTPS. Der Proxy muss `X-Forwarded-For` und `X-Forwarded-Proto` setzen (Nginx Proxy Manager tut das) und seine Adresse steht in `TRUSTED_PROXIES`.

## 23. Beweisfotos und Freundesgruppe

Unter Mehr, Freundesgruppe gründest du eine Gruppe (oder trittst mit einem Code bei). Bei den Beweis-Habits (Schalter ebenda: Aus, Foto, Foto + KI) gehört ein Foto zum Abhaken. Alle in der Gruppe sehen es im Foto-Feed und können zweifeln. Zweifelt mehr als die Hälfte der anderen, zählt der Tag nicht.

- **Wertung:** pro Monat die Quote (erledigt gegen fällig) über alle Beweis-Habits einer Person. Die niedrigste Quote schuldet die Strafe, die der Gründer in der Gruppe festlegt. Der Gründer hakt ab, wer bezahlt hat.
- **Löschen:** Nach der eingestellten Aufbewahrung (Standard 30 Tage, pro Gruppe, bei mehreren Gruppen gilt die kürzeste) wird das Bild stündlich gelöscht. Die Wertung bleibt.
- **Speicher:** Fotos liegen verkleinert (höchstens 1280 px, meist unter 300 KB) in der SQLite-Datenbank. Der Server nimmt höchstens 4 MB und nur JPEG, PNG und WebP.
- **KI-Prüfung (optional):** `PROOF_AI_KEY` (Schlüssel der Anthropic API) einschalten, dann gibt es pro Habit „Foto + KI“. Das Foto geht dafür an die API, die Antwort (passt, unsicher, passt nicht) ist nur eine Einschätzung und blockiert nichts. `PROOF_AI_MODEL` ändert das Modell (Standard `claude-haiku-5-5`). Ohne Schlüssel bleibt alles auf deinem Server.
- Die Demo (AUTH_MODE=demo) hat das nicht.
