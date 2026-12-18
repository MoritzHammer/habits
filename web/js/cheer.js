// Anfeuern in Gruppen: gemeinsam genutzt von Heute (Sheet) und dem Gruppen-Tab.
import { api, guard } from "./api.js";
import { h } from "./util.js";
import { haptics } from "./haptics.js";
import { toast } from "./ui.js";

const KINDS = [["fire", "🔥", "Anfeuern"], ["clap", "👏", "Applaus"], ["muscle", "💪", "Weiter so"], ["nudge", "👋", "Erinnern"]];

/** Knopfreihe für eine Person: Erledigte bekommen Applaus, Offene eine Erinnerung. */
export function cheerRow(hb, m) {
  const row = h("div", { class: "cheer-row", role: "group", "aria-label": `${m.name} anfeuern` });
  KINDS.filter(([k]) => (m.done_today ? k !== "nudge" : k !== "clap")).forEach(([k, sym, label]) => {
    row.append(h("button", { type: "button", class: "cheer-btn", title: `${label}: ${m.name}`, "aria-label": `${label}: ${m.name}`, disabled: m.cheered, onclick: async () => {
      const ok = await guard(async () => { await api.post(`/api/habits/${hb.id}/cheer`, { to: m.username, kind: k }); return true; });
      if (ok) { haptics.success(); toast(`${sym} ${m.name} wurde benachrichtigt`); row.querySelectorAll("button").forEach((b) => { b.disabled = true; }); }
    } }, sym));
  });
  return row;
}
