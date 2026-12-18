# DESIGN.md: Habits

Gleiche Designsprache wie die Bibliothek ([DESIGN.md dort](https://github.com/MoritzHammer/library/blob/main/DESIGN.md)): Bauhaus / Swiss-Grid, Papier `#F5F2EC` und Graphit `#101113`, Primärfarben Rot, Blau, Gelb plus Grün für "erledigt", Hairlines statt Karten, Radien 2 und 4 px, lokal gehostete Schriften (`Big Shoulders Display`, `Instrument Sans`).

## Regeln (Handy zuerst, Maßstab 390 x 844)

- **Eine Aufgabe pro Bildschirm.** Heute: Ring, ein gefüllter Hauptknopf ("Alle erledigt"), Liste. Nichts darunter ist nötig, um schnell fertig zu werden.
- **Navigation:** vier feste Ziele (Heute, Statistik, Habits, Mehr), unten mit Glas-Effekt, am Desktop oben.
- **Großbuchstaben** nur in `.section-title`, `.shelf-title`, `.modal-title` und im Logo.
- **Farbe bedeutet Habit:** jedes Habit hat eine der fünf Farben, Abhaken füllt das Feld in dieser Farbe. Grün ist Fortschritt, Gelb die Belohnung (voller Ring, Meilenstein).
- **Logo:** 3x3-Raster, drei Felder in Gelb, Rot, Blau sind "abgehakt", der Rest blass.

## Belohnung

| Moment | Haptik | Animation |
| --- | --- | --- |
| Abhaken | kurzer Impuls | Feld füllt sich, Haken zeichnet sich, Funkenkranz, Zeile blitzt |
| Alle erledigt (Knopf) | Impuls je Habit | Haken laufen gestaffelt durch |
| Alles des Tages erledigt | Dreifach-Muster | Konfetti aus Quadraten, Kreisen, Dreiecken, goldener Ring |
| Serien-Meilenstein (3, 7, 14, 30 ...) | Doppel-Impuls | Flamme hüpft, goldener Hinweis |
| Langer Druck (460 ms) | mittlerer Impuls | Menü fährt als Sheet ein |

Alle Animationen entfallen bei `prefers-reduced-motion` oder wenn sie unter Mehr abgeschaltet sind. Haptik hat einen eigenen Schalter.

## Fortschritt und Heatmap

Fünf Stufen (leer, 1 bis 4) in Grün, relativ zum besten Tag des Jahres. Heute ist rot umrandet. Gleiche Darstellung in App und Widget (`web/widget/render.js`).
