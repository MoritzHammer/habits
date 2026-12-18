// Setzt Thema und Animationen vor dem ersten Paint (CSP verbietet Inline-Skripte).
(function () {
  try {
    var theme = localStorage.getItem("habits.theme") || "auto";
    var dark = theme === "night" || (theme === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "night" : "day";
    var width = localStorage.getItem("habits.width");
    if (width && width !== "full") document.documentElement.dataset.width = width;
    if (localStorage.getItem("habits.sidebar") === "off") document.documentElement.dataset.sidebar = "off";
    if (localStorage.getItem("habits.sidebarSide") === "right") document.documentElement.dataset.sidebarSide = "right";
    var bg = JSON.parse(localStorage.getItem("habits.bg") || "{}") || {};
    var gradients = ["schlicht", "sanft", "warm", "kuehl", "bauhaus", "aurora", "sonnenuntergang"];
    var style = bg.bg || "sanft";
    document.documentElement.dataset.bg = style;
    document.documentElement.dataset.bgKind = gradients.indexOf(style) < 0 ? "svg" : "";
    if (typeof bg.int === "number") document.documentElement.style.setProperty("--bg-int", String(bg.int));
    if (localStorage.getItem("habits.motion") === "off") document.documentElement.dataset.motion = "off";
  } catch (e) { /* localStorage gesperrt */ }
})();
