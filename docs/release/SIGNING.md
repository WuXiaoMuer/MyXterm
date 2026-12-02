# Code signing: getting MyXterm past SmartScreen and Gatekeeper

Status 2026-12-02: Windows and Linux builds are unsigned; macOS builds are ad-hoc signed. **Apple: account active
(Team GSP98WGP7L), certificate pending**; the release workflow signs and notarizes as soon as the `macos-signing`
environment holds the secrets (section 3).
Before that, 2026-11-28: **every build was unsigned.** On Windows, SmartScreen says "Windows protected your PC… Unknown
publisher" (seen on a lab Windows Server 2022 with `preview-2396081`). On macOS, Gatekeeper refuses to open a
downloaded MyXterm.app until the user goes to System Settings → Privacy & Security → Open Anyway. Linux has no such
gate.

Only a signature from a certificate the OS trusts removes the warning. Each route below needs the owner's identity
(and, for Apple, money), so **applying is an owner action**. Everything on the build side is prepared so signing turns
on as soon as a certificate or approval exists. Prices and terms are as remembered on 2026-11-28: **check them when
applying.**

## Recommended plan

| Platform | Route | Cost | Who | Result |
|---|---|---|---|---|
| Windows | **SignPath Foundation** (free code signing for open-source projects) | free | owner applies; CI does the rest | signed `.exe`/`.msi`, publisher "SignPath Foundation"; SmartScreen reputation builds over downloads |
| Windows | **Microsoft Store** (MSIX) + **winget** | free (individual developer account) | owner creates the Partner Center account; CI builds the MSIX | Store packages are signed by Microsoft: no SmartScreen warning |
| macOS | **Apple Developer Program** → Developer ID Application certificate + notarization | **$99 / year** (paid; account active, Team GSP98WGP7L) | owner creates the certificate and API key; CI signs and notarizes | opens with no warning; Homebrew cask possible |
| Linux | none required; optional GPG-signed apt/dnf repository, Flathub | free | later | — |

Alternatives, if the plan above stalls:
- **Certum "Open Source Code Signing" certificate** (Windows): a certificate in the owner's name for open-source
  developers, low cost (about €50–100 / year), smart card or Certum's cloud signing. Works with `signtool` in CI.
- **Azure Trusted Signing**: about $10 / month; identity rules for individuals depend on the country.
- **EV certificates** no longer give instant SmartScreen reputation (since 2024), so they are not worth their price here.

What signing does **not** do: a brand-new certificate can still show a SmartScreen warning for its first few hundred
downloads, until reputation accrues. The Store route avoids that. Never tell users to turn SmartScreen or Gatekeeper
off; "More info → Run anyway" / "Open Anyway" is acceptable for preview builds only.

## Owner steps

### 1. SignPath Foundation (Windows, free)
**Status: application submitted 2026-11-28** (download URL left empty: the download page may only claim SignPath signing once approved).
1. Go to SignPath's open-source programme page (signpath.org) and apply for the project.
2. Paste the application text from the section below; repository `https://github.com/adramelech/MyXterm`.
3. When approved, SignPath gives an organisation ID, a project slug and a CI user API token. Add them as GitHub
   repository secrets (Settings → Secrets and variables → Actions):
   `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_API_TOKEN` (and the signing-policy slug they name).
   Only the owner sees or handles the token.

### 2. Microsoft Partner Center (Store + winget, free)
1. Create an individual developer account at Microsoft Partner Center with your Microsoft account.
2. Reserve the app name (MyXterm is subject to the trademark decision, T13.4).
3. Note the publisher identity string the account shows (`CN=…`); it goes into `packaging/msix/store-identity.json`
   (full checklist: `MICROSOFT_STORE.md`).

### 3. Apple Developer ID (macOS)
**Status: account active (Team GSP98WGP7L), certificate pending.** Update 2026-12-02: the certificate exists
(`Developer ID Application: Pavel Stegnii (GSP98WGP7L)`, valid until 2028-01-01) and the `macos-signing` environment
holds the secrets; the first signed run is the check in 3.6. Everything below runs on the owner's Mac; the
certificate, its private key, the .p12 password and the API key never leave it except as GitHub secrets. Nobody else
sees or handles them.

