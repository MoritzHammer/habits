# AGENTS.md: Einstieg für KI-Coding-Agenten

**Habits** ist ein selbst gehosteter Habit Tracker (Schwesterprojekt der Bibliothek).

## Leitplanken

- **Stack:** ein Rust/Axum-Binary, SQLite (WAL), eingebettetes Vanilla-JS (ES-Module) und CSS via `rust-embed`. Kein Node-Build, kein Redis/Postgres. Keine neuen Crates ohne Not.
- **Sprache:** UI-Texte und Meldungen Deutsch, kompakt. **Keine Gedankenstriche (Em-Dash)** in Code, UI und Kommentaren.
- **Auth:** alles unter `/api/*` (außer `/api/health`, `/api/widget`) läuft durch `auth::require_user` (Authelia-Header, `TRUSTED_PROXIES`). Jede Abfrage ist nach `user_id` begrenzt, Handler mit Habit-ID prüfen `habits::get_habit`.
- **Frontend:** strikte CSP, keine Inline-Skripte oder Style-Attribute im HTML. Dynamische Stile per `style.setProperty` (siehe `util.js: h()`). Nutzerdaten nur über `textContent`.
- **Design:** siehe DESIGN.md. Schriftgrößen in `rem`, Tippziele mindestens 44 px.

## Struktur

```text
src/main.rs        Start, Router, Sicherheits-Header
src/api.rs         HTTP-Handler (Habits, Checks, Kategorien, Ziele, Statistik, Einstellungen, Sync)
src/habits.rs      Modelle, Abfragen, Heute-Ansicht, Statistik, Widget-Daten
src/schedule.rs    reine Logik: Fälligkeit, Serien, Quoten (mit Tests)
src/caldav.rs      Radicale: ICS bauen, PUT/DELETE/PROPFIND
src/datacare.rs    Datenpflege: Überblick, Status, Dubletten, Aufräumen, Einträge gesammelt ändern
src/widget.rs      Widget-JSON per Schlüssel und /widget/*-Seiten
src/auth.rs        Authelia-Header-Auth
migrations/        nur ergänzen, nie ändern
web/js/            app, today, habits, habit-editor, stats, settings, fx, haptics, longpress, ui, api, util, prefs
web/widget/        render.js (geteilt mit der App), Widget-Seite
web/sw.js          Service Worker (Version bei Änderungen erhöhen)
```

## Workflow

Nach Änderungen unter `web/`: `touch src/assets.rs`, in `web/sw.js` `VERSION` erhöhen, neue JS-Dateien in `PRECACHE` eintragen.
Vor jedem Commit: `grep -rn "—" web src` (leer), `cargo test`. Browser-Tests: `cargo build`, dann `cd tests/e2e && npx playwright test -c playwright.config.mjs` (README, Abschnitt E2E-Tests).

## Bauhaus-Kit

Die Regeln des Kits stehen in `docs/KIT-RULES.md`. `node tools/kit-report.mjs [--detail]` zählt die Verstöße (nur Bericht, bricht nie ab). Neuer Code soll die Regeln einhalten; Altlasten werden schrittweise abgebaut (Umbau auf das Kit).
