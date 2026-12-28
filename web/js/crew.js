// Freundesgruppe: Foto-Feed, Monatswertung mit Strafe, Gruppe verwalten, Beweis-Habits einstellen.
import { api, guard } from "./api.js";
import { h, errorBox, clear, pageHead, plural, pct } from "./util.js";
import { toast, confirmSheet, openSheet } from "./ui.js";
import { seg } from "./settings-ui.js";

const TABS = [["feed", "Fotos"], ["wertung", "Wertung"], ["gruppe", "Gruppe"]];
const AI = { ok: ["KI: passt", "ai-ok"], doubtful: ["KI: unsicher", "ai-doubt"], no: ["KI: passt nicht", "ai-no"] };
const MONTH_NAMES = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

function monthLabel(m) {
  const [y, mo] = m.split("-").map(Number);
  return `${MONTH_NAMES[mo - 1]} ${y}`;
}

function lastMonths(n) {
  const out = [];
  const d = new Date();
  d.setDate(1);
  for (let i = 0; i < n; i++) {
    out.push(`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`);
    d.setMonth(d.getMonth() - 1);
  }
  return out;
}

export async function renderCrew(root, params = new URLSearchParams()) {
  const redo = () => renderCrew(root, params);
  const crews = await api.get("/api/crews").catch((e) => { errorBox(clear(root), e, redo); return null; });
  if (!crews) return;
  const tab = TABS.some(([id]) => id === params.get("t")) ? params.get("t") : "feed";
  const crew = crews.find((c) => String(c.id) === params.get("c")) || crews[0];
  const body = h("div", { class: "stack" });
  const head = [pageHead("Mehr", "Freundesgruppe")];
  if (crews.length > 1) head.push(seg(crews.map((c) => [String(c.id), c.name]), String(crew.id), (v) => { location.hash = `#/crew?c=${v}&t=${tab}`; }));
  if (crew) head.push(seg(TABS, tab, (v) => { location.hash = `#/crew?c=${crew.id}&t=${v}`; }));
  clear(root).append(...head, body);
  try {
    if (!crew) await emptyView(body, redo);
    else await ({ feed: feedTab, wertung: rankingTab, gruppe: groupTab }[tab])(body, crew, redo);
    await proofSettings(body, redo);
  } catch (e) {
    errorBox(body, e, redo);
  }
}

async function emptyView(body, redo) {
  body.append(h("section", { class: "panel stack-sm" },
    h("h2", { class: "panel-title" }, "Noch keine Gruppe"),
    h("p", { class: "hint" }, "Gründe eine Freundesgruppe oder tritt mit einem Code bei. Wer ein Beweis-Habit abhakt, lädt ein Foto hoch. Alle in der Gruppe sehen es. Am Monatsende zahlt, wer am wenigsten geschafft hat."),
    h("div", { class: "settings-actions" },
      h("button", { type: "button", class: "btn btn--primary", onclick: () => createSheet(redo) }, "Gruppe gründen"),
      h("button", { type: "button", class: "btn", onclick: () => joinSheet(redo) }, "Mit Code beitreten"))));
}

function createSheet(redo) {
  const name = h("input", { class: "input", id: "crew-name", maxLength: 40, placeholder: "z. B. Gym-Gang" });
  const penalty = h("input", { class: "input", id: "crew-penalty", maxLength: 120, placeholder: "z. B. Eine Runde Döner" });
  const keep = h("input", { class: "input", id: "crew-keep", type: "number", min: 1, max: 365, value: 30 });
  const close = openSheet("Gruppe gründen", [
    h("div", { class: "field" }, h("label", { for: "crew-name" }, "Name"), name),
    h("div", { class: "field" }, h("label", { for: "crew-penalty" }, "Strafe für den Schlechtesten im Monat"), penalty),
    h("div", { class: "field" }, h("label", { for: "crew-keep" }, "Fotos löschen nach (Tage)"), keep),
    h("div", { class: "sheet-actions" }, h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
      const r = await guard(() => api.post("/api/crews", { name: name.value, penalty: penalty.value, keep_days: Number(keep.value) || 30 }));
      if (r) { close(); location.hash = `#/crew?c=${r.id}`; redo(); }
    } }, "Gründen")),
  ]);
}

