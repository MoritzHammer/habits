// Gruppen-Tab: alle gemeinsamen Habits mit Gruppenserie, Mitgliedern und Anfeuern.
import { api, guard } from "./api.js";
import { h, errorBox, clear, colorVar, plural, rhythmLabel } from "./util.js";
import { openSheet, toast, confirmSheet } from "./ui.js";
import { cheerRow } from "./cheer.js";
import { joinSheet } from "./habits.js";
import { openEditor } from "./habit-editor.js";

async function copy(code) {
  try {
    await navigator.clipboard.writeText(code);
    toast("Code kopiert");
  } catch {
    toast(`Code: ${code}`);
  }
}

function startSheet(habits, done) {
  const free = habits.filter((x) => !x.archived && !x.share_code);
  const pick = h("select", { class: "input", id: "group-habit", "aria-label": "Habit" }, free.map((x) => h("option", { value: String(x.id) }, `${x.icon ? `${x.icon} ` : ""}${x.title}`)));
  const close = openSheet("Gruppe starten", [
    free.length
      ? h("div", { class: "field" }, h("label", { for: "group-habit" }, "Welches Habit teilst du?"), pick)
      : h("p", { class: "hint" }, "Du hast noch kein Habit, das du teilen kannst. Lege zuerst eines an."),
    h("p", { class: "hint" }, "Du bekommst einen Einladungscode. Wer ihn eingibt, bekommt eine eigene Kopie. Gesehen werden nur Name, Serie, Stärke und ob heute erledigt ist."),
    h("div", { class: "sheet-actions" },
      free.length ? h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        const r = await guard(() => api.post(`/api/habits/${pick.value}/share`));
        if (r) { close(); toast("Gruppe gestartet"); done(); }
      } }, "Gruppe starten") : null,
      h("button", { type: "button", class: "btn", onclick: () => { close(); openEditor(null, { onSaved: done }); } }, "Neues Habit anlegen")),
  ]);
}

const pctText = (x) => `${Math.round((x || 0) * 100)} %`;

/** Verwaltung für den Ersteller: Übersicht, Mitglieder entfernen, Code erneuern. */
async function manageSheet(hb, reload) {
  const d = await guard(() => api.get(`/api/habits/${hb.id}/manage`));
  if (!d) return;
  const body = h("div", { class: "stack-sm" });
  const paint = (data) => {
    const sm = data.summary;
    const goal = data.goal;
    const goalText = goal.kind === "count" ? `Ziel: ${goal.target} ${goal.unit || ""} pro Tag`.trim() : `${rhythmLabel({ freq: goal.freq, per_week: goal.per_week, weekdays: hb.weekdays })}`;
    body.replaceChildren(
      h("div", { class: "kpis" },
        h("div", { class: "kpi" }, h("span", { class: "num" }, `${sm.members}/${sm.max_members}`), h("span", { class: "meta-label" }, "Mitglieder")),
        h("div", { class: "kpi" }, h("span", { class: "num" }, `${sm.done_today}`), h("span", { class: "meta-label" }, "Heute erledigt")),
        h("div", { class: "kpi" }, h("span", { class: "num" }, pctText(sm.avg_rate30)), h("span", { class: "meta-label" }, "Quote 30 Tage")),
        h("div", { class: "kpi" }, h("span", { class: "num" }, String(sm.total)), h("span", { class: "meta-label" }, "Erledigt gesamt"))),
      h("p", { class: "hint" }, goalText),
      h("div", { class: "member-list" }, data.members.map((m) => h("div", { class: "member-row" },
        h("div", { class: "stat-row" },
          h("span", { class: "panel-title" }, `${m.name}${m.me ? " (du)" : ""}${m.owner ? ", Ersteller" : ""}`),
          h("span", { class: "meta-label" }, `Dabei seit ${m.joined}, ${m.total} mal erledigt${m.last_done ? `, zuletzt ${m.last_done}` : ""}`),
          h("span", { class: "meta-label" }, `Serie ${m.streak} (Bestwert ${m.best}), Quote 30 Tage ${pctText(m.rate30)}, ${m.done_today ? "heute erledigt" : "heute offen"}`),
          h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.round(m.strength * 100)}%` } }))),
        m.me ? null : h("button", { type: "button", class: "btn btn--sm btn--danger", "aria-label": `${m.name} entfernen`, onclick: () => confirmSheet(`${m.name} entfernen?`, "Die Person behält ihr eigenes Habit mit allen Einträgen, ist aber nicht mehr in der Gruppe und sieht eure Serie nicht mehr.", "Entfernen", async () => {
          if (await guard(async () => { await api.del(`/api/habits/${hb.id}/members/${encodeURIComponent(m.username)}`); return true; })) {
            toast(`${m.name} entfernt`, { kind: "ok" });
            const fresh = await guard(() => api.get(`/api/habits/${hb.id}/manage`));
            if (fresh) paint(fresh);
            reload();
          }
        }) }, "Entfernen")))),
      h("div", { class: "invite" },
        h("span", { class: "meta-label" }, "Einladungscode"),
        h("code", {}, data.code),
        h("button", { type: "button", class: "btn btn--sm", onclick: () => confirmSheet("Neuen Code erzeugen?", "Der bisherige Code funktioniert danach nicht mehr. Wer schon dabei ist, bleibt in der Gruppe.", "Neuer Code", async () => {
          const r = await guard(() => api.post(`/api/habits/${hb.id}/share/rotate`));
          if (r) { toast("Neuer Code", { kind: "ok" }); const fresh = await guard(() => api.get(`/api/habits/${hb.id}/manage`)); if (fresh) paint(fresh); reload(); }
        }) }, "Code erneuern")));
  };
  paint(d);
  openSheet(`Gruppe verwalten: ${hb.title}`, [body]);
}

function groupCard(hb, members, group, owner, reload) {
  const streak = group && group.members > 1 ? h("div", { class: "group-streak" },
    h("span", { class: "num" }, String(group.streak)),
    h("span", { class: "meta-label" }, group.all_today ? "Tage in Folge, alle sind heute durch" : "Tage in Folge, alle zusammen")) : null;
  const doneCount = members.filter((m) => m.done_today).length;
  return h("article", { class: "panel group-card", style: { "--hc": colorVar(hb.color) } },
    h("div", { class: "group-card-head" },
      h("div", {}, h("h2", { class: "panel-title" }, `${hb.icon ? `${hb.icon} ` : ""}${hb.title}`),
        h("span", { class: "meta-label" }, `${plural(members.length, "Person", "Personen")}, ${rhythmLabel(hb)}, heute ${doneCount} von ${members.length}`)),
      h("div", { class: "page-actions" },
        owner ? h("button", { type: "button", class: "btn btn--sm", title: "Mitglieder und Gruppe verwalten", onclick: () => manageSheet(hb, reload) }, "Verwalten") : null,
        h("button", { type: "button", class: "btn btn--sm btn--outline", title: "Habit bearbeiten", onclick: () => openEditor(hb, { onSaved: reload }) }, "Bearbeiten"))),
    streak,
    h("div", { class: "member-list" }, members.map((m) => h("div", { class: "member-row" },
      h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, m.me ? `${m.name} (du)` : m.name),
        h("span", { class: "meta-label" }, `${m.done_today ? "Heute erledigt" : "Heute offen"}, Serie ${m.streak}`),
        h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.round(m.strength * 100)}%` } }))),
      m.me ? null : cheerRow(hb, m)))),
    h("div", { class: "invite" },
      h("span", { class: "meta-label" }, "Einladungscode"),
      h("code", {}, hb.share_code),
      h("button", { type: "button", class: "btn btn--sm", title: "Einladungscode kopieren", onclick: () => copy(hb.share_code) }, "Kopieren")));
}

