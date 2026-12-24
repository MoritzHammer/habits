// Einstellungen: Benachrichtigungen, Tagesroutine, Pausen.
import { api, guard } from "./api.js";
import { h, fmtDate, clear, todayStr, addDays } from "./util.js";
import { haptics } from "./haptics.js";
import { toast, confirmSheet, openSheet } from "./ui.js";
import { toggle } from "./settings-ui.js";

export function notifyBoxes() {
  // Web-Push
  const pushBox = h("div", { class: "stack-sm" });
  const unb64 = (str) => Uint8Array.from(atob(str.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
  const paintPush = async () => {
    clear(pushBox);
    if (!("serviceWorker" in navigator) || !("PushManager" in window) || !window.isSecureContext) {
      pushBox.append(h("p", { class: "hint" }, "Dieses Gerät oder dieser Zugang (nur über https) unterstützt keine Benachrichtigungen. Auf dem iPhone muss die App zuerst zum Home-Bildschirm hinzugefügt werden."));
      return;
    }
    const reg = await navigator.serviceWorker.ready.catch(() => null);
    const sub = reg ? await reg.pushManager.getSubscription() : null;
    pushBox.append(toggle("Erinnerungen als Benachrichtigung", "Zu den Erinnerungszeiten, mit Knopf Erledigt", !!sub && Notification.permission === "granted", async (on) => {
      try {
        if (on) {
          if ((await Notification.requestPermission()) !== "granted") { toast("Benachrichtigungen sind in den Einstellungen des Geräts blockiert"); return paintPush(); }
          const { public_key } = await api.get("/api/push/key");
          const made = await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: unb64(public_key) });
          await api.post("/api/push/subscribe", made.toJSON());
          haptics.success();
        } else if (sub) {
          await api.post("/api/push/unsubscribe", { endpoint: sub.endpoint });
          await sub.unsubscribe();
        }
      } catch (e) { toast(e.message || "Das hat nicht geklappt"); }
      paintPush();
    }));
    if (sub) {
      pushBox.append(h("button", { type: "button", class: "btn", onclick: async () => {
        const r = await guard(() => api.post("/api/push/test"));
        if (r) toast(r.sent ? "Testnachricht gesendet" : "Es konnte nichts gesendet werden");
      } }, "Testnachricht senden"));
    }
    pushBox.append(h("p", { class: "hint" }, "Erinnert wird zur Zeit des Habits (inklusive Vorlauf und weiterer Zeiten), aber nur wenn es noch offen ist und keine Pause läuft. Montags kommt der Wochenrückblick. Gilt pro Gerät."));
  };
  paintPush();

  const ntfyBox = h("div", { class: "stack-sm" });
  const paintNtfy = async () => {
    const n = await api.get("/api/ntfy").catch(() => null);
    if (!n) { ntfyBox.replaceChildren(); return; }
    if (!n.configured) {
      ntfyBox.replaceChildren(h("p", { class: "hint" }, "ntfy ist auf dem Server nicht eingerichtet. Anleitung: SETUP.md, Abschnitt 9."));
      return;
    }
    const topic = h("input", { class: "input", id: "ntfy-topic", maxLength: 64, value: n.topic, placeholder: "z. B. habits-name-zufall", autocomplete: "off", spellcheck: false, "aria-label": "ntfy-Thema" });
    const gen = () => `habits-${[...crypto.getRandomValues(new Uint8Array(10))].map((b) => b.toString(16).padStart(2, "0")).join("")}`;
    const save = async (value) => {
      const r = await guard(() => api.put("/api/ntfy", { topic: value }));
      if (r) { toast(value ? "ntfy gespeichert" : "ntfy ausgeschaltet"); paintNtfy(); }
    };
    ntfyBox.replaceChildren(
      h("p", { class: "hint" }, `Zusätzlich oder statt Web-Push über den eigenen ntfy-Server (${n.server}). Gleiches Thema in der ntfy-App abonnieren.${n.actions ? " Der Knopf Erledigt ist aktiv." : " Ohne PUBLIC_URL gibt es keinen Knopf Erledigt."}`),
      h("div", { class: "field" }, h("label", { for: "ntfy-topic" }, "Thema"), topic),
      h("div", { class: "settings-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: () => save(topic.value.trim()) }, "Speichern"),
        h("button", { type: "button", class: "btn", onclick: () => { topic.value = gen(); } }, "Zufälliges Thema"),
        n.topic ? h("button", { type: "button", class: "btn", onclick: async () => {
          const r = await guard(() => api.post("/api/ntfy/test"));
          if (r) toast(r.sent ? "Testnachricht gesendet" : "ntfy hat die Nachricht nicht angenommen, Logs prüfen");
        } }, "Testnachricht") : null,
        n.topic ? h("button", { type: "button", class: "btn btn--danger", onclick: () => save("") }, "Ausschalten") : null));
  };
  paintNtfy();

  // Pausen und Urlaub
  const pauseBox = h("div", { class: "stack-sm" });
  const paintPauses = async () => {
    const [list, habits] = await Promise.all([api.get("/api/pauses").catch(() => []), api.get("/api/habits").catch(() => [])]);
    clear(pauseBox);
    const from = h("input", { class: "input", type: "date", id: "pause-from", value: todayStr() });
    const to = h("input", { class: "input", type: "date", id: "pause-to", value: addDays(todayStr(), 6) });
    const which = h("select", { class: "input", "aria-label": "Für welche Habits" }, h("option", { value: "" }, "Alle Habits"),
      ...habits.filter((x) => !x.archived).map((x) => h("option", { value: String(x.id) }, x.title)));
    const note = h("input", { class: "input", maxLength: 80, placeholder: "z. B. Urlaub, krank", "aria-label": "Grund" });
    pauseBox.append(
      list.length ? h("div", {}, list.map((p) => h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, `${fmtDate(p.start_date)} bis ${fmtDate(p.end_date)}`),
        h("span", { class: "meta-label" }, `${p.habit_title || "Alle Habits"}${p.note ? `, ${p.note}` : ""}`),
        h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
          if (!(await guard(async () => { await api.del(`/api/pauses/${p.id}`); return true; }))) return;
          paintPauses();
          toast("Pause beendet.", { actionLabel: "Rückgängig", onAction: async () => { await guard(() => api.post("/api/pauses", { habit_id: p.habit_id ?? null, start_date: p.start_date, end_date: p.end_date, note: p.note || "" })); paintPauses(); } });
        } }, "Beenden")))) : h("p", { class: "hint" }, "Keine Pause eingetragen."),
      h("div", { class: "field" }, h("label", { for: "pause-from" }, "Von"), from),
      h("div", { class: "field" }, h("label", { for: "pause-to" }, "Bis"), to),
      h("div", { class: "field" }, h("label", {}, "Für"), which),
      h("div", { class: "field" }, h("label", {}, "Grund (optional)"), note),
      h("button", { type: "button", class: "btn", onclick: async () => {
        const r = await guard(() => api.post("/api/pauses", { habit_id: which.value ? Number(which.value) : null, start_date: from.value, end_date: to.value, note: note.value }));
        if (r) { haptics.success(); toast("Pause eingetragen"); paintPauses(); }
      } }, "Pause eintragen"));
  };
  paintPauses();

  const routineBox = h("div", { class: "stack-sm" });
  const paintRoutine = async () => {
    const r = await api.get("/api/routine").catch(() => null);
    if (!r) { routineBox.replaceChildren(h("p", { class: "hint" }, "Nicht verfügbar.")); return; }
    const save = async () => { await guard(() => api.put("/api/routine", { nudge_minutes: r.nudge_minutes, jokers: r.jokers || 0 })); };
    const jokers = h("select", { class: "input", id: "jokers", "aria-label": "Joker-Tage pro Habit und Monat", onchange: async () => {
      const res = await guard(() => api.put("/api/routine", { nudge_minutes: r.nudge_minutes, jokers: Number(jokers.value) }));
      if (res) { r.jokers = res.jokers; toast(res.jokers ? `${res.jokers} Joker pro Habit und Monat.` : "Joker-Tage aus.", { kind: "ok" }); } else jokers.value = String(r.jokers || 0);
    } },
      ...[[0, "Aus, Überspringen ist unbegrenzt"], [1, "1 pro Habit und Monat"], [2, "2 pro Habit und Monat"], [3, "3 pro Habit und Monat"], [4, "4 pro Habit und Monat"], [5, "5 pro Habit und Monat"]]
        .map(([v, l]) => h("option", { value: String(v), selected: v === (r.jokers || 0) }, l)));
    const nudge = h("select", { class: "input", "aria-label": "Nachfragen nach", onchange: () => { r.nudge_minutes = Number(nudge.value); save(); } },
      ...[[0, "Nie nachfragen"], [30, "Nach 30 Minuten"], [60, "Nach 1 Stunde"], [90, "Nach 90 Minuten"], [120, "Nach 2 Stunden"]]
        .map(([v, l]) => h("option", { value: String(v), selected: v === r.nudge_minutes }, l)));
    routineBox.replaceChildren(
      h("p", { class: "hint" }, "Jedes Habit kann Zeitfenster pro Tagestyp haben. Ist nur für manche Tagestypen ein Fenster eingetragen, kommt das Habit und seine Erinnerung nur an diesen Tagen. Die Tagestypen legst du darüber unter Tagestypen an."),
      h("div", { class: "field" }, h("span", { class: "label" }, "Nachfragen, wenn offen"), nudge),
      h("p", { class: "hint" }, "Die Nachfrage kommt als Benachrichtigung, wenn ein Habit so lange nach Beginn seines Zeitfensters noch offen ist."),
      h("div", { class: "field" }, h("label", { for: "jokers" }, "Joker-Tage (optional)"), jokers,
        h("p", { class: "hint" }, "Mit Jokern begrenzt du das Überspringen: Jeder übersprungene Tag kostet einen Joker, danach bricht die Serie wieder. Aus heißt unbegrenzt überspringen.")));
  };
  paintRoutine();

  const quietBox = h("div", { class: "stack-sm" });
  const paintQuiet = async () => {
    const q = await api.get("/api/notify/quiet").catch(() => null);
    if (!q) { clear(quietBox); return; }
    const snoozed = q.snooze_until && q.snooze_until >= todayStr();
    const qFrom = h("input", { class: "input input--sm", type: "time", id: "quiet-from", value: q.quiet_from || "" });
    const qTo = h("input", { class: "input input--sm", type: "time", id: "quiet-to", value: q.quiet_to || "" });
    quietBox.replaceChildren(
      toggle("Heute stummschalten", "Keine Erinnerungen für den Rest des Tages", !!snoozed, async (on) => {
        const res = await guard(() => api.put("/api/notify/quiet", { quiet_from: q.quiet_from, quiet_to: q.quiet_to, snooze_today: on }));
        if (res) { toast(on ? "Erinnerungen heute stummgeschaltet." : "Stummschaltung aufgehoben.", { kind: "ok" }); paintQuiet(); }
      }),
      h("div", { class: "row" },
        h("div", { class: "field" }, h("label", { for: "quiet-from" }, "Ruhezeit von"), qFrom),
        h("div", { class: "field" }, h("label", { for: "quiet-to" }, "bis"), qTo)),
      h("div", { class: "settings-actions" },
        h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
          const res = await guard(() => api.put("/api/notify/quiet", { quiet_from: qFrom.value || null, quiet_to: qTo.value || null }));
          if (res) { toast(res.quiet_from ? `Ruhezeit ${res.quiet_from} bis ${res.quiet_to} gespeichert.` : "Ruhezeit ausgeschaltet.", { kind: "ok" }); paintQuiet(); }
        } }, "Ruhezeit speichern"),
        q.quiet_from ? h("button", { type: "button", class: "btn btn--sm btn--outline", onclick: async () => {
          const res = await guard(() => api.put("/api/notify/quiet", { quiet_from: null, quiet_to: null }));
          if (res) { toast("Ruhezeit ausgeschaltet."); paintQuiet(); }
        } }, "Ruhezeit löschen") : null));
  };
  paintQuiet();

  return { pushBox, quietBox, ntfyBox, pauseBox, routineBox };
}
