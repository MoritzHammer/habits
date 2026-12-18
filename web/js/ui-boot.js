// Setzt Thema und Animationen vor dem ersten Paint (CSP verbietet Inline-Skripte).
(function () {
  try {
    var theme = localStorage.getItem("habits.theme") || "auto";
    var dark = theme === "night" || (theme === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "night" : "day";
    if (localStorage.getItem("habits.motion") === "off") document.documentElement.dataset.motion = "off";
  } catch (e) { /* localStorage gesperrt */ }
})();
