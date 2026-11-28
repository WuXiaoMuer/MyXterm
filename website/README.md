# MyXterm website (myxterm.org)

Plain static HTML and CSS with one small vanilla script. No framework, no build step, no external fonts,
CDNs, trackers or analytics. Everything the site serves is in this folder; the helper scripts that
regenerate parts of it live in `scripts/website/` (outside the deployed folder).

| Path | What |
|---|---|
| `index.html` | What MyXterm is, what works today, principles, screenshots |
| `download.html` | Per-platform download buttons filled from the GitHub Releases API at runtime; build from source |
| `releases.html` | Every entry on GitHub Releases, read live from the API (not in the sitemap: empty without JavaScript) |
| `mobaxterm-alternative.html` | Sourced comparison with MobaXterm (nav label "Compare") and migration steps |
| `ssh-client-mac-linux.html` | MyXterm as an SSH/SFTP client for Mac and Linux |
| `faq.html` | FAQ (with schema.org `FAQPage` data built from the visible questions) |
| `news.html`, `news.xml` | Devlog and its Atom feed, generated from git history |
| `privacy.html` | What the site and the app send (nothing, plus the GitHub API call on two pages) |
| `docs/` | Getting started, features and status, roadmap, security model, contributing, changelog |
| `404.html` | Served by Cloudflare Pages for unknown paths (root-relative links only) |
| `favicon.svg`, `favicon.ico`, `apple-touch-icon.png` | Plain "M" monogram, not a logo (`scripts/website/icons.py`) |
| `assets/site.css` | All styles; colours mirror the app's theme roles in `apps/desktop/src/theme.rs` |
| `assets/releases.js` | GitHub Releases client for `/download` and `/releases` |
| `assets/*.png` | Screenshots copied from `docs/screenshots/`; `og-card.png` is the 1200 × 630 share image |
| `_headers` | Cloudflare Pages response headers (CSP and friends) |
| `robots.txt`, `sitemap.xml` | Crawling; the sitemap lists the canonical `https://myxterm.org/...` URLs |
| `llms.txt`, `llms-full.txt` | Summary and full text for language-model search ([llmstxt.org](https://llmstxt.org/)), generated from the HTML |

## Owner decisions before launch

Nothing here is live yet. These are the owner's calls (CLAUDE.md §8), not Claude's:

1. **Trademark opinion before promoting the site** (ACCESS_STATUS Decision 7, deferred to T13.4). The site names
   MobaXterm only descriptively: on the comparison page, in the import line and the footer disclaimer, never in the home
   page title, and never in the phrasings that NAME_CHECK.md mitigation 2 and WEBSITE_R1 rule out.
2. **Connect `myxterm.org`** to Cloudflare Pages (move the zone to Cloudflare, see below) and decide when the site
   goes public. Creating the Cloudflare account and project is the owner's step.
3. **Keep Cloudflare Web Analytics off** (it is opt-in) so the privacy page stays true. If it is ever turned on,
   update `privacy.html` first.
4. **HSTS preload**: `_headers` sends `max-age=31536000` only. Add `includeSubDomains; preload` only if every
   subdomain will be HTTPS-only for good.
5. **Release state sentence.** The hero, FAQ, comparison, download and docs pages say: "No signed release. Unsigned
   preview builds for some platforms, or build from source." On the day of deploy, check it against
   `gh release list`. If it no longer matches, change it in every page that carries it
   (`grep -rl "No signed release." website`), then re-run `scripts/website/llms.py`.
6. **Cloudflare "AI crawl control" / "Block AI bots" must stay off** (the zone's AI crawler / bot settings in the
   Cloudflare dashboard). If it is on, Cloudflare blocks the crawlers that
   `robots.txt` allows and the site disappears from ChatGPT, Claude, Perplexity and Gemini answers. Check it once the
   zone exists.
7. **Screenshots of a remote session** (SSH pane with identity strip, Files dock or Commander) would sell the product
   better than the current local-terminal captures; they need a demo or lab host the owner is happy to show.

## Cloudflare Pages settings

Create the project from the dashboard: Workers & Pages, Create, Pages, Connect to Git, pick `adramelech/MyXterm`.

| Setting | Value |
|---|---|
| Production branch | `main` |
| Framework preset | **None** |
| Build command | *(empty)* |
| Build output directory | `website` |
| Root directory | *(empty: repository root)* |
| Environment variables | none |

Every push to `main` deploys production; other branches get preview deployments on `<hash>.<project>.pages.dev`
(kept out of search engines by `_headers`).

**URLs.** Internal links are root-relative and extensionless (`/download`, `/docs/getting-started`, `/docs/`), which is
how Cloudflare Pages serves `download.html` and `docs/index.html`, so no internal click is redirected. Preview locally
with `npx wrangler pages dev website` (no account needed) or any static server that maps `/x` to `x.html`;
`python3 -m http.server` does not, so extensionless links 404 there.

## Custom domain `myxterm.org`

The domain is registered at IONOS and uses IONOS name servers. A Cloudflare Pages custom domain on the **apex**
(`myxterm.org`) requires the domain to be a zone on Cloudflare:

1. Cloudflare dashboard: Add a site, `myxterm.org`, Free plan. Cloudflare imports the existing DNS records and shows two
   name servers.
2. IONOS: Domains, `myxterm.org`, Name servers: replace the IONOS name servers with the two Cloudflare ones. Wait until
   Cloudflare reports the zone as active (usually minutes, up to 24 h).
3. Pages project: Custom domains, Set up a custom domain, `myxterm.org`. Cloudflare creates the DNS record and the
   certificate. Repeat for `www.myxterm.org`, then add a redirect rule (Rules, Redirect Rules) from `www.myxterm.org/*`
   to `https://myxterm.org/${1}` (301) so there is one canonical host.
4. SSL/TLS: mode Full (strict); Edge Certificates: Always Use HTTPS on.
5. Check after deploy (WEBSITE_R1 acceptance 8): `curl -sI https://myxterm.org/download` is 200 with the
   `Content-Security-Policy` header; no internal link answers 3xx; `https://<project>.pages.dev/` carries
   `X-Robots-Tag: noindex`; `/favicon.ico` and `/favicon.svg` are 200; a missing path shows the 404 page.

Keep the IONOS registration on auto-renew (it expires 2027-11-27); moving DNS to Cloudflare does not move the
registration.

## Download buttons and release asset names

`/download` asks `https://api.github.com/repos/adramelech/MyXterm/releases` (no token; the unauthenticated limit is 60
requests per hour per IP, so the answer is cached in `sessionStorage` for 10 minutes) and then:

- sorts by `published_at` and skips drafts;
- fills each slot from the **newest stable release** (not a pre-release) that has a matching file: primary
  **Download** button;
- if there is no stable release, or it lacks that file, offers the **newest pre-release** that has it: secondary
  **Download unsigned preview** button with a `PREVIEW` plate and "Preview build (unsigned, not a release)";
- no match anywhere: "Not released yet, see build from source";
- API error or rate limit: "Couldn't check GitHub." with a link to GitHub Releases (never "Not released yet").
  Each card also has a static "All files on GitHub Releases" link that works without JavaScript.

Matching (case-insensitive, `SLOTS` in `assets/releases.js`): the name must carry the slot's architecture (`x86_64`,
`x64` or `amd64` for x64 slots; `arm64` or `aarch64` for Apple silicon) and not the other one, and must not look like a
symbol, debug or signature file (`dSYM`, `pdb`, `symbols`, `debug`, `dbgsym`, `debuginfo`, `.sig`, `.asc`, `.sha256`).

| Button | Pattern (after the architecture rule) |
|---|---|
| Windows .zip | `windows.*\.zip$` |
| Windows .msi | `windows.*\.msi$`, then `\.msi$` |
| macOS Apple silicon / Intel | `macos.*\.dmg$`, then `macos.*\.zip$` |
| Linux .deb / .rpm / .AppImage | `\.deb$` / `\.rpm$` / `\.AppImage$` |
| Linux .tar.gz | `linux.*\.tar\.gz$` |
| Checksums | `SHA256SUMS` or `SHA256SUMS.txt` (linked from the status line) |

Names that light up every button, for a tag `v0.4.0`:

```
myxterm-windows-x86_64-v0.4.0.zip
myxterm-windows-x86_64-v0.4.0.msi
myxterm-macos-arm64-v0.4.0.dmg        (or .zip)
myxterm-macos-x86_64-v0.4.0.dmg       (or .zip)
myxterm_0.4.0_amd64.deb
myxterm-0.4.0-1.x86_64.rpm
MyXterm-0.4.0-x86_64.AppImage
myxterm-linux-x86_64-v0.4.0.tar.gz
SHA256SUMS
```

The current `release-build.yml` names (`myxterm-<label>-<tag>.zip` / `.tar.gz` with labels `windows-x86_64`,
`macos-arm64`, `linux-x86_64`) match. Links are only accepted inside
`https://github.com/adramelech/MyXterm/releases/download/`. When GitHub provides an asset `digest` (`sha256:...`) the
button shows it; the page says that this hash comes from the same API as the file.

Tests (fixture JSON, no network): `node --test scripts/website/releases.test.cjs`.

## Devlog and feed

`news.html` and `news.xml` are generated from the real git history:

```bash
python3 scripts/website/devlog.py            # reads origin/main (what GitHub has), else main, else HEAD
python3 scripts/website/devlog.py --check    # exit 1 if news.html or news.xml is stale
```

It replaces only the block between the `devlog:begin` / `devlog:end` markers in `news.html` and rewrites `news.xml`
(one Atom entry per day). Each day shows a hand-written summary (`DAY_NOTES` in the script, written only from that
day's commits), any internal milestones, and every commit in a collapsed list with a link to GitHub. Public lines are
stripped of internal review references; only feature IDs that exist in `docs/features.toml` are kept as tags. Internal
milestones (`MILESTONES`) are shown as "Internal milestone N" because they have no git tag or GitHub release; give a
version number only once a tag and a release exist. When the log spans more than two weeks, switch to one entry per
week.

## Other helpers

- `python3 scripts/website/icons.py`: rewrites `favicon.svg`, `favicon.ico` (16/32/48) and `apple-touch-icon.png`.
  A geometric "M" on the app's graphite colour; replace it when the owner picks a brand mark (`docs/design/logo/`).
- `sh scripts/website/og-card.sh` (macOS, `sips`): crops the top-left 1200 × 630 of `assets/hosts-dark.png` at native
  scale into `assets/og-card.png`. Nothing is drawn on it.

## Editing pages

Pages are hand-written HTML sharing one header and footer; when you change navigation or the footer, change every page
(`grep -l 'site-nav' -r website`). Content rules (from `CLAUDE.md` §10 and WEBSITE_R1): never invent features,
benchmarks, versions, download links or screenshots; mark planned items as planned; performance numbers only with a
link to a result in `benchmarks/`; describe Fable as "a second AI model", and say no human or third-party audit has
been done until one has; every negative statement about MobaXterm needs a Mobatek source link and its date.

Screenshots: copy from `docs/screenshots/` under the same names (`hosts-dark.png`, `hosts-light.png`,
`hosts-high-contrast.png`, `terminal-highlight-dark.png`, `terminal-split-dark.png`, `palette-dark.png`,
`editor-dark.png`; 1440 × 900), then re-run `og-card.sh`. Update the `alt` text when a screenshot's content changes.

The docs pages and feature tables mirror files in the repository at the commit named on each page; the repository
wins when they differ.

## Search and LLM answers (SEO and GEO)

The goal is to be the accurate, citable source for questions about MyXterm, without spam:

- Every key page opens with a short self-contained answer (what it is, for whom, price, platforms, status) and a
  dated "Last updated" line; FAQ answers start with the direct answer. The home page has an "At a glance" fact list.
  Everything there must stay verifiable: no "best" or "fastest", no numbers without a source.
- Structured data: `WebSite` and `SoftwareApplication` on the home page (no rating, review or `softwareVersion` until
  real ones exist; `sameAs` is only the GitHub repository), `FAQPage` built from the visible FAQ, `BreadcrumbList` on
  docs pages; `dateModified` only where the date is the page's real last change.
- `robots.txt` names Googlebot, Bingbot, Google-Extended, Applebot-Extended, GPTBot, OAI-SearchBot, ChatGPT-User,
  ClaudeBot, Claude-SearchBot, Claude-User, PerplexityBot, Perplexity-User and CCBot with `Allow: /`. The Cloudflare
  "block AI bots" setting must stay off (owner decision 6 above).
- `llms.txt` and `llms-full.txt` are generated from the published HTML, so they can't drift from it:

```bash
python3 scripts/website/llms.py            # rewrite both files after any page change
python3 scripts/website/llms.py --check    # exit 1 if either is stale
```

When a page's content changes, update its "Last updated" date (and `dateModified` where it applies), then re-run
`devlog.py` and `llms.py`.

## Privacy and security

- No cookies, no analytics, no third-party fonts or scripts. The only cross-origin request is the browser's call to
  `api.github.com` on `/download` and `/releases` (explained on `/privacy`).
- `_headers` sets a CSP of `default-src 'none'` with `self` for scripts, styles, images and fonts and
  `connect-src https://api.github.com`, plus `frame-ancestors 'none'`, `nosniff`, `Referrer-Policy: no-referrer`.
  No inline scripts or styles (the JSON-LD blocks are non-executable data).
- Release data is inserted with `textContent` only.