function joinSheet(redo) {
  const code = h("input", { class: "input", id: "crew-code", autocomplete: "off", spellcheck: false, placeholder: "Einladungscode" });
  const close = openSheet("Mit Code beitreten", [
    h("div", { class: "field" }, h("label", { for: "crew-code" }, "Code"), code),
    h("div", { class: "sheet-actions" }, h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
      const r = await guard(() => api.post("/api/crews/join", { code: code.value }));
      if (r) { close(); toast(`Du bist bei ${r.name} dabei`); location.hash = `#/crew?c=${r.id}`; redo(); }
    } }, "Beitreten")),
  ]);
}

// ---------------------------------------------------------------- Fotos

async function feedTab(body, crew, redo) {
  const feed = await api.get(`/api/crews/${crew.id}/feed`);
  if (!feed.length) {
    body.append(h("p", { class: "hint" }, "Noch keine Fotos. Schalte unten bei einem Habit den Beweis ein und hake es mit Foto ab."));
    return;
  }
  body.append(h("div", { class: "proof-feed" }, feed.map((p) => {
    const ai = p.ai ? AI[p.ai] : null;
    return h("article", { class: `proof-card${p.void ? " is-void" : ""}` },
      p.has_image
        ? h("img", { class: "proof-img", src: `/api/proofs/${p.id}/image`, loading: "lazy", alt: `Beweisfoto von ${p.name}: ${p.habit}` })
        : h("div", { class: "proof-img proof-gone" }, "Foto gelöscht"),
      h("div", { class: "proof-body" },
        h("span", { class: "panel-title" }, `${p.mine ? "Du" : p.name}: ${p.icon ? `${p.icon} ` : ""}${p.habit}`),
        h("span", { class: "meta-label" }, p.day),
        ai ? h("span", { class: `proof-ai ${ai[1]}`, title: p.ai_note || "" }, p.ai_note ? `${ai[0]}, ${p.ai_note}` : ai[0]) : null,
        p.void ? h("span", { class: "proof-ai ai-no" }, "Zählt nicht: die Gruppe zweifelt") : p.flags ? h("span", { class: "meta-label" }, plural(p.flags, "Zweifel", "Zweifel")) : null,
        p.mine ? null : h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
          if (await guard(async () => { await api.put(`/api/proofs/${p.id}/flag`, { flag: !p.flagged }); return true; })) redo();
        } }, p.flagged ? "Zweifel zurücknehmen" : "Zweifeln")));
  })));
}

// ---------------------------------------------------------------- Wertung

