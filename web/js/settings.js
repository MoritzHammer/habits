import { api, guard } from "./api.js";
import { h, clear } from "./util.js";
import { prefs } from "./prefs.js";
import { haptics } from "./haptics.js";
import { toast, confirmSheet } from "./ui.js";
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

export async function renderSettings(root) {
  let me, st;
  try {
    [me, st] = await Promise.all([api.get("/api/me"), api.get("/api/settings")]);
  } catch (e) {
    clear(root).append(h("p", { class: "hint" }, e.message));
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

  const saveCal = async () => {
    const body = { caldav_url: url.value, caldav_user: user.value, default_reminder_time: defTime.value || null, default_reminder_lead: Number(defLead.value) };
    if (pass.value) body.password = pass.value;
    const res = await guard(() => api.put("/api/settings", body));
    if (res) { pass.value = ""; status.textContent = res.caldav_configured ? "Gespeichert. Erinnerungen werden geschrieben." : "Gespeichert."; haptics.success(); }
    return res;
  };

  const importInput = h("input", { type: "file", accept: "application/json,.json", hidden: true, "aria-label": "JSON-Datei wählen", onchange: async () => {
    const file = importInput.files[0];
    importInput.value = "";
    if (!file) return;
    let data;
    try { data = JSON.parse(await file.text()); } catch { toast("Die Datei ist kein gültiges JSON"); return; }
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
        seg([["0", "Sofort"], ["60", "1 Minute"], ["300", "5 Minuten"]], String(lockDelay()), (v) => setLockDelay(Number(v))));
    }
    lockBox.append(h("p", { class: "hint" }, "Die Sperre gilt nur auf diesem Gerät und schützt vor fremdem Zugriff. Die Anmeldung am Server bleibt davon unberührt."));
  };
  paintLock();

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

  clear(root).append(h("div", { class: "stack" },
    h("h1", { class: "section-title" }, "Mehr"),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Darstellung"),
      seg([["auto", "System"], ["day", "Tag"], ["night", "Nacht"]], prefs.theme, (v) => { prefs.theme = v; }),
      toggle("Haptisches Feedback", "Vibration beim Abhaken", prefs.haptics, (v) => { prefs.haptics = v; if (v) haptics.success(); }),
      toggle("Animationen", "Funken und Konfetti", prefs.motion, (v) => { prefs.motion = v; })),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Sicherheit"), lockBox),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Kalender (Radicale)"),
      h("p", { class: "hint" }, "Habits mit Uhrzeit erscheinen als wiederkehrender Termin mit Erinnerung in diesem Kalender. Adresse des Kalenders, nicht des Servers."),
      h("div", { class: "field" }, h("label", { for: "def-time" }, "Standard-Erinnerungszeit für neue Habits"), defTime,
        h("p", { class: "hint" }, "Wird beim Anlegen vorausgefüllt. Leer lassen, wenn neue Habits keine Erinnerung bekommen sollen.")),
      h("div", { class: "field" }, h("label", { for: "def-lead" }, "Standard-Vorlaufzeit"), defLead),
      h("div", { class: "field" }, h("label", { for: "cal-url" }, "Kalender-URL"), url),
      h("div", { class: "field" }, h("label", { for: "cal-user" }, "Benutzer"), user),
      h("div", { class: "field" }, h("label", { for: "cal-pass" }, "Passwort"), pass),
      status,
      h("div", { class: "sheet-actions", style: { "margin-top": "0" } },
        h("button", { type: "button", class: "btn btn--primary", onclick: saveCal }, "Speichern"),
        h("button", { type: "button", class: "btn", onclick: async () => {
          if (!(await saveCal())) return;
          try { await api.post("/api/settings/caldav-test"); status.textContent = "Verbindung steht."; toast("Radicale erreichbar"); }
          catch (e) { status.textContent = e.message; haptics.warn(); }
        } }, "Verbindung testen"),
        h("button", { type: "button", class: "btn", onclick: async () => {
          const list = await guard(() => api.post("/api/sync"));
          if (!list) return;
          const bad = list.filter((x) => x.sync_status === "error" || x.sync_status === "nocal").length;
          toast(bad ? `${bad} Erinnerungen nicht gesendet` : "Erinnerungen aktualisiert");
        } }, "Erinnerungen neu schreiben"))),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Daten sichern"),
      h("p", { class: "hint" }, "Export enthält Habits, Einträge, Werte und Notizen. JSON lässt sich wieder importieren, CSV öffnet sich in jeder Tabellenkalkulation."),
      h("div", { class: "sheet-actions", style: { "margin-top": "0" } },
        h("a", { class: "btn", href: "/api/export", download: "" }, "Export als JSON"),
        h("a", { class: "btn", href: "/api/export?format=csv", download: "" }, "Export als CSV"),
        h("button", { type: "button", class: "btn", onclick: () => importInput.click() }, "Aus JSON importieren")),
      importInput,
      h("p", { class: "hint" }, "Beim Import bleiben vorhandene Habits mit gleichem Namen erhalten, ihre Einträge werden ergänzt.")),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Widgets einbetten"), keyBox,
      h("button", { type: "button", class: "btn", onclick: () => {
        const make = async () => { const r = await guard(() => api.post("/api/settings/widget-key")); if (r) paintKey(r.widget_key); };
        if (st.widget_key) confirmSheet("Neuen Schlüssel erzeugen?", "Bisher eingebettete Widgets zeigen dann nichts mehr an.", "Neu erzeugen", make); else make();
      } }, st.widget_key ? "Schlüssel erneuern" : "Schlüssel erzeugen")),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Konto"),
      h("p", {}, me.display_name),
      me.logout_url ? h("a", { class: "btn", href: me.logout_url }, "Abmelden") : null,
      h("p", { class: "hint" }, "Tipp: Im Browser „Zum Home-Bildschirm“ wählen. Ein langer Druck auf das App-Symbol bietet Schnellaktionen wie „Alle erledigt“.")),
  ));
}
