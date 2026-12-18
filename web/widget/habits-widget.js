// Habits: iPhone-Widget für die App Scriptable (https://scriptable.app, kostenlos).
// Zeigt Habits auf dem Home- oder Sperrbildschirm. Ein Tipp erhöht das Habit (Zahl +1, Ja/Nein erledigt).
// Widget-Parameter (Widget bearbeiten): Name des Habits, z. B. "Wasser"; "auswahl" für ein Widget, das beim Tippen alle Habits zur Auswahl zeigt.
// Leer: Liste der Habits des Tages (Tipp auf eine Zeile erhöht sie, Tipp auf die Kopfzeile oder den Rand öffnet die Auswahl).
// Beim ersten Start in der App fragt das Skript nach Adresse und Schlüssel (Einstellungen, Daten, Automationen).
// Beides liegt nur im iOS-Schlüsselbund, nicht in diesem Skript.

const K_URL = "habits.url";
const K_TOKEN = "habits.token";
const INK = new Color("#111111");
const PAPER = new Color("#f4f1ea");
const RED = new Color("#d62718");
const DONE = new Color("#1f5fbf");

async function ask(title, message, placeholder) {
  const a = new Alert();
  a.title = title;
  a.message = message;
  a.addTextField(placeholder, "");
  a.addAction("Speichern");
  a.addCancelAction("Abbrechen");
  const i = await a.presentAlert();
  return i === 0 ? a.textFieldValue(0).trim() : null;
}

async function ensureConfig() {
  if (Keychain.contains(K_URL) && Keychain.contains(K_TOKEN)) return true;
  if (!config.runsInApp) return false;
  const url = await ask("Adresse der App", "Zum Beispiel https://habits.example.com", "https://");
  if (!url) return false;
  const token = await ask("Schlüssel", "Aus der App: Einstellungen, Daten, Automationen. Beginnt mit hbt_", "hbt_");
  if (!token) return false;
  Keychain.set(K_URL, url.replace(/\/+$/, ""));
  Keychain.set(K_TOKEN, token);
  return true;
}

async function call(path, method, body) {
  const r = new Request(Keychain.get(K_URL) + path);
  r.method = method;
  r.headers = { Authorization: "Bearer " + Keychain.get(K_TOKEN), "Content-Type": "application/json" };
  if (body) r.body = JSON.stringify(body);
  const json = await r.loadJSON();
  const code = r.response ? r.response.statusCode : 0;
  if (code >= 400) throw new Error((json && json.error) || "Fehler " + code);
  return json;
}

const list = () => call("/api/hook", "GET");

function fmt(h) {
  if (h.kind === "count") return h.value + (h.target ? " / " + h.target : "") + (h.unit ? " " + h.unit : "");
  return h.done ? "erledigt" : "offen";
}

// Erhöht ein Habit: Zahl-Habits um 1, Ja/Nein-Habits werden erledigt.
async function bump(h) {
  const body = h.kind === "count" ? { habit: h.id, value: (h.value || 0) + 1 } : { habit: h.id, done: true };
  return call("/api/hook", "POST", body);
}

function runUrl(extra) {
  return "scriptable:///run/" + encodeURIComponent(Script.name()) + "?" + extra;
}

function find(habits, name) {
  const t = (name || "").trim().toLowerCase();
  if (!t) return null;
  return habits.find((h) => h.title.toLowerCase() === t) || habits.find((h) => h.title.toLowerCase().includes(t));
}

function addRow(stack, h, size) {
  const row = stack.addStack();
  row.centerAlignContent();
  row.url = runUrl("inc=" + h.id);
  const more = h.open || h.kind === "count";
  const mark = row.addText(more ? "+" : "✓");
  mark.font = Font.boldSystemFont(size + 2);
  mark.textColor = h.open ? RED : DONE;
  row.addSpacer(6);
  const t = row.addText(h.title);
  t.font = Font.semiboldSystemFont(size);
  t.textColor = INK;
  t.lineLimit = 1;
  row.addSpacer();
  const v = row.addText(fmt(h));
  v.font = Font.systemFont(size - 2);
  v.textColor = Color.gray();
}

