// Reihenfolge der Heute-Ansicht: Dringlichkeit und verkettete Habits.

/** Kleiner Wert = dringender: Wochenziel nur noch knapp erreichbar, überfällig, mit Uhrzeit, Wochenziel, Rest. */
export function urgency(i, date, isToday) {
  const nowMin = new Date().getHours() * 60 + new Date().getMinutes();
  const mins = (t) => { const [a, b] = t.split(":"); return Number(a) * 60 + Number(b); };
  let daysLeft = 7;
  if (i.week) { const idx = i.week.findIndex((c) => c.d === date); if (idx >= 0) daysLeft = 7 - idx; }
  const remaining = i.week_target ? Math.max(0, i.week_target - (i.week_done || 0)) : 0;
  if (i.week_target && remaining >= daysLeft) return (daysLeft - remaining) / 100;
  if (i.slot) {
    const end = i.slot.to ? mins(i.slot.to) : mins(i.slot.from);
    if (isToday && nowMin > end) return 1 + (nowMin - end) / 10000;
    return 2 + mins(i.slot.from) / 10000;
  }
  if (i.week_target) return 3 + (daysLeft - remaining) / 100;
  return 4;
}

/** Habits, die auf ein anderes folgen, stehen direkt hinter diesem. */
export function chained(items) {
  const ids = new Set(items.map((i) => i.habit.id));
  const out = [];
  const place = (it, depth = 0) => {
    out.push(it);
    if (depth > 10) return;
    for (const f of items.filter((x) => x.habit.after_id === it.habit.id && !out.includes(x))) place(f, depth + 1);
  };
  for (const it of items) if (!it.habit.after_id || !ids.has(it.habit.after_id)) place(it);
  for (const it of items) if (!out.includes(it)) out.push(it);
  return out;
}
