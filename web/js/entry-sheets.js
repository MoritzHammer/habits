import { h, longDate } from "./util.js";
import { haptics } from "./haptics.js";
import { burst } from "./fx.js";
import { openSheet, toast } from "./ui.js";

const fmtNum = (n) => String(Math.round(n * 100) / 100).replace(".", ",");

/** Eingabeblätter für Wert und Notiz eines Eintrags. ctx: date, rows, setEntry, setHalf, flash. */
export function entrySheets({ date, rows, setEntry, setHalf, flash }) {
  function valueSheet(item) {
    const hb = item.habit;
    const input = h("input", { class: "input", type: "number", inputMode: "decimal", step: "any", min: 0, value: item.value ?? "", "aria-label": `Wert${hb.unit ? ` in ${hb.unit}` : ""}` });
    const close = openSheet(hb.title, [
      h("div", { class: "field" }, h("label", {}, `Wert${hb.unit ? ` (${hb.unit})` : ""}, Ziel ${fmtNum(hb.target)}`), input),
      h("div", { class: "sheet-actions" },
        hb.mode !== "quit" && h("button", { type: "button", class: "btn", onclick: () => { close(); setHalf(item); } }, `Hälfte (${fmtNum(hb.target / 2)})`),
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          const v = Number(String(input.value).replace(",", "."));
          if (input.value === "" || !Number.isFinite(v) || v < 0) {
            input.setAttribute("aria-invalid", "true");
            input.focus();
            toast("Bitte eine Zahl eingeben", { kind: "error" });
            return;
          }
          close();
          const done = hb.mode === "quit" ? v <= hb.target : v >= hb.target || (hb.minimal_target != null && v >= hb.minimal_target);
          const fresh = await setEntry(hb.id, { value: v, done });
          if (fresh && done) { haptics.success(); burst(rows.get(hb.id).main.querySelector(".check"), hb.color); }
          if (fresh) {
            toast(`${fmtNum(v)}${hb.unit ? ` ${hb.unit}` : ""} gespeichert${done ? ", Ziel erreicht" : `, Ziel ${fmtNum(hb.target)}`}.`, { kind: "ok" });
            flash(hb.id);
          }
        } }, "Speichern"),
      ),
    ]);
  }

  function noteSheet(item) {
    const hb = item.habit;
    const area = h("textarea", { class: "input", rows: 4, maxLength: 500, "aria-label": "Notiz", placeholder: "Wie war es heute?" });
    area.value = item.note || "";
    const close = openSheet(`Notiz: ${hb.title}`, [
      h("div", { class: "field" }, h("label", {}, longDate(date)), area),
      h("div", { class: "sheet-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          close();
          const fresh = await setEntry(hb.id, { done: item.done, skip: item.skipped, value: item.value ?? undefined, note: area.value });
          if (fresh) { toast(area.value.trim() ? "Notiz gespeichert." : "Notiz entfernt.", { kind: "ok" }); flash(hb.id); }
        } }, "Notiz speichern"),
      ),
    ]);
  }
  return { valueSheet, noteSheet };
}
