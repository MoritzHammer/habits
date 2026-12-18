// App-Sperre per Geräte-Biometrie (WebAuthn, Plattform-Authenticator: Face ID, Touch ID, Passcode).
// Die Prüfung läuft nur auf diesem Gerät und schützt vor fremdem Zugriff auf ein entsperrtes Handy.
// Sie ersetzt nicht die Anmeldung am Server (Authelia).
import { h } from "./util.js";

const KEY = "habits.lock";
const DELAY_KEY = "habits.lockdelay";
const SEEN_KEY = "habits.lockseen";
const b64 = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const unb64 = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const rand = (n) => crypto.getRandomValues(new Uint8Array(n));

function read(k) { try { return localStorage.getItem(k); } catch { return null; } }
function write(k, v) { try { if (v == null) localStorage.removeItem(k); else localStorage.setItem(k, v); } catch { /* ignorieren */ } }

export async function lockSupported() {
  try {
    return !!(window.PublicKeyCredential && window.isSecureContext && (await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()));
  } catch { return false; }
}

export const lockEnabled = () => !!read(KEY);
/** Sekunden im Hintergrund, nach denen gesperrt wird (0 = immer). */
export const lockDelay = () => { const v = read(DELAY_KEY); return v == null ? 300 : Number(v); };
export const setLockDelay = (s) => write(DELAY_KEY, String(s));

export async function enableLock() {
  const cred = await navigator.credentials.create({
    publicKey: {
      challenge: rand(32),
      rp: { name: "Habits" },
      user: { id: rand(16), name: "habits", displayName: "Habits" },
      pubKeyCredParams: [{ type: "public-key", alg: -7 }, { type: "public-key", alg: -257 }],
      authenticatorSelection: { authenticatorAttachment: "platform", userVerification: "required", residentKey: "discouraged" },
      timeout: 60000,
    },
  });
  if (!cred) throw new Error("Es wurde kein Schlüssel angelegt.");
  write(KEY, b64(cred.rawId));
}

export async function disableLock() {
  await verify();
  write(KEY, null);
}

async function verify() {
  const id = read(KEY);
  if (!id) return true;
  // Die Face-ID-Abfrage schickt die Seite kurz in den Hintergrund, das darf nicht erneut sperren.
  verifying = true;
  try {
    const res = await navigator.credentials.get({
      publicKey: { challenge: rand(32), allowCredentials: [{ type: "public-key", id: unb64(id), transports: ["internal"] }], userVerification: "required", timeout: 60000 },
    });
    if (!res) throw new Error("Nicht bestätigt.");
    write(SEEN_KEY, String(Date.now()));
    return true;
  } finally {
    setTimeout(() => { verifying = false; }, 1500);
  }
}

let overlay = null;
let verifying = false;

function setInert(on) {
  for (const el of document.body.children) {
    if (el === overlay || el.id === "toasts" || el.tagName === "SCRIPT") continue;
    el.inert = on;
  }
}

export function showLock() {
  if (overlay || !lockEnabled()) return;
  const msg = h("p", { class: "hint", role: "status" }, "Mit Gesichts-, Fingerabdruck oder Gerätecode entsperren.");
  const btn = h("button", { type: "button", class: "btn btn--primary", onclick: () => unlock() }, "Entsperren");
  overlay = h("div", { class: "lock", role: "dialog", "aria-modal": "true", "aria-label": "App gesperrt" },
    h("div", { class: "lock-box stack" }, h("h1", { class: "section-title" }, "Gesperrt"), msg, btn));
  document.body.append(overlay);
  setInert(true);
  btn.focus({ preventScroll: true });

  async function unlock() {
    btn.disabled = true;
    try {
      await verify();
      setInert(false);
      overlay.remove();
      overlay = null;
    } catch (e) {
      btn.disabled = false;
      msg.textContent = e?.name === "NotAllowedError" ? "Abgebrochen. Noch einmal versuchen." : "Das hat nicht geklappt. Noch einmal versuchen.";
    }
  }
  unlock();
}

/** Sperrt beim Start und wenn die App länger als die eingestellte Zeit im Hintergrund war. */
export function initLock() {
  const seen = Number(read(SEEN_KEY) || 0);
  // Kurz nach der letzten Nutzung (innerhalb der Sperrzeit) bleibt die App beim Öffnen offen.
  if (!(lockDelay() > 0 && seen && Date.now() - seen < lockDelay() * 1000)) showLock();
  let hiddenAt = 0;
  document.addEventListener("visibilitychange", () => {
    if (verifying || !lockEnabled()) return;
    if (document.visibilityState === "hidden") {
      hiddenAt = Date.now();
      write(SEEN_KEY, String(hiddenAt));
      if (lockDelay() === 0) showLock();
    } else if (hiddenAt && (Date.now() - hiddenAt) / 1000 >= lockDelay()) {
      showLock();
    }
  });
}
