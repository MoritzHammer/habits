import { api } from "./api.js";
import { h } from "./util.js";
import { haptics } from "./haptics.js";
import { toast } from "./ui.js";

let achievementsAt = 0;
/** Zeigt neu freigeschaltete Erfolge genau einmal an. */
export async function checkAchievements() {
  if (Date.now() - achievementsAt < 2500) return;
  achievementsAt = Date.now();
  try {
    const res = await api.get("/api/achievements");
    const fresh = res.badges.filter((b) => b.new);
    if (!fresh.length) return;
    await api.post("/api/achievements/seen");
    haptics.streak();
    fresh.forEach((b, i) => setTimeout(() => toast(`Erfolg: ${b.title}`, { kind: "ok", duration: 4500 }), i * 900));
  } catch { /* nicht kritisch */ }
}

const CHEER_TEXT = { fire: "feuert dich an", clap: "klatscht für dich", muscle: "sagt: weiter so", nudge: "erinnert dich" };
const CHEER_SYM = { fire: "🔥", clap: "👏", muscle: "💪", nudge: "👋" };
let cheersAt = 0;
/** Zeigt neues Anfeuern aus der Gruppe genau einmal an. */
export async function checkCheers() {
  if (Date.now() - cheersAt < 2500) return;
  cheersAt = Date.now();
  try {
    const list = await api.get("/api/cheers");
    if (!list.length) return;
    await api.post("/api/cheers/seen");
    haptics.streak();
    list.slice(0, 4).forEach((c, i) => setTimeout(() => toast(`${CHEER_SYM[c.kind] || "🔥"} ${c.from} ${CHEER_TEXT[c.kind] || "feuert dich an"}${c.habit ? `: ${c.habit}` : ""}`, { duration: 4500 }), i * 900));
  } catch { /* nicht kritisch */ }
}

/** Zusammenhänge: Habits mit dem größten Unterschied bei Stimmung oder Energie (mindestens je drei Tage mit und ohne). */
export function insightsCard(m) {
  const f = (v) => String(Math.round(v * 10) / 10).replace(".", ",");
  const top = (m?.habits || []).map((x) => ({ ...x, diff: x.with - x.without })).filter((x) => Math.abs(x.diff) >= 0.2)
    .sort((a, b) => Math.abs(b.diff) - Math.abs(a.diff)).slice(0, 3);
  if (!top.length) return null;
  return h("div", { class: "panel today-insights stack-sm" },
    h("h3", { class: "shelf-title" }, "Zusammenhänge"),
    ...top.map((x) => h("div", { class: "stat-row" },
      h("span", { class: "panel-title" }, `${x.icon ? `${x.icon} ` : ""}${x.title}`),
      h("span", { class: "meta-label" }, `${x.metric === "mood" ? "Stimmung" : "Energie"} Ø ${f(x.with)} mit, ${f(x.without)} ohne (${x.diff >= 0 ? "+" : ""}${f(x.diff)})`))),
    h("a", { class: "btn btn--outline btn--sm", href: "#/stats" }, "Mehr in der Statistik"));
}
