# Embedded RDP review R1 (PROTO-003, research `docs/research/RDP_EMBED_2026-11-28.md`)

Reviewer: Fable (independent). Date: 2026-11-28. Gates: CLAUDE.md §6 "architecture/stack", "threat model", "perf strategy".
Scope: the research report, the header of `apps/desktop/src/remote_desktop.rs`, UI_SPEC §5/§6, `crates/ftp/src/tls.rs`
(the trust model the report wants to reuse), the pinned GPUI source (zed rev `46375fb`, local cargo checkout).

**Verdict: go to the prototype, not to an ADR.** IronRDP on all three OSes is the right default direction and I agree
with not embedding Microsoft's control in v1. The plan as written is **not approved**: 3 blockers and 8 required
changes. The largest: the helper process moves from P2 into the MVP (B1), the certificate model the report describes
cannot be built on the IronRDP callback it names (B2), and the "no GPUI patch on macOS" claim is false (B3).

## 0. How I checked, and what I did not check

- Read-only. **Nothing was built, run or connected.** No RDP server was contacted.
- **[src]** = I read it in the local GPUI checkout at `46375fb`. **[readme]** = I read the IronRDP README on `master`
  today (2026-11-28) over HTTPS; that is the project's own description, not its code, and `master` is ahead of the
  published `ironrdp` 0.17.0 (crates.io, 2026-07-10: confirmed). **[memory]** = Win32/RDP behaviour from memory, to be
  tested. Everything about MobaXterm, FreeRDP advisory counts, and the mstscax COM surface: **not verified by me**.
- Confirmed from the report: `CreateTargetForHwnd(hwnd, false)` at `gpui_windows/src/directx_renderer.rs:1040` [src];
  `Surface`/`paint_surface` are `cfg(macos|ios)` only (`gpui/src/window.rs:5675`) [src]; `Keystroke` has only
  `modifiers`, `key`, `key_char`, no physical code [src]; IronRDP TLS validation off by default, strict mode and a
  rustls callback exist [readme]; `ironrdp-displaycontrol` says "DVC processing (TODO)" [readme]; `ironrdp-client` is
  winit-agnostic with a bounded output channel [readme].
- Found wrong or incomplete in the report: B2, B3, and Q1 point (b) below.

## 1. Blockers

**B1. Process isolation is an MVP requirement, not P2.** Details in Q2. `catch_unwind` on a task is not the isolation
CLAUDE.md §5 asks for ("one session's crash never affects another"): it does not catch stack overflow, allocation
failure (abort), a CPU spin or a deadlock in the decoder, a panic while panicking, or any fault in `unsafe` code. A
protocol parser of server-controlled bytes in a 0.x crate is the component most likely to do one of these, and the
app it would take down holds up to 100 live SSH sessions and other sessions' secrets in memory.

**B2. The pin model in report §5 is not implementable through the callback the report names.** [readme]
`upgrade_with_certificate_validation_callback` is called "after normal validation fails". Our FTPS rule is: a pinned
host whose certificate changes is a **hard stop even if the new certificate validates** (`crates/ftp/src/tls.rs`
header). With IronRDP's callback a CA-valid replacement never reaches us. Also `ironrdp-client`'s `Config` exposes
`CertificateValidation::Strict` but I saw no documented way to pass our own verifier through the high-level client.
Required: MyXterm performs the TLS upgrade itself with its own `rustls::ClientConfig` and `ServerCertVerifier` (move
the verifier out of `crates/ftp` into a shared crate; do not copy it), and hands IronRDP the established stream and
the server public key for CredSSP. If the high-level `ironrdp-client` cannot accept an external TLS stream, build on
`ironrdp-connector`/`ironrdp-session` instead. The prototype must show which (P-3).

**B3. macOS needs a GPUI patch too.** The report says `CVPixelBufferPool` + `Surface` "works without a patch". [src]
`gpui_apple/src/metal_renderer.rs:1267-1271` rejects every pixel format except
`kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`. A desktop converted to 4:2:0 smears coloured text and costs a
full-frame colour conversion per update. So: a BGRA `IOSurface` path in the Metal renderer (small), plus the sub-rect
texture update on DirectX and wgpu. That is **three renderer patches plus the key-code patch** on a pinned git rev that
the project does not fork today (`apps/desktop/Cargo.toml` pins upstream). Carrying a GPUI fork is itself an
architecture decision: it needs its own ADR paragraph (who rebases, how often, upstream PRs filed first).

