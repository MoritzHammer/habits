// Gemeinsame Bausteine der Einstellungsseiten.
import { h } from "./util.js";

export function seg(options, value, onChange) {
  const box = h("div", { class: "seg", role: "group" });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
  options.forEach(([v, label]) => box.append(h("button", { type: "button", dataset: { v }, onclick: () => { paint(v); onChange(v); } }, label)));
  paint(value);
  return box;
}

export function toggle(label, hint, checked, onChange) {
  const input = h("input", { type: "checkbox", checked, role: "switch", onchange: () => onChange(input.checked) });
  return h("label", { class: "switch" }, h("span", {}, h("span", { class: "panel-title" }, label), hint ? h("br") : null, hint ? h("span", { class: "meta-label" }, hint) : null), input);
}
