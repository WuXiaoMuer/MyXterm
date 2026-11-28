# MyXterm website (myxterm.org)

Plain static HTML and CSS with one small vanilla script. No framework, no build step, no external fonts,
CDNs, trackers or analytics. Everything the site serves is in this folder.

| Path | What |
|---|---|
| `index.html` | What MyXterm is, what works today, principles, screenshots |
| `download.html` | Per-platform download buttons filled from the GitHub Releases API at runtime, build from source |
| `releases.html` | All releases, read live from the GitHub Releases API |
| `mobaxterm-alternative.html` | MyXterm vs MobaXterm, factual comparison and migration |
| `ssh-client-mac-linux.html` | MyXterm as an SSH/SFTP client for macOS and Linux |
| `faq.html` | FAQ (with schema.org `FAQPage` data built from the visible questions) |
| `news.html` | Development log generated from git history (see below) |
| `docs/` | Getting started, features and status, roadmap, security model, contributing, changelog |
| `404.html` | Served by Cloudflare Pages for unknown paths (uses absolute `/assets/...` links) |
| `assets/site.css` | All styles; colours mirror the app's theme roles in `apps/desktop/src/theme.rs` |
| `assets/releases.js` | GitHub Releases API client for `download.html` and `releases.html` |
| `assets/*.png` | Screenshots copied from `docs/screenshots/` |
| `_headers` | Cloudflare Pages response headers (CSP and friends) |
| `robots.txt`, `sitemap.xml` | Crawling; the sitemap lists the canonical `https://myxterm.org/...` URLs |
| `tools/devlog.py` | Regenerates the development log |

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

Every push to `main` deploys production; pushes to other branches get preview deployments on
`<hash>.<project>.pages.dev` (kept out of search engines by `_headers`). Cloudflare Pages serves
`/download.html` as `/download` (it redirects `.html` URLs to the extensionless form), which is why canonical
URLs and the sitemap use the extensionless form.

## Custom domain `myxterm.org`

The domain is registered at IONOS and currently uses IONOS name servers. A Cloudflare Pages custom domain on the
**apex** (`myxterm.org`) requires the domain to be a zone on Cloudflare:

1. Cloudflare dashboard: Add a site, `myxterm.org`, Free plan. Cloudflare imports the existing DNS records and shows two
   name servers.
2. IONOS: Domains, `myxterm.org`, Name servers: replace the IONOS name servers with the two Cloudflare ones. Wait until
   Cloudflare reports the zone as active (usually minutes, up to 24 h).
3. Pages project: Custom domains, Set up a custom domain, `myxterm.org`. Cloudflare creates the DNS record and the
   certificate. Repeat for `www.myxterm.org`, then add a redirect rule (Rules, Redirect Rules) from `www.myxterm.org/*`
   to `https://myxterm.org/${1}` (301) so there is one canonical host.
4. SSL/TLS: mode Full (strict); Edge Certificates: Always Use HTTPS on.
5. Check: `https://myxterm.org/`, `https://myxterm.org/download`, a missing path shows the 404 page, and the response
   headers include the `Content-Security-Policy` from `_headers`.

`_headers` sends `Strict-Transport-Security: max-age=31536000` (no `includeSubDomains`, no `preload`). Add those
only once every subdomain is HTTPS-only for good, since preload is hard to undo.

Keep the IONOS registration on auto-renew (it expires 2027-11-27); moving DNS to Cloudflare does not move the
registration.

## Download buttons and release asset names

`download.html` asks `https://api.github.com/repos/adramelech/MyXterm/releases` (no token; the unauthenticated limit is
60 requests per hour per IP, so the answer is cached in `sessionStorage` for 10 minutes), takes the newest
non-draft release (pre-releases included) and matches its assets by name (`ASSETS` in `assets/releases.js`):

