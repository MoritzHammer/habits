// Einstellungen: Kalender-Abos.
import { api, guard } from "./api.js";
import { h, fmtDate, clear, todayStr, addDays } from "./util.js";
import { haptics } from "./haptics.js";
import { toast, confirmSheet, openSheet } from "./ui.js";

export function subsBox() {
  // Kalender-Abos: nur auswerten, nicht anzeigen
  const subBox = h("div", { class: "stack-sm" });
  const paintSubs = async (data) => {
    const d = data || await api.get("/api/calendar-subs").catch(() => null);
    if (!d) { subBox.replaceChildren(h("p", { class: "hint" }, "Nicht verfügbar.")); return; }
    const MODES = [["auto", "Termine am Titel erkennen"], ["holiday", "Feiertagskalender: jeder Ganztagstermin ist ein Feiertag"], ["vacation", "Urlaubskalender: jeder Ganztagstermin ist Urlaub"]];
    const modeSel = h("select", { class: "input", id: "sub-mode", "aria-label": "Art des Kalenders" }, MODES.map(([v, l]) => h("option", { value: v }, l)));
    const add = async (urlValue, label) => {
      const r = await guard(() => api.post("/api/calendar-subs", { url: urlValue, label, mode: modeSel.value }));
      if (r) { haptics.success(); const s = r.subs[r.subs.length - 1]; toast(s?.error ? `Abo angelegt, aber: ${s.error}.` : "Kalender abonniert.", { kind: s?.error ? "error" : "ok" }); paintSubs(r); }
    };
    const manual = h("input", { class: "input", id: "sub-url", type: "url", placeholder: "https://… .ics oder Radicale-Kalender", autocomplete: "off", "aria-label": "Adresse des Kalenders" });
    const found = h("div", { class: "stack-sm" });
    const hw = h("input", { class: "input", id: "sub-hw", value: d.holiday_words, placeholder: d.default_holiday_words, "aria-label": "Suchwörter für Feiertage" });
    const vw = h("input", { class: "input", id: "sub-vw", value: d.vacation_words, placeholder: d.default_vacation_words, "aria-label": "Suchwörter für Urlaub" });
    subBox.replaceChildren(
      h("p", { class: "hint" }, "Abonnierte Kalender werden nur gelesen und nicht angezeigt. Aus den Terminen erkennt die App Feiertage und Urlaubstage am Titel. Urlaub pausiert alle Habits, ein Feiertag zählt als der Tagestyp, den du dafür gewählt hast. Eigene Tagestypen (zum Beispiel Homeoffice) erkennt sie an den Suchwörtern, die du unter Tagestypen einträgst."),
      d.subs.length ? h("div", {}, d.subs.map((sub) => h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, sub.label || sub.url.replace(/^https?:\/\//, "")),
        h("select", { class: "input input--sm", "aria-label": "Art des Kalenders", onchange: async (e) => { const r = await guard(() => api.put(`/api/calendar-subs/${sub.id}/mode`, { mode: e.target.value })); if (r) { toast("Gespeichert.", { kind: "ok" }); paintSubs(r); } } },
          MODES.map(([v, l]) => h("option", { value: v, selected: v === sub.mode }, l))),
        h("button", { type: "button", class: "btn btn--sm", title: "Abo entfernen", onclick: async () => {
          if (!(await guard(async () => { await api.del(`/api/calendar-subs/${sub.id}`); return true; }))) return;
          paintSubs();
          toast("Abo entfernt.", { actionLabel: "Rückgängig", onAction: async () => { await guard(() => api.post("/api/calendar-subs", { url: sub.url, label: sub.label })); paintSubs(); } });
        } }, "Entfernen"),
        h("span", { class: "meta-label" }, sub.error ? `Fehler: ${sub.error}` : sub.synced_at ? `${sub.holidays} ${sub.holidays === 1 ? "Feiertag" : "Feiertage"}, ${sub.vacation} ${sub.vacation === 1 ? "Urlaubstag" : "Urlaubstage"} erkannt` : "Wird abgeglichen"))))
        : h("p", { class: "hint" }, "Noch kein Kalender abonniert."),
      h("div", { class: "settings-actions" },
        h("button", { type: "button", class: "btn", onclick: async () => {
          const list = await guard(() => api.get("/api/calendar-subs/discover"));
          if (!list) return;
          const fresh = list.filter((c) => !d.subs.some((x) => x.url === c.url));
          found.replaceChildren(fresh.length ? fresh.map((c) => h("div", { class: "row row--between" }, h("span", { class: "panel-title" }, c.name),
            h("button", { type: "button", class: "btn btn--sm", title: `${c.name} abonnieren`, onclick: () => add(c.url, c.name) }, "Abonnieren")))
            : h("p", { class: "hint" }, "Keine weiteren Kalender auf dem Radicale-Konto gefunden."));
        } }, "Aus Radicale wählen"),
        d.subs.length ? h("button", { type: "button", class: "btn", onclick: async () => { const r = await guard(() => api.post("/api/calendar-subs/sync")); if (r) { toast("Kalender abgeglichen.", { kind: "ok" }); paintSubs(r); } } }, "Jetzt abgleichen") : null),
      found,
      h("div", { class: "field" }, h("label", { for: "sub-mode" }, "Art des Kalenders"), modeSel,
        h("p", { class: "hint" }, "Für einen eigenen Feiertagskalender, etwa eine öffentliche .ics-Adresse deines Bundeslands, wähle Feiertagskalender. Dann zählt jeder ganztägige Termin, egal wie er heißt. Welcher Tagestyp an Feiertagen gilt, stellst du unter Tagestypen ein.")),
      h("div", { class: "field" }, h("label", { for: "sub-url" }, "Oder Adresse eintragen"), manual),
      h("button", { type: "button", class: "btn btn--primary", onclick: () => { if (manual.value.trim()) add(manual.value.trim(), ""); else toast("Bitte eine Adresse eintragen."); } }, "Abonnieren"),
      h("details", { class: "stack-sm" }, h("summary", { class: "panel-title" }, "Suchwörter anpassen"),
        h("p", { class: "hint" }, "Kommagetrennt, Groß und Klein egal. Leer heißt Standardliste. Urlaub und Homeoffice zählen nur bei Terminen über ganze Tage."),
        h("div", { class: "field" }, h("label", { for: "sub-hw" }, "Feiertag"), hw),
        h("div", { class: "field" }, h("label", { for: "sub-vw" }, "Urlaub"), vw),
        h("button", { type: "button", class: "btn", onclick: async () => { const r = await guard(() => api.put("/api/calendar-subs/words", { holiday_words: hw.value, vacation_words: vw.value })); if (r) { toast("Gespeichert.", { kind: "ok" }); paintSubs(r); } } }, "Suchwörter speichern")));
  };
  paintSubs();

  return { subBox };
}
