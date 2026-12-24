import { api, guard } from "./api.js";
import { h } from "./util.js";
import { openSheet } from "./ui.js";
import { cheerRow } from "./cheer.js";

export async function membersSheet(hb) {
  const [list, group] = await Promise.all([guard(() => api.get(`/api/habits/${hb.id}/members`)), api.get(`/api/habits/${hb.id}/group`).catch(() => null)]);
  if (!list) return;
  openSheet(`Gemeinsam: ${hb.title}`, [
    group && group.members > 1 ? h("div", { class: "group-streak" },
      h("span", { class: "num" }, String(group.streak)),
      h("span", { class: "meta-label" }, group.all_today ? "Tage in Folge, alle sind heute durch" : "Tage in Folge, alle zusammen")) : null,
    h("div", {}, list.map((m) => h("div", { class: "stack-sm member" },
      h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, m.me ? `${m.name} (du)` : m.name),
        h("span", { class: "meta-label" }, `${m.done_today ? "Heute erledigt" : "Heute offen"}, Serie ${m.streak}`),
        h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.round(m.strength * 100)}%` } }))),
      m.me ? null : cheerRow(hb, m)))),
    h("p", { class: "hint" }, "Geteilt werden nur Name, Serie, Stärke und ob das Habit heute erledigt ist. Anfeuern geht einmal pro Person und Tag. Die Gruppenserie zählt Tage, an denen alle erledigt haben."),
  ]);
}