## 2. Answers

### Q1. IronRDP everywhere vs ActiveX on Windows

**IronRDP everywhere is the right default. The owner's proposal is reasonable and loses on integration cost, not merit.**

- (a) The z-order objection is real. [src] line 1040 passes `topmost = false`, so GPUI content is composed *behind*
  child windows.
- (b) The report misses a second problem that may be worse: [src] `gpui_windows/src/window.rs:514` creates the window
  with `WS_EX_NOREDIRECTIONBITMAP`. [memory] A window with that style has no redirection surface, and child windows
  that paint with GDI draw into the top-level window's redirection surface, so such a child shows nothing. Whether
  mstscax presents through its own swap chain (visible) or GDI (invisible) depends on the Windows build and session
  type. Test before anyone estimates ActiveX again.
- (c) Mitigations, all workable, none free:
  1. *Hide the control and paint its last frame while an overlay is open.* Works for modal overlays (command box,
     menus, auth card). Does not work for toasts, tooltips, drag previews or the find bar: those would each blank the
     live desktop. Getting the last frame out of the control needs `PrintWindow`/DWM capture [memory], which is
     unreliable for DirectX content.
  2. *Host the control in a separate borderless top-level window owned by the main window, tracking the tab rect.*
     Fixes (b). Owned windows are always above their owner, so overlays are still covered unless they also become
     separate windows. [src] GPUI has `WindowKind::AnchoredPopup`; whether `gpui_windows` implements it at this rev I
     did not check. It also adds window activation between two top-levels (title-bar flicker, and our "no background
     event moves focus" invariant gets a second code path) and visible lag when the main window is dragged.
  3. *Keep every overlay outside the RDP rect.* Contradicts UI_SPEC; reject.
- (d) What ActiveX really costs beyond airspace: a second engine with a second security model (its own certificate
  dialog, CredUI prompts that take focus, its own reconnect UI), a message-loop hook in GPUI, no headless CI, and
  in-process native crashes (so it needs the helper process anyway).
- (e) The report oversells one thing: "Windows loses little". Windows admins are the heaviest RDP users and lose, in
  v1: RD Gateway at production maturity, smart-card logon, Remote Credential Guard, multi-monitor, RemoteApp, UDP,
  printer redirection, and years of mstsc tuning. The fallback covers them, but in a separate window, which is exactly
  the owner's complaint. Say this plainly to the owner.
- **I would choose ActiveX on Windows if any of these holds:** the prototype fails P-1/P-2/P-6 against Windows
  targets; or the owner makes RD Gateway + smart card / Entra / AVD an MVP requirement on Windows; or six months after
  MVP the "Open in system client" usage on Windows stays high for reasons IronRDP cannot close. Then: mitigation 2,
  control hosted in the helper process, behind the same `crates/rdp` session trait, Windows only. Design the trait now
  so that a second engine is possible (frames may arrive as "a native window to place" as well as "a framebuffer").

### Q2. In-process vs helper process

**Required for the MVP: one helper process per RDP session. In-process is allowed in the prototype and in tests only.**

- Why not later: (1) the failures listed in B1 are not panics; (2) P2 needs the helper anyway before Media Foundation,
  OpenH264, CPAL or native clipboard code runs, and H.264 is what makes Windows usable over WAN, so the work is moved,
  not added; (3) isolation retrofitted after clipboard, audio and resize are wired in-process is a rewrite of the
  session crate's edges; (4) a helper receives exactly one credential and no vault access, which is the right blast
  radius for untrusted-input code; (5) it is the place a sandbox can go later (seatbelt, AppContainer/job, seccomp).
- One per session, not "per N": per N restores shared fate. [memory] Expect 10-20 MB per helper; state the measured
  number in the ADR and add it to the performance budget.
- Shape: the same executable re-executed in an engine mode (no second signed binary). The parent passes an inherited
  pipe/socket; **credentials go over that pipe after start, never argv or environment**. The helper exits on pipe EOF;
  on Windows also a job object with kill-on-close, on Linux also `PR_SET_PDEATHSIG` (no orphans, CLAUDE.md §5).
  IPC messages are fixed-layout binary, length-capped, versioned; the parent treats the helper as untrusted (it relays
  server data): every rect, size and length is validated in the parent before use.
- Frame transport: one shared BGRA framebuffer per session, mapped once at connect and on resize (IOSurface on macOS,
  which is also what the renderer wants; file mapping on Windows; memfd on Linux). Damage rects travel in a fixed-size
  ring inside the mapping or on the pipe; on overflow the ring collapses to "full frame". The UI process uploads only
  damaged rects at most once per display frame.
- Zero-allocation rule: unaffected. Steady state has no allocation in the UI process (persistent mapping, fixed ring,
  persistent texture). The rule must also be asserted for the helper's decode-to-framebuffer path, or the ADR must
  state the measured exception; IronRDP's decoders may allocate per PDU (not verified).
- Tearing: the helper writes while the parent uploads. Either a seqlock per damage batch or accept one-frame tears;
  measure in the prototype and decide (P-9).
- Cost: I estimate +2 to 3 engineer-weeks in the MVP and the same amount removed from P2 (**proposed**, unmeasured).

### Q3. Security model

Agree: NLA by default, platform verifier then per host:port pin, changed = hard stop, vault-only credentials, redirection
off, load-balancer redirect re-verified. Missing or wrong:

1. **B2** (verifier ownership).
2. **Refuse Standard RDP Security (RC4) outright** in v1: not an "insecure" option. It has no server authentication
   worth the name. TLS-without-NLA may exist as a per-session, policy-lockable "insecure" mode, and in that mode
   **never send the vault password in the Client Info PDU**: the user types into the remote logon screen.
3. **What the server gets.** Plain CredSSP delegates the cleartext password to the server. A first-use "Trust" on a
   rogue host therefore gives away the password or, with NTLM, material for offline cracking [memory]. So: first-use
   card has no default button (as SSH, UI_SPEC §5), shows the fingerprint, and states "your password will be sent to
   this computer". Restricted Admin / Remote Credential Guard are the real fix; list them in P3 with gateway.
4. **`sspi` is in the trust base.** NTLM and Kerberos implemented in a third-party Rust crate, with MD4/MD5/RC4
   inside. That is not us reinventing crypto, but it is new crypto-adjacent code: pin exactly, run `cargo deny`/`audit`
   on it, review its feature flags (no network KDC discovery, no DNS lookups we did not ask for), and make sure its
   logging can never emit credentials or NTLM hashes at any level. Not verified by me: its dependency graph.
5. **Clipboard.** [memory] In CLIPRDR the server can request the content of any format the client has announced. Rule:
   announce the local clipboard only while that RDP pane has keyboard focus, never from a background tab; split the
   setting into local→remote and remote→local; text only in MVP; size cap. Defaults: I disagree with "off for
   everyone": an RDP client without text paste will be judged broken. Recommend text clipboard on for non-PROD
   (focus-gated), **off for PROD**, lockable by policy, state shown in the identity strip.
6. **Drive redirection** (P2): never a whole drive or the home directory by default; a chosen folder, read-only
   unless ticked; shown in the strip. Printers, smart cards, USB, camera, microphone: not compiled into the MVP helper
   at all (feature-gate them off; less parser surface).
7. **Server redirection PDU.** The redirect can carry a target address and credentials material. Treat the target as a
   new host (own pin, own card); never forward the vault password to a target the user has not seen; cap redirect
   depth at 1.
8. **Auto-reconnect.** "Zeroize after CredSSP" and "auto-reconnect" conflict. Use the server's auto-reconnect cookie
   where offered [memory]; otherwise ask the broker again. Do not keep the password in the helper. PROD: no
   auto-reconnect (UI_SPEC §5), a Reconnect card instead.
9. **PROD safety (UI_SPEC §5) for an RDP pane**, each a release-gate test: identity strip with `PROD` tag and band
   outside the remote framebuffer (the remote can never draw over it); second confirmation before connect (already in
   the launcher at `remote_desktop.rs:520`, keep the same wording); close confirms with host name; no auto-connect on
   restore; never a broadcast target; clipboard and drives off; **observe mode = no input events sent** (cheap and
   valuable for RDP); full-screen mode keeps a visible identity bar.
10. **Anti-spoofing.** The remote desktop is attacker-controlled pixels. No MyXterm prompt (auth, trust, confirm) is
    ever drawn inside the framebuffer rect without our chrome around it, and credential prompts appear only in the
    pre-connect card, never over a live remote image.
11. **Resource bounds.** Max desktop size (propose 8192 x 4320 total, lower default), max framebuffer bytes per
    session and across sessions, bounded decompression output, channel count and DVC message size caps. A server asking
    for more is a clean error.
12. **Tunnels and gateway.** Through an SSH tunnel the TCP peer is loopback: the pin and the name check must use the
    *session's* host:port, never `127.0.0.1:<random>`. RD Gateway later: gateway certificate and credentials are a
    separate identity with a separate pin; no gateway in MVP, including no half-enabled code path.
13. **`.rdp` import.** Imported files may carry `password 51:b:` blobs and `full address` values: never store the
    blob, validate every field as today, never let a file enable redirection or lower security silently.

### Q4. UX in a tab

- **Keyboard: two explicit states, shown in the strip.** *Captured* (after a click in the desktop or Enter on the
  focused pane): every key goes to the remote, including Cmd/Ctrl/Alt chords, Tab and Esc, except one **release
  chord**. *Released*: the app's normal keymap; the pane shows a dim "click or press Enter to control" hint. This is
  the terminal rule ("the terminal owns the keyboard") made stricter, and it removes the per-shortcut guessing.
- Release chord: must not be `Ctrl+Alt+key` (UI_SPEC §6, AltGr). Propose the existing leader (`Cmd+;` /
  `Ctrl+Shift+Space`) as the only chord taken while captured: it releases and opens the leader layer, so tab switching
  is leader + key. Shown permanently in the strip. Alternative for the owner: also keep `Cmd+1..9`/tab-switch chords
  local on macOS, since Cmd has no Windows meaning unless mapped to Win.
- OS-reserved keys (Cmd+Tab, Alt+Tab, Win, Ctrl+Alt+Del, Cmd+Q) are not captured in a tab; send them from a strip menu
  ("Send Ctrl+Alt+Del", "Send Win key"). Full keyboard grab only in full-screen, later.
- Modifier state: on focus loss send key-up for every held key and re-sync lock keys on focus gain (stuck-modifier
  bugs are the classic failure here). IME: composition goes as Unicode events; test with one CJK and one dead-key layout.
- **Resize:** dynamic resolution (Display Control) when the server supports it, debounced, **and** local scaling as
  the always-available fallback; per-session choice "match pane / fixed size + scale / fixed size + scroll". HiDPI:
  send the scale factor; default to 100 % remote scale with integer or high-quality local scaling, measured. Overlays,
  side panels sliding over, and tab-bar changes never trigger a remote resize; only a settled pane-size change does.
- **Background tabs:** send Suppress Output so the server stops sending graphics [memory; IronRDP support not
  verified], release the GPU texture, keep the session alive; on show, allow output and request a full refresh. If
  suppression is unavailable: decode in the helper, upload nothing. Occluded/minimised window: same. Audio (later)
  continues by setting, default mute in background.
- **Idle 0 %:** no polling in either process; the UI wakes only on a damage notification; no cursor-blink timer (the
  remote draws its own). Pointer shapes come from the server; draw the pointer locally.
- **Tab states** (all need dark/light/HC, keyboard, a11y, small-pane states): Connecting (stage text: resolving, TLS,
  authenticating, negotiating; Cancel) · Trust card · Credentials card (in-pane, broker) · Connected · Disconnected by
  server (reason code translated, Reconnect) · Failed (cause, "Open in system client", "Copy details") · Helper crashed
  (one tab only, Reconnect, crash is logged without remote content). The last frame may stay dimmed behind a
  disconnect card but must be visibly stale. Screen readers: the pane is announced as a remote desktop with host and
  state; the remote content is not accessible, say so in docs.
- Split panes and several RDP tabs: each its own helper and framebuffer; a global framebuffer memory cap with a clear
  message when reached.

### Q5. The prototype

The six criteria are a good start and insufficient. Problems: criterion 3 has no workload definition and no latency
measure; none of them tests the helper, the macOS BGRA path, key codes, a hidden tab, or hostile input; criterion 2
tests the wrong layer if B2 stands. Replacement spec in §4. Lab: a Windows Server evaluation VM and a Windows 11 VM are
**owner actions** (lab VM creation; evaluation licences are free but time-limited: owner to confirm). xrdp in a
container must not be built locally on the 16 GB host (resource limits): use a prebuilt image under colima, or CI.
"Windows GitHub runners can't be RDP targets" is unconfirmed in the report; a loopback RDP session on a runner is worth
one cheap experiment because it would give CI interop on Windows for free.

### Q6. Phasing and fallback

- **Keep "Open in system client" permanently**, per session and as a one-click action on the failed card. It is the
  honest answer to feature gaps (smart card, RCG, RemoteApp, multi-monitor), it is already written and reviewed, and it
  costs nothing at idle. Default: embedded once PROTO-003 ships; a policy can force either.
- Effort: 8-11 weeks for three OSes, four GPUI patches, a helper and an interop matrix is optimistic. I would plan
  12-16 (**proposed**; re-estimate after the prototype with real numbers).
- Order: prototype → ADR-0008 (engine, helper, GPUI fork policy) → MVP on **macOS + Windows first**, Linux in the same
  milestone only if the wgpu patch is cheap → gateway before RemoteApp/multi-monitor (admins behind a gateway cannot
  use the feature at all without it).
- VNC (PROTO-004) will want the same pane, helper and framebuffer transport: name the crate boundary for that now
  (`remote-display` transport and view vs `rdp` engine), build only RDP.
- `features.toml`: PROTO-003 stays `planned` until the ADR; no progress credit for the prototype.

## 3. Required changes to the plan

1. Helper process per session in the MVP; in-process only in prototype/tests (B1, Q2).
2. MyXterm owns TLS and the verifier; shared trust crate with FTPS; engine layer chosen accordingly (B2).
3. Correct the GPUI patch list: BGRA surface (macOS), sub-rect texture update (DirectX, wgpu), physical key codes (all
   three). File upstream issues/PRs first; record the fork policy in the ADR (B3).
4. Standard RDP Security refused; TLS-only mode never auto-sends the password (Q3.2).
5. Clipboard rules and defaults per Q3.5; unused channels compiled out of the MVP helper (Q3.6).
6. PROD safety list Q3.9 and anti-spoofing Q3.10 written as tests before UI work starts.
7. Keyboard capture model and release chord decided with the owner before the MVP (Q4); UI design goes through the
   UI gate separately.
8. Resource caps and their numbers added to `docs/performance/PERFORMANCE_BUDGET.md` as **proposed**, then measured.
9. Session trait shaped so a second engine (ActiveX host on Windows) is possible later; do not build it.
10. Tell the owner plainly what Windows users lose versus MobaXterm in v1 (Q1.e), and that MobaXterm embeds
    Microsoft's control rather than launching mstsc (report §1, likely but unconfirmed).
11. Re-estimate after the prototype; all numbers stay "proposed" until then.

## 4. Prototype spec (throwaway code under `prototypes/`, no product wiring)

Targets: Windows Server 2022 and 2025, Windows 11 (lab VMs, owner action), xrdp (prebuilt container). Client: the M1
Pro; Windows client via CI or a lab VM. Each check records method, raw numbers and commit in `benchmarks/results/`.

| # | Must prove | Acceptance check |
|---|---|---|
| P-1 | NLA interop | Connects with CredSSP (NTLM) to all four targets; Kerberos against a domain is recorded as tested or "not verified". Uses published crates at exact versions, not `master`; if `master` is needed, say which commit and why. |
| P-2 | No credential before identity | With our verifier rejecting, a packet capture or a transport shim shows zero bytes sent after the TLS handshake. Three cases: unknown cert, **changed cert that is CA-valid**, changed self-signed cert. |
| P-3 | Verifier ownership | The TLS upgrade uses MyXterm's `ServerCertVerifier`; document whether `ironrdp-client` allows it or the lower crates are needed. |
| P-4 | Downgrade refusal | A server offering only Standard RDP Security, and one offering TLS without HYBRID, both end in a typed error, no fallback. |
| P-5 | Helper + shared memory | Engine in a child process; frames through a shared mapping on macOS and Windows. `kill -9` of the helper, and a deliberate stack overflow inside it, leave the parent and a second session running. No orphan after the parent is killed. Helper RSS reported. |
| P-6 | Frame cost | 1920x1080, no H.264, three scripted workloads (typing in an editor, scrolling a long document for 30 s, dragging a window): presented fps, p50/p95 time from PDU arrival to present, CPU of both processes, on a 60 Hz and the 120 Hz display. Proposed pass: scroll ≥ 55 fps at 60 Hz, parent + helper < 1 core, p95 arrival-to-present < 2 frames. Also record 2560x1440. |
| P-7 | Zero allocation | Counting allocator: 0 allocations per steady-state frame in the parent's receive-upload-paint path. Helper decode path: measured and reported (pass/fail decided in the ADR). |
| P-8 | Renderer patches | BGRA surface on macOS and sub-rect upload on DirectX run in the pinned GPUI with a diff small enough to upstream; diff size reported. wgpu: at least a feasibility note. No atlas churn (atlas size constant over 10 min). |
| P-9 | Tearing | Shared-buffer scheme chosen (seqlock or none) with a recorded visual test under the scroll workload. |
| P-10 | Idle and hidden | Static remote desktop: both processes 0.0 % CPU within 2 s (10 s sample). Hidden tab: no uploads, no paints; state whether Suppress Output works per target; correct full repaint on show. |
| P-11 | Resize | Display Control resize works per target or does not (table). Where it works, new resolution < 1 s after the debounce; where not, local scaling path shown. Repeated resize (50 times) leaks nothing. |
| P-12 | Keys | Physical key codes on macOS and Windows: a non-US layout (one ISO, one with dead keys), modifiers released on focus loss, lock-key sync, Ctrl+Alt+Del via command. |
| P-13 | Hostile input | Fuzz or replay malformed PDUs against the helper for a fixed budget (≥ 1 CPU-hour): crashes are counted and classified; the parent survives all of them. Oversized desktop / rect out of bounds rejected by the parent. |
| P-14 | Supply chain | `cargo deny` + `cargo audit` on the full IronRDP graph; licence list; count of `unsafe` blocks in decode crates; duplicate major versions added to our tree; release-binary size delta. |
| P-15 | Windows child-window fact | One-hour experiment, not a build: does a GDI child window render inside a GPUI window on Windows (Q1.b)? Recorded so the ActiveX question can be reopened with facts. |

Decision rule: P-1..P-5 fail → evaluate FreeRDP in the helper (alternative B), and on Windows reopen ActiveX. P-6..P-9
fail → fix transport/renderer, engine unchanged. P-11 fail → ship scaling + "reconnect at this size", not a blocker.
An ADR is written only when P-1..P-10 and P-13..P-14 have recorded results.

## 5. Open questions for the owner

1. **Lab (owner action):** create Windows Server 2022, 2025 and Windows 11 VMs in the home lab with test-only accounts;
   confirm evaluation licences are acceptable. Optional: a small AD domain for Kerberos.
2. Is a **separate window on Windows for smart card / Remote Credential Guard / RemoteApp / multi-monitor** acceptable
   in v1 (embedded tab for the common case)? If not, ActiveX on Windows moves up and the schedule changes.
3. Is **RD Gateway** needed for your own daily use? It decides whether it comes right after the MVP.
4. **Keyboard:** when the remote desktop has the keyboard, should Cmd-based app shortcuts (tab switch, command box)
   still work on macOS, or should Cmd be sent as the Windows key? (My default: everything to the remote, one release
   chord.)
5. **Clipboard default:** text on for non-PROD and off for PROD (my recommendation), or off everywhere (the report)?
6. Acceptance of **carrying a small GPUI fork** (four patches) until upstream takes them.
7. Shipping order: macOS + Windows first, Linux right after, or all three at once?
