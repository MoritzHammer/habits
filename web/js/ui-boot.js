// Setzt Thema und Animationen vor dem ersten Paint (CSP verbietet Inline-Skripte).
(function () {
  try {
    // Die öffentliche Seite (public.html, data-guest) folgt immer dem Gerät des Besuchers, nicht der Wahl in der App.
    var guest = document.documentElement.hasAttribute("data-guest");
    var system = window.matchMedia("(prefers-color-scheme: dark)");
    var theme = (!guest && localStorage.getItem("habits.theme")) || "auto";
    var paint = function () {
      var dark = theme === "night" || (theme === "auto" && system.matches);
      document.documentElement.dataset.theme = dark ? "night" : "day";
      document.documentElement.classList.toggle("is-night", dark);
    };
    paint();
    if (guest) system.addEventListener("change", paint);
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
