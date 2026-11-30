# ADR-0012: Microsoft Store MSIX

Status: accepted (2026-11-29) · Feature: APP-102 · Related: ADR-0010 (portable mode), UPD-001/UPD-002 (updates),
`docs/release/SIGNING.md`, `docs/release/MICROSOFT_STORE.md`

## Context

Every Windows build is unsigned, so SmartScreen warns on the zip and the MSI ("Unknown publisher"). The owner decided on
2026-11-29 to distribute on Windows through the **Microsoft Store**: an individual developer account is free, and
Microsoft signs every package the Store delivers, so Store installs get no warning. The owner registers the account and
submits; the project builds the package.

## Decision

1. **Package**: an MSIX (`packaging/msix/AppxManifest.xml.in`), `Windows.Desktop` only, x64, full trust
   (`runFullTrust`, `EntryPoint="Windows.FullTrustApplication"`): MyXterm is an ordinary Win32 program (ConPTY shells,
   the system OpenSSH client, serial ports, the RDP helper process), not a sandboxed app. `myxterm` works on the
   command line through an app execution alias. Logos at scale 100/125/150/200/400 and target sizes 16–256 are drawn
   from the interim monogram by `scripts/release/msix_assets.py` and indexed with `makepri` (`resources.pri`).
2. **No second build**: the release workflow's `msix` job packs the exact `myxterm.exe` and `myxterm-rdp-engine.exe`
   of the Windows zip with `makeappx` (Windows SDK on the runner), **unsigned**: the Store signs it. The `.msix` is a
   workflow artifact for Partner Center, never a GitHub release asset, never in `SHA256SUMS` or `latest.json` (an
   unsigned MSIX can't be installed by users anyway).
3. **Store build detected at run time**, not by a build feature: `myxterm-package-identity` asks Windows
   (`GetCurrentPackageFullName`); only a process started from an installed package has an identity. Inside a package:
   - the built-in update checker stands down: no checks, no downloads, no swap bookkeeping at start, the update helpers
     refuse to run; Settings › Updates and About say "Updates come from Microsoft Store." As a second guard, an
     executable under a `\WindowsApps\` folder is treated the same even if the identity call were to fail, so a Store
     copy can never be mistaken for the per-machine MSI (which lives under Program Files too) and download an MSI;
   - portable mode is impossible: the `MyXterm.portable` marker is not looked for (the package folder is read-only and
     Microsoft-signed, and the package never carries one);
   - data locations are still decided by `myxterm-paths` only.
4. **Real profile folders, not MSIX's private copy**: the manifest turns file-system write virtualization off
   (restricted capability `unvirtualizedResources` + `desktop6:FileSystemWriteVirtualization disabled`). Writes to
   `%APPDATA%\MyXterm` and `%LOCALAPPDATA%\MyXterm` go to those real folders: the same data as the MSI and zip builds,
   and **uninstalling the Store app keeps it**, as the MSI's uninstall does. With virtualization on (the default),
   new files would land in `%LOCALAPPDATA%\Packages\<family>\LocalCache\…`, invisible to other programs and **deleted on
   uninstall**: a user's sessions, tunnels and logs gone with an uninstall or a reinstall is a data-integrity failure.
   This needs Windows 10 2004 (build 19041), so `MinVersion` is `10.0.19041.0` (Windows 10 1809–1909 are out of
   support except LTSC 2019, which ships without the Store; those users keep the MSI or zip).
5. **Helpers use the real executable path**: the RDP helper is found next to `std::env::current_exe()`, and the system
   OpenSSH `ProxyCommand` names that path. Started through the alias, `current_exe()` is the package's own file under
   `C:\Program Files\WindowsApps\…`; the CI test checks this from inside the package (`myxterm --self-check`: relaunch, `--proxy-exec`,
   the RDP helper) and that `myxterm.exe` there also runs when started by its full path from outside the package (as
   OpenSSH does for a `ProxyCommand`). The RDP helper cannot be started from outside the package (Windows refuses it,
   seen in CI); only the app starts it, from inside, so this needs nothing.
6. **Saved passwords** stay in Windows Credential Manager, unchanged: a packaged full-trust process uses the same
   per-user store (checked in CI from inside the package, and that uninstalling keeps the entry).
7. **Identity values** (`Name`, `Publisher`, `PublisherDisplayName`) live in `packaging/msix/store-identity.json`; the
   owner copies them from Partner Center. They are public. Until then they are `PLACEHOLDER` and the workflow warns.
8. **CI test** (`scripts/release/msix-test.ps1`): a self-signed certificate whose subject is the manifest's Publisher is
   created in the job, trusted in `LocalMachine\TrustedPeople` of that runner, used to sign a *copy* of the package and
   deleted afterwards; it is never committed or uploaded, nor is the signed copy. The copy is installed with
   `Add-AppxPackage`, exercised through the alias and uninstalled.

## Alternatives considered

- **Store listing of the unpackaged MSI/EXE** (the Store's "Win32 app" submission, an installer URL): no MSIX work, but
  the Store requires that installer to be **signed by us** with a certificate a CA issued (the Store does not sign
  it), which is the cost and identity problem we are trying to avoid (`SIGNING.md`); the app also updates itself
  outside the Store. Rejected for now; it becomes possible once SignPath (or another certificate) signs the MSI.
- **Azure Trusted Signing** for the MSI and zip: about $10 a month and identity rules for individuals that depend on
  the country; MyXterm must stay free of paid dependencies, and SmartScreen reputation still has to build up. Rejected
  for now (`SIGNING.md` keeps it as a fallback).
- **A build feature for the Store build** (`--no-default-features`, as for Flatpak): compiles the network checker out,
  but needs a second fat-LTO Windows build (~25 minutes) and ships a binary nobody tested as the zip/MSI. Flathub
  requires the checker to be absent; the Store does not. Rejected: one binary, run-time identity from the OS.
- **Keep MSIX virtualization on**: no restricted capability to justify in certification, but data in a private,
  uninstall-deleted folder that other installs of MyXterm can't see. Rejected (data integrity first). If certification
  refuses `unvirtualizedResources`, the fallback is to drop it, and to warn in the app that the Store copy's data is
  removed on uninstall, before any user relies on it.
- **Detect the Store build by path** (`\WindowsApps\`) only: simple, but a path is not an identity. Kept as the second
  guard for updates only.

## Not verified

- Store certification (Partner Center's checks of the package, `runFullTrust` and `unvirtualizedResources`
  justifications): only Microsoft runs it; it happens when the owner submits.
- What CI verifies on a Windows Server runner is listed in `docs/release/MICROSOFT_STORE.md` ("What CI checks"). Not
  done by hand: installing from the Store on Windows 10/11 desktop, Start-menu tiles as a user sees them, the app
  window of the packaged build as a user sees it (on the runner a Start-menu launch left a `myxterm` process with a
  window titled "MyXterm" after 15 s, run 46313457430; nothing about what it drew was checked).
