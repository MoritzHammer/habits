import { api, guard } from "./api.js";
import { h, errorBox, fmtDate, clear, pageHead, todayStr, addDays, DAY_LABELS } from "./util.js";
import { prefs } from "./prefs.js";
import { haptics } from "./haptics.js";
import { toast, confirmSheet, openSheet } from "./ui.js";
import { shortcutList, openShortcutsDialog } from "./shortcuts.js";
import { libraryPanel } from "./library-link.js";
import { dayTypesPanel } from "./daytypes.js";
import { performLogout } from "./session.js";
import { csvToImport } from "./importers.js";
import { healthMapPanel } from "./healthmap.js";
import { backgroundPanel, sidebarSide, setSidebarSide } from "./background.js";
import { lockSupported, lockEnabled, lockDelay, setLockDelay, enableLock, disableLock } from "./lock.js";

function seg(options, value, onChange) {
  const box = h("div", { class: "seg", role: "group" });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
  options.forEach(([v, label]) => box.append(h("button", { type: "button", dataset: { v }, onclick: () => { paint(v); onChange(v); } }, label)));
  paint(value);
  return box;
}

function toggle(label, hint, checked, onChange) {
  const input = h("input", { type: "checkbox", checked, role: "switch", onchange: () => onChange(input.checked) });
  return h("label", { class: "switch" }, h("span", {}, h("span", { class: "panel-title" }, label), hint ? h("br") : null, hint ? h("span", { class: "meta-label" }, hint) : null), input);
}

