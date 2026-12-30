// Startzeit am echten Programm: erster Start und wieder öffnen, mit Wartezeit je Anfrage wie im Mobilfunk.
import { expect, test } from 'playwright/test';
import { startTests } from '../../kit/start.mjs';

// Einmal messen reicht, die Größe des Fensters ändert am Start nichts.
test.skip(({ isMobile }) => !isMobile, 'nur einmal');

startTests(test, expect, {
  ready: (page) => page.locator('#main .today-main'),
  // Der erste Start ist weiter als im Kit: Stand vom 30.12.2026 waren 88 Anfragen.
  limits: { first: { ms: 3500, requests: 120, kb: 700 } },
});