export async function renderGroups(root, params) {
  const load = () => renderGroups(root, new URLSearchParams());
  let habits;
  try {
    habits = await api.get("/api/habits");
  } catch (e) {
    errorBox(root, e, () => renderGroups(root, new URLSearchParams()));
    return;
  }
  const shared = habits.filter((x) => !x.archived && x.share_code);
  const data = await Promise.all(shared.map(async (hb) => {
    const [members, group, mg] = await Promise.all([api.get(`/api/habits/${hb.id}/members`).catch(() => []), api.get(`/api/habits/${hb.id}/group`).catch(() => null), api.get(`/api/habits/${hb.id}/manage`).catch(() => null)]);
    return { hb, members, group, owner: !!mg?.is_owner };
  }));
  clear(root).append(
    h("div", { class: "page-head" },
      h("div", {}, h("span", { class: "meta-label" }, "Gemeinsam dranbleiben"), h("h1", { class: "section-title" }, "Gruppen")),
      h("div", { class: "page-actions" },
        h("button", { type: "button", class: "btn btn--outline", title: "Mit Einladungscode beitreten", onclick: () => joinSheet(load) }, "Mit Code beitreten"),
        h("button", { type: "button", class: "btn btn--accent", title: "Gruppe starten", onclick: () => startSheet(habits, load) }, "+ Gruppe"))),
    data.length
      ? h("div", { class: "page-grid page-grid--2" }, data.map((d) => groupCard(d.hb, d.members, d.group, d.owner, load)))
      : h("div", { class: "empty" },
        h("p", { class: "hint" }, "Noch keine Gruppe. Teile ein Habit oder tritt mit einem Code bei."),
        h("div", { class: "page-actions" },
          h("button", { type: "button", class: "btn btn--accent", onclick: () => startSheet(habits, load) }, "+ Gruppe"),
          h("button", { type: "button", class: "btn btn--outline", onclick: () => joinSheet(load) }, "Mit Code beitreten"))));
  if (params.get("neu") === "1") { history.replaceState(null, "", "#/groups"); startSheet(habits, load); }
  if (params.get("beitreten") === "1") { history.replaceState(null, "", "#/groups"); joinSheet(load); }
}
