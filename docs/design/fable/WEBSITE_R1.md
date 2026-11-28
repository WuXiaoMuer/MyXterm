# WEBSITE_R1: review of the myxterm.org site before go-live

Reviewer: Fable (claude-fable-5-2), 2026-11-28. Scope: `website/` at branch `feature/v0.4-tree-polish` (HEAD 992ca5f).
This is my own text. Not legal advice where trademarks are discussed.

## How I checked
- Read every page, `site.css`, `releases.js`, `_headers`, `README.md`, `sitemap.xml`, `robots.txt`, `NAME_CHECK.md`.
- Served `website/` on loopback and rendered index, download and news at 1280 px and 360 px, dark and light. Measured
  `scrollWidth` of all 14 pages at 360 px (no horizontal overflow anywhere).
- Cross-checked every feature ID and status in `mobaxterm-alternative.html` against `docs/features.toml` (36 IDs, all match),
  and the 200 / 53 / 1 / 146 numbers (match).
- Queried the live GitHub Releases API and compared it with what the download page renders.
- Not checked: the deployed Cloudflare behaviour (headers, redirects, 404), real phones, screen readers, Lighthouse numbers.
  Screenshots at 360 px of the comparison table failed in my tool; I verified its stacking only by reading the CSS.

## Verdict
**Do not go live yet. Go live after the 7 must-fixes; all are small.** The base is good: honest about pre-alpha, no
invented versions, testimonials, star counts or download links, tiny page weight, no third-party requests, a strict CSP,
and the look is clearly the app's. The feature tables are true to `features.toml`. The problems are (a) four statements that
are not backed by evidence or contradict the live state, (b) download logic that will misreport as soon as there is more than
one release or the API fails, and (c) wording that raises the trademark risk for no SEO gain.

On the owner's goal of "top 1 in Google": no page design gets a new domain with no inbound links and no released product to
number one for "MobaXterm alternative"; that query is held by directories and by products with years of links. What this site
can do is be indexable, accurate and the best answer to narrower queries ("MobaXterm alternative Mac open source",
"import MobaXterm sessions"), and climb as real releases, packages (Homebrew, winget, Flathub), directory listings and
mentions arrive. Any shortcut (keyword stuffing, near-duplicate landing pages, bought links, fake ratings in structured data)
risks a penalty and breaks CLAUDE.md §10. I recommend none of them.

## Must fix (blocking)

1. **Performance stated as fact without a measurement (CLAUDE.md §10).** `index.html` "Fast" card: "When idle it uses 0 % CPU"
   and "a performance budget enforced by benchmarks". The project's own result
   (`benchmarks/results/2026-11-27-gpui-gate1/README.md`) says idle CPU "needs a ≥ 60 s settled measurement before pass/fail",
   and no workflow in `.github/workflows/` runs a benchmark. Reword as a design rule and a target (copy below), or measure and link.
   Also give "Session store built for 10,000+ hosts" a link to its benchmark result or soften it; I did not verify that number.

2. **"Daily use" is not supportable.** It appears on `index.html`, `download.html`, `ssh-client-mac-linux.html`,
   `docs/getting-started.html` and in the FAQ ("used daily"). The whole git history is 2026-11-27 to 2026-11-28. Say
   "developed and run on macOS (Apple silicon)".

