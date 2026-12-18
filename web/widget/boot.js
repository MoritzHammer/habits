// Thema der Widget-Seite: ?theme=night|day, sonst Systemeinstellung.
(function () {
  var t = new URLSearchParams(location.search).get("theme");
  var dark = t ? t === "night" : window.matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.dataset.theme = dark ? "night" : "day";
})();
