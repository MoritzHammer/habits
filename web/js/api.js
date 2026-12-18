import { toast } from "./ui.js";

/** Leert den Daten-Cache des Service Workers (Tagesdaten, Einstellungen), z. B. beim Abmelden. */
export async function clearDataCache() {
  try {
    if (!("caches" in window)) return;
    const keys = await caches.keys();
    await Promise.all(keys.filter((k) => k.startsWith("habits-data-")).map((k) => caches.delete(k)));
  } catch { /* Cache nicht verfügbar */ }
}

export class ApiError extends Error {
  constructor(message, status) {
    super(message);
    this.status = status;
  }
}

async function request(method, url, body) {
  let res;
  try {
    res = await fetch(url, {
      method,
      headers: body === undefined ? {} : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: "same-origin",
      redirect: "manual",
    });
  } catch (e) {
    const err = new ApiError("Keine Verbindung.");
    err.offline = true;
    throw err;
  }
  // Abgelaufene Authelia-Sitzung: Weiterleitung auf die Anmeldung erzwingen.
  if (res.type === "opaqueredirect" || res.status === 401) {
    // Sitzung ist weg: zwischengespeicherte Daten nicht länger lesbar lassen.
    await clearDataCache();
    if (!sessionStorage.getItem("habits.reauth")) {
      sessionStorage.setItem("habits.reauth", "1");
      location.reload();
    } else {
      window.dispatchEvent(new Event("habits:unauthorized"));
    }
    throw new ApiError("Bitte neu anmelden.", 401);
  }
  sessionStorage.removeItem("habits.reauth");
  if (method !== "GET" && res.ok) window.dispatchEvent(new Event("habits:changed"));
  if (res.status === 204) return null;
  const data = await res.json().catch(() => null);
  if (!res.ok) throw new ApiError(data?.error || `Fehler ${res.status}`, res.status);
  return data;
}

export const api = {
  get: (u) => request("GET", u),
  post: (u, b = {}) => request("POST", u, b),
  put: (u, b = {}) => request("PUT", u, b),
  del: (u) => request("DELETE", u),
};

/** Führt eine Aktion aus und zeigt Fehler als Toast. */
export async function guard(fn) {
  try {
    return await fn();
  } catch (e) {
    toast(e.message || "Das hat nicht geklappt.", { kind: "error" });
    return undefined;
  }
}
