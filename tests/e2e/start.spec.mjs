// Startzeit am echten Programm: erster Start und wieder öffnen, mit Wartezeit je Anfrage wie im Mobilfunk.
import { expect, test } from 'playwright/test';
import { startTests } from './start.mjs';

// Einmal messen reicht, die Größe des Fensters ändert am Start nichts.
test.skip(({ isMobile }) => !isMobile, 'nur einmal');

startTests(test, expect, {
  ready: (page) => page.locator('#main .today-main'),
  // Weiter als im Kit: Stand vom 30.12.2026 waren 88 und 64 Anfragen. Enger stellen, sobald der Start die Dateien aus dem Speicher nimmt.
  limits: { first: { ms: 3500, requests: 120, kb: 700 }, again: { ms: 3500 } },
});
