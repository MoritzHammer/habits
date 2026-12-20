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
    const creds = [
      h("div", { class: "field" }, h("label", { for: "lib-url" }, "Adresse"), url),
      h("div", { class: "field" }, h("label", { for: "lib-key" }, "Widget-Schlüssel"), key),
      h("div", { class: "settings-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: save }, d.linked ? "Speichern" : "Verknüpfen"),
        d.linked ? h("button", { type: "button", class: "btn", onclick: async () => { const r = await guard(() => api.post("/api/library/sync")); if (r) { toast(r.error ? `Fehler: ${r.error}` : "Abgeglichen.", { kind: r.error ? "error" : "ok" }); paint(r); } } }, "Jetzt abgleichen") : null,
        d.linked ? h("button", { type: "button", class: "btn btn--danger", onclick: () => confirmSheet("Verknüpfung trennen?", "Die Habits bleiben, werden aber nicht mehr aus der Bibliothek abgehakt.", "Trennen", async () => { await guard(() => api.del("/api/library")); toast("Getrennt.", { kind: "ok" }); paint(); }) }, "Trennen") : null),
    ];
    const parts = [
      h("p", { class: "hint" }, "Liest nur gelesene Seiten aus der Bibliothek und hakt zugeordnete Habits alle fünf Minuten ab (Widget-Schlüssel aus der Bibliothek, verschlüsselt gespeichert)."),
    ];
    if (d.linked) {
      parts.push(
        h("p", { class: `hint${d.error ? " is-error" : ""}`, role: "status" },
          d.error ? `Fehler: ${d.error}` : d.synced_at ? `Verbunden. Heute gelesen: ${d.pages_today} ${d.pages_today === 1 ? "Seite" : "Seiten"}${d.book ? `, aktuelles Buch: ${d.book}` : ""}.` : "Wird abgeglichen."),
        habitList(d, () => paint()),
        h("details", { class: "archive" }, h("summary", { class: "meta-label" }, "Zugangsdaten und Abgleich"), h("div", { class: "stack-sm" }, ...creds)),
      );
    } else {
      parts.push(...creds);
    }
    box.replaceChildren(...parts);
  };
  paint();
  return box;
}

function habitList(d, repaint) {
  const wrap = h("div", { class: "stack-sm" });
  api.get("/api/habits").then((list) => {
    const active = list.filter((x) => !x.archived);
    const byId = new Map(active.map((x) => [x.id, x]));
    const linked = new Set(d.habits.map((x) => x.habit_id));
    const available = active.filter((x) => !linked.has(x.id));

    wrap.append(
      d.habits.length ? h("div", {}, d.habits.map((m) => {
        const hb = byId.get(m.habit_id);
        const title = hb ? `${hb.icon ? `${hb.icon} ` : ""}${hb.title}` : `Habit #${m.habit_id}`;
        const desc = hb?.kind === "count" ? "übernimmt gelesene Seiten" : `ab ${m.min_pages} ${m.min_pages === 1 ? "Seite" : "Seiten"}`;
        return h("div", { class: "stat-row" },
          h("span", { class: "panel-title" }, title),
          h("span", { class: "meta-label" }, desc),
          h("button", { type: "button", class: "btn btn--outline btn--sm", onclick: async () => {
            if (await guard(() => api.put("/api/library/habit", { habit_id: m.habit_id, enabled: false, min_pages: m.min_pages }))) {
              toast("Zuordnung entfernt");
              repaint();
            }
          } }, "Entfernen"));
      })) : h("p", { class: "hint" }, "Noch kein Habit verknüpft."),
    );

    if (available.length) {
      const sel = h("select", { class: "input", id: "lib-habit", "aria-label": "Habit auswählen" },
        ...available.map((x) => h("option", { value: String(x.id) }, x.title)));
      const min = h("input", { class: "input", id: "lib-min", type: "number", min: "1", max: "1000", value: "1", placeholder: "Mindestens Seiten", "aria-label": "Mindestens Seiten" });
      const minField = h("div", { class: "field" }, h("label", { for: "lib-min" }, "Mindestens Seiten"), min);
      const syncKind = () => {
        const hb = byId.get(Number(sel.value));
        minField.hidden = hb?.kind === "count";
      };
      sel.addEventListener("change", syncKind);
      syncKind();
      wrap.append(
        h("div", { class: "field" }, h("label", { for: "lib-habit" }, "Habit"), sel),
        minField,
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          const r = await guard(() => api.put("/api/library/habit", { habit_id: Number(sel.value), enabled: true, min_pages: Number(min.value) || 1 }));
          if (r) { haptics.success(); toast("Zuordnung gespeichert"); repaint(); }
        } }, "Zuordnen"),
      );
    } else if (!active.length) {
      wrap.append(h("p", { class: "hint" }, "Lege zuerst ein Habit an, zum Beispiel \"Lesen\"."));
    }
  }).catch(() => wrap.append(h("p", { class: "hint" }, "Habits nicht verfügbar.")));
  return wrap;
}