async function buildWidget(param) {
  const w = new ListWidget();
  w.backgroundColor = PAPER;
  w.refreshAfterDate = new Date(Date.now() + 15 * 60 * 1000);
  let data;
  try {
    data = await list();
  } catch (e) {
    const t = w.addText("Habits nicht erreichbar");
    t.font = Font.boldSystemFont(13);
    t.textColor = RED;
    const m = w.addText(String(e.message || e));
    m.font = Font.systemFont(11);
    return w;
  }
  if ((param || "").trim().toLowerCase() === "auswahl") {
    w.url = runUrl("pick=1");
    const t = w.addText("Habit erhöhen");
    t.font = Font.boldSystemFont(15);
    t.textColor = INK;
    w.addSpacer();
    const v = w.addText("+");
    v.font = Font.boldSystemFont(44);
    v.textColor = RED;
    const sub = w.addText(data.open + " offen, Tipp zum Wählen");
    sub.font = Font.systemFont(11);
    sub.textColor = Color.gray();
    return w;
  }
  const one = find(data.habits, param);
  if (one) {
    w.url = runUrl("inc=" + one.id);
    const t = w.addText(one.title);
    t.font = Font.boldSystemFont(15);
    t.textColor = INK;
    t.lineLimit = 2;
    w.addSpacer();
    const v = w.addText(one.kind === "count" ? String(one.value) : one.done ? "✓" : "+");
    v.font = Font.boldSystemFont(38);
    v.textColor = one.open ? RED : DONE;
    const sub = w.addText(one.kind === "count" ? fmt(one) : "Serie " + (one.streak || 0));
    sub.font = Font.systemFont(11);
    sub.textColor = Color.gray();
    return w;
  }
  const size = config.widgetFamily || "medium";
  const max = size === "small" ? 3 : size === "large" ? 9 : 4;
  w.url = runUrl("pick=1");
  const head = w.addText(data.open + " von " + data.total + " offen");
  head.font = Font.boldSystemFont(12);
  head.textColor = INK;
  w.addSpacer(6);
  const sorted = [...data.habits].sort((a, b) => Number(b.open) - Number(a.open));
  sorted.slice(0, max).forEach((h) => {
    addRow(w, h, size === "small" ? 12 : 14);
    w.addSpacer(4);
  });
  return w;
}

async function pick() {
  const data = await list();
  // Alle Habits zur Auswahl: offene zuerst, Zahl-Habits auch wenn schon eingetragen (man kann weiter erhöhen).
  const open = data.habits.filter((h) => h.open || h.kind === "count").sort((a, b) => Number(b.open) - Number(a.open));
  if (!open.length) {
    const a = new Alert();
    a.title = "Alles erledigt";
    a.addCancelAction("OK");
    await a.presentAlert();
    return;
  }
  const a = new Alert();
  a.title = "Welches Habit erhöhen?";
  open.forEach((h) => a.addAction(h.label));
  a.addCancelAction("Abbrechen");
  const i = await a.presentSheet();
  if (i >= 0) await done(open[i]);
}

async function done(h) {
  const r = await bump(h);
  const n = new Notification();
  n.title = r.habit;
  n.body = "Eingetragen. Serie " + (r.streak || 0) + ", noch offen: " + r.open_today;
  await n.schedule();
}

const ok = await ensureConfig();
if (!ok) {
  if (config.runsInWidget) {
    const w = new ListWidget();
    w.addText("Skript einmal in Scriptable öffnen und Adresse und Schlüssel eintragen.");
    Script.setWidget(w);
  }
} else if (config.runsInWidget) {
  Script.setWidget(await buildWidget(args.widgetParameter));
} else if (args.queryParameters && args.queryParameters.pick) {
  await pick();
} else if (args.queryParameters && args.queryParameters.inc) {
  const data = await list();
  const h = data.habits.find((x) => String(x.id) === args.queryParameters.inc);
  if (h) await done(h);
} else {
  await pick();
}
Script.complete();
