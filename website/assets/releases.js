// MyXterm website: reads the public GitHub Releases API (no token) and fills
//  - the per-platform download buttons on /download (#platforms), and
//  - the release list on /releases (#release-list).
// Remote data is untrusted: it is only ever inserted with textContent, and links are accepted only
// when they point into this repository's GitHub releases.
// The selection logic (plan) is plain functions with no DOM, tested by scripts/website/releases.test.cjs.
(function () {
  "use strict";

  var REPO = "adramelech/MyXterm";
  var API = "https://api.github.com/repos/" + REPO + "/releases?per_page=30";
  var RELEASES_PAGE = "https://github.com/" + REPO + "/releases";
  var DOWNLOAD_PREFIX = "https://github.com/" + REPO + "/releases/download/";
  var CACHE_KEY = "myxterm-releases-v2";
  var CACHE_MS = 10 * 60 * 1000; // unauthenticated API: 60 requests per hour per IP

  var ARM = /(arm64|aarch64)/i;
  var X64 = /(x86_64|x64|amd64)/i;
  // Symbol, debug and signature files are never offered as a download button.
  var EXCLUDE = /(dsym|\.pdb|[-_.]pdb[-_.]|symbols?|debug|dbgsym|debuginfo|\.sig$|\.asc$|\.sha256$)/i;

  // Slot -> architecture rule + ordered name patterns. The release workflow must produce matching names.
  var SLOTS = {
    "win-zip": { arch: "x64", patterns: [/windows.*\.zip$/i] },
    "win-msi": { arch: "x64", patterns: [/windows.*\.msi$/i, /\.msi$/i] },
    "mac-arm": { arch: "arm64", patterns: [/macos.*\.dmg$/i, /macos.*\.zip$/i] },
    "mac-intel": { arch: "x64", patterns: [/macos.*\.dmg$/i, /macos.*\.zip$/i] },
    "deb": { arch: "x64", patterns: [/\.deb$/i] },
    "rpm": { arch: "x64", patterns: [/\.rpm$/i] },
    "appimage": { arch: "x64", patterns: [/\.AppImage$/i] },
    "tar": { arch: "x64", patterns: [/linux.*\.tar\.gz$/i] }
  };
  var SUMS = /^SHA256SUMS(\.txt)?$/i;

  // ---------- pure logic ----------
  function safeDownload(url) {
    return typeof url === "string" && url.indexOf(DOWNLOAD_PREFIX) === 0 ? url : null;
  }

  function safeReleasePage(url) {
    return typeof url === "string" && url.indexOf(RELEASES_PAGE + "/") === 0 ? url : RELEASES_PAGE;
  }

  function archOk(name, arch) {
    if (arch === "arm64") return ARM.test(name) && !X64.test(name);
    return X64.test(name) && !ARM.test(name);
  }

  function pickAsset(release, slot) {
    var rule = SLOTS[slot];
    var assets = release && Array.isArray(release.assets) ? release.assets : [];
    if (!rule) return null;
    for (var i = 0; i < rule.patterns.length; i++) {
      for (var j = 0; j < assets.length; j++) {
        var a = assets[j];
        if (!a || typeof a.name !== "string" || !safeDownload(a.browser_download_url)) continue;
        if (EXCLUDE.test(a.name) || !archOk(a.name, rule.arch)) continue;
        if (rule.patterns[i].test(a.name)) return a;
      }
    }
    return null;
  }

  function sumsAsset(release) {
    var assets = release && Array.isArray(release.assets) ? release.assets : [];
    for (var j = 0; j < assets.length; j++) {
      var a = assets[j];
      if (a && typeof a.name === "string" && SUMS.test(a.name) && safeDownload(a.browser_download_url)) return a;
    }
    return null;
  }

  function time(rel) {
    var t = Date.parse((rel && (rel.published_at || rel.created_at)) || "");
    return isNaN(t) ? 0 : t;
  }

  function sorted(list) {
    return (Array.isArray(list) ? list : [])
      .filter(function (r) { return r && typeof r === "object" && !r.draft; })
      .sort(function (a, b) { return time(b) - time(a); });
  }

  // plan(list) -> { stable, preview, slots: { slot: { kind: "stable"|"preview"|"none", asset, release } } }
  // plan(null, error) -> every slot { kind: "error" }
  function plan(list, error) {
    var slots = {};
    var names = Object.keys(SLOTS);
    if (error) {
      names.forEach(function (s) { slots[s] = { kind: "error" }; });
      return { error: error, slots: slots, stable: null, preview: null };
    }
    var rels = sorted(list);
    var stables = rels.filter(function (r) { return !r.prerelease; });
    var previews = rels.filter(function (r) { return !!r.prerelease; });
    var stable = stables[0] || null;
    names.forEach(function (s) {
      var a = stable ? pickAsset(stable, s) : null;
      if (a) { slots[s] = { kind: "stable", asset: a, release: stable }; return; }
      for (var i = 0; i < previews.length; i++) {
        var p = pickAsset(previews[i], s);
        if (p) { slots[s] = { kind: "preview", asset: p, release: previews[i] }; return; }
      }
      slots[s] = { kind: "none" };
    });
    return { slots: slots, stable: stable, preview: previews[0] || null, releases: rels };
  }

  function size(bytes) {
    if (typeof bytes !== "number" || !isFinite(bytes) || bytes < 0) return "";
    var units = ["B", "KB", "MB", "GB"];
    var i = 0;
    while (bytes >= 1024 && i < units.length - 1) { bytes /= 1024; i++; }
    return (i === 0 ? bytes : bytes.toFixed(1)) + " " + units[i];
  }

  function day(iso) {
    var m = typeof iso === "string" ? /^(\d{4}-\d{2}-\d{2})/.exec(iso) : null;
    return m ? m[1] : "";
  }

  function sha256(asset) {
    var d = asset && typeof asset.digest === "string" ? asset.digest : "";
    return /^sha256:[0-9a-f]{64}$/i.test(d) ? d.slice(7).toLowerCase() : "";
  }

  // One platform card: which of its slots have a file. kind "error" (couldn't check), "empty" (no file at all: the
  // card shows one quiet line instead of a "Not released yet" per row), "some" (only the files that exist are shown,
  // the rest listed in one muted line) or "all".
  function cardSummary(slotNames, p) {
    var available = [], missing = [], error = false;
    (slotNames || []).forEach(function (s) {
      var k = p && p.slots && p.slots[s] ? p.slots[s].kind : "none";
      if (k === "error") error = true;
      else if (k === "stable" || k === "preview") available.push(s);
      else missing.push(s);
    });
    var kind = error ? "error" : !available.length ? "empty" : missing.length ? "some" : "all";
    return { kind: kind, available: available, missing: missing };
  }

  var api = { plan: plan, pickAsset: pickAsset, sorted: sorted, sha256: sha256, safeDownload: safeDownload, cardSummary: cardSummary, SLOTS: SLOTS };
  if (typeof module !== "undefined" && module.exports) { module.exports = api; }
  if (typeof document === "undefined") return;

  // ---------- network ----------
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
        writeCache(data);
        return data;
      });
  }

  function errorText(err) {
    if (err && err.rateLimited) return "GitHub's API limit for your network was reached; try again in a few minutes.";
    if (err && err.status) return "GitHub answered with an error (" + err.status + ").";
    return "The release list could not be loaded (offline, or blocked by the network).";
  }

  // ---------- DOM helpers ----------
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

  function put(node, parts) {
    node.textContent = "";
    for (var i = 0; i < parts.length; i++) node.appendChild(typeof parts[i] === "string" ? document.createTextNode(parts[i]) : parts[i]);
  }

  function visitorOs() {
    var p = "";
    try { p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent || ""; } catch (e) { p = ""; }
    p = String(p).toLowerCase();
    if (p.indexOf("win") !== -1) return "windows";
    if (p.indexOf("mac") !== -1 && !/iphone|ipad/.test(p)) return "macos";
    if (p.indexOf("linux") !== -1 && p.indexOf("android") === -1) return "linux";
    return "";
  }

  // ---------- /download ----------
  function renderSlot(li, s) {
    var old = li.querySelectorAll(".dl-action, .dl-meta");
    for (var k = 0; k < old.length; k++) old[k].remove();
    var row = el("span", "dl-action");
    if (s.kind === "stable" || s.kind === "preview") {
      var preview = s.kind === "preview";
      var a = link(s.asset.browser_download_url, preview ? "Download unsigned preview" : "Download", preview ? "btn" : "btn btn-primary");
      a.setAttribute("aria-label", (preview ? "Download unsigned preview " : "Download ") + s.asset.name);
      row.appendChild(a);
      if (preview) row.appendChild(el("span", "plate plate-warn", "PREVIEW"));
      li.appendChild(row);
      var meta = [s.asset.name, size(s.asset.size), s.release.tag_name || "", day(s.release.published_at)].filter(Boolean).join(" · ");
      li.appendChild(el("span", "dl-meta mono", meta));
      if (preview) li.appendChild(el("span", "dl-meta", "Preview build (unsigned, not a release)"));
      var h = sha256(s.asset);
      if (h) li.appendChild(el("span", "dl-meta mono", "SHA-256 " + h));
    } else if (s.kind === "error") {
      row.appendChild(el("span", "dl-none", "Couldn't check GitHub."));
      row.appendChild(link(RELEASES_PAGE, "Open GitHub Releases", "small"));
      li.appendChild(row);
    } else {
      row.appendChild(el("span", "dl-none", "Not released yet"));
      row.appendChild(link("#build", "see build from source", "small"));
      li.appendChild(row);
    }
  }

  // Collapse a card's rows: hide the slots without a file and say what is missing in one line.
  // The format list comes from the page's own data-formats attribute (static markup, not remote data).
  function summarizeCard(card, p) {
    var list = card.querySelector(".dl-list");
    var lis = card.querySelectorAll("[data-asset]");
    if (!list || !lis.length) return;
    var old = card.querySelectorAll(".dl-empty");
    for (var k = 0; k < old.length; k++) old[k].remove();
    var names = [], byName = {};
    for (var i = 0; i < lis.length; i++) { var n = lis[i].getAttribute("data-asset"); names.push(n); byName[n] = lis[i]; }
    var sum = cardSummary(names, p);
    var line = el("p", "dl-empty small");
    if (sum.kind === "error") {
      put(line, ["Couldn't check GitHub for files. ", link(RELEASES_PAGE, "Open GitHub Releases")]);
    } else if (sum.kind === "empty") {
      var formats = card.getAttribute("data-formats");
      put(line, ["No preview build yet." + (formats ? " Formats when released: " + formats + "." : "") + " ", link("#build", "Build from source")]);
    } else if (sum.kind === "some") {
      var labels = sum.missing.map(function (s) {
        var lab = byName[s].querySelector(".dl-label");
        return lab ? lab.textContent : s;
      });
      put(line, ["Not published yet: " + labels.join(", ") + "."]);
    }
    var hideAll = sum.kind === "error" || sum.kind === "empty";
    list.hidden = hideAll;
    for (var j = 0; j < names.length; j++) byName[names[j]].hidden = !hideAll && sum.available.indexOf(names[j]) === -1;
    if (sum.kind !== "all") list.parentNode.insertBefore(line, list.nextSibling);
  }

  function fillPlatforms(root, status) {
    var os = visitorOs();
    var mine = os ? root.querySelector('[data-os="' + os + '"]') : null;
    if (mine) {
      mine.classList.add("is-yours");
      var badge = mine.querySelector(".yours");
      if (badge) badge.hidden = false;
    }
    var slots = root.querySelectorAll("[data-asset]");
    function apply(p) {
      for (var i = 0; i < slots.length; i++) renderSlot(slots[i], p.slots[slots[i].getAttribute("data-asset")] || { kind: "none" });
      var cards = root.querySelectorAll(".platform");
      for (var c = 0; c < cards.length; c++) summarizeCard(cards[c], p);
    }
    load().then(function (list) {
      var p = plan(list);
      apply(p);
      var rel = p.stable || p.preview;
      if (!rel) {
        put(status, [el("strong", null, "Nothing published on GitHub Releases yet."), " Use ", link("#build", "build from source"), "."]);
        return;
      }
      var parts = p.stable
        ? [el("strong", null, "Latest release: " + (p.stable.name || p.stable.tag_name || "release")), " (" + (p.stable.tag_name || "") + ", " + day(p.stable.published_at) + ")"]
        : [el("strong", null, "No stable release yet."), " Newest preview build (unsigned, not a release): " + (rel.name || rel.tag_name || "") + " (" + (rel.tag_name || "") + ", " + day(rel.published_at) + ")"];
      parts.push(" · ");
      parts.push(link(safeReleasePage(rel.html_url), "release notes"));
      var sums = sumsAsset(rel);
      if (sums) { parts.push(" · "); parts.push(link(sums.browser_download_url, "SHA256SUMS")); }
      put(status, parts);
    }).catch(function (err) {
      apply(plan(null, err));
      put(status, [el("strong", null, "Couldn't check GitHub."), " " + errorText(err) + " ", link(RELEASES_PAGE, "Open GitHub Releases")]);
    });
  }

  // ---------- /releases ----------
  function renderList(root, status) {
    load().then(function (list) {
      var rels = sorted(list);
      root.textContent = "";
      if (!rels.length) {
        put(status, [el("strong", null, "Nothing published on GitHub Releases yet."), " ", link("/download#build", "Build from source"), " in the meantime."]);
        return;
      }
      put(status, [rels.length + (rels.length === 1 ? " entry" : " entries") + " on GitHub Releases, newest first. Entries marked PREVIEW are unsigned test builds, not releases."]);
      rels.forEach(function (rel) {
        var card = el("article", "card release");
        var h = el("h2");
        h.appendChild(link(safeReleasePage(rel.html_url), rel.name || rel.tag_name || "Release"));
        if (rel.prerelease) h.appendChild(el("span", "plate plate-warn", "PREVIEW"));
        card.appendChild(h);
        card.appendChild(el("p", "muted small mono", (rel.tag_name || "") + " · " + day(rel.published_at)));
        if (typeof rel.body === "string" && rel.body.trim()) card.appendChild(el("div", "release-body", rel.body.slice(0, 20000)));
        var assets = (Array.isArray(rel.assets) ? rel.assets : []).filter(function (a) { return a && typeof a.name === "string" && safeDownload(a.browser_download_url); });
        if (assets.length) {
          var ul = el("ul", "asset-list");
          assets.forEach(function (a) {
            var li = el("li");
            li.appendChild(link(a.browser_download_url, a.name));
            var hsum = sha256(a);
            li.appendChild(el("span", "mono", size(a.size) + (hsum ? " · SHA-256 " + hsum : "")));
            ul.appendChild(li);
          });
          card.appendChild(ul);
        } else {
          card.appendChild(el("p", "muted small", "No files attached."));
        }
        root.appendChild(card);
      });
    }).catch(function (err) {
      put(status, [el("strong", null, "Couldn't check GitHub."), " " + errorText(err) + " ", link(RELEASES_PAGE, "Open GitHub Releases")]);
    });
  }

  function start() {
    var status = document.getElementById("release-status");
    if (!status) return;
    var platforms = document.getElementById("platforms");
    var list = document.getElementById("release-list");
    if (typeof fetch !== "function" || typeof Promise !== "function") {
      put(status, ["This browser can't read the release list. ", link(RELEASES_PAGE, "Open GitHub Releases")]);
      return;
    }
    if (platforms) fillPlatforms(platforms, status);
    if (list) renderList(list, status);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
