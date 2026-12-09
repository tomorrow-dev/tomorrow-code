/* Maquette : bascule de theme, d'etat, de colonnes, de niveau et compteur de controles. Pas de code produit. */
(function () {
  var d = document, h = d.documentElement, q = new URLSearchParams(location.search);
  h.dataset.theme = q.get("theme") || localStorage.getItem("mock-theme") || "dark";
  if (q.has("bare")) d.body.classList.add("au-bare");
  function all(s) { return Array.prototype.slice.call(d.querySelectorAll(s)); }
  function press(attr, val) { all("[" + attr + "]").forEach(function (b) { b.setAttribute("aria-pressed", String(b.getAttribute(attr) === String(val))); }); }
  function count() {
    var n = all("[data-ctl]").filter(function (e) { return e.getClientRects().length > 0; }).length;
    all("[data-count]").forEach(function (e) { e.textContent = n; });
  }
  function pick(l) {
    all("[data-pick]").forEach(function (e) { e.setAttribute("aria-checked", String(e.dataset.pick === l)); });
    all("[data-sum]").forEach(function (e) { e.hidden = e.dataset.sum !== l; });
  }
  function state(s) {
    d.body.dataset.state = s;
    all("[data-show]").forEach(function (e) { e.hidden = e.dataset.show.split(" ").indexOf(s) < 0; });
    if (all("[data-pick]").length) pick(s === "careful" ? "careful" : "hands");
    press("data-set-state", s); count();
  }
  function cols(n) {
    all("[data-cols]").forEach(function (e) { e.classList.toggle("au-on", e.dataset.cols === String(n)); });
    press("data-set-cols", n); count();
  }
  d.addEventListener("click", function (e) {
    var t = e.target.closest("[data-set-state],[data-go-state],[data-set-cols],[data-pick],[data-theme-toggle],[data-ctl-toggle]");
    if (!t) return;
    if (t.dataset.setState) state(t.dataset.setState);
    if (t.dataset.goState) state(t.dataset.goState);
    if (t.dataset.setCols) cols(t.dataset.setCols);
    if (t.dataset.pick) pick(t.dataset.pick);
    if (t.hasAttribute("data-theme-toggle")) { h.dataset.theme = h.dataset.theme === "dark" ? "light" : "dark"; localStorage.setItem("mock-theme", h.dataset.theme); }
    if (t.hasAttribute("data-ctl-toggle")) { d.body.classList.toggle("au-show-ctl"); t.setAttribute("aria-pressed", String(d.body.classList.contains("au-show-ctl"))); }
  });
  state(q.get("state") || "ok");
  if (all("[data-cols]").length) cols(q.get("cols") || "100");
  if (q.has("open")) all("details[data-open]").forEach(function (e) { e.open = true; });
  if (q.has("ctl")) d.body.classList.add("au-show-ctl");
  window.addEventListener("resize", count);
  setTimeout(count, 60);
})();