**3.1 Certificate signing request (CSR).** Keychain Access → menu Keychain Access → Certificate Assistant → Request a
Certificate From a Certificate Authority. User Email Address: your Apple ID email; Common Name: `Pavel Stegnii`;
CA Email Address: empty; **Saved to disk**; Continue. This makes `CertificateSigningRequest.certSigningRequest` and
keeps the private key in your login keychain.

**3.2 Developer ID Application certificate.** developer.apple.com → Account → Certificates, Identifiers & Profiles →
Certificates → **+** → **Developer ID Application** → Continue → Profile Type **G2 Sub-CA (Xcode 11.4.1 or later)** →
upload the CSR → Continue → Download `developerID_application.cer`, double-click it so it joins the private key in
the login keychain. Check: `security find-identity -v -p codesigning` lists
`"Developer ID Application: Pavel Stegnii (GSP98WGP7L)"`.

**3.3 Export the .p12.** Keychain Access → login → My Certificates → expand `Developer ID Application: Pavel Stegnii
(GSP98WGP7L)` so the private key shows → select the certificate → File → Export Items → format Personal Information
Exchange (.p12) → `cert.p12` → set a strong export password (a new one, kept in your password manager). Keep the
file out of any repository folder; delete it after step 3.5.

**3.4 App Store Connect API key (notarization).** appstoreconnect.apple.com → Users and Access → Integrations →
App Store Connect API → Team Keys → **+** → name `MyXterm notarization`, Access **Developer** → Generate. Note the
**Key ID** and the **Issuer ID** shown above the table, then **Download API Key** (`AuthKey_<KEYID>.p8`; Apple lets you
download it only once).

**3.5 GitHub environment and secrets.** The secrets live in the environment `macos-signing`, which only `main` and
`v*` tags can use, so no pull request or other branch ever sees them. Create or update it (safe to rerun; GitHub also
creates an empty one the first time the workflow names it):
```sh
repo=adramelech/MyXterm
gh api -X PUT "repos/$repo/environments/macos-signing" --input - <<'JSON'
{"deployment_branch_policy": {"protected_branches": false, "custom_branch_policies": true}}
JSON
gh api -X POST "repos/$repo/environments/macos-signing/deployment-branch-policies" -f name=main -f type=branch
gh api -X POST "repos/$repo/environments/macos-signing/deployment-branch-policies" -f name='v*' -f type=tag
gh api "repos/$repo/environments/macos-signing/deployment-branch-policies" --jq '.branch_policies[] | "\(.type) \(.name)"'
```
(The same in the web UI: Settings → Environments → New environment `macos-signing` → Deployment branches and tags →
Selected branches and tags → add branch `main` and tag `v*`. Add no required reviewers: they would hold every push
to `main`.)

Then set the secrets from the files, never pasting a value into a command line or a chat (run from the folder that
holds the files; `gh secret set` without a value prompts for it with hidden input):
```sh
repo=adramelech/MyXterm
base64 -i cert.p12 | gh secret set MACOS_CERT_P12_BASE64 --env macos-signing --repo "$repo"
gh secret set MACOS_CERT_PASSWORD --env macos-signing --repo "$repo"        # prompts: the .p12 export password
base64 -i AuthKey_<KEYID>.p8 | gh secret set ASC_KEY_P8_BASE64 --env macos-signing --repo "$repo"
gh secret set ASC_KEY_ID --env macos-signing --repo "$repo"                 # prompts: the Key ID
gh secret set ASC_ISSUER_ID --env macos-signing --repo "$repo"              # prompts: the Issuer ID
gh variable set APPLE_TEAM_ID --env macos-signing --repo "$repo" --body GSP98WGP7L   # not a secret
gh secret list --env macos-signing --repo "$repo"; gh variable list --env macos-signing --repo "$repo"
```
Then delete `cert.p12` (the key stays in the login keychain) and store `AuthKey_<KEYID>.p8` in your password manager
or delete it (a lost key is revoked and replaced in App Store Connect, step 3.4).

**3.6 Verify.** Run the workflow by hand on `main`: `gh workflow run release-build.yml --ref main --repo
adramelech/MyXterm` (or Actions → release-build → Run workflow → main). In the `macos-15` job, the step
`macos-sign: configured?` says "on"; `macos-sign: sign, notarize and staple MyXterm.app` and the `.dmg` step show
`status: Accepted` from the notary service, `The staple and validate action worked!` and
`source=Notarized Developer ID` from `spctl`. On a Mac, download the `.dmg` artifact and open it: no Gatekeeper
warning. Some but not all of the secrets is an error that fails the job (it never falls back to ad-hoc silently).

