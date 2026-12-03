# Code signing: getting MyXterm past SmartScreen and Gatekeeper

Status 2026-12-02: **every build is unsigned** (macOS: ad-hoc signature only). The signing steps are in the release
workflow and switch on by themselves when the secrets listed under "Secrets to add" exist; until then each run prints
a notice saying signing was skipped. On Windows, SmartScreen says "Windows protected your PC… Unknown
publisher" (seen on a lab Windows Server 2022 with `preview-2396081`). On macOS, Gatekeeper refuses to open a
downloaded MyXterm.app until the user goes to System Settings → Privacy & Security → Open Anyway. Linux has no such
gate.

Only a signature from a certificate the OS trusts removes the warning. Each route below needs the owner's identity
(and, for Apple, money), so **applying is an owner action**. The build side is in place (see "What CI does"), so signing
turns on as soon as a certificate exists. Prices and terms are as remembered on 2026-11-28: **check them when
applying.**

## Recommended plan

| Platform | Route | Cost | Who | Result |
|---|---|---|---|---|
| Windows | **SignPath Foundation** (free code signing for open-source projects) | free | owner applies; CI does the rest | signed `.exe`/`.msi`, publisher "SignPath Foundation"; SmartScreen reputation builds over downloads |
| Windows | **Microsoft Store** (MSIX) + **winget** | free (individual developer account) | owner creates the Partner Center account; CI builds the MSIX | Store packages are signed by Microsoft: no SmartScreen warning |
| macOS | **Apple Developer Program** → Developer ID Application certificate + notarization | **$99 / year** | owner enrols and creates the certificate; CI signs and notarizes | opens with no warning; Homebrew cask possible |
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
**Status: applied 2026-11-28, declined.** Re-apply once the project has public use. Until then the Microsoft Store
package is the signed Windows route and the `.msi` / `.zip` stay marked unsigned, unless a certificate from
"Alternatives" above is bought. The steps below are kept for the re-application.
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

### 3. Apple Developer Program (macOS, $99 / year)
Not urgent: buy it when the first real release is close.
1. Enrol as an individual at developer.apple.com with your Apple ID (identity check).
2. In Certificates, Identifiers & Profiles, create a **Developer ID Application** certificate; export it as `.p12`
   with a strong password.
3. Create an **app-specific password** (appleid.apple.com) or an App Store Connect API key for notarization.
4. Add the GitHub secrets listed under "Secrets to add" below.

## Secrets to add

GitHub → repository → Settings → Secrets and variables → Actions → **New repository secret**. Names are exact.
Nothing else has to change: the next `release-build` run on `main`, on a tag or started by hand signs. Pull requests
never sign (and never see the secrets).

**macOS (Developer ID + notarization)**

| Secret | Value |
|---|---|
| `MACOS_CERT_P12_BASE64` | the **Developer ID Application** certificate with its private key, exported from Keychain Access as `.p12`, then `base64 -i cert.p12 \| pbcopy`. Its presence is what turns macOS signing on |
| `MACOS_CERT_PASSWORD` | the password chosen when exporting the `.p12` |
| `APPLE_TEAM_ID` | the 10-character Team ID (developer.apple.com → Membership). The build refuses a certificate of another team |

and, for notarization, **one** of these two sets (the API key is preferred: it is not tied to the Apple ID's password
and can be revoked on its own):

| Secret | Value |
|---|---|
| `ASC_KEY_ID` | App Store Connect → Users and Access → Integrations → Team Keys: the key's ID (role "Developer" is enough) |
| `ASC_ISSUER_ID` | the Issuer ID shown on the same page |
| `ASC_KEY_P8_BASE64` | the downloaded `AuthKey_<id>.p8`, base64-encoded (`base64 -i AuthKey_XXXX.p8 \| pbcopy`) |

| Secret | Value |
|---|---|
| `APPLE_ID` | the Apple ID e-mail of the developer account |
| `APPLE_APP_PASSWORD` | an app-specific password made at account.apple.com for that Apple ID |