async function rankingTab(body, crew, redo) {
  const months = lastMonths(6);
  let month = months[0];
  const box = h("div", { class: "stack" });
  const pick = h("select", { class: "input", "aria-label": "Monat", onchange: () => { month = pick.value; paint(); } }, months.map((m) => h("option", { value: m }, monthLabel(m))));
  body.append(pick, box);
  async function paint() {
    const r = await guard(() => api.get(`/api/crews/${crew.id}/ranking?month=${month}`));
    if (!r) return;
    const losers = r.scores.filter((x) => r.losers.includes(x.username));
    box.replaceChildren(
      !r.scores.length
        ? h("p", { class: "hint" }, "Noch keine Wertung. Gewertet werden Habits mit Beweis-Modus, fällig seit Monatsbeginn.")
        : h("div", { class: "member-list" }, r.scores.map((x, i) => h("div", { class: "member-row" },
          h("div", { class: "stat-row" },
            h("span", { class: "panel-title" }, `${i + 1}. ${x.name}${x.me ? " (du)" : ""}`),
            h("span", { class: "meta-label" }, `${pct(x.rate)}, ${Math.round(x.done * 10) / 10} von ${Math.round(x.expected * 10) / 10} erledigt${x.voided ? `, ${x.voided} abgelehnt` : ""}`),
            h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.round(x.rate * 100)}%` } })))))),
      losers.length
        ? h("div", { class: "alert-box", role: "status" },
          h("p", { class: "panel-title" }, `${r.final ? "Schuldet" : "Liegt hinten und würde schulden"}: ${losers.map((x) => x.name).join(", ")}`),
          r.penalty ? h("p", { class: "hint" }, r.penalty) : h("p", { class: "hint" }, "Der Gründer hat noch keine Strafe festgelegt."),
          r.final && r.owner ? h("div", { class: "settings-actions" }, losers.map((x) => {
            const paid = r.paid.includes(x.username);
            return h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
              if (await guard(async () => { await api.put(`/api/crews/${crew.id}/paid/${month}`, { username: x.username, paid: !paid }); return true; })) paint();
            } }, paid ? `${x.name}: bezahlt (zurücknehmen)` : `${x.name} hat bezahlt`);
          })) : r.final ? h("p", { class: "meta-label" }, r.paid.length ? `Bezahlt: ${r.paid.join(", ")}` : "Noch nicht bezahlt.") : null)
        : null,
      h("p", { class: "hint" }, "Quote = erledigt gegen fällig bei Habits mit Beweis-Modus. So zählen unterschiedlich viele Habits fair. Fotos, an denen mehr als die Hälfte der anderen zweifelt, zählen nicht."));
  }
  await paint();
}

// ---------------------------------------------------------------- Gruppe

async function groupTab(body, crew, redo) {
  const name = h("input", { class: "input", id: "g-name", value: crew.name, maxLength: 40, disabled: !crew.owner });
  const penalty = h("input", { class: "input", id: "g-penalty", value: crew.penalty, maxLength: 120, disabled: !crew.owner });
  const keep = h("input", { class: "input", id: "g-keep", type: "number", min: 1, max: 365, value: crew.keep_days, disabled: !crew.owner });
  body.append(h("section", { class: "panel stack-sm" },
    h("h2", { class: "panel-title" }, crew.name),
    h("p", { class: "hint" }, `${plural(crew.members, "Mitglied", "Mitglieder")}. Einladungscode: ${crew.code}`),
    h("div", { class: "field" }, h("label", { for: "g-name" }, "Name"), name),
    h("div", { class: "field" }, h("label", { for: "g-penalty" }, "Strafe für den Schlechtesten im Monat"), penalty),
    h("div", { class: "field" }, h("label", { for: "g-keep" }, "Fotos löschen nach (Tage)"), keep),
    h("div", { class: "settings-actions" },
      crew.owner ? h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        if (await guard(() => api.put(`/api/crews/${crew.id}`, { name: name.value, penalty: penalty.value, keep_days: Number(keep.value) || 30 }))) { toast("Gespeichert"); redo(); }
      } }, "Speichern") : null,
      h("button", { type: "button", class: "btn", onclick: async () => {
        try { await navigator.clipboard.writeText(crew.code); toast("Code kopiert"); } catch { toast(`Code: ${crew.code}`); }
      } }, "Code kopieren"),
      h("button", { type: "button", class: "btn btn--danger", onclick: () => confirmSheet(crew.owner ? "Gruppe auflösen?" : "Gruppe verlassen?",
        crew.owner ? "Alle Mitglieder verlieren die Gruppe und ihren Foto-Feed." : "Du siehst die Fotos der anderen nicht mehr.", crew.owner ? "Auflösen" : "Verlassen", async () => {
          if (await guard(async () => { await api.del(`/api/crews/${crew.id}`); return true; })) { location.hash = "#/crew"; redo(); }
        }) }, crew.owner ? "Gruppe auflösen" : "Gruppe verlassen")),
    h("p", { class: "hint" }, "Neue Gruppe oder Beitritt mit Code:"),
    h("div", { class: "settings-actions" },
      h("button", { type: "button", class: "btn", onclick: () => createSheet(redo) }, "Weitere Gruppe gründen"),
      h("button", { type: "button", class: "btn", onclick: () => joinSheet(redo) }, "Mit Code beitreten"))));
}

// ---------------------------------------------------------------- Beweis-Habits

async function proofSettings(body, redo) {
  const s = await api.get("/api/proofs/settings");
  const opts = [["off", "Aus"], ["photo", "Foto"]];
  if (s.ai) opts.push(["photo_ai", "Foto + KI"]);
  body.append(h("section", { class: "panel stack-sm" },
    h("h2", { class: "panel-title" }, "Beweis-Habits"),
    h("p", { class: "hint" }, `Bei diesen Habits gehört ein Foto zum Abhaken. Nur sie zählen in der Wertung.${s.ai ? " Bei „Foto + KI“ geht das Foto zur Einschätzung an die Anthropic API." : ""}`),
    s.habits.length ? s.habits.map((x) => h("div", { class: "stat-row" },
      h("span", { class: "panel-title" }, `${x.icon ? `${x.icon} ` : ""}${x.title}`),
      seg(opts, x.mode, async (v) => { if (await guard(async () => { await api.put(`/api/habits/${x.id}/proof-mode`, { mode: v }); return true; })) toast("Gespeichert"); }))) : h("p", { class: "hint" }, "Lege zuerst ein Habit an.")));
}
