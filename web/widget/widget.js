import { renderWidget } from "/widget/render.js";
import { api } from "/kit/js/api.js";

const art = location.pathname.split("/").pop();
const key = new URLSearchParams(location.search).get("key") || "";
const root = document.getElementById("root");

async function load() {
  try {
    const data = await api.get(`/api/widget?key=${encodeURIComponent(key)}`, { cache: "no-store" });
    root.replaceChildren(renderWidget(art, data));
  } catch (e0) {
    const e = { message: e0.status === 401 ? "Widget-Schlüssel fehlt oder ist ungültig." : "Nicht erreichbar." };
    const p = document.createElement("p");
    p.className = "hint";
    p.textContent = e.message;
    root.replaceChildren(p);
  }
}
load();
setInterval(load, 5 * 60 * 1000);
