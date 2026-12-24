// Umschalter: <div class="seg-group"> mit Knöpfen data-theme="day|night|system".
const KEY = 'mh_theme';
const dark = matchMedia('(prefers-color-scheme: dark)');

export function getTheme() {
  try { return localStorage.getItem(KEY) || 'system'; } catch { return 'system'; }
}

function paint(choice) {
  const night = choice === 'system' ? dark.matches : choice === 'night';
  const root = document.documentElement;
  root.classList.toggle('is-night', night);
  const paper = getComputedStyle(root).getPropertyValue('--paper').trim();
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', paper);
  syncThemeButtons(choice);
}

export function syncThemeButtons(choice = getTheme()) {
  for (const btn of document.querySelectorAll('button[data-theme]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.theme === choice));
  }
}

export function setTheme(choice) {
  try {
    if (choice === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, choice);
  } catch { /* gilt dann nur bis zum Neuladen */ }
  paint(choice);
}

export function initTheme() {
  paint(getTheme());
  dark.addEventListener('change', () => { if (getTheme() === 'system') paint('system'); });
  document.addEventListener('click', (e) => {
    const btn = e.target instanceof Element ? e.target.closest('button[data-theme]') : null;
    if (btn) setTheme(btn.dataset.theme);
  });
}