| Button | First pattern that matches wins |
|---|---|
| Windows .zip | `windows.*(x86_64\|x64\|amd64).*\.zip$` |
| Windows .msi | `windows.*(x86_64\|x64\|amd64).*\.msi$`, then `(x86_64\|x64\|amd64).*\.msi$` |
| macOS Apple silicon | `macos.*(arm64\|aarch64).*\.dmg$`, then the same with `.zip` |
| macOS Intel | `macos.*(x86_64\|x64\|intel).*\.dmg$`, then the same with `.zip` |
| Linux .deb | `(amd64\|x86_64).*\.deb$`, then any `.deb` |
| Linux .rpm | `(x86_64\|amd64).*\.rpm$`, then any `.rpm` |
| Linux .AppImage | `(x86_64\|amd64).*\.AppImage$`, then any `.AppImage` |
| Linux .tar.gz | `linux.*(x86_64\|amd64).*\.tar\.gz$`, then `linux.*\.tar\.gz$` |
| Checksums | `SHA256SUMS` or `SHA256SUMS.txt` (linked from the status line) |

Matching is case-insensitive. Names that light up every button, for a tag `v0.4.0`:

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

The current `release-build.yml` already produces `myxterm-<label>-<tag>.zip` / `.tar.gz` with the labels
`windows-x86_64`, `macos-arm64` and `linux-x86_64`, which match. It uploads workflow artifacts only; a button lights up only once a GitHub Release
(pre-releases count, for example an unsigned `preview-<commit>` build) carries a matching file. Links are only accepted when they point into
`https://github.com/adramelech/MyXterm/releases/download/`. When GitHub provides an asset `digest`
(`sha256:...`), the button shows it. With no release, no matching asset, an API error or a rate limit, the
button is disabled and points to build-from-source; the site never invents a download link.

## Development log

`news.html` is generated from the real git history. Refresh it before committing website changes:

```bash
git fetch origin
python3 website/tools/devlog.py            # reads origin/main (what GitHub has), else main, else HEAD
python3 website/tools/devlog.py --check    # exit 1 if news.html is stale
```

It replaces only the block between the `devlog:begin` / `devlog:end` markers. Milestones (v0.1, v0.2, v0.3) are the
first commits whose subjects name a version listed in `MILESTONE_NOTES` in the script; they are internal development
milestones, not releases. Add a note there when a new milestone lands. They have no version tag or
GitHub release, and the log must never claim one.

## Editing pages

Pages are hand-written HTML sharing one header and footer; when you change navigation or the footer, change it
in every page (`grep -l 'site-nav' -r website`). Content rules (from `CLAUDE.md`): never invent features,
benchmarks, versions, download links or screenshots; mark planned items as planned; MobaXterm is named only
descriptively (never "free MobaXterm" or "MobaXterm clone"; see `docs/research/NAME_CHECK.md`), and every page footer
says MyXterm is not affiliated with Mobatek or MobaXterm.

Screenshots: copy from `docs/screenshots/` under the same names (`hosts-dark.png`, `hosts-light.png`,
`hosts-high-contrast.png`, `terminal-highlight-dark.png`, `terminal-split-dark.png`, `palette-dark.png`,
`editor-dark.png`; 1440 × 900). `hosts-dark.png` is also the Open Graph image. Update the `alt` text when a
screenshot's content changes.

The docs pages and feature tables mirror files in the repository at the commit named on each page; the
repository wins when they differ.

## Privacy and security

- No cookies, no analytics, no third-party fonts or scripts. The only cross-origin request is the browser's call to
  `api.github.com` on the download and releases pages.
- `_headers` sets a CSP of `default-src 'none'` with `self` for scripts, styles, images and fonts and
  `connect-src https://api.github.com`, plus `frame-ancestors 'none'`, `nosniff`, `Referrer-Policy: no-referrer`.
  No inline scripts or styles (the JSON-LD blocks are non-executable data).
- Release data is inserted with `textContent` only.