export async function renderSettings(root, params = new URLSearchParams()) {
  let me, st;
  try {
    [me, st] = await Promise.all([api.get("/api/me"), api.get("/api/settings")]);
  } catch (e) {
    errorBox(root, e, () => renderSettings(root, params));
    return;
  }

  const url = h("input", { class: "input", id: "cal-url", value: st.caldav_url, placeholder: st.caldav_default_url || "https://radicale.example.com/benutzer/habits/", autocomplete: "off" });
  const user = h("input", { class: "input", id: "cal-user", value: st.caldav_user, autocomplete: "username" });
  const pass = h("input", { class: "input", id: "cal-pass", type: "password", placeholder: st.has_password ? "Gespeichert, leer lassen zum Behalten" : "", autocomplete: "current-password" });
  const defTime = h("input", { class: "input", id: "def-time", type: "time", value: st.default_reminder_time || "" });
  const defLead = h("select", { class: "input", id: "def-lead", "aria-label": "Standard-Vorlaufzeit" },
    ...[[0, "Zur Uhrzeit"], [5, "5 Minuten vorher"], [10, "10 Minuten vorher"], [15, "15 Minuten vorher"], [30, "30 Minuten vorher"], [60, "1 Stunde vorher"]]
      .map(([v, l]) => h("option", { value: String(v), selected: v === st.default_reminder_lead }, l)));
  const status = h("p", { class: "hint", role: "status" }, st.caldav_configured ? "Kalender ist eingerichtet." : "Noch kein Kalender eingetragen.");
  const cal = { mode: st.caldav_mode || "event", color: st.caldav_color || "#144DB3" };
  const COLLECTION_COLORS = ["#144DB3", "#C42222", "#F2B705", "#196A3B", "#111111", "#D4570C", "#6B3FA0", "#0E7C86", "#C2337A", "#7A4B2A"];
  const swatchBox = h("div", { class: "swatches", role: "group", "aria-label": "Farbe der Sammlung" });
  const paintSwatches = () => swatchBox.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === cal.color)));
  COLLECTION_COLORS.forEach((c) => swatchBox.append(h("button", { type: "button", class: "swatch", dataset: { v: c }, "aria-label": `Farbe ${c}`, style: { "--sw": c }, onclick: () => { cal.color = c; paintSwatches(); } })));
  paintSwatches();

  const saveCal = async () => {
    const body = { caldav_url: url.value, caldav_user: user.value, default_reminder_time: defTime.value || null, default_reminder_lead: Number(defLead.value), caldav_mode: cal.mode, caldav_color: cal.color };
    if (pass.value) body.password = pass.value;
    const res = await guard(() => api.put("/api/settings", body));
    if (res) { pass.value = ""; status.textContent = res.caldav_configured ? "Gespeichert. Erinnerungen werden geschrieben." : "Gespeichert."; haptics.success(); }
    return res;
  };

  const importInput = h("input", { type: "file", accept: "application/json,.json,text/csv,.csv", hidden: true, "aria-label": "Datei wählen (JSON oder CSV)", onchange: async () => {
    const file = importInput.files[0];
    importInput.value = "";
    if (!file) return;
    let data;
    const text = await file.text();
    try { data = JSON.parse(text); } catch { data = csvToImport(text); }
    if (!data) { toast("Die Datei ist weder JSON noch eine bekannte CSV (Loop Checkmarks.csv, eigener Export)"); return; }
    const r = await guard(() => api.post("/api/import", data));
    if (r) { haptics.success(); toast(`${r.created} neu, ${r.matched} vorhanden, ${r.checks} Einträge`); }
  } });

  const lockBox = h("div", { class: "stack-sm" });
  const paintLock = async () => {
    clear(lockBox);
    if (!(await lockSupported())) {
      lockBox.append(h("p", { class: "hint" }, "Dieses Gerät oder dieser Zugang (nur über https) unterstützt keine Sperre per Biometrie."));
      return;
    }
    lockBox.append(
      toggle("Mit Biometrie sperren", "Face ID, Touch ID oder Gerätecode beim Öffnen", lockEnabled(), async (on) => {
        try { if (on) await enableLock(); else await disableLock(); haptics.success(); }
        catch { toast("Nicht bestätigt, die Sperre bleibt unverändert"); }
        paintLock();
      }));
    if (lockEnabled()) {
      lockBox.append(h("span", { class: "label" }, "Sperren nach"),
        seg([["0", "Sofort"], ["60", "1 Min"], ["300", "5 Min"], ["900", "15 Min"], ["3600", "1 Std"]], String(lockDelay()), (v) => setLockDelay(Number(v))));
    }
    lockBox.append(h("p", { class: "hint" }, "Die Sperre gilt nur auf diesem Gerät und schützt vor fremdem Zugriff. Die Anmeldung am Server bleibt davon unberührt."));
  };
  paintLock();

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
          toast("Pause beendet.", { action: "Rückgängig", onAction: async () => { await guard(() => api.post("/api/pauses", { habit_id: p.habit_id ?? null, start_date: p.start_date, end_date: p.end_date, note: p.note || "" })); paintPauses(); } });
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

  // Zugangsschlüssel für Automationen
  const tokenBox = h("div", { class: "stack-sm" });
  const paintTokens = async () => {
    const list = await api.get("/api/tokens").catch(() => []);
    clear(tokenBox);
    const name = h("input", { class: "input", maxLength: 40, placeholder: "z. B. Home Assistant", "aria-label": "Name des Schlüssels" });
    tokenBox.append(...[
      list.length ? h("div", {}, list.map((t) => h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, t.name),
        h("span", { class: "meta-label" }, t.last_used ? `Zuletzt benutzt ${t.last_used.slice(0, 16)} UTC` : "Noch nicht benutzt"),
        h("button", { type: "button", class: "btn btn--sm btn--danger", onclick: () => confirmSheet("Schlüssel löschen?", "Automationen mit diesem Schlüssel funktionieren danach nicht mehr.", "Löschen", async () => { await guard(() => api.del(`/api/tokens/${t.id}`)); paintTokens(); }) }, "Löschen")))) : null,
      h("div", { class: "field" }, h("label", {}, "Neuer Schlüssel"), name),
      h("button", { type: "button", class: "btn", onclick: async () => {
        const r = await guard(() => api.post("/api/tokens", { name: name.value }));
        if (!r) return;
        const curl = `curl -X POST ${location.origin}/api/hook -H "Authorization: Bearer ${r.token}" -H "Content-Type: application/json" -d '{"habit":"Name des Habits"}'`;
        openSheet(`Schlüssel: ${r.name}`, [
          h("p", { class: "hint" }, "Der Schlüssel wird nur jetzt angezeigt. Bitte sicher aufbewahren."),
          h("div", { class: "token-box" }, r.token),
          h("p", { class: "hint" }, "Beispiel zum Abhaken, auch für Kurzbefehle oder Home Assistant (rest_command):"),
          h("pre", { class: "code" }, curl),
          h("button", { type: "button", class: "btn", onclick: async () => { try { await navigator.clipboard.writeText(r.token); toast("Schlüssel kopiert"); } catch { toast("Kopieren nicht möglich"); } } }, "Schlüssel kopieren"),
        ], { onClose: paintTokens });
      } }, "Schlüssel erzeugen"),
      h("p", { class: "hint" }, "Optionen im Aufruf: date (JJJJ-MM-TT), done (false macht rückgängig), value (Zahl-Habits, setzt den Wert), increment (Zahl-Habits, addiert, true ist +1), skip, note. Mit GET /api/hook erhält man die Liste der Habits. Läuft die App hinter Authelia, braucht /api/hook dort eine Ausnahmeregel (siehe SETUP.md).")].filter(Boolean));
  };
  paintTokens();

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

  const pubBox = h("div", { class: "stack-sm" });
  const paintPub = async () => {
    const ps = await api.get("/api/public-settings").catch(() => null);
    if (!ps) { pubBox.replaceChildren(h("p", { class: "hint" }, "Nicht verfügbar.")); return; }
    const save = async (patch) => { const r = await guard(() => api.put("/api/public-settings", { enabled: ps.enabled, bio: ps.bio, badges: ps.badges, ...patch })); if (r) { Object.assign(ps, r); paintPub(); } };
    const bio = h("input", { class: "input", maxLength: 160, value: ps.bio, placeholder: "Kurzbeschreibung (optional)", "aria-label": "Kurzbeschreibung", onchange: () => save({ bio: bio.value }) });
    const url = `${location.origin}/u/${ps.username}`;
    pubBox.replaceChildren(
      h("p", { class: "hint" }, "Jede Person kann eine öffentliche Seite haben. Sie ist ohne Anmeldung sichtbar und zeigt nur, was du freigibst: ausgewählte Habits mit Serie und Aktivität, optional Abzeichen. Notizen, Werte, Stimmung und Erinnerungen bleiben privat."),
      toggle("Öffentliches Profil", "Standardmäßig aus", ps.enabled, (v) => save({ enabled: v })));
    if (ps.enabled) {
      pubBox.append(bio,
        h("span", { class: "label" }, "Was auf der Seite steht"),
        toggle("Echter Name", "Aus: nur der Benutzername", ps.show.name, (v) => save({ show: { name: v } })),
        toggle("Kennzahlen", "Erledigt gesamt und beste Serie", ps.show.stats, (v) => save({ show: { stats: v } })),
        toggle("Aktivitätsraster", "Alle freigegebenen Habits zusammen", ps.show.heatmap, (v) => save({ show: { heatmap: v } })),
        toggle("Level", "Level und Erfahrungspunkte", ps.show.level, (v) => save({ show: { level: v } })),
        toggle("Abzeichen", null, ps.badges, (v) => save({ badges: v })),
        toggle("Übernehmen erlauben", "Aus: kein Habit lässt sich übernehmen", ps.show.adopt, (v) => save({ show: { adopt: v } })),
        toggle("In der Übersicht auflisten", "Du erscheinst auf der öffentlichen Startseite zur Auswahl. Aus: nur wer deinen Link kennt, findet dich", ps.show.list, (v) => save({ show: { list: v } })),
        h("p", { class: "hint" }, `${ps.public_habits} ${ps.public_habits === 1 ? "Habit ist" : "Habits sind"} freigegeben. Welche Angaben pro Habit sichtbar sind, stellst du im Editor ein.`),
        h("div", { class: "token-box" }, url),
        h("div", { class: "settings-actions" },
          h("a", { class: "btn", href: `/u/${ps.username}`, target: "_blank", rel: "noopener" }, "Ansehen"),
          h("button", { type: "button", class: "btn", onclick: async () => { try { await navigator.clipboard.writeText(url); toast("Link kopiert"); } catch { toast("Kopieren nicht möglich"); } } }, "Link kopieren")));
    }
  };
  paintPub();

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
          toast("Abo entfernt.", { action: "Rückgängig", onAction: async () => { await guard(() => api.post("/api/calendar-subs", { url: sub.url, label: sub.label })); paintSubs(); } });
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

  const keyBox = h("div", { class: "stack-sm" });
  const paintKey = (key) => {
    clear(keyBox);
    if (!key) {
      keyBox.append(h("p", { class: "hint" }, "Mit einem Schlüssel lassen sich Widgets auf Startseiten oder Dashboards einbetten, ohne Anmeldung und nur lesend."));
      return;
    }
    const base = location.origin;
    for (const [art, label] of [["heute", "Heute"], ["streak", "Serien"], ["woche", "Woche"], ["heatmap", "Aktivität"]]) {
      const src = `${base}/widget/${art}?key=${key}`;
      const code = `<iframe src="${src}" width="320" height="${art === "heatmap" ? 220 : 180}" style="border:0"></iframe>`;
      keyBox.append(h("div", { class: "stack-sm" },
        h("div", { class: "row row--between" }, h("span", { class: "panel-title" }, label),
          h("button", { type: "button", class: "btn btn--sm", onclick: async () => { try { await navigator.clipboard.writeText(code); toast("Code kopiert"); } catch { toast("Kopieren nicht möglich"); } } }, "Code kopieren")),
        h("pre", { class: "code" }, code)));
    }
    keyBox.append(h("p", { class: "hint" }, "Nur mit ?theme=night oder ?theme=day lässt sich das Farbschema erzwingen."));
  };
  paintKey(st.widget_key);

  // Einrichtung und Tour: Zustand, Schalter fürs Anbieten, Knöpfe zum Starten (die Klicks fängt app.js ab).
  const ONB = { erledigt: "Erledigt", uebersprungen: "Übersprungen", offen: "Noch offen" };
  const setupBox = h("div", { class: "stack-sm" });
  const paintSetup = (m) => {
    const st = m.onboarding_state || (m.onboarding_done ? "erledigt" : "offen");
    const line = h("p", { class: "meta-label" }, st === "erledigt" && m.onboarding_at ? `Erledigt am ${fmtDate(m.onboarding_at.slice(0, 10))}` : ONB[st]);
    const offer = h("input", { type: "checkbox", id: "onb-offer", checked: st === "offen" });
    offer.addEventListener("change", async () => {
      const res = await guard(() => api.put("/api/me/onboarding", { skipped: !offer.checked }));
      if (!res) { offer.checked = !offer.checked; return; }
      Object.assign(me, res);
      paintSetup(me);
      toast(offer.checked ? "Einrichtung wird wieder angeboten." : "Einrichtung wird nicht mehr angeboten.");
    });
    setupBox.replaceChildren(
      h("p", { class: "hint" }, "Zeigt die wichtigsten Schritte: Darstellung, erste Habits, Erinnerungen, öffentliche Seite und ein Monatsziel."),
      line,
      h("label", { class: "check-row", for: "onb-offer" }, offer, " Beim Start anbieten"),
      h("div", { class: "row" }, h("button", { type: "button", class: "btn btn--outline btn--sm", dataset: { onbStart: "1" }, title: "Einrichtung von Anfang an starten" }, "Einrichtung starten")),
      h("p", { class: "panel-title" }, "Funktionen"),
      h("p", { class: "meta-label" }, m.tour_done ? "Schon einmal durchlaufen" : "Noch nicht gemacht"),
      h("div", { class: "row" }, h("button", { type: "button", class: "btn btn--outline btn--sm", dataset: { tourStart: "1" }, title: "Funktionen in einer kurzen Tour zeigen" }, "Tour starten")));
  };
  paintSetup(me);

  const versionLine = h("p", { class: "meta-label", id: "app-version" }, "Habits, Version wird geladen");
  api.get("/api/health").then((d) => { versionLine.textContent = `Habits, Version ${d.version || "unbekannt"}`; }).catch(() => { versionLine.textContent = "Version nicht abrufbar"; });

  const sections = [
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Darstellung"),
      seg([["auto", "System"], ["day", "Tag"], ["night", "Nacht"]], prefs.theme, (v) => { prefs.theme = v; }),
      h("p", { class: "meta-label" }, "Breite am Desktop"),
      seg([["960", "Schmal"], ["1360", "Mittel"], ["1600", "Breit"], ["full", "Voll"]], prefs.width, (v) => { prefs.width = v; }),
      h("p", { class: "hint" }, "Leerraum links und rechts neben dem Inhalt. Gilt sofort."),
      toggle("Haptisches Feedback", "Vibration beim Abhaken", prefs.haptics, (v) => { prefs.haptics = v; if (v) haptics.success(); }),
      toggle("Animationen", "Funken und Konfetti", prefs.motion, (v) => { prefs.motion = v; })),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Menüleiste"),
      h("p", { class: "hint" }, "Die Seitenleiste mit Aktionen, Ansicht und Konto gibt es am Desktop. Die Auswahl gilt sofort."),
      toggle("Seitenleiste anzeigen", null, prefs.sidebar, (v) => { prefs.sidebar = v; }),
      h("p", { class: "meta-label" }, "Seite"),
      seg([["left", "Links"], ["right", "Rechts"]], sidebarSide(), (v) => { setSidebarSide(v); })),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Hintergrund"), backgroundPanel()),
    h("section", { class: "panel stack-sm", id: "sec-einrichtung" }, h("h2", { class: "panel-title" }, "Einrichtung"), setupBox),
    h("section", { class: "panel stack-sm", id: "sec-version" }, h("h2", { class: "panel-title" }, "Version"), versionLine),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Tastenkürzel"),
      h("p", { class: "hint" }, "Schneller navigieren mit der Tastatur. Mit ? öffnest du die Übersicht überall in der App."), shortcutList(),
      h("button", { type: "button", class: "btn btn--sm", onclick: () => openShortcutsDialog() }, "Als Fenster öffnen")),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Benachrichtigungen"), pushBox, ntfyBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Pause und Urlaub"),
      h("p", { class: "hint" }, "In dieser Zeit sind Habits kein Muss. Serie und Stärke bleiben erhalten, die Tage zählen weder als erledigt noch als verpasst."), pauseBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Tagestypen"), dayTypesPanel()),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Tagesroutine"), routineBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Automationen"),
      h("p", { class: "hint" }, "Mit einem Schlüssel können Home Assistant, Kurzbefehle oder Skripte Habits abhaken, ohne Anmeldung. Der Schlüssel darf nur Habits lesen und Einträge schreiben."), tokenBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Öffentliches Profil"), pubBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Sicherheit"), lockBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Kalender-Abos"), subBox),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Kalender (Radicale)"),
      h("p", { class: "hint" }, "Habits mit Uhrzeit erscheinen als wiederkehrender Termin mit Erinnerung in diesem Kalender. Adresse des Kalenders, nicht des Servers."),
      h("div", { class: "field" }, h("label", { for: "def-time" }, "Standard-Erinnerungszeit für neue Habits"), defTime,
        h("p", { class: "hint" }, "Wird beim Anlegen vorausgefüllt. Leer lassen, wenn neue Habits keine Erinnerung bekommen sollen.")),
      h("div", { class: "field" }, h("label", { for: "def-lead" }, "Standard-Vorlaufzeit"), defLead),
      h("div", { class: "field" }, h("span", { class: "label" }, "Darstellung in Radicale"),
        seg([["event", "Termine"], ["todo", "Erinnerungen"]], cal.mode, (v) => { cal.mode = v; }),
        h("p", { class: "hint" }, "Termine: ein kurzer Eintrag (5 Minuten, zeigt dich als frei) pro Habit im Kalender. Erinnerungen: das Habit erscheint in Apple Erinnerungen mit Fälligkeit und Alarm. Hakst du es dort ab, wird es hier für heute abgehakt (alle fünf Minuten abgeglichen). Für Erinnerungen brauchst du eine eigene Sammlung, siehe unten.")),
      h("div", { class: "field" }, h("label", { for: "cal-url" }, "Kalender-URL"), url),
      h("div", { class: "field" }, h("span", { class: "label" }, "Farbe der eigenen Sammlung"), swatchBox),
      h("div", { class: "field" }, h("label", { for: "cal-user" }, "Benutzer"), user),
      h("div", { class: "field" }, h("label", { for: "cal-pass" }, "Passwort"), pass),
      status,
      h("div", { class: "settings-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: saveCal }, "Speichern"),
        h("button", { type: "button", class: "btn", onclick: async () => {
          if (!(await saveCal())) return;
          try { await api.post("/api/settings/caldav-test"); status.textContent = "Verbindung steht."; toast("Radicale erreichbar"); }
          catch (e) { status.textContent = e.message; haptics.warn(); }
        } }, "Verbindung testen"),
        h("button", { type: "button", class: "btn", onclick: () => confirmSheet("Eigene Sammlung „Habits“ anlegen?", "Neben dem eingetragenen Kalender entsteht eine neue Sammlung in der gewählten Farbe. Die Adresse wird darauf umgestellt, bisherige Habit-Einträge werden im alten Kalender entfernt und neu geschrieben.", "Anlegen", async () => {
          await saveCal();
          const r = await guard(() => api.post("/api/settings/caldav-collection", { mode: cal.mode, color: cal.color }));
          if (r) { url.value = r.caldav_url; status.textContent = "Sammlung „Habits“ angelegt, Erinnerungen geschrieben."; toast("Sammlung angelegt", { kind: "ok" }); haptics.success(); }
        }) }, "Eigene Sammlung anlegen"),
        h("button", { type: "button", class: "btn", onclick: async () => {
          const list = await guard(() => api.post("/api/sync"));
          if (!list) return;
          const bad = list.filter((x) => x.sync_status === "error" || x.sync_status === "nocal").length;
          toast(bad ? `${bad} Erinnerungen nicht gesendet` : "Erinnerungen aktualisiert");
        } }, "Erinnerungen neu schreiben"))),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Daten sichern"),
      h("p", { class: "hint" }, "Export enthält Habits, Einträge, Werte und Notizen. JSON lässt sich wieder importieren, CSV öffnet sich in jeder Tabellenkalkulation."),
      h("div", { class: "settings-actions" },
        h("a", { class: "btn", href: "/api/export", download: "" }, "Export als JSON"),
        h("a", { class: "btn", href: "/api/export?format=csv", download: "" }, "Export als CSV"),
        h("button", { type: "button", class: "btn", onclick: () => importInput.click() }, "Importieren (JSON, Loop-CSV)")),
      importInput,
      h("p", { class: "hint" }, "Beim Import bleiben vorhandene Habits mit gleichem Namen erhalten, ihre Einträge werden ergänzt.")),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Apple Health"), healthMapPanel()),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Bibliothek verknüpfen"), libraryPanel()),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Widgets einbetten"), keyBox,
      h("button", { type: "button", class: "btn", onclick: () => {
        const make = async () => { const r = await guard(() => api.post("/api/settings/widget-key")); if (r) paintKey(r.widget_key); };
        if (st.widget_key) confirmSheet("Neuen Schlüssel erzeugen?", "Bisher eingebettete Widgets zeigen dann nichts mehr an.", "Neu erzeugen", make); else make();
      } }, st.widget_key ? "Schlüssel erneuern" : "Schlüssel erzeugen")),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Konto"),
      h("div", { class: "account-row" },
        h("span", { class: "user-initial", "aria-hidden": "true" }, (me.display_name || "?").trim()[0].toUpperCase()),
        h("div", {}, h("p", { class: "panel-title" }, me.display_name), h("p", { class: "meta-label" }, `@${me.username}`))),
      me.auth_mode === "none"
        ? h("p", { class: "hint" }, "Lokaler Modus ohne Anmeldung (AUTH_MODE=none).")
        : h("button", { type: "button", class: "btn btn--danger", onclick: () => performLogout(me) }, "Abmelden"),
      h("button", { type: "button", class: "btn btn--danger", onclick: () => deleteAccountSheet(me) }, "Konto und alle Daten löschen"),
      h("p", { class: "hint" }, "Löscht alle deine Habits, Einträge, Ziele, Schlüssel und Einstellungen auf diesem Server, endgültig. Gruppen bleiben für die anderen bestehen. Dein Login bei Authelia bleibt, er gehört dem Server-Admin. Sichere vorher den Export unter „Daten sichern“."),
      h("p", { class: "hint" }, "Tipp: Im Browser „Zum Home-Bildschirm“ wählen. Ein langer Druck auf das App-Symbol bietet Schnellaktionen wie „Alle erledigt“.")),
  ];
  const secTitle = (el) => el.querySelector("h2")?.textContent;
  const bySec = (names) => names.map((n) => sections.find((x) => secTitle(x) === n)).filter(Boolean);
  const THEME = { auto: "System", day: "Tag", night: "Nacht" };
  const PAGES = [
    ["konto", "Konto", me.display_name || me.username, ["Konto"]],
    ["darstellung", "Darstellung", THEME[prefs.theme] || "", ["Darstellung", "Menüleiste", "Hintergrund"]],
    ["benachrichtigungen", "Benachrichtigungen", "", ["Benachrichtigungen", "Tagestypen", "Tagesroutine", "Pause und Urlaub"]],
    ["privat", "Öffentlich", lockEnabled() ? "Sperre an" : "Sperre aus", ["Öffentliches Profil", "Sicherheit"]],
    ["kalender", "Kalender", st.caldav_configured ? "Eingerichtet" : "Nicht eingerichtet", ["Kalender-Abos", "Kalender (Radicale)"]],
    ["hilfe", "Hilfe", me.onboarding_state === "erledigt" ? "Einrichtung erledigt" : "", ["Einrichtung", "Tastenkürzel", "Version"]],
    ["daten", "Daten", "", ["Daten sichern", "Automationen", "Apple Health", "Bibliothek verknüpfen", "Widgets einbetten"]],
  ];
  const ps0 = await api.get("/api/public-settings").catch(() => null);
  const wanted = params.get("s");
  const current = PAGES.find((x) => x[0] === wanted);
  const desktopPage = current || PAGES[0];
  const list = h("nav", { class: "settings-list", "aria-label": "Einstellungen" }, PAGES.map(([id, title, value]) =>
    h("a", { class: "settings-row", href: `#/mehr?s=${id}`, title, "aria-current": current && current[0] === id ? "true" : null },
      h("span", { class: "panel-title" }, title),
      h("span", { class: "meta-label" }, value),
      h("span", { class: "chev", "aria-hidden": "true" }))),
    ps0?.enabled ? h("a", { class: "settings-row", href: `/u/${encodeURIComponent(ps0.username)}`, target: "_blank", rel: "noopener", title: "Meine öffentliche Seite ansehen" },
      h("span", { class: "panel-title" }, "Mein Profil"), h("span", { class: "meta-label" }, "Öffentliche Seite"), h("span", { class: "chev", "aria-hidden": "true" })) : null);
  const pageEl = h("div", { class: "settings-page stack" },
    h("a", { class: "back-link", href: "#/mehr", title: "Zurück zu den Einstellungen" }, h("span", { "aria-hidden": "true" }, "←"), " Einstellungen"),
    bySec(desktopPage[3]));
  root.replaceChildren();
  clear(root).append(pageHead("", "Einstellungen"), h("div", { class: `settings-layout${current ? " has-page" : ""}` }, list, pageEl));
  // Sprung aus der Suche: zum Abschnitt scrollen und ihn kurz hervorheben.
  const sec = params.get("sec");
  const target = sec && [...pageEl.querySelectorAll("section")].find((x) => secTitle(x) === sec);
  if (target) {
    target.id ||= `sec-${encodeURIComponent(sec)}`;
    target.setAttribute("tabindex", "-1");
    target.scrollIntoView({ block: "start" });
    target.focus({ preventScroll: true });
    target.classList.add("is-found");
    setTimeout(() => target.classList.remove("is-found"), 2500);
  }
}

