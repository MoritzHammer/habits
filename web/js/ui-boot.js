// Setzt Thema und Animationen vor dem ersten Paint (CSP verbietet Inline-Skripte).
(function () {
  try {
    var theme = localStorage.getItem("habits.theme") || "auto";
    var dark = theme === "night" || (theme === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "night" : "day";
    var width = localStorage.getItem("habits.width");
    if (width && width !== "full") document.documentElement.dataset.width = width;
    if (localStorage.getItem("habits.sidebar") === "off") document.documentElement.dataset.sidebar = "off";
    if (localStorage.getItem("habits.motion") === "off") document.documentElement.dataset.motion = "off";
  } catch (e) { /* localStorage gesperrt */ }
})();
