---
title: Release packages for every OS, and why they are unsigned for now
slug: release-packages-unsigned
publish: 2027-03-29
summary: The release workflow builds .deb, .rpm, AppImage, .dmg and .msi packages with one SHA256SUMS. None are signed yet. What that means, and the plan.
---

Since 28 November 2026 MyXterm's release workflow produces real installable packages, not just zip files ([503740a](https://github.com/adramelech/MyXterm/commit/503740a)). They are all unsigned, and this post explains why.

## What gets built

From one run of `release-build.yml`, using the `release` profile with full link-time optimisation:

| OS | Files |
|---|---|
| Linux x86_64 | `.tar.gz`, `.deb`, `.rpm`, AppImage |
| macOS Apple silicon | `.zip` and `.dmg` (MyXterm.app with an Applications link) |
| Windows x86_64 | `.zip` and `.msi` (per-machine install with a Start menu entry) |

One `SHA256SUMS` file covers all of them. On Linux there is a desktop entry and AppStream metadata, and the window reports the id `org.myxterm.MyXterm` so docks group it with its launcher ([d2ab4b7](https://github.com/adramelech/MyXterm/commit/d2ab4b7)). Release builds show the tag's version in `--version`, the About page and the macOS Info.plist. The packaging tools are pinned to exact versions, and the AppImage tool and its runtime are checked against recorded SHA-256 sums before use.

The workflow also tests what it builds on the CI runners. It checks the `.deb` and `.rpm` metadata, runs the AppImage with `--version`, mounts the `.dmg` and runs the app inside, and installs, runs and uninstalls the MSI. A manual run on 28 November [passed](https://github.com/adramelech/MyXterm/actions/runs/46162473662). A fix the same day removed duplicate library dependencies that both `.deb` and `.rpm` tooling already detect ([9d1aa43](https://github.com/adramelech/MyXterm/commit/9d1aa43)).

Pushing a `v*` tag ends in a **draft** pre-release that stays private until it is reviewed and published by hand. A manual run publishes nothing. How it all works is described in the [build guide](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/BUILD_GUIDE.md).

As of 28 November 2026 no `v*` tag exists, so there is no MyXterm release. The previews on GitHub Releases are CI test builds and say so.

## Why unsigned

On Windows, SmartScreen says "Windows protected your PC" and "Unknown publisher" for an unsigned program. On macOS, Gatekeeper refuses to open a downloaded app until you allow it in System Settings > Privacy & Security. Only a signature from a certificate the OS trusts removes those warnings, and every way of getting one needs the maintainer's identity, and for Apple a paid membership. So signing is a step the maintainer has to take; CI can't do it alone.

The plan is written down in [SIGNING.md](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/release/SIGNING.md):

- **Windows:** SignPath Foundation, which signs open-source projects for free. The application was submitted on 28 November 2026. A Microsoft Store package and winget are planned too, and a winget manifest generator already exists ([0747db9](https://github.com/adramelech/MyXterm/commit/0747db9)).
- **macOS:** a Developer ID certificate and Apple notarization.
- **Linux:** no gate. Signed apt and dnf repositories and Flathub are possible later.

The CI steps for signing are described in that document. They will switch on once the certificates exist.

Until then, the download page labels preview builds "Download unsigned preview", and every preview on GitHub Releases comes with a `SHA256SUMS` file to check the download against. "More info > Run anyway" on Windows, or "Open Anyway" on macOS, is fine for a preview you have verified. Don't turn SmartScreen or Gatekeeper off to run MyXterm, and don't use a preview build against production hosts.