With the certificate but neither notarization set, the app is signed and **not** notarized; the run says so in a
warning, and Gatekeeper still warns users.

**Windows (Authenticode), only if a certificate is bought**

| Secret / variable | Value |
|---|---|
| `WINDOWS_CERT_PFX_BASE64` (secret) | a code-signing certificate with its private key as `.pfx`, base64-encoded. Its presence turns Windows signing on |
| `WINDOWS_CERT_PASSWORD` (secret) | the `.pfx` password |
| `WINDOWS_TIMESTAMP_URL` (variable, optional) | the RFC 3161 timestamp server of the certificate's issuer; default `http://timestamp.digicert.com` |

Certificates issued since June 2023 live on a hardware token or in the issuer's cloud and cannot be exported as a
`.pfx`. For such a certificate (Azure Trusted Signing, Certum SimplySign, SignPath) the provider's call goes into
`Sign-Files` in `scripts/release/windows-sign.ps1` behind its own secrets; that part is **not written yet**, because the
route is not chosen. The `.pfx` path is what exists and is tested (with a throw-away certificate) today.

**Not secrets of this workflow:** the update-signing keys (`UPDATE_KEYS.md`) and the Store identity
(`MICROSOFT_STORE.md`) are separate.

## What CI does

All of it is in `.github/workflows/release-build.yml`; the scripts are `scripts/release/macos-sign.sh` and
`scripts/release/windows-sign.ps1`.

- **macOS, every run:** a rehearsal signs a *copy* of `MyXterm.app` ad hoc with the same options a Developer ID build
  gets (hardened runtime, `packaging/macos/entitlements.plist`) and starts it (`--version`, `--self-check`). This proves
  the options and the entitlements file; it does not prove that the window and a shell work under the hardened
  runtime (that needs a person: manual checklist).
- **macOS, with the secrets:** import the `.p12` into a temporary keychain with a random password; sign the RDP
  helper, then the app, with `codesign --options runtime --timestamp` (no `--deep`); `notarytool submit --wait`;
  `stapler staple`; the step fails unless `spctl` reports `Notarized Developer ID`. The `.zip` and the `.dmg` are
  made from the stapled app; the `.dmg` is then signed, notarized and stapled itself. The keychain is deleted at the
  end, also after a failure. The note inside the archives becomes `SIGNED.txt`.
- **Entitlements:** one, `com.apple.security.automation.apple-events`, so that a program started in a tab
  (`osascript`, for example) can ask to control another app; macOS asks the user per app. No JIT, no unsigned
  executable memory, no disabled library validation, no camera or microphone. The file explains each choice.
- **Windows, every run:** both programs are linked with Control Flow Guard (`/guard:cf`), ASLR, high-entropy VA and
  NX, and the build checks the PE header for them. A self-test signs copies of both programs with a throw-away
  self-signed certificate and checks the signature, so the hook is known to work before a real certificate exists.
- **Windows, with the secrets:** `myxterm.exe` and `myxterm-rdp-engine.exe` are signed (SHA-256, RFC 3161 timestamp)
  before anything packs them, so the `.zip`, the `.msi` and the Store `.msix` carry signed programs; then the `.msi`
  is signed. Every file must verify as `Valid` with a timestamp (`Get-AuthenticodeSignature`) or the build fails.
- **Store**: done (ADR-0012): the release workflow's `msix` job packs the release `myxterm.exe` into an unsigned
  MSIX for Store upload and tests a test-signed copy on the runner; the publisher comes from
  `packaging/msix/store-identity.json` (step 2.3). Submission stays manual: `MICROSOFT_STORE.md`.
- **winget**: a manifest pointing at the GitHub release asset and its SHA-256, submitted as a PR to
  `microsoft/winget-pkgs` after each real release.

Not verified, because no certificate exists yet: the Developer ID path (import, notarization, stapling) and the
real Authenticode path (timestamp server, `Valid` status) have never run. Expect to fix small things on the first
signed run. When signing is on, the words "unsigned" in the release title, the preview notes and on the website's
download pages must be changed by hand.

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
