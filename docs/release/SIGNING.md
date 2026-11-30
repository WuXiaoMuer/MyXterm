# Code signing: getting MyXterm past SmartScreen and Gatekeeper

Status 2026-11-28: **every build is unsigned.** On Windows, SmartScreen says "Windows protected your PC… Unknown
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

### 3. Apple Developer Program (macOS, $99 / year)
Not urgent: buy it when the first real release is close.
1. Enrol as an individual at developer.apple.com with your Apple ID (identity check).
2. In Certificates, Identifiers & Profiles, create a **Developer ID Application** certificate; export it as `.p12`
   with a strong password.
3. Create an **app-specific password** (appleid.apple.com) or an App Store Connect API key for notarization.
4. Add GitHub secrets: `MACOS_CERT_P12_BASE64`, `MACOS_CERT_PASSWORD`, `APPLE_TEAM_ID`, `APPLE_ID`,
   `APPLE_APP_PASSWORD` (or `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8_BASE64`).

## What CI does once the secrets exist

- **Windows**: after the release build, upload `myxterm.exe` (and the MSI when it exists) to SignPath through its
  GitHub action, wait for the signed artifact, verify the signature (`Get-AuthenticodeSignature` must be `Valid`),
  then package. Skipped, with a notice, when the secrets are absent.
- **macOS**: import the `.p12` into a temporary keychain; `codesign --options runtime --timestamp` every binary,
  then the `.app`; `xcrun notarytool submit --wait`; `xcrun stapler staple`; verify with `spctl -a -vv` and
  `codesign --verify --deep --strict`. Skipped when the secrets are absent.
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
