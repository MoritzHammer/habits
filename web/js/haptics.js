// Haptisches Feedback. Android/Chrome: navigator.vibrate. iOS (Safari, PWA ab 17.4):
// ein Schalter (input switch) löst beim Umlegen einen Taptic-Impuls aus.
import { h } from "./util.js";
import { prefs } from "./prefs.js";

let iosLabel;
function iosTick() {
  if (!iosLabel) {
    const input = h("input", { type: "checkbox", tabIndex: -1 });
    input.setAttribute("switch", "");
    iosLabel = h("label", { "aria-hidden": "true", style: { position: "fixed", left: "-100px", top: "0", opacity: "0", "pointer-events": "none" } }, input);
    document.body.append(iosLabel);
  }
  iosLabel.click();
}

const canVibrate = typeof navigator.vibrate === "function";

function pulse(pattern) {
  if (!prefs.haptics) return;
  if (canVibrate) navigator.vibrate(pattern);
  else if (/iPhone|iPad/.test(navigator.userAgent)) {
    const beats = [].concat(pattern).filter((_, i) => i % 2 === 0);
    beats.forEach((_, i) => setTimeout(iosTick, i * 90));
  }
}

export const haptics = {
  tap: () => pulse(12),
  press: () => pulse(18),
  success: () => pulse([14, 40, 22]),
  streak: () => pulse([16, 50, 16, 50, 34]),
  celebrate: () => pulse([20, 60, 20, 60, 20, 60, 70]),
  undo: () => pulse(8),
  warn: () => pulse([30, 50, 30]),
};
