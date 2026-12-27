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
import { lockEnabled } from "./lock.js";
import { seg, toggle } from "./settings-ui.js";
import { notifyBoxes } from "./settings-notify.js";
import { accessBoxes } from "./settings-access.js";
import { subsBox } from "./settings-subs.js";
import { importPreviewSheet } from "./datacare.js";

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
  const diag = h("div", { class: "stack-sm", role: "status" });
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
    const preview = await guard(() => api.post("/api/import", { ...data, dry_run: true }));
    if (!preview) return;
    importPreviewSheet(preview, async () => {
      const r = await guard(() => api.post("/api/import", data));
      if (r) { haptics.success(); toast(`${r.created} neu, ${r.matched} vorhanden, ${r.checks} Einträge`); }
    });
  } });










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

  const { pushBox, quietBox, ntfyBox, pauseBox, routineBox } = notifyBoxes();
  const { lockBox, pubBox, tokenBox, keyBox } = accessBoxes(st);
  const { subBox } = subsBox();

  const sections = [
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Darstellung"),
      seg([["auto", "System"], ["day", "Tag"], ["night", "Nacht"]], prefs.theme, (v) => { prefs.theme = v; }),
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
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Benachrichtigungen"), pushBox, quietBox, ntfyBox),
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
      diag,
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
          const r = await guard(() => api.get("/api/settings/caldav-diagnose"));
          if (!r) return;
          const c = r.collection;
          const lines = [
            c.reachable ? "Radicale ist erreichbar." : `Radicale nicht erreichbar: ${c.error || "unbekannt"}`,
            c.reachable ? `Darstellung: ${r.mode === "todo" ? "Erinnerungen" : "Termine"}. In der Sammlung liegen ${c.resources} Einträge.` : "",
            c.reachable && r.mode === "todo" && c.accepts_todo === false ? "Achtung: Diese Sammlung nimmt keine Erinnerungen an. „Eigene Sammlung anlegen“ mit Darstellung Erinnerungen erzeugt eine passende." : "",
            c.reachable && r.mode !== "todo" && c.accepts_event === false ? "Achtung: Diese Sammlung nimmt keine Termine an." : "",
            ...r.habits.map((x) => `${x.state === "ok" ? "✓" : x.state === "skip" ? "–" : "!"} ${x.title}: ${x.text}`),
          ].filter(Boolean);
          diag.replaceChildren(...lines.map((l) => h("p", { class: "hint" }, l)));
        } }, "Prüfen, was ankommt"),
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
        me.is_admin ? h("a", { class: "btn", href: "/api/backup", download: "" }, "SQLite-Sicherung") : null,
        h("button", { type: "button", class: "btn", onclick: () => importInput.click() }, "Importieren (JSON, Loop-CSV)"),
        h("a", { class: "btn", href: "#/daten" }, "Datenpflege")),
      importInput,
      h("p", { class: "hint" }, "Vor dem Import siehst du eine Vorschau. Vorhandene Habits mit gleichem Namen bleiben erhalten, ihre Einträge werden ergänzt, am selben Tag gewinnt die Datei. Unter „Datenpflege“ findest du Aufräumen, Zusammenführen und die Eintragsliste.")),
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
        h("div", {}, h("p", { class: "panel-title" }, me.display_name), h("p", { class: "meta-label" }, `@${me.username}${me.timezone ? `, ${me.timezone}` : ""}`))),
      me.auth_mode === "demo"
        ? h("p", { class: "hint" }, "Das ist ein Demo-Konto. Mit „Neu starten“ oben bekommst du frische Beispieldaten.")
        : me.auth_mode === "none"
          ? h("p", { class: "hint" }, "Lokaler Modus ohne Anmeldung (AUTH_MODE=none).")
          : h("button", { type: "button", class: "btn btn--danger", onclick: () => performLogout(me) }, "Abmelden"),
      ...(me.auth_mode === "demo" ? [] : [h("button", { type: "button", class: "btn btn--danger", onclick: () => deleteAccountSheet(me) }, "Konto und alle Daten löschen")]),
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
