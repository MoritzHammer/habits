// Kurze Belohnungs-Animationen aus Bauhaus-Formen. Web Animations API, keine Bibliothek.
import { h, colorVar } from "./util.js";
import { reducedMotion } from "./prefs.js";

let layer;
function getLayer() {
  if (!layer || !layer.isConnected) {
    layer = h("div", { class: "fx-layer", "aria-hidden": "true" });
    document.body.append(layer);
  }
  return layer;
}

const PALETTE = ["var(--red)", "var(--blue)", "var(--yellow)", "var(--green)", "var(--ink)"];

function piece(color, shape) {
  return h("span", { class: `fx fx--${shape}`, style: { "--fx": color } });
}

function fly(el, x, y, dx, dy, rot, ms, gravity = 0) {
  el.style.left = `${x}px`;
  el.style.top = `${y}px`;
  getLayer().append(el);
  const anim = el.animate(
    [
      { transform: "translate(0,0) rotate(0deg) scale(1)", opacity: 1 },
      { transform: `translate(${dx}px, ${dy + gravity * 0.35}px) rotate(${rot * 0.6}deg) scale(1)`, opacity: 1, offset: 0.55 },
      { transform: `translate(${dx * 1.15}px, ${dy + gravity}px) rotate(${rot}deg) scale(.4)`, opacity: 0 },
    ],
    { duration: ms, easing: "cubic-bezier(.2,.7,.3,1)" },
  );
  anim.onfinish = () => el.remove();
}

/** Kleiner Funkenkranz um das Abhak-Feld. */
export function burst(target, color) {
  if (reducedMotion()) return;
  const r = target.getBoundingClientRect();
  const cx = r.left + r.width / 2;
  const cy = r.top + r.height / 2;
  const c = color ? colorVar(color) : "var(--green)";
  const shapes = ["square", "round", "tri"];
  for (let i = 0; i < 10; i++) {
    const a = (Math.PI * 2 * i) / 10 + Math.random() * 0.4;
    const dist = 34 + Math.random() * 26;
    fly(piece(i % 3 === 0 ? "var(--yellow)" : c, shapes[i % 3]), cx - 5, cy - 5, Math.cos(a) * dist, Math.sin(a) * dist, Math.random() * 240 - 120, 520 + Math.random() * 160);
  }
}

/** Konfetti über den ganzen Bildschirm, wenn alles erledigt ist. */
export function confetti() {
  if (reducedMotion()) return;
  const w = window.innerWidth;
  const shapes = ["square", "round", "tri"];
  for (let i = 0; i < 46; i++) {
    const fromLeft = i % 2 === 0;
    const x = fromLeft ? w * 0.1 : w * 0.9;
    const y = window.innerHeight * 0.62;
    const dx = (fromLeft ? 1 : -1) * (40 + Math.random() * w * 0.45);
    const dy = -(120 + Math.random() * window.innerHeight * 0.42);
    fly(piece(PALETTE[i % PALETTE.length], shapes[i % 3]), x, y, dx, dy, Math.random() * 720 - 360, 1100 + Math.random() * 700, 260 + Math.random() * 180);
  }
}

export function pop(el, cls = "pop") {
  if (reducedMotion()) return;
  el.classList.remove(cls);
  void el.offsetWidth;
  el.classList.add(cls);
  el.addEventListener("animationend", () => el.classList.remove(cls), { once: true });
}