Renewal: the certificate (`Developer ID Application: Pavel Stegnii (GSP98WGP7L)`) is valid until 2028-01-01; repeat
3.1–3.3 and replace the two certificate secrets before then. Apps signed before then keep working (secure timestamp).

## What CI does once the secrets exist

- **Windows**: after the release build, upload `myxterm.exe` (and the MSI when it exists) to SignPath through its
  GitHub action, wait for the signed artifact, verify the signature (`Get-AuthenticodeSignature` must be `Valid`),
  then package. Skipped, with a notice, when the secrets are absent.
- **macOS** (done; `scripts/release/macos-sign.sh`, steps `macos-sign: …` in `release-build.yml`): the macOS job uses
  the `macos-signing` environment only on `main` and `v*` tags. With the secrets it imports the `.p12` into a
  temporary keychain with a random password; picks the identity by its hash and checks it is
  `Developer ID Application: … (GSP98WGP7L)`; signs nested code first (`myxterm-rdp-engine`, any dylib), then
  `MyXterm.app`, with `codesign --force --options runtime --timestamp` and no entitlements (nothing JITs, loads
  unsigned code or sends Apple events; an entitlement is added only for an engine shown to need one); notarizes the
  app (`notarytool submit --wait --timeout 30m`, the notary log printed on failure) and staples it, so the `.zip` and
  the app inside the `.dmg` carry their ticket; builds the `.dmg`, signs, notarizes and staples it; verifies with
  `codesign --verify --deep --strict`, `spctl -a -vv` (app) and `spctl -a -vv -t install` (dmg), both required to say
  `source=Notarized Developer ID`; an `always()` step deletes the keychain and key files. The `.dmg` is not touched
  after stapling, so SHA256SUMS and `latest.json` hash the final file. Without any secret (pull requests, branches,
  forks) the app stays ad-hoc signed (`cargo xtask bundle-macos`) and a notice says so; some but not all of them
  fails the job. `MYXTERM_SKIP_ADHOC_SIGN=1` makes `bundle-macos` skip the ad-hoc signature when real signing
  follows.
- **Store**: done (ADR-0012): the release workflow's `msix` job packs the release `myxterm.exe` into an unsigned
  MSIX for Store upload and tests a test-signed copy on the runner; the publisher comes from
  `packaging/msix/store-identity.json` (step 2.3). Submission stays manual: `MICROSOFT_STORE.md`.
- **winget**: a manifest pointing at the GitHub release asset and its SHA-256, submitted as a PR to
  `microsoft/winget-pkgs` after each real release.

## SignPath application text (ready to paste)

> **Project:** MyXterm — https://github.com/adramelech/MyXterm (website https://myxterm.org)
>
> **What it is:** a free, open-source (Apache-2.0) remote-infrastructure workstation for macOS, Windows and Linux:
> terminal, SSH, SFTP/FTP(S), tunnels, serial consoles, Telnet, RDP/VNC launchers and network tools, for network,
> security and systems engineers. Free forever: no paid edition, no accounts, no telemetry.
>
> **Why signing:** Windows users get a SmartScreen "Unknown publisher" warning on every build. We want users to be
> able to verify that a download really comes from this repository's CI.
>
> **Build:** fully automated on GitHub Actions (`.github/workflows/release-build.yml`) from tagged commits on a
> branch-protected `main`; Actions are pinned by commit SHA; builds are reproducible from the public source;
> dependency licences and advisories are checked in CI (`cargo deny`, secret scanning).
>
> **Maintainer:** Pavel Stegnii (GitHub `adramelech`). Contributions under DCO sign-off.
>
> **Artifacts to sign:** `myxterm.exe` (x86_64) and, later, its MSI installer.

## Verification after signing
- Windows: `Get-AuthenticodeSignature myxterm.exe` → `Status: Valid`; download on a clean VM and check whether
  SmartScreen still warns (record it; reputation takes time).
- macOS: `spctl -a -vv MyXterm.app` → `accepted, source=Notarized Developer ID`; open the downloaded `.dmg` on a
  clean Mac with no warning.
