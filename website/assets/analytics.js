// MyXterm website: optional Google Analytics, loaded only after the visitor accepts it.
//  - Until "Accept" is chosen nothing is requested from Google and no cookie is set.
//  - The choice is kept in localStorage (not a cookie) and can be changed with any [data-analytics-settings] button.
//  - Global Privacy Control (navigator.globalPrivacyControl) counts as "Decline": no banner, nothing loaded.
//  - Ads features are off: no Google signals, no ad personalisation.
(function () {
  "use strict";

  var ID = "G-H48F0XMTFN";
  var KEY = "myxterm-analytics";
  var loaded = false;

  function stored() {
    try { return window.localStorage.getItem(KEY); } catch (e) { return null; }
  }

  function store(v) {
    try { window.localStorage.setItem(KEY, v); } catch (e) { /* storage blocked: ask again next time */ }
  }

  function gpc() {
    try { return navigator.globalPrivacyControl === true; } catch (e) { return false; }
  }

  function load() {
    if (loaded) return;
    loaded = true;
    window.dataLayer = window.dataLayer || [];
    window.gtag = function () { window.dataLayer.push(arguments); };
    window.gtag("js", new Date());
    window.gtag("config", ID, { allow_google_signals: false, allow_ad_personalization_signals: false });
    var s = document.createElement("script");
    s.async = true;
    s.src = "https://www.googletagmanager.com/gtag/js?id=" + encodeURIComponent(ID);
    document.head.appendChild(s);
  }

  // Google Analytics keeps its cookies once set; on "Decline" after an earlier "Accept", remove them for this site.
  function clearCookies() {
    var names = document.cookie.split(";").map(function (c) { return c.split("=")[0].trim(); });
    names.forEach(function (n) {
      if (n === "_ga" || n.indexOf("_ga_") === 0) {
        ["", "; domain=myxterm.org", "; domain=.myxterm.org"].forEach(function (d) {
          document.cookie = n + "=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/" + d;
        });
      }
    });
  }

  var banner = null;

  function close() {
    if (banner && banner.parentNode) banner.parentNode.removeChild(banner);
    banner = null;
  }

  function choose(v) {
    store(v);
    close();
    if (v === "granted") {
      load();
    } else {
      if (loaded) {
        // Tell the running script to stop storing anything, then reload to unload it. Its last write can land
        // during unload, so start() removes leftover cookies again on every page load while declined.
        window.gtag("consent", "update", { analytics_storage: "denied" });
        clearCookies();
        window.location.reload();
        return;
      }
      clearCookies();
    }
  }

  function button(text, v, primary) {
    var b = document.createElement("button");
    b.type = "button";
    b.className = primary ? "btn btn-primary" : "btn";
    b.textContent = text;
    b.addEventListener("click", function () { choose(v); });
    return b;
  }

  function show() {
    if (banner) return;
    banner = document.createElement("section");
    banner.className = "consent";
    banner.setAttribute("role", "region");
    banner.setAttribute("aria-label", "Analytics consent");
    var p = document.createElement("p");
    p.appendChild(document.createTextNode("May this site use Google Analytics to count visits? It sets cookies and sends page views to Google. Nothing is loaded unless you accept. "));
    var a = document.createElement("a");
    a.href = "/privacy#analytics";
    a.textContent = "Privacy";
    p.appendChild(a);
    var actions = document.createElement("div");
    actions.className = "consent-actions";
    actions.appendChild(button("Accept", "granted", true));
    actions.appendChild(button("Decline", "denied", false));
    banner.appendChild(p);
    banner.appendChild(actions);
    document.body.appendChild(banner);
  }

  function start() {
    var c = stored();
    if (c === "granted" && !gpc()) load();
    else {
      if (c === "denied" || gpc()) clearCookies();
      else show();
    }
    var settings = document.querySelectorAll("[data-analytics-settings]");
    for (var i = 0; i < settings.length; i++) settings[i].addEventListener("click", show);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
