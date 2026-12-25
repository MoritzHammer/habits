// Anmeldung: Authelia führt die Anmeldung durch, die App zeigt Nutzer, Abmelden und klare Fehlerseiten.
import { h, clear } from "./util.js";
import { toast } from "./ui.js";
import { clearDataCache } from "./api.js";

/** Meldet ab: Logout-Adresse von Authelia mit Rücksprung auf die App. */
export async function performLogout(me) {
  if (me?.auth_mode === "demo") {
    toast("In der Demo gibt es keine Anmeldung.");
    return;
  }
  if (me?.auth_mode === "none") {
    toast("Im lokalen Modus (AUTH_MODE=none) gibt es keine Anmeldung.");
    return;
  }
  const rd = encodeURIComponent(`${location.origin}/`);
  let target = me?.logout_url || "";
  if (target) {
    if (!/[?&]rd=/.test(target)) target += `${target.includes("?") ? "&" : "?"}rd=${rd}`;
  } else {
    // Auth-Host aus dem Domainnamen ableiten (habits.example.com -> auth.example.com).
    const host = location.hostname;
    const parts = host.split(".");
    const isIp = /^\d{1,3}(\.\d{1,3}){3}$/.test(host);
    target = !isIp && parts.length >= 3
      ? `${location.protocol}//auth.${parts.slice(1).join(".")}/logout?rd=${rd}`
      : `/authelia/logout?rd=${rd}`;
  }
  sessionStorage.removeItem("habits.reauth");
  await clearDataCache();
  location.assign(target);
}

/** Neu anmelden: Seite neu laden, der Proxy leitet dann zu Authelia. */
export async function relogin() {
  sessionStorage.removeItem("habits.reauth");
  await clearDataCache();
  location.assign("/");
}

/** Name oben rechts, führt zu Mehr (Konto). */
export function mountUserPill(me) {
  const pill = document.getElementById("user-pill");
  if (!pill) return;
  const name = me.display_name || me.username || "";
  pill.replaceChildren(
    h("span", { class: "user-initial", "aria-hidden": "true" }, (name.trim()[0] || "?").toUpperCase()),
    h("span", { class: "user-name" }, name));
  pill.setAttribute("aria-label", `Angemeldet als ${name}, Konto öffnen`);
  pill.hidden = false;
}

/** Banner, wenn die Sitzung während der Nutzung abläuft. */
export function initSessionBanner() {
  const banner = document.getElementById("session-banner");
  document.getElementById("session-relogin")?.addEventListener("click", relogin);
  window.addEventListener("habits:unauthorized", () => {
    if (banner) banner.hidden = false;
    else toast("Sitzung abgelaufen. Bitte neu anmelden.");
  });
}

/** Ganzseitige Meldung beim Start, wenn der Zugang nicht klappt (401, 403). */
export function showAccessProblem(root, err) {
  const denied = err.status === 403;
  clear(root).append(h("div", { class: "access-card", role: "alert" },
    h("h1", { class: "section-title" }, denied ? "Kein Zugriff" : "Bitte anmelden"),
    h("p", {}, denied
      ? "Der Server hat die Anfrage abgelehnt. Die Habit-App nimmt Anmeldungen nur von deinem Reverse Proxy (Authelia) an."
      : "Die Sitzung fehlt oder ist abgelaufen."),
    h("p", { class: "hint" }, `Antwort des Servers: ${err.message}`),
    denied ? h("ul", { class: "hint access-tips" },
      h("li", {}, "Ruf die App über die Adresse hinter Authelia auf, nicht direkt über Port oder IP."),
      h("li", {}, "Betreiber: TRUSTED_PROXIES muss die Adresse des Proxys enthalten. Sie steht in den Logs des Containers (\"request from untrusted address rejected\")."),
      h("li", {}, "Der Proxy muss die Header Remote-User und Remote-Name setzen.")) : null,
    h("div", { class: "sheet-actions" },
      h("button", { type: "button", class: "btn btn--primary", onclick: relogin }, denied ? "Erneut versuchen" : "Neu anmelden"))));
}

/** Demo-Hinweis oben: Beispieldaten, Lebensdauer, Neustart und Weg zur Projektseite. */
export function mountDemoBanner(me) {
  if (!me?.demo) return;
  const hours = me.demo_ttl_hours || 6;
  const reset = h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
    await fetch("/api/demo/reset", { method: "POST" }).catch(() => {}); // kit-ok: Antwort ist 204 ohne Inhalt
    await clearDataCache();
    location.assign("/");
  } }, "Neu starten");
  const home = me.demo_home_url ? h("a", { class: "btn btn--sm", href: me.demo_home_url }, "Zum Projekt") : null;
  const bar = h("div", { class: "session-banner demo-banner", role: "note" },
    h("div", { class: "wrap session-banner-inner" },
      h("span", {}, `Demo mit Beispieldaten. Nichts davon ist echt, alles wird nach ${hours} Stunden gelöscht.`),
      h("span", { class: "demo-actions" }, reset, home)));
  const anchor = document.getElementById("offline-banner");
  anchor?.before(bar);
}
