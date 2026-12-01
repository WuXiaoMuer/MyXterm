// MyXterm website: Google consent state and the Google Tag Manager start event, before any Google script runs.
// Loaded synchronously in <head>, right before the literal Google Tag Manager tag
// (<script async src="https://www.googletagmanager.com/gtm.js?id=GTM-TGWDWL9G">); the CSP allows no inline scripts,
// so the dataLayer setup that Google's inline snippet does lives here.
//  - Analytics storage is granted by default: Google Analytics counts visits for every visitor, no banner.
//  - Exceptions: Global Privacy Control (navigator.globalPrivacyControl) and a stored opt-out
//    (localStorage "myxterm-analytics" = "denied", set by the button on /privacy) deny analytics storage and switch
//    Google Analytics off for this property (window["ga-disable-<id>"]); assets/analytics.js then loads nothing.
//  - Every advertising signal is denied, ad data redaction is on and URL passthrough is off, whatever the choice.
(function () {
  "use strict";

  var GA_ID = "G-H48F0XMTFN";
  var KEY = "myxterm-analytics";

  function optedOut() {
    try { if (navigator.globalPrivacyControl === true) return true; } catch (e) { /* no GPC support */ }
    try { return window.localStorage.getItem(KEY) === "denied"; } catch (e) { return false; }
  }

  var off = optedOut();
  window.dataLayer = window.dataLayer || [];
  if (typeof window.gtag !== "function") {
    window.gtag = function () { window.dataLayer.push(arguments); };
  }
  if (off) window["ga-disable-" + GA_ID] = true;
  window.gtag("consent", "default", {
    ad_storage: "denied",
    ad_user_data: "denied",
    ad_personalization: "denied",
    analytics_storage: off ? "denied" : "granted",
    functionality_storage: "denied",
    personalization_storage: "denied",
    security_storage: "granted"
  });
  window.gtag("set", "ads_data_redaction", true);
  window.gtag("set", "url_passthrough", false);
  window.dataLayer.push({ "gtm.start": new Date().getTime(), event: "gtm.js" });
})();
