import { renderWidget } from "/widget/render.js";

const art = location.pathname.split("/").pop();
const key = new URLSearchParams(location.search).get("key") || "";
const root = document.getElementById("root");

async function load() {
  try {
    const res = await fetch(`/api/widget?key=${encodeURIComponent(key)}`, { cache: "no-store" });
    if (!res.ok) throw new Error(res.status === 401 ? "Widget-Schlüssel fehlt oder ist ungültig." : "Nicht erreichbar.");
    root.replaceChildren(renderWidget(art, await res.json()));
  } catch (e) {
    const p = document.createElement("p");
    p.className = "hint";
    p.textContent = e.message;
    root.replaceChildren(p);
  }
}
load();
setInterval(load, 5 * 60 * 1000);
