// Theme switch: system, light, dark. In <head> without defer, so a stored choice applies before the first paint.
(function (d, modes, t, sys) {
  "use strict";
  function apply(read) {
    if (read) try { t = localStorage["myxterm-theme"]; } catch (e) { /* blocked */ }
    if (modes.indexOf(t) < 1) t = modes[0];
    d.documentElement.setAttribute("data-theme", t);
    d.querySelectorAll("meta[name=theme-color],.theme-toggle").forEach(function (n) {
      if (n.media) n.content = (modes.indexOf(t) ? t : n.media).indexOf("dark") < 0 ? "#F1EFEA" : "#111318";
      else {
        sys = sys || n.title;
        n.title = n.getAttribute("data-label-" + t) || sys;
        n.setAttribute("aria-label", n.title);
      }
    });
  }
  apply(1);
  d.addEventListener("DOMContentLoaded", apply);
  addEventListener("storage", apply);
  addEventListener("pageshow", apply);
  d.addEventListener("click", function (e) {
    if (!e.target.closest(".theme-toggle")) return;
    t = modes[(modes.indexOf(t) + 1) % 3];
    try { localStorage["myxterm-theme"] = t; } catch (x) { /* blocked */ }
    apply();
  });
})(document, ["system", "light", "dark"]);
