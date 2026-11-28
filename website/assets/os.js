// MyXterm website: makes the download button for the visitor's own system the primary one and puts it first.
// Without JavaScript, or on a system we don't build for (phones, tablets), all three buttons stay equal.
// The one visible sentence comes from STRINGS; a translated page overrides it with the JSON data block
// <script type="application/json" id="ui-strings"> written by scripts/website/i18n.py.
(function () {
  "use strict";

  // i18n:strings:begin
  var STRINGS = {
    "os_detected": "Matches the system you are browsing from."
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

  function visitorOs() {
    var p = "";
    try { p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent || ""; } catch (e) { p = ""; }
    p = String(p).toLowerCase();
    var ua = "";
    try { ua = String(navigator.userAgent || "").toLowerCase(); } catch (e) { ua = ""; }
    if (/iphone|ipad|ipod|android/.test(ua)) return "";
    if (p.indexOf("win") !== -1) return "windows";
    if (p.indexOf("mac") !== -1) return "macos";
    if (p.indexOf("linux") !== -1) return "linux";
    return "";
  }

  var os = visitorOs();
  if (!os) return;
  var groups = document.querySelectorAll("[data-os-downloads]");
  for (var i = 0; i < groups.length; i++) {
    var mine = groups[i].querySelector('a[data-os="' + os + '"]');
    if (!mine) continue;
    mine.classList.add("btn-primary");
    mine.setAttribute("aria-describedby", "os-detected");
    groups[i].insertBefore(mine, groups[i].firstChild);
  }
  if (groups.length && !document.getElementById("os-detected")) {
    var note = document.createElement("span");
    note.id = "os-detected";
    note.hidden = true;
    note.textContent = text("os_detected");
    document.body.appendChild(note);
  }
})();
