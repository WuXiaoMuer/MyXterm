---
title: First users are trying MyXterm. Here is what they asked for
slug: first-user-feedback-and-plans
publish: 2026-12-02
kind: announcement
summary: Built-in RDP by default is fixed; copy on select, the Mac icon, password changes and custom labels are in progress. Plus RC test findings and a plan.
---

People outside the project have started using the preview builds, and they write to us in [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). Six threads came in on 1 and 2 December 2026. Thank you. This is the state on the evening of 2 December.

## What testers asked for

| Request | Status |
|---|---|
| Open RDP sessions on a Mac without Microsoft's app ([#89](https://github.com/adramelech/MyXterm/discussions/89)) | **Fixed** in [#93](https://github.com/adramelech/MyXterm/pull/93) |
| Copy on select, as in PuTTY ([#90](https://github.com/adramelech/MyXterm/discussions/90)) | In progress, in review ([#95](https://github.com/adramelech/MyXterm/pull/95)) |
| Blank Dock icon on the newest macOS ([#88](https://github.com/adramelech/MyXterm/discussions/88)) | In progress, in review ([#96](https://github.com/adramelech/MyXterm/pull/96)) |
| Change or forget a stored password ([#87](https://github.com/adramelech/MyXterm/discussions/87)) | In progress |
| Your own environment labels next to PROD ([#86](https://github.com/adramelech/MyXterm/discussions/86)) | In progress |
| A Git plugin ([#66](https://github.com/adramelech/MyXterm/discussions/66)) | Comes with the plugin system, later |

We write "fixed" only when the pull request is merged.

**RDP.** A tester opened a saved RDP session on a Mac and was told to install Windows App first, although MyXterm has its own RDP tab. Now RDP sessions open in that tab by default. **Settings → Remote desktop → RDP client** switches between Built-in and System app, and each session has its own **Open in** choice. Two limits remain: a session through an SSH tunnel still needs the system app, and VNC still opens in the system viewer. The change goes into the next preview build.

**In progress.** Copy on select is a setting, off by default, with optional paste on a mouse button; pasting into PROD still asks first. The new icon carries the format newer macOS versions expect. We develop on macOS 26 and have not seen the blank icon ourselves, so we will ask the reporter to confirm. **Change password** and **Forget password** come to the session editor and the Credentials window. Custom labels (DEV, QA, DR, a customer name) get their own colour and an optional production-like flag with the same prompts as PROD. Until there are plugins, `git`, `lazygit` and `tig` work in any tab.

## What the release-candidate test run found

The first release-candidate build went through independent manual testing on macOS, Windows and Linux. It found real problems, and RC1 will not ship with them:

- On macOS, saving a credential could freeze the app.
- **Remember password** did not always work.
- One paste path into a PROD session skipped the paste guard.
- The portable Linux packages crashed on start.
- An RDP tab did not always redraw after a resize.

None of these is fixed yet.

## Signed Mac downloads: in progress

MyXterm now has an Apple Developer account and a Developer ID certificate. Signing and notarization in CI are in review ([#98](https://github.com/adramelech/MyXterm/pull/98)). Starting with the next build after that merges, Mac downloads will be signed with Developer ID and notarized by Apple, so they open without the "damaged" or "unidentified developer" warning. We won't use the Mac App Store: its sandbox blocks shells, ssh-agent, serial ports and `~/.ssh`. We plan Homebrew instead.

## What's next and when

All of this is **planned**. The dates are rough, and dates may move.

| When (rough) | What |
|---|---|
| December 2026 | **RC1**, after the fixes above and the new Mac icon. |
| December 2026 or January 2027 | **RC2**, to test signed update notifications inside the app. The owner's update signing keys are now built in ([#94](https://github.com/adramelech/MyXterm/pull/94)), so RC1 can be told that RC2 exists. |
| Q1 2027 | The Microsoft Store; Homebrew for macOS. |
| 2027 | The plugin system (and Git with it), a vault screen, built-in VNC. |

The [roadmap](/roadmap) carries the same plan.

## Tell us what is missing

Tried a preview build? Tell us what broke or what is missing in [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). Please blank out host names and addresses in screenshots.
