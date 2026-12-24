// Synchron im <head> laden: setzt Tag oder Nacht vor dem ersten Zeichnen.
// mh_theme ist 'day' oder 'night'. Fehlt der Wert, gilt die Einstellung des Geräts.
(function () {
  var saved = null;
  try { saved = localStorage.getItem('mh_theme'); } catch (e) { /* Speicher gesperrt */ }
  var night = saved ? saved === 'night' : matchMedia('(prefers-color-scheme: dark)').matches;
  document.documentElement.classList.toggle('is-night', night);
})();
