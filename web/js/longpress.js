// Tippen = Hauptaktion, langes Drücken (oder Rechtsklick, Kontexttaste) = Aktionsmenü.
import { haptics } from "./haptics.js";

export function pressable(el, { onTap, onLong, ms = 460, slop = 10 }) {
  let timer = null;
  let start = null;
  let fired = false;
  let handled = false;

  const cancel = () => {
    clearTimeout(timer);
    timer = null;
    el.classList.remove("is-pressing");
  };

  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    fired = false;
    handled = true;
    start = { x: e.clientX, y: e.clientY };
    el.classList.add("is-pressing");
    timer = setTimeout(() => {
      fired = true;
      cancel();
      haptics.press();
      onLong(e);
    }, ms);
  });
  el.addEventListener("pointermove", (e) => {
    if (timer && start && Math.hypot(e.clientX - start.x, e.clientY - start.y) > slop) cancel();
  });
  el.addEventListener("pointerup", () => {
    const wasPending = timer !== null;
    cancel();
    if (wasPending && !fired) onTap();
  });
  el.addEventListener("pointercancel", cancel);
  el.addEventListener("pointerleave", cancel);
  el.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (!fired) {
      fired = true;
      cancel();
      haptics.press();
      onLong(e);
    }
  });
  // Tastatur: Enter/Leertaste lösen click ohne Zeiger aus.
  el.addEventListener("click", (e) => {
    if (handled && e.detail !== 0) { handled = false; return; }
    if (e.detail === 0) onTap();
  });
}
