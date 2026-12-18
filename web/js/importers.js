// Importe aus anderen Apps. Alles passiert im Browser, der Server bekommt das eigene Importformat.

/** CSV in Zeilen und Zellen zerlegen (Anführungszeichen, Komma oder Semikolon). */
export function parseCsv(text) {
  const src = text.replace(/^\uFEFF/, "");
  const first = src.split(/\r?\n/, 1)[0] || "";
  const sep = (first.match(/;/g) || []).length > (first.match(/,/g) || []).length ? ";" : ",";
  const rows = [];
  let row = [], cell = "", q = false;
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (q) {
      if (c === '"') { if (src[i + 1] === '"') { cell += '"'; i++; } else q = false; } else cell += c;
    } else if (c === '"') q = true;
    else if (c === sep) { row.push(cell); cell = ""; }
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && src[i + 1] === "\n") i++;
      row.push(cell); cell = "";
      if (row.some((x) => x !== "")) rows.push(row);
      row = [];
    } else cell += c;
  }
  row.push(cell);
  if (row.some((x) => x !== "")) rows.push(row);
  return rows;
}

const DAY = /^\d{4}-\d{2}-\d{2}$/;

/**
 * Loop Habit Tracker (Checkmarks.csv): erste Spalte Date, dann eine Spalte je Habit.
 * 2 und 1 heißt erledigt, 3 übersprungen, 0 und -1 nichts. Eigener CSV-Export (habit,datum,status,wert,notiz) geht auch.
 */
export function csvToImport(text) {
  const rows = parseCsv(text);
  if (rows.length < 2) return null;
  const head = rows[0].map((x) => x.trim());
  const byTitle = new Map();
  const habit = (title) => {
    if (!byTitle.has(title)) byTitle.set(title, { title: title.slice(0, 60), checks: [] });
    return byTitle.get(title);
  };
  if (head[0].toLowerCase() === "date" && head.length > 1) {
    for (const r of rows.slice(1)) {
      const day = (r[0] || "").trim();
      if (!DAY.test(day)) continue;
      head.slice(1).forEach((name, i) => {
        if (!name) return;
        const v = Number((r[i + 1] || "").trim());
        if (!Number.isFinite(v) || v === 0 || v === -1) return;
        habit(name).checks.push({ day, status: v === 3 ? "skip" : "done" });
      });
    }
    // Spalten ohne Eintrag trotzdem anlegen.
    head.slice(1).forEach((name) => { if (name) habit(name); });
  } else if (head[0].toLowerCase() === "habit" && head[1]?.toLowerCase() === "datum") {
    for (const r of rows.slice(1)) {
      const title = (r[0] || "").trim(), day = (r[1] || "").trim();
      if (!title || !DAY.test(day)) continue;
      const value = r[3] !== undefined && r[3] !== "" ? Number(r[3]) : undefined;
      habit(title).checks.push({ day, status: r[2] || "done", value: Number.isFinite(value) ? value : undefined, note: r[4] || "" });
    }
  } else return null;
  const habits = [...byTitle.values()].map((x) => {
    const days = x.checks.map((c) => c.day).sort();
    return { ...x, start_date: days[0] || null };
  });
  return habits.length ? { format: "habits", habits } : null;
}