3. **The site contradicts the live release state.** Hero: "No signed release yet. You build it from source." FAQ (visible and
   JSON-LD): "Until then, build it from source." Migration step 1: "(no release yet)". But GitHub has pre-release
   `preview-2396081` with `myxterm-windows-x86_64-2396081.zip`, and the download page shows a blue primary **Download** button
   for it, inside a card that says "not tested by hand yet". Fix both sides: one sentence everywhere ("No signed release.
   Unsigned preview builds for some platforms, or build from source"), and the button for a pre-release must read
   **"Download unsigned preview"**, in the secondary style with the amber `PREVIEW` plate, never the primary style.

4. **`releases.js` release selection and failure states.**
   - It takes `list[0]`, the newest non-draft of any kind. After the first stable release, the next CI preview replaces it on
     the buttons, usually with fewer files. Rule: sort by `published_at` yourself; primary buttons come from the newest
     non-prerelease; if there is none, or it lacks a file, offer the newest pre-release per slot, labelled as in item 3.
   - On an API error or rate limit every slot says **"Not released yet"**. That is false when releases exist, and the audience
     sits behind corporate NAT where 60 requests/hour per IP runs out. The error state must say "Couldn't check" and link to
     GitHub Releases. Better: keep a static "All files on GitHub Releases" link in each card in the HTML, so the page works
     with no JavaScript, for crawlers and when the API is down.
   - Fallback patterns ignore architecture: `/\.deb$/`, `/\.rpm$/`, `/\.AppImage$/`, `/linux.*\.tar\.gz$/` will present an
     arm64 file under a card that says x64. Exclude `arm64|aarch64` in the fallbacks or drop them.
   - `.zip` patterns also match symbol archives (`…-dSYM.zip`, `…-pdb.zip`, `…-symbols.zip`). Exclude those names.
   - The footer says only "the Releases page asks the public GitHub API"; the Download page does too. Correct it.

5. **Trademark and comparative-claims hygiene** (NAME_CHECK mitigation 2 is followed in the letter; these go beyond it).
   - Take "MobaXterm" out of the **home page** `<title>`, `og:title` and `twitter:title`. Keep it on the comparison page,
     where the use is plainly descriptive. A brand home page titled with a competitor's mark, from a product with a
     similar name in the same class, is the weakest position to defend and adds little ranking value.
   - `docs/features.html`: remove "Defects: 140 MobaXterm issues collected during research (MOBA-*)". Publishing a count of a
     competitor's defects on a product site is denigration with no user value. Keep the research in the repository.
   - Replace "coloured like MobaXterm" (changelog) and "2/4 presets like MobaXterm" (features) with neutral wording.
   - Comparison table: the rows that assert something negative ("Its FAQ suggests deleting the `known_hosts` file",
     "No checksum verification documented", "Not documented", "marked experimental", the Home edition limits) each need the
     source link and "as of 2026-11-27" in or under the cell, and wording that states only what the source says. Mobatek is
     a French company; comparative statements there are expected to be objective and verifiable. Drop any row you
     cannot source to a Mobatek page.
   - Nav label "vs MobaXterm" on every page: change to "Compare". The page title carries the keyword.
   - Going live is the public launch that `ACCESS_STATUS.md` decision 7 deferred to T13.4. List "trademark opinion before
     promoting the site" under Pending owner actions; that decision is the owner's, not Claude's.

6. **Describe the review honestly.** "an independent AI reviewer, Fable" (home, FAQ, security page): I am a second AI model
   invoked by the implementing agent. Say "a second AI model, Fable, reviews … at fixed gates. No human or third-party
   security audit has been done yet." The security page already admits the missing audit; the home page and FAQ should too.

7. **Ambiguous safety claim.** "Selecting a PROD host says 'Connect to PROD' out loud" reads as speech output. Write
   "shows 'Connect to PROD' in words, not only in colour".

## Should fix

**First impression (question 1)**
- The H1 is the wordmark with a small grey subtitle; the value sits in a 50-word paragraph. At 360 px the header is 117 px
  tall and the screenshot starts at 773 px, below the first screen. Put the value in the H1, cut the lede to two lines.
- No screenshot shows a remote session. All terminal shots are local zsh. For a site selling SSH and SFTP the hero or the
  first gallery image should be a real capture of an SSH pane with its identity strip and the Files dock or Commander
  (demo names, lab or container sshd). The Hosts page is a good second image.
- "How to get it" is vague; use "Download or build". Pre-alpha status is honest and not off-putting; keep the strip.
- No favicon, app icon or logo anywhere (`/favicon.ico` will 404). Add `favicon.svg`, a 48 px PNG and an apple-touch-icon.

**Information architecture (question 2)**
- Missing and worth adding, in this order: an **import guide** (MobaXterm, PuTTY, SecureCRT, `~/.ssh/config`: what is read,
  what is skipped, never passwords); a **keyboard shortcuts** page generated from the command table; a short **privacy**
  page (what the app and the site send: nothing, plus the GitHub API call); an **Atom feed** for the devlog; a
  **community** line (GitHub Discussions is enabled on the repository but not linked anywhere).
- The footer has only GitHub links. Add a site column (Download, Docs, Compare, FAQ, Devlog, Roadmap, Security).
- Docs pages have breadcrumbs but no sibling navigation. Add a docs sidebar or a prev/next row.
- `docs/features.html` is 28,880 px tall at 360 px and `docs/changelog.html` 23,474 px. Add an in-page index and put the
  P1 and P2 tables in `<details>`.
- `releases.html` is empty without JavaScript and duplicates the download page. Fold it into Download or keep it out of
  the sitemap until it has content.
- `website/tools/devlog.py` is deployed with the site. Move it outside the output directory.

**SEO (question 3)**
- Internal links use `.html` while canonicals are extensionless; on Cloudflare Pages every internal click is a 308.
  Link to the extensionless URLs (preview locally with `wrangler pages dev`, which needs no account).
- Structured data: `SoftwareApplication` is valid, but Google shows the software rich result only with a rating or review.
  Do not add one until real ones exist. Remove the duplicate block from the comparison page. `FAQPage` matches the visible
  text and is harmless, but Google limits FAQ rich results to a few site categories, so expect nothing from it. Add
  `WebSite` on the home page and `BreadcrumbList` on docs pages.
- Open Graph image: a 1440 × 900 screenshot is cropped in 1.91:1 cards and its text is unreadable at card size. Make one
  1200 × 630 image (wordmark, one-line value, a cropped piece of the Hosts page) and add `og:image:width`/`height`.
- Images: 1.3 MB of PNG on the home page. LCP risk is low (187 KB hero, dimensions set, lazy below the fold), CLS risk none.
  Still, ship WebP at 1440 and 720 with `srcset`/`sizes` and PNG fallback; gallery images render at about 560 px wide.
- `sitemap.xml`: use each page's real last-change date, not one date for all.
- `/assets/*` is cached for one hour; move to versioned file names and a long `max-age`.
- Do not split into many near-identical landing pages ("for Mac", "for Linux", "PuTTY alternative"…). Add a page only when
  it has its own content, for example per-OS install instructions once packages exist.
- Body copy says "macOS" only; people search "Mac". Use both naturally on the two landing pages.

**Download and headers (question 4)**
- Security is sound: API data goes in through `textContent`, hrefs are prefix-checked, `credentials: "omit"`, CSP
  `default-src 'none'` with `connect-src https://api.github.com`. I found a leftover test entry in the browser's
  `sessionStorage` on the local origin (release name `<img src=x onerror=alert(1)>`); it rendered as inert text. I removed it.
- `<span class="btn btn-disabled" aria-disabled="true">` has no role, so the attribute does nothing. Use plain text.
- The SHA-256 shown comes from the same GitHub API as the file: it detects corruption, not a compromised account.
  The "Before you trust a build" section says this well; move one sentence of it next to the hashes.
- OS highlight works; add ARM Linux and Windows-on-ARM wording when such builds exist.

**Visual design (question 5)**
- Tokens, plates, the mono status strip and the density match DES-007 and the app. Dark and light both hold up. The hero
  swapping to the light screenshot in light mode is a good touch.
- Environment colour is used as decoration: the red PROD edge on "Safe by design", green on "Yours", amber on the status
  strip. ENV_COLOUR_R1's rule is that these colours mean an environment and nothing else. Use the neutral border or the
  accent for feature cards; keep red, amber and teal for the PROD, STG and LAB plates.
- Mobile 360 px: no overflow on any page; nav wraps to three rows. Collapse it to one scrolling row or a `<details>` menu.
- Accessibility: skip link, focus ring, `aria-current`, table headers, forced-colors and reduced-motion are all present.
  Seven inline footer/nav links are under 24 px tall; give footer links more line height.

**Devlog (question 6)**
- It is honest: generated from git, every line links to a commit, milestones marked INTERNAL and "nothing to download".
- It is not engaging: 149 commit subjects in two day-sections, with internal references in the text
  ("SESSION_TREE_R1 2.1 2.2 2.3 2.4 2.6", "(Fable UI R2 #3)", "B6"). Strip review IDs from the public lines.
- "v0.1, v0.2, v0.3" on consecutive days look like releases even with the plate. Call them "Milestone 1/2/3" until a git
  tag and a GitHub release exist; then the version number means one thing everywhere.
- Structure that shows activity without padding: (1) top strip with last commit date, commit count and a link to the
  commit list; (2) one hand-written entry per week, three to five sentences plus one real screenshot, written only from
  that week's commits; (3) under each entry the generated list inside `<details>`; (4) group by ISO week once the log
  spans more than 14 days; (5) Atom feed of the weekly entries; (6) rename the nav item from "News" to "Devlog".
  A project two days old should look two days old. Regularity over the coming weeks is what reads as active.

## Copy suggestions (exact text)

Home
- `<title>`: `MyXterm: free SSH and SFTP client for Mac, Linux and Windows`
- description: `MyXterm is a free, open-source terminal, SSH and SFTP workstation for macOS, Linux and Windows, built for network, SRE and security engineers. Pre-alpha: unsigned preview builds or build from source.`
- H1: `One free app for SSH, SFTP, tunnels and serial consoles, on macOS, Linux and Windows`
- lede: `MyXterm is an open-source workstation for people who run infrastructure from a terminal. It always shows which host your keystrokes go to. No accounts, no telemetry, no paid edition.`
- strip: `PRE-ALPHA · No signed release · Developed and run on macOS (Apple silicon) · Windows and Linux build in CI, not hand-tested`
- buttons: `Download or build` · `What works today` · `Source on GitHub`
- "Fast" card: `A GPU-rendered terminal built against a written performance budget. The design rule: an idle window draws no frames and runs no polling timers. Most budget numbers are targets and are not all measured yet.`
- "How it's built", last bullet: `Claude Code (Anthropic) writes the code. A second AI model, Fable, reviews design, architecture, security and performance at fixed gates, and its reviews are kept word for word in the repository. No human or third-party security audit has been done yet.`

Comparison page (nav label `Compare`)
- `<title>`: `Open-source alternative to MobaXterm for Mac and Linux | MyXterm`
- description: `MobaXterm runs on Windows. MyXterm is a free, open-source SSH, SFTP and terminal app that runs natively on macOS, Linux and Windows and imports MobaXterm sessions. A sourced, feature-by-feature comparison; MyXterm is pre-alpha.`
- H1: `An open-source alternative to MobaXterm for macOS, Linux and Windows`
- migration step 1: `Get MyXterm: an unsigned preview build if one exists for your system, or build from source.`

SSH landing page
- `<title>`: keep. description: `MyXterm is a free, open-source SSH and SFTP client and terminal for Mac and Linux (and Windows): jump hosts, tunnels, serial consoles, secrets only in the OS keychain. Pre-alpha.`

Download
- `<title>`: `Download MyXterm for Windows, macOS and Linux (preview builds)`
- description: `Get MyXterm for Windows, macOS and Linux. Pre-alpha: unsigned preview builds when available, with SHA-256 for every file, or build from source in three commands.`
- pre-release button: `Download unsigned preview`; API failure: `Couldn't check GitHub. Open GitHub Releases`

FAQ
- "Where can I download it?": `From the download page, which links to files on GitHub Releases. Today those are unsigned preview builds for some platforms; you can also build from source with Rust 1.100 using cargo run --release -p myxterm-desktop.`
- New question: `Is there a MobaXterm for Mac or Linux?` Answer: `MobaXterm is a Windows program made by Mobatek. MyXterm is a separate open-source project, not affiliated with Mobatek, that runs natively on macOS and Linux as well as Windows and can import MobaXterm session files.`
- "Which platforms": replace `used daily on macOS` with `developed and run on macOS`.

Never write: "free MobaXterm", "MobaXterm for Mac" as a name for this product, "MobaXterm clone", "like MobaXterm".

## Acceptance checks
1. `grep -rn "daily use\|used daily\|0&nbsp;% CPU\|out loud\|like MobaXterm\|MOBA-\|MobaXterm issues" website/` returns nothing.
2. `grep -c -i mobaxterm website/index.html`: the mark is absent from `<title>`, `og:title`, `twitter:title`; present only in
   body links, the import line and the footer disclaimer.
3. Every negative or limit statement in the comparison table has a link to a Mobatek page and a date.
4. `releases.js` tests with fixture JSON (run in Node or a browser harness), all passing:
   stable + newer preview → buttons show the stable; preview only → every live button reads "Download unsigned preview" and
   is not `.btn-primary`; arm64-only `.deb` → the x64 slot stays empty; `…-dSYM.zip` is not picked; HTTP 403 with
   `x-ratelimit-remaining: 0` and a network error → no slot says "Not released yet"; a release name containing markup
   renders as text; an asset URL outside `/releases/download/` is ignored.
5. With JavaScript disabled, each platform card still has a working link to GitHub Releases.
6. Hero, FAQ (visible text and JSON-LD, identical), comparison page and download page describe the release state with the
   same sentence, and it matches `gh release list` on the day of deploy.
7. `/favicon.ico` and `/favicon.svg` return 200; the OG image is 1200 × 630 and declared with width and height.
8. On the deployed site: `curl -sI https://myxterm.org/download` is 200 with the CSP header; no internal link on any page
   answers with a 3xx; `https://<project>.pages.dev/` carries `X-Robots-Tag: noindex`; `/tools/devlog.py` is 404.
9. Rich Results Test and Schema Markup Validator report no errors for `/` and `/faq`; no `aggregateRating`, `review` or
   `softwareVersion` is present until real ones exist.
10. At 360 × 740 the H1, the status strip and the primary button are on the first screen; `scrollWidth == clientWidth` on
    every page; header height ≤ 64 px.
11. Feature cards use no environment colour; red, amber and teal appear only on PROD, STG and LAB plates and status text.
12. Devlog: no review IDs in public lines; no "v0.x" label without a matching git tag; `news` has an Atom feed linked with
    `<link rel="alternate" type="application/atom+xml">`; `devlog.py --check` passes.
13. Lighthouse mobile on `/` (run after deploy, recorded, not assumed): LCP ≤ 2.5 s, CLS ≤ 0.1, accessibility ≥ 95.
14. `ACCESS_STATUS.md` → Pending owner actions lists the trademark opinion (T13.4) as open before the site is promoted.

## Side note for Claude
`CLAUDE.md` §11 says the repository is private; `gh repo view` reports it PUBLIC with Discussions enabled. Update the
environment facts, since every GitHub link and the download page depend on it staying public.
