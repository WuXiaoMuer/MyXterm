// MyXterm website: reads the public GitHub Releases API (no token) and fills
//  - the per-platform buttons on download.html (#platforms), and
//  - the release list on releases.html (#release-list).
// Remote data is untrusted: it is only ever inserted with textContent, and links are
// accepted only when they point into this repository's GitHub releases.
(function () {
  "use strict";

  var REPO = "adramelech/MyXterm";
  var API = "https://api.github.com/repos/" + REPO + "/releases?per_page=30";
  var RELEASES_PAGE = "https://github.com/" + REPO + "/releases";
  var DOWNLOAD_PREFIX = "https://github.com/" + REPO + "/releases/download/";
  var CACHE_KEY = "myxterm-releases-v1";
  var CACHE_MS = 10 * 60 * 1000; // unauthenticated API: 60 requests per hour per IP

  // Asset name patterns. The release workflow must produce names that match these.
  var ASSETS = {
    "win-zip": [/windows.*(x86_64|x64|amd64).*\.zip$/i],
    "win-msi": [/windows.*(x86_64|x64|amd64).*\.msi$/i, /(x86_64|x64|amd64).*\.msi$/i],
    "mac-arm": [/macos.*(arm64|aarch64).*\.dmg$/i, /macos.*(arm64|aarch64).*\.zip$/i],
    "mac-intel": [/macos.*(x86_64|x64|intel).*\.dmg$/i, /macos.*(x86_64|x64|intel).*\.zip$/i],
    "deb": [/(amd64|x86_64).*\.deb$/i, /\.deb$/i],
    "rpm": [/(x86_64|amd64).*\.rpm$/i, /\.rpm$/i],
    "appimage": [/(x86_64|amd64).*\.AppImage$/i, /\.AppImage$/i],
    "tar": [/linux.*(x86_64|amd64).*\.tar\.gz$/i, /linux.*\.tar\.gz$/i]
  };
  var SUMS = /^SHA256SUMS(\.txt)?$/i;

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined && text !== null) e.textContent = String(text);
    return e;
  }

  function link(href, text, cls) {
    var a = el("a", cls, text);
    a.href = href;
    return a;
  }

  function safeDownload(url) {
    return typeof url === "string" && url.indexOf(DOWNLOAD_PREFIX) === 0 ? url : null;
  }

  function safeReleasePage(url) {
    return typeof url === "string" && url.indexOf(RELEASES_PAGE + "/") === 0 ? url : RELEASES_PAGE;
  }

  function size(bytes) {
    if (typeof bytes !== "number" || !isFinite(bytes) || bytes < 0) return "";
    var units = ["B", "KB", "MB", "GB"];
    var i = 0;
    while (bytes >= 1024 && i < units.length - 1) { bytes /= 1024; i++; }
    return (i === 0 ? bytes : bytes.toFixed(1)) + " " + units[i];
  }

  function day(iso) {
    if (typeof iso !== "string") return "";
    var m = /^(\d{4}-\d{2}-\d{2})/.exec(iso);
    return m ? m[1] : "";
  }

  function sha256(asset) {
    var d = asset && typeof asset.digest === "string" ? asset.digest : "";
    return /^sha256:[0-9a-f]{64}$/i.test(d) ? d.slice(7).toLowerCase() : "";
  }

  function readCache() {
    try {
      var raw = window.sessionStorage.getItem(CACHE_KEY);
      if (!raw) return null;
      var c = JSON.parse(raw);
      if (c && Date.now() - c.t < CACHE_MS && Array.isArray(c.data)) return c.data;
    } catch (e) { /* storage blocked: fetch instead */ }
    return null;
  }

  function writeCache(data) {
    try { window.sessionStorage.setItem(CACHE_KEY, JSON.stringify({ t: Date.now(), data: data })); } catch (e) { /* ignore */ }
  }

  function load() {
    var cached = readCache();
    if (cached) return Promise.resolve(cached);
    return fetch(API, { headers: { "Accept": "application/vnd.github+json" }, credentials: "omit", referrerPolicy: "no-referrer" })
      .then(function (r) {
        if (!r.ok) {
          var err = new Error("HTTP " + r.status);
          err.status = r.status;
          err.rateLimited = (r.status === 403 || r.status === 429) && r.headers.get("x-ratelimit-remaining") === "0";
          throw err;
        }
        return r.json();
      })
      .then(function (data) {
        if (!Array.isArray(data)) throw new Error("Unexpected response");
        var list = data.filter(function (rel) { return rel && !rel.draft; });
        writeCache(list);
        return list;
      });
  }

  function errorText(err) {
    if (err && err.rateLimited) return "GitHub's API rate limit for your network was reached. Try again in a few minutes.";
    if (err && err.status) return "GitHub answered with an error (" + err.status + ").";
    return "The release list could not be loaded (offline, or blocked by the network).";
  }

  // ---------- OS detection (only to highlight a card) ----------
  function visitorOs() {
    var p = "";
    try {
      p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent || "";
    } catch (e) { p = ""; }
    p = String(p).toLowerCase();
    if (p.indexOf("win") !== -1) return "windows";
    if (p.indexOf("mac") !== -1 && !/iphone|ipad/.test(p)) return "macos";
    if (p.indexOf("linux") !== -1 && p.indexOf("android") === -1) return "linux";
    return "";
  }

  // ---------- download.html ----------
  function pickAsset(assets, patterns) {
    for (var i = 0; i < patterns.length; i++) {
      for (var j = 0; j < assets.length; j++) {
        var a = assets[j];
        if (a && typeof a.name === "string" && patterns[i].test(a.name) && safeDownload(a.browser_download_url)) return a;
      }
    }
    return null;
  }

  function notReleased(li) {
    var row = el("span", "dl-action");
    var b = el("span", "btn btn-disabled", "Not released yet");
    b.setAttribute("aria-disabled", "true");
    row.appendChild(b);
    row.appendChild(document.createTextNode(" "));
    row.appendChild(link("#build", "see build from source", "small"));
    li.appendChild(row);
  }

  function released(li, asset, rel) {
    var row = el("span", "dl-action");
    var a = link(asset.browser_download_url, "Download", "btn btn-primary");
    a.setAttribute("aria-label", "Download " + asset.name);
    row.appendChild(a);
    li.appendChild(row);
    var meta = el("span", "dl-meta mono");
    meta.textContent = asset.name + " · " + size(asset.size) + " · " + (rel.tag_name || "") + " · " + day(rel.published_at);
    li.appendChild(meta);
    var h = sha256(asset);
    if (h) li.appendChild(el("span", "dl-meta mono", "SHA-256 " + h));
  }

  function fillPlatforms(root, status) {
    var os = visitorOs();
    if (os) {
      var mine = root.querySelector('[data-os="' + os + '"]');
      if (mine) {
        mine.classList.add("is-yours");
        var badge = mine.querySelector(".yours");
        if (badge) badge.hidden = false;
      }
    }
    var slots = root.querySelectorAll("[data-asset]");
    function clearSlots() {
      for (var i = 0; i < slots.length; i++) {
        var old = slots[i].querySelectorAll(".dl-action, .dl-meta");
        for (var k = 0; k < old.length; k++) old[k].remove();
      }
    }
    function setStatus(nodes) {
      status.textContent = "";
      for (var i = 0; i < nodes.length; i++) status.appendChild(typeof nodes[i] === "string" ? document.createTextNode(nodes[i]) : nodes[i]);
    }

    load().then(function (list) {
      clearSlots();
      var rel = list[0];
      if (!rel) {
        for (var i = 0; i < slots.length; i++) notReleased(slots[i]);
        setStatus([el("strong", null, "No release published yet."), " Nothing to download here; use ", link("#build", "build from source"), " or watch ", link(RELEASES_PAGE, "GitHub Releases"), "."]);
        return;
      }
      var assets = Array.isArray(rel.assets) ? rel.assets : [];
      var found = 0;
      for (var s = 0; s < slots.length; s++) {
        var asset = pickAsset(assets, ASSETS[slots[s].getAttribute("data-asset")] || []);
        if (asset) { released(slots[s], asset, rel); found++; } else { notReleased(slots[s]); }
      }
      var parts = [el("strong", null, "Latest: " + (rel.name || rel.tag_name || "release")), " (" + (rel.tag_name || "") + ", " + day(rel.published_at) + (rel.prerelease ? ", pre-release" : "") + ") · ",
        link(safeReleasePage(rel.html_url), "release notes")];
      var sums = pickAsset(assets, [SUMS]);
      if (sums) { parts.push(" · "); parts.push(link(sums.browser_download_url, "SHA256SUMS")); }
      if (!found) parts.push(" · this release has no files for these platforms yet");
      setStatus(parts);
    }).catch(function (err) {
      clearSlots();
      for (var i = 0; i < slots.length; i++) notReleased(slots[i]);
      setStatus([el("strong", null, "Could not check releases."), " " + errorText(err) + " ", link(RELEASES_PAGE, "Open GitHub Releases"), "."]);
    });
  }

  // ---------- releases.html ----------
  function renderList(root, status) {
    load().then(function (list) {
      root.textContent = "";
      if (!list.length) {
        status.textContent = "";
        status.appendChild(el("strong", null, "No releases yet."));
        status.appendChild(document.createTextNode(" MyXterm is pre-alpha and nothing has been published. "));
        status.appendChild(link("download.html#build", "Build from source"));
        status.appendChild(document.createTextNode(" in the meantime."));
        return;
      }
      status.textContent = list.length + (list.length === 1 ? " release" : " releases") + " on GitHub, newest first.";
      list.forEach(function (rel) {
        var card = el("article", "card release");
        var h = el("h2");
        h.appendChild(link(safeReleasePage(rel.html_url), rel.name || rel.tag_name || "Release"));
        if (rel.prerelease) h.appendChild(el("span", "plate plate-warn", "PRE-RELEASE"));
        card.appendChild(h);
        card.appendChild(el("p", "muted small mono", (rel.tag_name || "") + " · " + day(rel.published_at)));
        if (typeof rel.body === "string" && rel.body.trim()) card.appendChild(el("div", "release-body", rel.body.slice(0, 20000)));
        var assets = (Array.isArray(rel.assets) ? rel.assets : []).filter(function (a) { return a && safeDownload(a.browser_download_url); });
        if (assets.length) {
          var ul = el("ul", "asset-list");
          assets.forEach(function (a) {
            var li = el("li");
            li.appendChild(link(a.browser_download_url, a.name));
            var meta = size(a.size);
            var hsum = sha256(a);
            li.appendChild(el("span", "mono", meta + (hsum ? " · SHA-256 " + hsum : "")));
            ul.appendChild(li);
          });
          card.appendChild(ul);
        } else {
          card.appendChild(el("p", "muted small", "No files attached."));
        }
        root.appendChild(card);
      });
    }).catch(function (err) {
      status.textContent = "";
      status.appendChild(el("strong", null, "Could not load releases. "));
      status.appendChild(document.createTextNode(errorText(err) + " "));
      status.appendChild(link(RELEASES_PAGE, "Open GitHub Releases"));
    });
  }

  function start() {
    var status = document.getElementById("release-status");
    var platforms = document.getElementById("platforms");
    var list = document.getElementById("release-list");
    if (!status) return;
    if (typeof fetch !== "function" || typeof Promise !== "function") {
      status.textContent = "";
      status.appendChild(document.createTextNode("This browser can't read the release list. "));
      status.appendChild(link(RELEASES_PAGE, "Open GitHub Releases"));
      return;
    }
    if (platforms) fillPlatforms(platforms, status);
    if (list) renderList(list, status);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
