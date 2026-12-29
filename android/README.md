# Habits für Android

Eine schlanke Hülle um die Habits-Web-App, dazu **Strafen**: Apps sperren oder bremsen, solange ein Habit heute offen ist.
Keine Abhängigkeiten außer dem Android-SDK (reines Kotlin, keine AndroidX).

## Installieren

1. Die APK `habits-<version>.apk` vom Release laden (oder aus dem Lauf der Action "Android", Artefakt `habits-apk`).
2. Auf dem Handy öffnen, "Aus dieser Quelle installieren" erlauben.
3. App öffnen: Adresse deiner Habits-App (https) und einen Schlüssel eintragen (in Habits unter Mehr, Schlüssel für Automationen).

## Strafen einrichten

In der App oben "Strafen":

1. **Sperrdienst einschalten**: Bedienungshilfen, "Habits Sperre". Ab Android 13 vorher in den App-Infos über die drei Punkte "Eingeschränkte Einstellungen zulassen". Der Dienst sieht nur den Namen der vorderen App.
2. **Neue Regel**: Habit wählen, Art wählen, Apps wählen, optional "ab Uhrzeit".

| Art | Wirkung, solange das Habit heute offen ist |
| --- | --- |
| Komplett sperren | Die App öffnet nicht, stattdessen der Sperrschirm mit Knopf zum Habit. |
| Bremse | Erst N Sekunden warten, dann 5 Minuten frei. Mehr Reibung statt Verbot. |
| Zeitlimit | Pro Tag und App nur N Minuten, danach gesperrt. |

| Hartnäckige Erinnerung | Alle N Minuten eine Benachrichtigung (bis 22 Uhr) mit Knopf "Erledigt". |
| Graues Display | Der Bildschirm wird grau. Braucht einmalig am Computer: `adb shell pm grant org.moritzhammer.habits android.permission.WRITE_SECURE_SETTINGS`. |
| Geldstrafe (Döner-Kasse) | Für jeden verpassten Tag kommt der Betrag in die Kasse (Einstellungen, Döner-Kasse). Abgerechnet wird tagsweise über `GET /api/hook?date=`, "Bezahlt" leert die Kasse. Vor dem Anlegen der Regel verpasste Tage zählen nicht. |

Normale Habit-Erinnerungen (Zeit, Wochentage und "Erinnern über" aus dem Habit) zeigt die App zusätzlich als Benachrichtigung mit Knopf "Erledigt" (nicht bei Zahl-Habits). Dafür Benachrichtigungen erlauben. Der Sperrdienst muss laufen, er tickt alle 15 Sekunden.

Regeln liegen nur auf dem Handy. Der Zustand (offen oder erledigt) kommt von `GET /api/hook` des Servers, alle Minute und beim Wechsel in eine App.
Ist der Zustand unbekannt (kein Netz, Schlüssel falsch), wird **nichts** gesperrt. Telefon, Einstellungen und Notruf sind nie betroffen, weil nur die von dir gewählten Apps gesperrt werden.
Hinweis: Wer den Dienst ausschaltet oder die App deinstalliert, umgeht die Sperre. Es ist eine Selbstverpflichtung, kein Kindersicherungs-Schutz.

Beweisfotos funktionieren in der App: die Kamera öffnet sich beim Abhaken wie im Browser.

## Bauen

Lokal: Android SDK 35 und Gradle 8.14, dann `cd android && gradle :app:assembleRelease`.
CI: `.github/workflows/android.yml` baut bei Änderungen unter `android/`, bei Releases (hängt die APK an) und per Hand (Actions, "Run workflow").

## Signatur

Standardmäßig signiert die CI mit dem öffentlichen Schlüssel `habits-sideload.keystore` (Passwort `habits-sideload`). Damit gehen Updates über die alte Installation, aber jeder könnte eine APK mit gleicher Signatur bauen. Für eine private Sideload-App reicht das. Eigener Schlüssel: Repo-Secrets `ANDROID_KEYSTORE_BASE64` (`base64 -w0 meine.keystore`), `ANDROID_KEYSTORE_PASSWORD` (gleiches Passwort für Store und Schlüssel) und `ANDROID_KEY_ALIAS` setzen. Beim Wechsel muss die App einmal deinstalliert werden.
