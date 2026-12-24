# RULES.md: feste Werte und Regeln

Verbindlich für jede App mit diesem Kit. Das Warum und die Seitenmuster stehen in `docs/DESIGN.md` im Kit-Repo. Bei Widerspruch gilt diese Datei.

**Geprüft** heißt: `kit/check.mjs`, der Server oder die Browser-Tests lehnen Verstöße ab. Alles andere prüfst du selbst.

## 1. Feste Werte

| Was | Erlaubt |
| --- | --- |
| Abstand | `--space-1` bis `--space-7`: 4, 8, 12, 16, 20, 24, 36 px. Dazu 1 und 2 px für Feines. |
| Schrift | `--text-xs` 0,6875 · `--text-sm` 0,8125 · `--text-md` 0,9375 · `--text-lg` 1,0625 rem, Titel `--title-sm/md/lg` |
| Breakpoints | 640, 960, 1200 px. Bei 960 wechselt die Navigation zwischen Handy und Desktop. |
| Radius | `--radius-sm` 2 px (Karten, Badges), `--radius-md` 4 px (Knöpfe, Felder, Panels) |
| Tippfläche | mindestens 44 x 44 px (`--tap`) |
| Dialog | 480, 820 oder 1120 px breit, ab 640 px abwärts Blatt von unten |
| Ebenen | 0 bis 4 innerhalb einer Karte, sonst `--z-sticky` 20, `--z-header` 90, `--z-nav` 100, `--z-sheet` 125, `--z-dialog` 200, `--z-toast` 300 |
| Bild einer Karte | 2:3 mit `.poster` |

| Farbe | Bedeutung |
| --- | --- |
| Rot | aktiv, Fokus, Fortschritt, Gefahr |
| Blau | in Arbeit, Information |
| Gelb | hinzufügen, Bewertung, Hervorhebung |
| Grün | erledigt, verbunden |

Text auf Rot, Blau und Grün ist `--on-color`, auf Gelb `--on-yellow`.

## 2. Oberfläche

1. Farben, Größen, Abstände und Ebenen nur über Tokens. **Geprüft.**
2. Höchstens ein gefüllter Hauptknopf und 25 Bedienelemente im ersten Blick. **Geprüft.**
3. Genau eine `h1` je Ansicht, kein seitliches Scrollen ab 320 px, Kontrast 4,5:1 in Tag und Nacht. **Geprüft.**
4. Inhalt vor Eingabe: Keine Seite beginnt mit einem Formular.
5. Untere Leiste mit drei bis fünf festen Zielen, die überall gleich heißen.
6. Rückgängig statt Rückfrage. `confirmDialog` nur, wenn es kein Zurück gibt, und der Knopf nennt die Aktion.
7. Großbuchstaben nur in Titeln. Texte deutsch, in Du-Form, ohne Gedankenstriche (Zeichen **geprüft**).
8. Kein Glas, Farbverlauf oder Schatten im Inhalt (Glas und Verlauf **geprüft**), keine Karte in einer Karte.
9. Icons fremder Dienste sind die echten, nicht nachgezeichnet.

## 3. Regeln aus den größten Problemen der Bibliothek

| Problem dort | Regel hier | Umgesetzt in |
| --- | --- | --- |
| Späte Antworten überschrieben die neue Ansicht | Ansichten schreiben nur in ihr `root` und geben `signal` an `api.get` weiter | `router.js` |
| Nach Updates liefen alte und neue Skripte gemischt | Version und Dateiliste kommen aus dem Inhalt der Dateien | `assets.rs`, `sw-core.js` |
| Geschützte Daten lagen im Offline-Speicher | Nur Pfade in `apiCache`, geleert bei 401, 403 und Nutzerwechsel | `sw-core.js` |
| Zugriff auf fremde Daten | `/api` liegt immer hinter der Anmeldung, jede Abfrage filtert nach `user.id`, jeder Bereich hat den Test mit zwei Nutzern | `auth.rs`, `testing.rs` |
| HTTP 500 bei gleichzeitigem Schreiben | Schreibtransaktionen nur mit `begin_write`. **Geprüft.** | `db.rs` |
| Datenverlust beim Löschen und bei Updates | Löschen setzt `deleted_at`. Vor jeder Migration entsteht eine Sicherung. Dateien erst löschen, wenn die Kopie vollständig ist. | `db.rs` |
| Fehlendes Maskieren in HTML | HTML nur mit ``render(el, html`…`)``. **Geprüft.** | `dom.js` |
| `confirm` und `prompt` des Browsers | Dialoge und Meldungen nur aus `ui.js`. **Geprüft.** | `ui.js` |
| Riesige Dateien, doppelte Helfer | Höchstens 600 Zeilen je Datei, Helfer aus dem Kit. **Geprüft.** | `check.mjs` |
| Fehlende Tokens, `style`-Attribute überall | `style`-Attribute blockiert die CSP. Berechnete Werte über `el.style.setProperty('--value', …)`. **Geprüft.** | `server.rs` |

## 4. Ausnahmen und Änderungen

- Ausnahme in einer Zeile: Kommentar `kit-ok: Grund` in derselben Zeile. Ohne Grund gilt sie nicht.
- `kit/` und `web/kit/` nie in der App ändern. **Geprüft** über `kit.lock.json`.
- Neues kommt erst ins Kit, wenn eine zweite App es braucht.
