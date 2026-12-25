# Habits

Leichtgewichtiger, selbst gehosteter Habit Tracker in **Rust (Axum)** und **SQLite (WAL)** mit eingebettetem **Vanilla-JS-Frontend**. Gleiche Grundlage wie die [Bibliothek](https://github.com/MoritzHammer/library): ein Binary, kein Node-Build, Anmeldung über **Authelia ForwardAuth**, Bauhaus-/Swiss-Grid-Design, Handy zuerst und als PWA nutzbar.

## Screenshots

| Heute | Statistik | Habits |
| --- | --- | --- |
| ![Heute auf dem Handy](docs/screenshots/heute-mobil.png) | ![Statistik auf dem Handy](docs/screenshots/statistik-mobil.png) | ![Habits auf dem Handy](docs/screenshots/habits-mobil.png) |

Dunkel und am Desktop (1440 x 900):

| Heute, dunkel | Statistik, dunkel |
| --- | --- |
| ![Heute dunkel](docs/screenshots/heute-mobil-dunkel.png) | ![Statistik dunkel](docs/screenshots/statistik-mobil-dunkel.png) |

![Heute am Desktop](docs/screenshots/heute-desktop.png)

![Tagestypen in den Einstellungen](docs/screenshots/tagestypen-desktop.png)

Öffentliche Übersicht für Besucher ohne Anmeldung:

![Öffentliche Übersicht](docs/screenshots/oeffentlich-desktop.png)

Die Bilder entstehen mit Demo-Daten per `node tests/e2e/screenshots.mjs` (vorher `cargo build`).

## Funktionen

- **Startseite "Heute":** alle Habits des Tages auf einen Blick. Tippen hakt ab, **"Alle erledigt"** erledigt alles Offene mit einem Tipp (mit Rückgängig).
- **Rhythmen:** täglich, **X pro Woche** (z. B. 2 mal) oder feste Wochentage. Serien zählen Tage bzw. Wochen, die das Ziel erreicht haben.
- **Priorität:** pro Habit "Auf jeden Fall", "Sollte" oder "Wäre schön". Sie bestimmt die Reihenfolge; nur die ersten beiden zählen in Serien (auch in Rückblick, Erfolgen, Gruppen und öffentlicher Ansicht).
- **Kategorien und größere Ziele:** Habits lassen sich gruppieren und Zielen wie "Halbmarathon" zuordnen. Ziele zeigen die Quote der letzten 30 Tage.
- **Erinnerungen über Radicale (CalDAV):** Ein Habit mit Uhrzeit wird automatisch als kurzer wiederkehrender Termin mit Alarm oder als Erinnerung (Apple Erinnerungen, Abhaken zählt zurück) in eine eigene Sammlung "Habits" geschrieben, bei Änderung aktualisiert und bei Archivieren oder Löschen entfernt.
- **Nachtragen:** einzelne Tage im Wochenstreifen oder ganze Summen ("35 mal dieses Jahr"), die in Statistik und Zielen zählen, ohne Serien zu verfälschen.
- **Statistik:** Jahres-Heatmap mit Filter (Habit, Kategorie, Ziel), Serien, Quoten, Wochentage, Kennzahlen.
- **Motivation:** eigener Reiter. Pro Habit Grund, Identität („Ich bin jemand, der schreibt“) und Belohnung nach N erledigten Tagen; Einträge für schlechte Tage mit Stimmung; auf der Übersicht Hinweise: gestern verpasst (nie zweimal), Belohnung erreicht, Ziel anheben bei dauerhaft leichter Anstrengung (Zahl-Habits und X pro Woche), Jahrestage (30, 100, 200, 365 Tage …) mit der ersten Notiz.
- **Timer, Zusammenhänge, Import:** Timer in der Seitenleiste (Handy: Mehr), Karte mit Zusammenhängen (Stimmung mit und ohne Habit), Import aus Loop (CSV), Anbindung von Home Assistant und Apple Health über den Schlüssel, Health-Upload mit Zuordnung Krafttraining zu Gym (SETUP.md Abschnitt 17 bis 19).
- **Widgets:** in der App (Heute, Serien, Woche, Aktivität) und zum Einbetten per iframe in Homepage, Homarr o. Ä. (`/widget/heute|streak|woche|heatmap?key=...`), außerdem ein iPhone-Widget zum Erhöhen per Scriptable (`/widget/habits-widget.js`, SETUP.md 11.1).
- **Belohnendes Feedback:** haptische Impulse (Android: Vibration, iOS 17.4+: Taptic über Schalter-Trick), Funken beim Abhaken, Konfetti bei "alles erledigt", Serien-Meilensteine. Alles abschaltbar und respektiert `prefers-reduced-motion`.
- **PWA:** installierbar, Shell offline, Abhaken ohne Netz wird nachgesendet. **Langer Druck** auf ein Habit öffnet das Aktionsmenü (Bearbeiten, für gestern nachtragen, archivieren), am Desktop Rechtsklick. Langer Druck auf das App-Symbol bietet Schnellaktionen (Alle erledigt, Neues Habit, Statistik).

- **Tagestypen und Kalender:** frei definierbare Tagestypen (Standard: Arbeitstag, Frei, Krank), jedem Wochentag zugeordnet, mit Zeitfenstern pro Habit. Monatskalender, einzelne Tage lassen sich auf Heute oder im Kalender ändern (spontan Homeoffice, krank). Krank pausiert ohne Serienbruch. Kalender-Abos (Feiertage, Urlaub) per ICS.
- **Suche und Tastenkürzel:** Suche über Habits und Seiten (`/` oder Strg+K), Kürzel wie `g t`, `n`, `d`, `m`, Pfeile für den Tag, `?` für die Übersicht.
- **Mehr:** Gruppen mit Anfeuern, öffentliche Profilseite (opt-in), Webhook und API-Token für Kurzbefehle und Home Assistant, ntfy und Web-Push, Rückblick, Ziele mit Messwerten, Verknüpfung mit der Bibliothek, Einrichtungsassistent und Tour.

## Demo

`AUTH_MODE=demo` startet eine öffentliche Demo: jeder Besucher bekommt ein eigenes, kurzlebiges Konto mit Beispieldaten, alles mit Außenwirkung ist gesperrt. Betrieb: `docker-compose.demo.yml`, SETUP.md Abschnitt 22.

## Schnellstart

```bash
AUTH_MODE=none DATA_DIR=./data cargo run     # http://localhost:8080, ohne Anmeldung (nur lokal!)
cargo test
```

### E2E-Tests

Browser-Tests mit Playwright (390 x 844 und 1440 x 900) laufen gegen das echte Binary mit frischer Datenbank:

```bash
cargo build
cd tests/e2e && npm install && npx playwright install chromium
npx playwright test -c playwright.config.mjs
```

In CI läuft der Job `e2e` bei jedem Pull Request.

Produktion: [SETUP.md](SETUP.md). Gestaltungsregeln: [DESIGN.md](DESIGN.md). Hinweise für Coding-Agenten: [AGENTS.md](AGENTS.md).

## Releases

Bei jedem veröffentlichten GitHub-Release (`.github/workflows/release.yml`) werden automatisch
Linux-Binaries (x86_64 und aarch64, als `.tar.gz` mit Prüfsumme) am Release angehängt und ein
Docker-Image nach `ghcr.io/moritzhammer/habits` gepusht (Tags: Version, `major.minor`, `latest`).
