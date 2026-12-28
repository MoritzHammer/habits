// Beweisfoto: Foto aufnehmen, verkleinern und beim Abhaken hochladen.
import { api, guard } from "./api.js";
import { h } from "./util.js";
import { openSheet } from "./ui.js";

const MAX_SIDE = 1280;

/** Verkleinert ein Foto auf höchstens 1280 px (JPEG) und gibt Blob und Vorschau (data:) zurück. */
export async function shrink(file) {
  const bmp = await createImageBitmap(file, { imageOrientation: "from-image" });
  const k = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bmp.width * k));
  canvas.height = Math.max(1, Math.round(bmp.height * k));
  canvas.getContext("2d").drawImage(bmp, 0, 0, canvas.width, canvas.height);
  bmp.close?.();
  const blob = await new Promise((ok) => canvas.toBlob(ok, "image/jpeg", 0.82));
  if (!blob) throw new Error("Das Foto konnte nicht gelesen werden.");
  return { blob, preview: canvas.toDataURL("image/jpeg", 0.5) };
}

/**
 * Fragt das Beweisfoto ab und hakt das Habit damit ab.
 * Gibt die neue Tagesansicht zurück oder null, wenn abgebrochen wurde.
 */
export function openProofSheet(habit, date, mode) {
  return new Promise((resolve) => {
    let picked = null;
    let result = null;
    const input = h("input", { type: "file", accept: "image/*", capture: "environment", class: "sr-only", "aria-label": "Foto aufnehmen", onchange: async () => {
      const f = input.files?.[0];
      if (!f) return;
      try {
        picked = await shrink(f);
      } catch (e) {
        hint.textContent = e.message || "Das Foto konnte nicht gelesen werden.";
        return;
      }
      preview.src = picked.preview;
      preview.hidden = false;
      send.disabled = false;
      shoot.textContent = "Neues Foto";
    } });
    const preview = h("img", { class: "proof-preview", alt: "Vorschau deines Beweisfotos", hidden: true });
    const hint = h("p", { class: "hint" },
      `Mach ein Foto als Beweis für „${habit.title}“. Deine Freundesgruppen sehen es und können zweifeln. ${mode === "photo_ai" ? "Eine KI schaut zusätzlich, ob es passt (nur eine Einschätzung). " : ""}Nach der Aufbewahrungszeit der Gruppe wird es gelöscht.`);
    const shoot = h("button", { type: "button", class: "btn", onclick: () => input.click() }, "Foto aufnehmen");
    const send = h("button", { type: "button", class: "btn btn--primary", disabled: true, onclick: async () => {
      if (!picked) return;
      send.disabled = true;
      const fresh = await guard(() => api.put(`/api/habits/${habit.id}/proof?date=${encodeURIComponent(date)}`, picked.blob));
      if (fresh) {
        result = fresh;
        close();
      } else {
        send.disabled = false;
      }
    } }, "Senden und abhaken");
    const close = openSheet("Beweisfoto", [hint, input, preview, h("div", { class: "sheet-actions" }, send, shoot)], { onClose: () => resolve(result) });
  });
}
