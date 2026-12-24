// Einstellungen: Sperre, öffentliches Profil, Zugangsschlüssel, Widgets.
import { api, guard } from "./api.js";
import { h, fmtDate, clear, todayStr, addDays } from "./util.js";
import { haptics } from "./haptics.js";
import { toast, confirmSheet, openSheet } from "./ui.js";
import { seg, toggle } from "./settings-ui.js";
import { lockSupported, lockEnabled, lockDelay, setLockDelay, enableLock, disableLock } from "./lock.js";

export function accessBoxes(st) {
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
      const code = `<iframe src="${src}" width="320" height="${art === "heatmap" ? 220 : 180}" style="border:0"></iframe>`; // kit-ok: Text zum Kopieren, kein Element
      keyBox.append(h("div", { class: "stack-sm" },
        h("div", { class: "row row--between" }, h("span", { class: "panel-title" }, label),
          h("button", { type: "button", class: "btn btn--sm", onclick: async () => { try { await navigator.clipboard.writeText(code); toast("Code kopiert"); } catch { toast("Kopieren nicht möglich"); } } }, "Code kopieren")),
        h("pre", { class: "code" }, code)));
    }
    keyBox.append(h("p", { class: "hint" }, "Nur mit ?theme=night oder ?theme=day lässt sich das Farbschema erzwingen."));
  };
  paintKey(st.widget_key);

  return { lockBox, pubBox, tokenBox, keyBox };
}
