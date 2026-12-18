import { h, icon } from "./util.js";

const host = () => document.getElementById("toasts");

/** Kurze Rückmeldung, optional mit Aktion (z. B. Rückgängig). */
export function toast(text, { action, onAction, gold = false, ms = 3600 } = {}) {
  const el = h("div", { class: `toast${gold ? " is-gold" : ""}`, role: "status" }, h("span", {}, text));
  if (action) {
    el.append(
      h("button", { type: "button", onclick: () => { el.remove(); onAction?.(); } }, action),
    );
  }
  host().append(el);
  setTimeout(() => el.remove(), ms);
  return el;
}

/** Unteres Sheet (am Desktop zentriert). Gibt `close` zurück. */
export function openSheet(title, body, { onClose } = {}) {
  const opener = document.activeElement;
  const close = () => {
    backdrop.remove();
    document.removeEventListener("keydown", onKey);
    onClose?.();
    if (opener && opener.isConnected) opener.focus?.();
  };
  const onKey = (e) => { if (e.key === "Escape") close(); };
  const sheet = h(
    "div", { class: "sheet", role: "dialog", "aria-modal": "true", "aria-label": title },
    h("div", { class: "row row--between" },
      h("h2", { class: "modal-title" }, title),
      h("button", { type: "button", class: "icon-btn", "aria-label": "Schließen", onclick: close }, icon("close")),
    ),
    h("div", { class: "stack", style: { "margin-top": "1rem" } }, body),
  );
  const backdrop = h("div", { class: "backdrop", onclick: (e) => { if (e.target === backdrop) close(); } }, sheet);
  document.body.append(backdrop);
  document.addEventListener("keydown", onKey);
  sheet.querySelector("input, button.btn, select")?.focus({ preventScroll: true });
  return close;
}

export function confirmSheet(title, text, label, onYes) {
  const close = openSheet(title, [
    h("p", { class: "hint" }, text),
    h("div", { class: "sheet-actions" },
      h("button", { type: "button", class: "btn btn--danger", onclick: () => { close(); onYes(); } }, label),
      h("button", { type: "button", class: "btn", onclick: () => close() }, "Abbrechen"),
    ),
  ]);
}
