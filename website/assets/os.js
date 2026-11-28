// MyXterm website: makes the download button for the visitor's own system the primary one and puts it first.
// Without JavaScript, or on a system we don't build for (phones, tablets), all three buttons stay equal.
(function () {
  "use strict";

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
    note.textContent = "Matches the system you are browsing from.";
    document.body.appendChild(note);
  }
})();