/** Löschen des Kontos: erst nach Eingabe des eigenen Benutzernamens. */
function deleteAccountSheet(me) {
  const input = h("input", { class: "input", type: "text", autocomplete: "off", autocapitalize: "off", spellcheck: "false", "aria-label": "Benutzername zur Bestätigung" });
  const btn = h("button", { type: "button", class: "btn btn--danger", disabled: true }, "Endgültig löschen");
  input.addEventListener("input", () => { btn.disabled = input.value.trim() !== me.username; });
  const close = openSheet("Konto löschen?", [
    h("p", { class: "hint" }, `Alle Daten von @${me.username} werden endgültig gelöscht, auch in Radicale die Erinnerungen dieser Habits. Das lässt sich nicht rückgängig machen. Zur Bestätigung gib deinen Benutzernamen ein.`),
    input,
    h("div", { class: "sheet-actions" }, btn, h("button", { type: "button", class: "btn", onclick: () => close() }, "Abbrechen")),
  ]);
  btn.addEventListener("click", async () => {
    btn.disabled = true;
    const r = await guard(() => api.del("/api/account", { confirm: input.value.trim() }));
    if (r !== null) { btn.disabled = false; return; } // 204 liefert null, bei Fehler undefined (Toast ist schon da)
    localStorage.clear();
    if (me.auth_mode === "none") { close(); location.assign("/"); return; }
    close();
    performLogout(me);
  });
}
