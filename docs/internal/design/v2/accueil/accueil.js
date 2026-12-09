/* Maquette : bascule de theme, d'etat, d'etape et compteur de controles. Pas de code produit. */
(function () {
  var d = document, h = d.documentElement, q = new URLSearchParams(location.search);
  h.dataset.theme = q.get("theme") || localStorage.getItem("mock-theme") || "dark";
  if (q.has("bare")) d.body.classList.add("ac-bare");
  function all(s) { return Array.prototype.slice.call(d.querySelectorAll(s)); }
  function press(attr, val) { all("[" + attr + "]").forEach(function (b) { b.setAttribute("aria-pressed", String(b.getAttribute(attr) === String(val))); }); }
  function count() {
    var n = all("[data-ctl]").filter(function (e) { return e.getClientRects().length > 0; }).length;
    all("[data-count]").forEach(function (e) { e.textContent = n; });
  }
  function state(s) {
    d.body.dataset.state = s;
    all("[data-show]").forEach(function (e) { e.hidden = e.dataset.show.split(" ").indexOf(s) < 0; });
    press("data-set-state", s); count();
  }
  function step(n) {
    all("[data-step]").forEach(function (e) { e.classList.toggle("ac-on", e.dataset.step === String(n)); });
    all("[data-bubble]").forEach(function (e) { e.classList.toggle("ac-on", e.dataset.bubble === String(n)); });
    press("data-set-step", n); count();
  }
  d.addEventListener("click", function (e) {
    var t = e.target.closest("[data-set-state],[data-set-step],[data-go],[data-theme-toggle],[data-ctl-toggle]");
    if (!t) return;
    if (t.dataset.setState) state(t.dataset.setState);
    if (t.dataset.setStep) step(t.dataset.setStep);
    if (t.dataset.go) step(t.dataset.go);
    if (t.hasAttribute("data-theme-toggle")) { h.dataset.theme = h.dataset.theme === "dark" ? "light" : "dark"; localStorage.setItem("mock-theme", h.dataset.theme); }
    if (t.hasAttribute("data-ctl-toggle")) { d.body.classList.toggle("ac-show-ctl"); t.setAttribute("aria-pressed", String(d.body.classList.contains("ac-show-ctl"))); }
  });
  state(q.get("state") || "normal");
  if (all("[data-step]").length || all("[data-bubble]").length) step(q.get("step") || "1");
  if (q.has("ctl")) d.body.classList.add("ac-show-ctl");
  window.addEventListener("resize", count);
  setTimeout(function () { count(); h.dataset.h = d.documentElement.scrollHeight; }, 60);
})();
