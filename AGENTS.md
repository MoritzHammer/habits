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
src/main.rs        Start, Router, Sicherheits-Header, Datenbank über das Kit
src/api.rs         HTTP-Handler (Habits, Checks, Kategorien, Ziele, Statistik, Einstellungen, Sync)
src/habits.rs      Modelle, Abfragen, Heute-Ansicht, Statistik, Widget-Daten
src/schedule.rs    reine Logik: Fälligkeit, Serien, Quoten (mit Tests)
src/caldav.rs      Radicale: ICS bauen, PUT/DELETE/PROPFIND
src/datacare.rs    Datenpflege: Überblick, Status, Dubletten, Aufräumen, Einträge gesammelt ändern
src/proof.rs       Beweisfotos: Upload, Pflicht beim Erledigen, Auslieferung, Aufbewahrung, optionale KI-Prüfung
src/crew.rs        Freundesgruppen: Feed, Monatswertung, Strafe
src/widget.rs      Widget-JSON per Schlüssel und /widget/*-Seiten
src/auth.rs        Authelia-Header-Auth
migrations/        nur ergänzen, nie ändern
web/js/            app, today, habits, habit-editor, stats, settings, fx, haptics, longpress, ui, api, util, prefs
web/widget/        render.js (geteilt mit der App), Widget-Seite
web/sw.js          Service Worker (Version bei Änderungen erhöhen)
```

## Arbeitsweise

- **Fehler beheben:** Zuerst mit einem Test nachstellen, der deswegen fehlschlägt. Erst dann ändern, bis er besteht. Der Test bleibt. Lässt sich der Fehler nicht im Test nachstellen, das mit Grund dazuschreiben.
- **Ursache vor Korrektur:** Erst belegen, woher der Fehler kommt (Meldung, Log, kleinster Fall), dann dort ändern, nicht am Symptom. Hilft eine Korrektur nicht, sie zurücknehmen, statt die nächste daraufzusetzen.
- **Fertig heißt geprüft:** „Fertig“ oder „behoben“ nur, wenn die Prüfungen unten seit der letzten Änderung gelaufen sind. Was nicht geprüft wurde, ausdrücklich nennen.

## Workflow

Nach Änderungen unter `web/`: `touch src/assets.rs`. Version und Dateiliste des Service Workers setzt der Server aus dem Inhalt ein, nichts von Hand zählen oder eintragen.
Vor jedem Commit: `node kit/check.mjs`, `cargo test`. Browser-Tests: `cargo build`, dann `cd tests/e2e && npx playwright test -c playwright.config.mjs` (README, Abschnitt E2E-Tests). `start.spec.mjs` misst die Startzeit. In der CI prüfen cargo-deny (`kit/deny.toml`) die Abhängigkeiten und zizmor die GitHub-Abläufe.

## Bauhaus-Kit

Feste Werte und Regeln: `kit/RULES.md` (zuerst lesen). Prüfen vor jedem Commit: `node kit/check.mjs` (blockiert in der CI).

- `kit/` und `web/kit/` sind Kopien des Kits (siehe `kit.lock.json`). **Nie hier ändern**, sondern in https://github.com/MoritzHammer/bauhaus-kit und dann mit `node <kit>/tools/sync.mjs <habits>` einspielen.
- Aus dem Kit kommen: Tokens und Schriften (`web/kit/css/tokens.css`, `web/kit/fonts/`), `api.js`, `ui.js` (Toast), `dom.js`, `login.js`, `sw-core.js` und in Rust `bauhaus_kit::assets::serve`, `bauhaus_kit::db::open` (Sicherung vor jeder Migration unter `/data/backups`) und `begin_write`.
- Ausnahme in einer Zeile: Kommentar `kit-ok: Grund`.
- Eigene Werte: `web/css/app-tokens.css`. Datenbank: `main.rs::open_db` (Kit-Konfiguration `own_users_table`, die Tabelle `users` legt Migration 0001 an).
- Bewusst noch nicht aus dem Kit: Router, Shell, Theme (eigene Speicherschlüssel), Anmeldung (`auth.rs`: konfigurierbare Header, E-Mail, öffentliche Endpunkte), Fehlerformat (`{"error": "Text"}`, von Hooks und Widgets gelesen) und `assets.rs` (Rückfall auf die App, Widget-Seite).
