// MyXterm website: Google Analytics 4 (G-H48F0XMTFN) on every page, with an opt-out.
//  - assets/consent-default.js runs first (synchronously in <head>): it creates dataLayer/gtag, sets Google's
//    consent state (analytics granted, every advertising signal denied) and starts the Google Tag Manager container.
//  - This script loads Google's gtag.js for G-H48F0XMTFN on page load, unless the visitor opted out or the browser
//    sends Global Privacy Control (navigator.globalPrivacyControl): then it loads nothing.
//  - Opt-out: an element with [data-analytics-control] (on /privacy#analytics) gets a status line and a button. The
//    choice is kept in localStorage ("myxterm-analytics" = "denied"), not in a cookie; opting out removes the _ga*
//    cookies and reloads the page so no Google Analytics code stays running.
//  - Ads features are off: no Google signals, no ad personalisation.
// The UI text comes from STRINGS; a translated page overrides it with the JSON data block
// <script type="application/json" id="ui-strings"> written by scripts/website/i18n.py.
(function () {
  "use strict";

  // i18n:strings:begin
  var STRINGS = {
    "analytics_on": "Google Analytics is on in this browser.",
    "analytics_off": "You have opted out: Google Analytics is off in this browser.",
    "analytics_gpc": "Your browser sends Global Privacy Control, so Google Analytics is off.",
    "analytics_opt_out": "Opt out of analytics",
    "analytics_opt_in": "Turn analytics back on"
  };
  // i18n:strings:end

  function text(key) {
    var node = document.getElementById("ui-strings");
    if (node) {
      try {
        var page = JSON.parse(node.textContent);
        if (page && typeof page[key] === "string") return page[key];
      } catch (e) { /* keep English */ }
    }
    return STRINGS[key];
  }

  var ID = "G-H48F0XMTFN";
  var KEY = "myxterm-analytics";

  function stored() {
    try { return window.localStorage.getItem(KEY); } catch (e) { return null; }
  }

  function store(v) {
    try {
      if (v === null) window.localStorage.removeItem(KEY);
      else window.localStorage.setItem(KEY, v);
      return true;
    } catch (e) { return false; }
  }

  function gpc() {
    try { return navigator.globalPrivacyControl === true; } catch (e) { return false; }
  }

  function gtag() {
    window.dataLayer = window.dataLayer || [];
    if (typeof window.gtag !== "function") {
      window.gtag = function () { window.dataLayer.push(arguments); };
    }
    window.gtag.apply(window, arguments);
  }

  function load() {
    gtag("js", new Date());
    gtag("config", ID, { allow_google_signals: false, allow_ad_personalization_signals: false });
    var s = document.createElement("script");
    s.async = true;
    s.src = "https://www.googletagmanager.com/gtag/js?id=" + encodeURIComponent(ID);
    document.head.appendChild(s);
  }

  // Google Analytics keeps its cookies once set; on opt-out, remove them for this site. Google sets them on the
  // highest domain it may (myxterm.org, or e.g. myxterm.pages.dev on a preview), so try the host and every parent.
  function cookieDomains() {
    var out = [""];
    var parts = window.location.hostname.split(".");
    for (var i = 0; i < parts.length - 1; i++) {
      var d = parts.slice(i).join(".");
      out.push("; domain=" + d, "; domain=." + d);
    }
    return out;
  }

  function clearCookies() {
    var names = document.cookie.split(";").map(function (c) { return c.split("=")[0].trim(); });
    names.forEach(function (n) {
      if (n === "_ga" || n.indexOf("_ga_") === 0) {
        cookieDomains().forEach(function (d) {
          document.cookie = n + "=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/" + d;
        });
      }
    });
  }

  function optOut() {
    window["ga-disable-" + ID] = true;
    gtag("consent", "update", { analytics_storage: "denied" });
    store("denied");
    clearCookies();
    window.location.reload();
  }

  function optIn() {
    store(null);
    window.location.reload();
  }

  function control(node, off) {
    while (node.firstChild) node.removeChild(node.firstChild);
    var p = document.createElement("p");
    p.textContent = text(gpc() ? "analytics_gpc" : off ? "analytics_off" : "analytics_on");
    node.appendChild(p);
    if (gpc()) return; // the browser setting decides; nothing to switch here
    var b = document.createElement("button");
    b.type = "button";
    b.className = "btn";
    b.textContent = text(off ? "analytics_opt_in" : "analytics_opt_out");
    b.addEventListener("click", off ? optIn : optOut);
    node.appendChild(b);
  }

  function start() {
    var off = gpc() || stored() === "denied";
    if (off) clearCookies(); // a last write of an earlier page can land during unload
    else load();
    var nodes = document.querySelectorAll("[data-analytics-control]");
    for (var i = 0; i < nodes.length; i++) control(nodes[i], off);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
