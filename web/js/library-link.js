// Verknüpfung mit der Bibliothek: gelesene Seiten haken Habits ab (Einstellungen, Daten und Automationen).
import { api, guard } from "./api.js";
import { h } from "./util.js";
import { toast, confirmSheet } from "./ui.js";
import { haptics } from "./haptics.js";

export function libraryPanel() {
  const box = h("div", { class: "stack-sm" });
  const paint = async (data) => {
    const d = data || await api.get("/api/library").catch(() => null);
    if (!d) { box.replaceChildren(h("p", { class: "hint" }, "Nicht verfügbar.")); return; }
    const url = h("input", { class: "input", id: "lib-url", type: "url", value: d.base_url || "", placeholder: "https://library.example.org", autocomplete: "off", "aria-label": "Adresse der Bibliothek" });
    const key = h("input", { class: "input", id: "lib-key", type: "password", placeholder: d.linked ? "Gespeichert, leer lassen zum Behalten" : "wgt_...", autocomplete: "off", "aria-label": "Widget-Schlüssel der Bibliothek" });
    const save = async () => {
      const r = await guard(() => api.put("/api/library", { base_url: url.value, widget_key: key.value }));
      if (!r) return;
      haptics.success();
      toast(r.error ? `Gespeichert, aber: ${r.error}` : "Mit der Bibliothek verbunden.", { kind: r.error ? "error" : "ok" });
      paint(r);
    };
    const parts = [
      h("p", { class: "hint" }, "Die App liest nur, wie viele Seiten du in der Bibliothek heute gelesen hast, und hakt damit ausgewählte Habits ab. Dafür brauchst du dort den Widget-Schlüssel (in der Bibliothek unter Einstellungen, Widgets). Er wird verschlüsselt gespeichert und nur an diese Adresse geschickt. Der Abgleich läuft alle fünf Minuten."),
      h("div", { class: "field" }, h("label", { for: "lib-url" }, "Adresse"), url),
      h("div", { class: "field" }, h("label", { for: "lib-key" }, "Widget-Schlüssel"), key),
      h("div", { class: "sheet-actions", style: { "margin-top": "0" } },
        h("button", { type: "button", class: "btn btn--primary", onclick: save }, d.linked ? "Speichern" : "Verknüpfen"),
        d.linked ? h("button", { type: "button", class: "btn", onclick: async () => { const r = await guard(() => api.post("/api/library/sync")); if (r) { toast(r.error ? `Fehler: ${r.error}` : "Abgeglichen.", { kind: r.error ? "error" : "ok" }); paint(r); } } }, "Jetzt abgleichen") : null,
        d.linked ? h("button", { type: "button", class: "btn btn--danger", onclick: () => confirmSheet("Verknüpfung trennen?", "Die Habits bleiben, werden aber nicht mehr aus der Bibliothek abgehakt.", "Trennen", async () => { await guard(() => api.del("/api/library")); toast("Getrennt.", { kind: "ok" }); paint(); }) }, "Trennen") : null),
    ];
    if (d.linked) {
      parts.splice(1, 0, h("p", { class: `hint${d.error ? " is-error" : ""}`, role: "status" },
        d.error ? `Fehler: ${d.error}` : d.synced_at ? `Verbunden. Heute gelesen: ${d.pages_today} ${d.pages_today === 1 ? "Seite" : "Seiten"}${d.book ? `, aktuelles Buch: ${d.book}` : ""}.` : "Wird abgeglichen."));
      parts.push(habitList(d, paint));
    }
    box.replaceChildren(...parts);
  };
  paint();
  return box;
}

function habitList(d, repaint) {
  const wrap = h("div", { class: "stack-sm" }, h("span", { class: "label" }, "Diese Habits abhaken"));
  api.get("/api/habits").then((list) => {
    const on = new Map(d.habits.map((x) => [x.habit_id, x.min_pages]));
    const rows = list.filter((x) => !x.archived).map((x) => {
      const min = h("input", { class: "input input--sm", type: "number", min: "1", max: "1000", value: String(on.get(x.id) || 1), "aria-label": `Mindestens Seiten für ${x.title}`, disabled: !on.has(x.id) });
      const send = async (enabled) => { const r = await guard(() => api.put("/api/library/habit", { habit_id: x.id, enabled, min_pages: Number(min.value) || 1 })); if (r) { d.habits = r.habits; on.clear(); r.habits.forEach((y) => on.set(y.habit_id, y.min_pages)); } return r; };
      const sw = h("input", { type: "checkbox", role: "switch", checked: on.has(x.id), "aria-label": `${x.title} aus der Bibliothek abhaken`, onchange: async () => { const r = await send(sw.checked); if (!r) sw.checked = !sw.checked; min.disabled = !sw.checked; } });
      min.addEventListener("change", () => { if (sw.checked) send(true); });
      return h("div", { class: "row row--between" },
        h("label", { class: "switch" }, h("span", {}, h("span", { class: "panel-title" }, `${x.icon ? x.icon + " " : ""}${x.title}`), h("br"),
          h("span", { class: "meta-label" }, x.kind === "count" ? "Zahl: bekommt die gelesenen Seiten als Wert" : "Ja/Nein: erledigt ab so vielen Seiten")), sw),
        x.kind === "count" ? null : min);
    });
    wrap.append(...(rows.length ? rows : [h("p", { class: "hint" }, "Lege zuerst ein Habit an, zum Beispiel \"Lesen\".")]),
      h("p", { class: "hint" }, "Es wird nie etwas zurückgenommen: Hast du ein Habit von Hand abgehakt oder übersprungen, bleibt es so."));
  }).catch(() => wrap.append(h("p", { class: "hint" }, "Habits nicht verfügbar.")));
  return wrap;
}
