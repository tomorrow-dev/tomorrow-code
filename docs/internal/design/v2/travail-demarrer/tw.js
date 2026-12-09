/* Mockup chrome only: theme toggle, state switch, language link. Query: ?theme=light ?state=empty ?clean=1 */
(function () {
  var q = new URLSearchParams(location.search);
  var root = document.documentElement;
  var fr = root.lang === "fr";
  root.dataset.theme = q.get("theme") || localStorage.getItem("tw-theme") || "dark";
  if (q.get("clean")) root.classList.add("tw-clean");
  function setTheme(t) { root.dataset.theme = t; localStorage.setItem("tw-theme", t); paint(); }
  var states = (document.body.dataset.states || "").split(",").filter(Boolean);
  var names = { normal: fr ? "Normal" : "Normal", empty: fr ? "Vide" : "Empty", loading: fr ? "Chargement" : "Loading", error: fr ? "Erreur" : "Error", long: fr ? "Texte long" : "Long text" };
  var cur = q.get("state") || "normal";
  function show(s) {
    cur = s;
    document.querySelectorAll("[data-tw-st]").forEach(function (e) { e.classList.toggle("on", e.dataset.twSt === s); });
    paint();
  }
  var bar = document.createElement("div");
  bar.className = "tw-chrome";
  function paint() {
    var h = "<b>" + (document.body.dataset.title || "") + "</b>";
    if (states.length > 1) {
      h += '<span class="tw-grp">' + states.map(function (s) { return '<button data-s="' + s + '" aria-pressed="' + (s === cur) + '">' + names[s] + "</button>"; }).join("") + "</span>";
    }
    h += '<span class="tw-sp"></span>';
    var alt = document.body.dataset.alt;
    if (alt) h += '<a href="' + alt + '">' + (fr ? "EN" : "FR") + "</a>";
    h += '<span class="tw-grp"><button data-t="dark" aria-pressed="' + (root.dataset.theme === "dark") + '">' + (fr ? "Sombre" : "Dark") + '</button><button data-t="light" aria-pressed="' + (root.dataset.theme === "light") + '">' + (fr ? "Clair" : "Light") + "</button></span>";
    bar.innerHTML = h;
  }
  bar.addEventListener("click", function (e) {
    var b = e.target.closest("button");
    if (!b) return;
    if (b.dataset.s) show(b.dataset.s);
    if (b.dataset.t) setTheme(b.dataset.t);
  });
  document.body.prepend(bar);
  show(cur);
})();
