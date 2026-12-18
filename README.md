# Habits

Leichtgewichtiger, selbst gehosteter Habit Tracker in **Rust (Axum)** und **SQLite (WAL)** mit eingebettetem **Vanilla-JS-Frontend**. Gleiche Grundlage wie die [Bibliothek](https://github.com/MoritzHammer/library): ein Binary, kein Node-Build, Anmeldung über **Authelia ForwardAuth**, Bauhaus-/Swiss-Grid-Design, Handy zuerst und als PWA nutzbar.

## Funktionen

- **Startseite "Heute":** alle Habits des Tages auf einen Blick. Tippen hakt ab, **"Alle erledigt"** erledigt alles Offene mit einem Tipp (mit Rückgängig).
- **Rhythmen:** täglich, **X pro Woche** (z. B. 2 mal) oder feste Wochentage. Serien zählen Tage bzw. Wochen, die das Ziel erreicht haben.
- **Kategorien und größere Ziele:** Habits lassen sich gruppieren und Zielen wie "Halbmarathon" zuordnen. Ziele zeigen die Quote der letzten 30 Tage.
- **Erinnerungen über Radicale (CalDAV):** Ein Habit mit Uhrzeit wird automatisch als wiederkehrender Termin mit Alarm in deinen Radicale-Kalender geschrieben, bei Änderung aktualisiert und bei Archivieren oder Löschen entfernt.
- **Statistik:** Jahres-Heatmap mit Filter (Habit, Kategorie, Ziel), Serien, Quoten, Wochentage, Kennzahlen.
- **Widgets:** in der App (Heute, Serien, Woche, Aktivität) und zum Einbetten per iframe in Homepage, Homarr o. Ä. (`/widget/heute|streak|woche|heatmap?key=...`).
- **Belohnendes Feedback:** haptische Impulse (Android: Vibration, iOS 17.4+: Taptic über Schalter-Trick), Funken beim Abhaken, Konfetti bei "alles erledigt", Serien-Meilensteine. Alles abschaltbar und respektiert `prefers-reduced-motion`.
- **PWA:** installierbar, Shell offline, Abhaken ohne Netz wird nachgesendet. **Langer Druck** auf ein Habit öffnet das Aktionsmenü (Bearbeiten, für gestern nachtragen, archivieren), am Desktop Rechtsklick. Langer Druck auf das App-Symbol bietet Schnellaktionen (Alle erledigt, Neues Habit, Statistik).

## Schnellstart

```bash
AUTH_MODE=none DATA_DIR=./data cargo run     # http://localhost:8080, ohne Anmeldung (nur lokal!)
cargo test
```

Produktion: [SETUP.md](SETUP.md). Gestaltungsregeln: [DESIGN.md](DESIGN.md). Hinweise für Coding-Agenten: [AGENTS.md](AGENTS.md).

## Releases

Bei jedem veröffentlichten GitHub-Release (`.github/workflows/release.yml`) werden automatisch
Linux-Binaries (x86_64 und aarch64, als `.tar.gz` mit Prüfsumme) am Release angehängt und ein
Docker-Image nach `ghcr.io/moritzhammer/habits` gepusht (Tags: Version, `major.minor`, `latest`).
