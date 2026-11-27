Review ID: PERF-001
Author: Fable (claude-fable-5-2 subagent) — independent architecture/performance reviewer
Date: 2026-11-27
Round: 1

# MyXterm — Architecture & Performance Review, Round 1

Status: advisory. No application code was written or reviewed (the repository is empty at the time of review). Every number in this document is either a **target** (something to hold the implementation to) or an **estimate** (my prior, to be replaced by week-1 measurements). Nothing here is a measurement of MyXterm.

## 0. Evidence labels

Every factual claim about a third-party project carries one of these tags:

- **[V]** verified by web search/fetch on 2026-11-27; source listed in Appendix A.
- **[V2]** verified only through secondary sources (news/aggregator sites, forks' docs), not the primary project page. Treat as probable.
- **[M]** from memory (training knowledge, cutoff mid-2026). May be stale.
- **[E]** my engineering estimate. Not a measurement of anything.

Where I could not verify something that matters to the decision, I say so and assign it to the week-1 bake-off.

## 1. Executive summary

1. **Recommendation: B — native Rust GPU UI on GPUI, with a UI-agnostic core**, conditional on a 5-day bake-off with numeric kill criteria (section 5.1). Hedge: **A (Tauri + xterm.js)** is the fallback if GPUI fails IME, accessibility, or no-GPU gates. **C is rejected.** A Qt Quick + Rust core variant (D) is the technically safest option but costs a second language and build system; I rank it second on engineering merit and note why it probably loses on project fit.
2. The brief's top requirement ("superfast") is unquantified. Section 3 turns it into 30 numeric budgets. Headline targets on reference hardware: cold start ≤ 250 ms, input-to-present p99 ≤ 10 ms, zero frames and ≤ 0.1% CPU when idle, ≤ 100 MB RSS with one tab and ≤ 550 MB with 100 tabs, SFTP ≥ 1.0x OpenSSH on a single large file and ≥ 10x on 10k small files at 50 ms RTT.
3. The biggest performance risk is not the renderer. It is **scrollback memory** (an unmodified `alacritty_terminal` grid costs roughly 24 bytes per cell [M], about 190 MB per 100k lines at 80 columns [E]; times 100 tabs that is fatal), followed by **GPU-less environments** (admins run this kind of tool inside VDI/RDP jump boxes), **Windows ConPTY**, and **SSH flow control**.
4. Build the measurement harness before the product. Section 5 specifies what can be gated on GitHub-hosted runners (instruction counts, allocation counts, binary size, idle wakeups) and what cannot (latency, frame time, cold start), and how to measure keystroke-to-photon without fooling ourselves.

## 2. Ranked recommendation

### 2.1 Ranking

| Rank | Option | Verdict |
|---|---|---|
| 1 | **B. Native Rust, GPUI** + `alacritty_terminal` or `libghostty-vt` behind a trait | Recommended, gated by bake-off |
| 2 | **D. Qt 6 Quick (QML + QRhi) UI over a Rust core** | Best maturity for IME/a11y/platform coverage; loses on single-language velocity and build complexity |
| 3 | **A. Tauri 2 + xterm.js WebGL** | Fallback. Fastest to ship, cannot meet the budget in section 3, weakest on Linux |
| 4 | **C. Native terminal surface + webview chrome** | Rejected: not implementable on Wayland with the stock toolchain, and it pays for both stacks |

### 2.2 Why B first

- **Existence proof.** Zed ships a terminal (built on `alacritty_terminal`), a code editor, large virtualized trees, and SSH remoting on macOS, Linux, and Windows from one GPUI codebase. Zed for Windows went stable on 2025-10-15 with a DirectX 11 backend and DirectWrite text [V]. No other candidate has a shipped product that close to MyXterm's shape.
- **Latency and throughput ceiling.** One process, no IPC serialization, no JS heap, no browser compositor hop. Estimated app-side input-to-present 2–6 ms [E] versus 8–25 ms for A [E].
- **License.** GPUI is Apache-2.0 [V]. `alacritty_terminal` is Apache-2.0 [M]. `libghostty-vt` is MIT [M].
- **One language, one build system.** Matters for an AI implementer and for six release targets.

What B costs, stated plainly:

- **GPUI is pre-1.0 and Zed-driven.** The newest crates.io release is 0.2.2 from 2025-10-22 [V], more than a year old; real development happens in the Zed monorepo, so MyXterm must pin a git revision and budget for breaking upgrades. A crop of forks (open-gpui, rgpui, adabraka-gpui, kael, fc-gpui) exists [V], which tells you both that there is demand and that upstream does not serve external users well.
- **Accessibility is unproven.** Several forks document AccessKit integration (NSAccessibility / UI Automation / AT-SPI) [V], and one fork's source comments state that Zed itself sets no accessibility properties on its elements [V2]. I could not confirm what upstream GPUI ships today. Assume "little to none" until the bake-off proves otherwise.
- **Zed's application crates are GPL-3.0** [M] (`terminal`, `terminal_view`, `editor`, and so on). Only `gpui` and a few support crates are Apache-2.0. The implementer must not copy from Zed's terminal view unless MyXterm itself is GPL-3.0-compatible. The brief does not state MyXterm's license; see disagreement 6.8.
- **Custom GPU surfaces.** GPUI paints through its own scene (quads, glyph sprites, images). I do not believe it exposes a general "draw this wgpu texture/custom shader here" API on all platforms [M, likely stale]. That matters for RDP/VNC frames more than for the terminal. Bake-off item P4d.
- **GPU requirement.** GPUI on Linux historically required working Vulkan [M]; whether a GL or software fallback now exists upstream is unverified (forks mention a wgpu renderer [V], upstream status unknown). See risk R2.

### 2.3 Why not A first

- **Throughput ceiling is documented by xterm.js itself:** 5–35 MB/s [V], an order of magnitude under native parsers, before IPC cost.
- **IPC is the least-measured part of the stack.** I found no official Tauri 2 channel throughput benchmark. The only data point is an unscientific user report of about 5 ms on macOS versus about 200 ms on Windows for a 10 MB binary payload [V, anecdotal], which would be about 50 MB/s on WebView2. Treat as unknown until measured.
- **Linux is the weak leg.** Tauri's own documentation has a page on WebKitGTK graphics failures: the DMABUF renderer against NVIDIA drivers produces blank windows on X11 and startup failures on Wayland, the workaround (`WEBKIT_DISABLE_DMABUF_RENDERER=1`) disables the fast path, and the docs advise shipping a non-WebGL fallback because WebGL can fail silently [V]. A terminal product whose GPU renderer is optional on one of three platforms has three performance profiles, not one.
- **100 tabs.** Browsers cap live WebGL contexts per page (about 16 in Chromium [M]). 100 xterm.js instances means disposing and re-creating the WebGL renderer on tab switch, or one shared canvas. xterm.js buffers cost about 12 bytes per cell in typed arrays [M], inside a JS heap the Rust side cannot compact or spill.
- **RDP/VNC.** Raw 1080p RGBA at 30 fps is about 250 MB/s. That does not go over webview IPC. It forces either in-webview decoding (WASM, no hardware path on WebKitGTK) or native child windows, which is option C's problem.
- **Baseline memory and start time** of a multi-process webview: 150–300 MB and 300–800 ms [E], with WebView2 process spawn the long pole on Windows.

What A gets right, and why it stays as fallback: DOM accessibility, mature IME via the browser, and the highest velocity for forms, tables, and dialogs. If the owner ranked accessibility above speed, A would be first.

### 2.4 Why C is rejected

- `wry`'s `build_as_child` is documented as supported on macOS, Windows, and **Linux X11 only** [V]. On Wayland there are no client-positioned child windows; the alternatives are subsurfaces inside a GTK widget tree or a separate overlay toplevel (one fork does this [V]), both fragile.
- Airspace: either the webview is above (then it must be transparent and every native pixel is occluded by any DOM popup) or below (then no web menu, tooltip, or dialog can overlap a terminal). Both produce visible seams during resize because two compositors present on different clocks.
- It pays the webview's baseline memory and start time and still requires a custom GPU renderer. Two UI stacks, two IME paths, two accessibility trees.

### 2.5 D alternatives considered

| Candidate | Assessment |
|---|---|
| **Qt 6 Quick + Rust core (cxx-qt)** | Most mature IME, accessibility, Wayland, Windows ARM64, and software-rendering story. Custom terminal item via QRhi/scene graph. WindTerm is a Qt terminal with a strong performance reputation [M]. Costs: C++/QML second language, LGPL-3.0 dynamic-linking obligations, heavy CI for six targets, about 40–60 MB of Qt libraries [E]. Choose this if the bake-off kills GPUI and the owner refuses web performance. |
| **egui + wgpu** | Custom wgpu paint callbacks make the terminal and RDP surfaces easy; AccessKit built in [M]; zero idle cost in reactive mode. Weak text shaping and IME, non-native look. Credible fallback for a prototype, doubtful for a polished product. |
| **iced** | MIT, powers COSMIC including a terminal built on `alacritty_terminal` [M]. Custom shader widget exists [M]. Windows/macOS less exercised; accessibility lives mostly in System76's fork [M]. |
| **Slint** | Good accessibility and embedded-style efficiency. GPL-3.0 / royalty-free / commercial licensing [M] constrains MyXterm's own license. Complex widgets (tables, editors) are thin. |
| **Custom winit + wgpu toolkit** | Best possible ceiling, worst velocity. Not for a product with this much non-terminal UI. Useful only as a week-1 "ceiling" reference (P3). |
| **Electron** | Fails the top requirement. Not considered further. |

### 2.6 Criterion-by-criterion comparison

All cells are estimates [E] unless tagged. They exist to be falsified in week 1.

| Criterion | A: Tauri + xterm.js | B: GPUI native | C: Hybrid | D: Qt Quick + Rust |
|---|---|---|---|---|
| Input-to-present, app-side | 8–25 ms | 2–6 ms | 2–6 ms terminal, web elsewhere | 3–8 ms |
| Throughput, local `cat` | 5–35 MB/s [V] minus IPC | 60–300 MB/s, PTY-bound | as B | as B |
| Baseline RSS, 1 tab | 150–300 MB | 60–120 MB | 180–350 MB | 80–140 MB |
| Marginal RSS per tab (10k lines, full) | 14–30 MB (JS heap) | 2–30 MB, controllable (section 4.3) | as B | as B |
| 100 tabs | WebGL context cap; JS GC pauses | Tasks, not processes; memory is the only limit | as B plus webview | as B |
| Cold start | 300–800 ms | 100–300 ms | 300–800 ms | 150–400 ms |
| Idle CPU | Near 0 achievable; webview timers | 0 achievable | webview timers | 0 achievable |
| Screen readers | Strong (DOM; xterm.js screen-reader mode [M]) | Weak/unknown upstream [V2] | Split tree | Strong |
| IME/CJK | Strong (browser) | Medium; must be tested per platform | Two paths | Strong |
| Velocity, non-terminal UI | Highest | Medium (gpui-component library [M]) | Lowest | Medium, two languages |
| Cross-platform risk | High on Linux [V], low elsewhere | Medium; GPU requirement | Highest [V] | Lowest |
| Licensing | MIT/Apache | Apache-2.0 [V]; avoid Zed GPL crates [M] | Mixed | LGPL-3.0 |

### 2.7 Common backend recommendations

**Architecture rule regardless of UI choice:** all protocol, terminal, transfer, and storage logic lives in UI-agnostic crates. The view layer consumes a per-terminal "frame snapshot" (damaged rows as cell runs) and a set of observable models. Target: no more than 30% of code depends on the UI toolkit. This is what makes the hedge real.

**VT engine.** Put both behind a `TermEngine` trait and measure.

- `alacritty_terminal`: pure Rust, mature, damage-tracking API [M], used by Zed and COSMIC. Costs: roughly 24-byte cells with full-width rows [M], no hook for evicted scrollback lines [M], no Kitty graphics.
- `libghostty-vt`: reached 1.0 with a stable C ABI on 2026-11-06 [V2]. SIMD parsing, Kitty graphics and keyboard, compact page-based storage [M]. Costs: Zig toolchain in the build, Rust bindings still pre-1.0 (0.2.0) and documented as not thread-safe [V], Windows and ARM64-Windows build support unverified.
- Decision metric: MB/s on the vtebench corpus, bytes per scrollback line, and whether it builds on all six targets in CI.

**SSH.** Not either/or. Define an `SshTransport` trait with two implementations.

- Primary: **russh 0.65.x** in-process. Verified feature list: publickey, password, keyboard-interactive, OpenSSH certificates, agent forwarding, Pageant, local/remote TCP and streamlocal forwarding, `mlkem768x25519-sha256`, ChaCha20-Poly1305 and AES-GCM/CTR, opt-in legacy (CBC, 3DES, SHA-1 kex, `ssh-rsa`), `aws-lc-rs` or `ring` backend [V]. **Not listed: GSSAPI, FIDO/`sk-` keys, X11 forwarding** [V]. I recall an X11 channel request in the russh API [M]; confirm in P5.
- Fallback per session: **system OpenSSH as transport**. Run `ssh` in a local PTY for shells and `ssh -s <host> sftp` as a byte pipe carrying MyXterm's own SFTP client. This gives GSSAPI, FIDO keys, and exact `~/.ssh/config` semantics on day one while keeping our pipelining. ControlMaster is not available in Windows' bundled OpenSSH [M], so do not build the design around multiplexing.
- libssh (LGPL-2.1, C) is the third option if both fall short; libssh2 is not recommended (feature gaps, slow SFTP [M]).

**RDP/VNC.** IronRDP is Apache-2.0/MIT, modular, and used in production by Devolutions and Cloudflare [V]; codec coverage includes RLE, RDP6 bitmap, RemoteFX [V]. H.264/AVC444 coverage is unverified. Decode on a dedicated thread, upload dirty rectangles only. The texture path into the UI toolkit is a bake-off item.

## 3. Performance budget

### 3.1 Reference conditions

- **REF-MAC:** MacBook Air M2, 16 GB, built-in 60 Hz panel; plus one 120 Hz ProMotion machine for latency.
- **REF-WIN / REF-LIN:** one x64 laptop-class machine (Ryzen 5 5600U or i5-1240P class, 16 GB, NVMe, integrated GPU), Windows 11 and Ubuntu 24.04 (GNOME Wayland and X11).
- **MIN:** 2018 4-core i5, 8 GB, integrated GPU. All time targets may be 2x on MIN.
- **NOGPU:** a VM with no GPU passthrough on each OS (WARP, llvmpipe/lavapipe). Separate targets in 3.4.
- "Target" is the goal; "Fail" blocks a release. Relative targets (versus Alacritty, OpenSSH) are measured on the same machine in the same session.
- 100-tab mix: 70 SSH shells, 20 local shells, 5 SFTP browsers, 5 other; one window, at most 4 panes visible.

### 3.2 Core budget

| # | Metric | Target | Fail | How to measure |
|---|---|---|---|---|
| 1 | Cold start: process spawn to first presented frame with interactive session list | ≤ 250 ms p50 | > 400 ms | After reboot (Windows), `purge` (macOS), `drop_caches` (Linux). Internal trace marks `t_main`, `t_window`, `t_first_present`; wall clock from a launcher that records spawn time. 20 runs, 5 reboots. |
| 2 | Cold start to first PTY byte rendered (`/bin/sh -c 'printf x'` as shell) | ≤ 300 ms p50 | > 500 ms | Same harness; isolates our overhead from user shell startup. |
| 3 | Warm start to first frame | ≤ 120 ms p50 | > 200 ms | `hyperfine --warmup 3 --runs 30` with a `--exit-after-first-frame` flag. |
| 4 | Input-to-present, app-side (OS key event timestamp to present of the frame containing the echo), idle tab, `cat` as foreground | p50 ≤ 4 ms, p99 ≤ 10 ms | p99 > 16 ms | Built-in tracing (section 5.3 tier 1); 1,000 synthetic keypresses at 10 Hz. |
| 5 | Keystroke-to-photon, hardware end-to-end, 60 Hz | within +2 ms p50 and +4 ms p99 of the fastest reference terminal on the same machine; absolute p50 ≤ 25 ms | more than +6 ms p50 | Photodiode + USB-HID microcontroller rig (tier 3); 1,000 samples. References: Alacritty, Ghostty, Windows Terminal, MobaXterm. |
| 6 | Same, 120 Hz | absolute p50 ≤ 14 ms, p99 ≤ 22 ms | p50 > 20 ms | Same rig. |
| 7 | Input-to-present p99 while another tab floods (`yes`) | ≤ 16 ms | > 33 ms | Tier 1 trace with background flood. |
| 8 | Throughput, local PTY, `cat` of 1 GB ASCII log | ≥ 0.8x Alacritty; floors: Linux 100 MB/s, macOS 60 MB/s, Windows 20 MB/s | < 0.5x Alacritty | `mxbench throughput`: time from first byte written to parser-drained marker (DSR round trip). 10 runs, median. Floors are PTY-bound [E]. |
| 9 | Parser-only throughput (bytes to grid, no PTY, no render) | ≥ 400 MB/s plain ASCII, ≥ 120 MB/s SGR-dense, ≥ 100 MB/s CJK/emoji | 30% below target | criterion + iai-callgrind on vtebench corpus. |
| 10 | vtebench suite | each test ≤ 1.25x Alacritty's time | any test > 2x | `vtebench` unmodified. |
| 11 | Flood responsiveness: Ctrl-C to output stop, `yes` local / over SSH | ≤ 50 ms / ≤ 100 ms + RTT | > 250 ms | Scripted key injection; detect last output byte timestamp. |
| 12 | Frame time under streaming output (CPU frame build + submit) | p50 ≤ 3 ms, p99 ≤ 8.3 ms; ≤ 0.5% frames over 16.7 ms in a 60 s flood | p99 > 16.7 ms | Internal frame histogram; PresentMon (Windows), Instruments Metal System Trace (macOS), `wp_presentation` feedback (Wayland). |
| 13 | Idle CPU, 1 tab, cursor blink off | ≤ 0.1% of one core; 0 frames presented; ≤ 2 wakeups/s | > 0.5% or any periodic frame | `powermetrics --samplers tasks` (macOS), `perf stat` + `powertop` (Linux), ETW/`typeperf` (Windows), 60 s windows. Frame counter must read zero. |
| 14 | Idle CPU, 100 idle tabs (SSH keepalive 30 s) | ≤ 0.5% of one core; ≤ 10 wakeups/s | > 2% | Same. |
| 15 | Idle RSS, 1 local tab, empty scrollback | ≤ 100 MB | > 150 MB | macOS `footprint`/phys_footprint; Linux PSS from `smaps_rollup`; Windows private working set. After 30 s settle. Report GPU memory separately. |
| 16 | Idle RSS, 25 tabs (mix), 2k lines each | ≤ 220 MB | > 320 MB | Scripted session restore against local sshd containers. |
| 17 | Idle RSS, 100 tabs (mix), 2k lines each | ≤ 550 MB | > 800 MB | Same. |
| 18 | Marginal memory per idle tab, empty scrollback (ours, excluding the child shell) | ≤ 3 MB local, ≤ 4 MB SSH | > 8 MB | Slope of RSS over 10/50/100 tabs. |
| 19 | Scrollback memory per 100k lines (typical logs, about 80 chars average) | ≤ 25 MB; stretch ≤ 10 MB with compressed cold tier | > 60 MB | `mxbench scrollback`: feed corpus, read allocator stats (mimalloc `mi_stats`) and RSS delta. |
| 20 | Session search over 10k entries, per keystroke | p50 ≤ 3 ms, p99 ≤ 10 ms; result list updated in the same frame | p99 > 16 ms | criterion on the index; tier 1 trace for end-to-end. Synthetic 10k-session fixture. |
| 21 | Session tree load, 10k sessions, from SQLite to model | ≤ 30 ms, off the main thread | > 100 ms | Trace span. |
| 22 | SFTP single 1 GB file, 50 ms RTT, 1 Gbit, no loss, both directions | ≥ 1.0x OpenSSH `sftp` defaults; stretch ≥ 1.3x download | < 0.85x | `tc netem delay 25ms` each way between network namespaces; OpenSSH server pinned by version; 5 runs, median; verify SHA-256. |
| 23 | SFTP 10,000 files of 4 KiB, 50 ms RTT | ≥ 10x OpenSSH `sftp -r`; absolute ≤ 90 s upload | < 3x | Same rig. |
| 24 | SFTP on LAN (0.2 ms RTT), 1 GB | ≥ 0.9x OpenSSH | < 0.7x | Loopback/netns, tmpfs both ends. |
| 25 | Remote listing, 100k entries | first 1,000 rows visible ≤ 200 ms + 3 RTT; full listing ≤ 1.2x OpenSSH `ls -l` in sftp; sort 100k ≤ 50 ms; ≤ 200 bytes/entry | first rows > 1 s on LAN | Fixture directory; trace spans; allocator stats. |
| 26 | Local listing, 100k entries | complete ≤ 250 ms; scrolling holds refresh rate | > 600 ms | Trace span + frame histogram. |
| 27 | Large log open, 10 GB local file: time to first line | ≤ 100 ms; background line index ≥ 1 GB/s; index memory ≤ 64 MB | > 500 ms | Trace span; file in page cache and cold variants. |
| 28 | Same, remote over SFTP | ≤ 150 ms + 3 RTT (ranged read, no full download) | downloads whole file | Trace span on netem rig. |
| 29 | Binary size, stripped main executable per architecture | ≤ 40 MB; compressed installer ≤ 20 MB | > 60 MB | `ls -l`, `cargo bloat --release --crates`; tracked per PR. |
| 30 | Tab switch to presented frame | p99 ≤ 1 refresh interval | > 2 intervals | Tier 1 trace. |

### 3.3 Secondary budget

| Metric | Target | Measure |
|---|---|---|
| New local tab: request to PTY spawned and first frame | ≤ 30 ms (ours) | Trace |
| SSH connect overhead beyond network round trips | ≤ 30 ms CPU | Trace against local sshd; subtract RTT count x RTT |
| Window resize with 100k-line scrollback | first frame at new size ≤ 16 ms (reflow visible region first, rest lazily) | Trace |
| Scrollback search, 100k lines, literal | ≤ 30 ms | criterion |
| RDP 1080p session | ≥ 30 fps sustained (target 60), ≤ 1 frame added latency, ≤ 25% of one core for decode + upload | Synthetic server replay; frame histogram |
| Main-thread longest task, any scenario | ≤ 8 ms p99.9, never > 50 ms | Watchdog thread sampling the UI loop heartbeat; hang reports in CI scenarios |
| Heap allocations per steady-state frame and per parsed byte | 0 | Counting allocator in tests (deterministic, CI-gateable) |

### 3.4 No-GPU budget (VM, RDP session, thin client)

| Metric | Target | Fail |
|---|---|---|
| Starts and renders correctly with software rasterizer on all three OSes | yes | no |
| Frame time, 1080p window, typing | ≤ 16 ms p99 | > 33 ms |
| Idle CPU | ≤ 0.2% | > 1% |

If the chosen toolkit cannot meet 3.4, it does not meet the brief, because jump boxes and VDI are a primary habitat for this product class.

## 4. Hot paths and optimization techniques

### 4.1 PTY read → VT parse → grid

- **Read buffer:** one reusable 1 MiB buffer per terminal reader. Read until `EWOULDBLOCK` or buffer full. No per-read allocation, no `Vec<u8>` per chunk, no channel of small messages between reader and parser: reader and parser are the same task.
- **Locking:** terminal state behind a fair mutex (Alacritty's pattern [M]). The parser holds it for at most 64 KiB of input or 2 ms, whichever comes first, when the renderer is waiting; otherwise it keeps going. The renderer holds it only to copy damaged rows into its own snapshot, target ≤ 200 µs.
- **Parser fast path:** SIMD scan for the next control byte (`memchr`-style over `0x00–0x1F`, `0x7F`, and the high bit), then bulk-insert the printable ASCII run into the row with one bounds check and one attribute fill. This is where the 400 MB/s target comes from. UTF-8 validation with `simdutf8`. Width lookup through a two-stage table, with a direct path for ASCII.
- **Cells:** target ≤ 8–12 bytes per hot cell. Styles interned per page or per terminal (16-bit style id), hyperlinks and grapheme clusters out of line. If `alacritty_terminal` stays, accept its 24-byte cell [M] in the hot tier only and keep the hot tier small.
- **Unix PTY I/O:** non-blocking master fd registered with the reactor (`AsyncFd`); no thread per PTY. **Windows:** ConPTY pipes are synchronous; use one small-stack (128 KiB) thread per PTY. Bundle a current `conpty.dll` + `OpenConsole.exe` (MIT) rather than relying on the in-box conhost, as other terminals do [M]; the in-box one is the throughput and correctness bottleneck on Windows 10 and early 11 [M].
- **Writes (keystrokes):** written to the PTY directly from the input handler through a non-blocking write with a small spill queue. Never routed through a queue behind output processing.

### 4.2 Grid → frame → present

- **Frame pacing:** event-driven, never timer-driven. Damage marks the terminal dirty and requests one frame; at most one frame per display refresh, driven by the platform's vsync source (display link on macOS, waitable swapchain or compositor clock on Windows, `wl_surface.frame` on Wayland, Present events on X11). The first damage after a quiet period draws immediately, which is what keeps typing latency at the vsync floor. Under sustained flood, draw every refresh and give the parser the rest of the interval.
- **Synchronized output (DEC mode 2026):** honor it with a 100–150 ms safety timeout so full-screen apps do not tear.
- **Damage tracking:** per-row dirty bits plus column bounds from the engine. The view keeps a per-row cache of shaped runs and instance data keyed by a row generation counter; unchanged rows cost nothing but a draw of existing instances. Scrolling is a rotation of the row cache, not a rebuild.
- **Text shaping:** bypass the shaper for ASCII when ligatures are off (direct char-to-glyph table per font face). Shape only runs containing non-ASCII or when ligatures are on, and cache by (run text hash, font, style). Never shape a row that is not dirty.
- **Glyph atlas:** one raster per (glyph, size, DPI scale, face); terminal cells sit on integer pixel origins, so no subpixel-position variants. Separate RGBA atlas for color emoji. Shelf packing, LRU eviction, prewarm printable ASCII in regular and bold before first frame. Draw box-drawing, block, Powerline, and Braille ranges procedurally for pixel-exact joins.
- **Draw calls:** if we control the renderer, two instanced draws per terminal pane (backgrounds, glyphs) plus cursor and selection; 16–32 bytes per instance; update only dirty row ranges of a persistent instance buffer. With GPUI, the equivalent is emitting cached per-row paint output and keeping element construction off the per-frame path; the bake-off measures how close that gets to the P3 ceiling.
- **Invisible work:** background tabs parse but never shape, build instances, or request frames. Occluded or minimized windows present nothing (check occlusion state on macOS and Windows; Wayland stops frame callbacks on its own).
- **Cursor blink:** default off, or stop after 15 s without input. A blinking cursor is two full-window presents per second forever and is the usual reason "idle" is not zero.

### 4.3 Scrollback

- **Hot tier:** ring buffer of fixed capacity (default 2,000–10,000 lines) in the engine's native cell format. O(1) scroll.
- **Cold tier:** lines leaving the hot tier are serialized as UTF-8 text plus style runs (run-length encoded), appended to 64 KiB blocks, compressed with LZ4 or zstd level 1 on a background thread. Per-block line index, small LRU of decompressed blocks for scrolling and search. Expected 5–10 MB per 100k log lines [E].
- **Trailing blank cells are never stored.** Most of the waste in full-width row storage is here.
- **Optional disk spill** for "unlimited" scrollback: unlinked temp file, encrypted with a per-process key, because scrollback contains secrets. Off by default.
- **Engine implication:** `alacritty_terminal` has no eviction hook [M]. Options are a small maintained patch, switching to `libghostty-vt` if its page storage already meets budget 19, or owning the grid (the `vte` parser crate plus our own grid, roughly 8–15k lines [E]). Decide from P0 numbers, not in advance.
- **Reflow on resize:** reflow the hot tier viewport first, the remainder lazily and off the UI thread; cold tier stores logical lines so it never needs reflow.

### 4.4 IPC and backpressure

- **In-process (B, D):** no IPC. Backpressure for a local PTY is simply not reading: the kernel buffer fills and the producer blocks. The 64 KiB / 2 ms lock-yield rule above bounds how stale the screen gets.
- **SSH shells:** tie the channel window to consumption. Bytes go from the transport task to the terminal task through a byte-bounded queue (1 MiB); send `CHANNEL_WINDOW_ADJUST` only after the parser has consumed. Shell channels advertise a small receive window (256 KiB–1 MiB) so that Ctrl-C is not followed by megabytes of in-flight output. **Verify in P5 that russh does not auto-replenish the window on receipt and that its internal channel is bounded** [M: this behavior has varied across versions]. The test is `yes` over SSH for 60 s: RSS must stay flat.
- **If option A is chosen:** one `Channel` per terminal carrying raw bytes (no JSON, no base64); coalesce on the Rust side to one message per 4–8 ms or 64 KiB; credit-based flow control using the `write` callback as acknowledgement with high/low watermarks, as the xterm.js flow-control guide prescribes [V]; hidden terminals get a larger coalescing interval. Budget for the documented 5–35 MB/s ceiling.

### 4.5 SSH channels and SFTP

Numbers below are OpenSSH defaults from memory [M]; pin and confirm against the server version used in the rig.

- **The governing equation:** per-channel throughput ≤ in-flight bytes / RTT. OpenSSH's session channel window is 2 MiB, so one channel at 50 ms RTT tops out near 40 MiB/s regardless of bandwidth. OpenSSH `sftp` defaults to 64 outstanding requests of 32 KiB, also 2 MiB in flight.
- **Downloads:** we own the receive window. Advertise 16–32 MiB on bulk channels and keep it topped up at half-consumption. Pipeline READ requests adaptively: start at 64 outstanding, grow while throughput grows, cap at 256 or 32 MiB in flight.
- **Uploads:** the server's 2 MiB window is the cap per channel. Go wider, not deeper: 2–4 parallel SFTP channels on the same connection for one large file (ranged writes), and separate connections when the CPU (one core per connection for cipher work) is the bound.
- **Chunk size:** query `limits@openssh.com` and use the server's maximum read/write length (about 255 KiB on current OpenSSH [M]); fall back to 32 KiB. Fewer, larger requests cut per-packet overhead on LAN.
- **Small files:** pipeline across files. Issue OPEN for N files at once, then WRITE + CLOSE without waiting for each status; 64–128 files in flight. Sequential clients spend 3–4 round trips per file, which is where the 10x target comes from.
- **Directory listing:** issue several READDIR requests on one handle concurrently and stream rows to the model as they arrive. Works against OpenSSH in practice [M]; confirm against other servers and fall back to serial.
- **Cipher choice:** prefer `aes128-gcm@openssh.com`/`aes256-gcm` on hardware with AES instructions and `chacha20-poly1305` otherwise; use the `aws-lc-rs` backend. Disable SSH compression by default on fast links.
- **Copies:** `bytes::Bytes` from socket to SFTP layer to file write with no intermediate copy; file writes use positional I/O on a bounded blocking pool; preallocate destination files; `TCP_NODELAY` on interactive connections; socket buffers left to autotuning.
- **Transfer engine:** global scheduler with per-host connection limits, priority for interactive channels over bulk (interactive packets must never queue behind a full bulk window on the same connection; if they do, bulk moves to its own connection).

### 4.6 Runtime and thread layout

| Thread(s) | Work | Rule |
|---|---|---|
| UI/main | Platform event loop, layout, paint | No blocking syscall, no lock held > 200 µs, no handler > 2 ms |
| `term-rt` (Tokio, 2 workers) | PTY and shell-channel read → parse | Parser yields every 64 KiB; isolated so transfers cannot starve terminals |
| `net-rt` (Tokio, min(4, cores/2) workers) | SSH transports, SFTP, tunnels, toolbox | One task per connection; cipher work inline |
| Blocking pool (cap 8, not the default 512) | File I/O, DNS, keychain, compression | Keychain calls can block on user prompts for seconds; never on UI or runtime workers |
| DB writer (1 thread) + 2 read connections | SQLite | All writes serialized; UI reads only from in-memory models |
| Windows only: 1 per PTY, 128 KiB stack | ConPTY blocking reads | Hands bytes to `term-rt` |
| Decode threads, on demand | RDP/VNC | One per active remote-desktop tab |

Start `net-rt` lazily (first network action) or on a background thread after first frame.

### 4.7 SQLite

- Pragmas: `journal_mode=WAL`, `synchronous=NORMAL`, `foreign_keys=ON`, `busy_timeout=2000`, `cache_size=-8000`, `temp_store=MEMORY`, `mmap_size=67108864`, `journal_size_limit=16777216`, `wal_autocheckpoint=1000`; `PRAGMA optimize` on shutdown.
- `prepare_cached` for every statement; bulk import in one transaction (10k rows ≤ 100 ms target); `WITHOUT ROWID` for pure key-value tables; no secrets in the database (keychain references only).
- **FTS5:** external-content table with triggers; `trigram` tokenizer for substring matches on host/name/tag, or `unicode61` with `prefix='2 3'`. Use it for notes, command history, and log search.
- **Do not use FTS5 for the interactive session filter.** 10k entries is a few hundred kilobytes: keep an in-memory index and run a fuzzy matcher per keystroke (sub-millisecond). Check the matcher's license (`nucleo` is MPL-2.0 [M]).
- Startup: open the database and load the session tree on a worker in parallel with window creation; first frame may show the tree skeleton from a small cached snapshot.

### 4.8 Startup

Before first frame, do only this: parse a small config file, create the window and GPU device, load one font face and prewarm ASCII glyphs, lay out the shell.

- At `main`, in parallel: (a) spawn the default shell's PTY so shell startup overlaps GPU init — usually the largest single win, since user shells take 30–300 ms; (b) open SQLite and load sessions; (c) main thread creates window and device.
- Defer until after first frame: keychain access, ssh-agent probing, `known_hosts` and `ssh_config` parsing, system font enumeration and fallback discovery (fontconfig initialization alone can cost 50–200 ms [E]), network runtime, RDP/VNC libraries, fuzzy and FTS indexes, update checks.
- Avoid: static initializers, eager regex compilation, synchronous DNS, linking GTK just for dialogs on Linux (use the desktop portal asynchronously), self-extracting executables on Windows (antivirus scan time), unsigned or unstapled macOS builds (Gatekeeper first-launch delay).
- Cache GPU pipeline/shader binaries where the backend allows.

### 4.9 Allocator

- `mimalloc` (MIT) as the global allocator on all targets. The gain is largest on Windows, where the system heap contends under multithreading [M]. jemalloc is a poor fit: weak MSVC support and page-size assumptions that bite on 16 KiB-page ARM64 systems [M].
- Measure idle RSS with and without it (budgets 15–18); tune purge delay if it retains memory.
- The real allocator strategy is not allocating: reusable buffers, arenas for per-frame scratch, `SmallVec` for short runs, and a counting-allocator test that asserts zero allocations across 1,000 steady-state frames and across 100 MB of parsed input.

### 4.10 Release profile

- `opt-level=3`, `lto="fat"`, `codegen-units=1`, `debug="line-tables-only"` with split debuginfo, stripped shipping binary, `overflow-checks=false`, `incremental=false`.
- **`panic="unwind"`, not `abort`.** One process holds 100 live sessions; a panic in one SFTP task must cost one tab. Catch at task boundaries, report, keep running. The size and speed cost is a few percent [E].
- x86-64 baseline `x86-64-v2` with runtime dispatch for wider SIMD (the SIMD crates already do this); never `target-cpu=native` in releases.
- **PGO** with `cargo-pgo` once the hot paths exist (not week 1): training workloads are the vtebench corpus, SFTP loopback transfers, session search, and a scripted UI tour. Expect 5–15% on parser-heavy paths [E]. Profiles must be collected per target on native runners. BOLT on Linux x64 afterwards if it pays.
- Dev profile: `opt-level=1` for workspace crates, `3` for dependencies, so that day-to-day builds are fast enough to feel regressions.

### 4.11 Main-thread discipline

- A watchdog thread samples a UI-loop heartbeat every 4 ms and records a stack when the loop is late by more than 16 ms; always on in debug and CI scenario runs, sampled in release.
- Lint-level bans in UI crates: `std::fs`, `std::net`, blocking channel receives, `block_on`, keychain and clipboard-provider calls.
- Every list is virtualized; every model update is a diff; sorting and filtering 100k rows runs off-thread with generation-checked results.

## 5. Benchmark and regression harness

### 5.1 Week 1: bake-off

Build the harness first, then prototypes. Each prototype is throwaway and limited to the stated scope.

| ID | Build | Measures |
|---|---|---|
| P0 | `mxbench` CLI: corpus generator (vtebench files, 1 GB ASCII log, SGR-dense, CJK/emoji, alt-screen scroll, `yes`), PTY driver, trace collector, result JSON. Headless engine bench for `alacritty_terminal` vs `libghostty-vt`. | Budgets 9, 10, 19; six-target build status for each engine |
| P1 | GPUI: one window, one PTY tab, engine via trait, 100-tab stress mode | Budgets 1–4, 7, 8, 12–18 on three OSes; NOGPU behavior |
| P2 | Tauri 2 + xterm.js WebGL + raw `Channel`, same scope | Same list, plus IPC MB/s per OS, WebKitGTK on NVIDIA/Wayland, WebGL context behavior at 100 tabs |
| P3 | winit + wgpu atlas renderer, no UI (1 day) | The ceiling: how far P1 is from the best possible |
| P4 | GPUI non-terminal spikes: (a) 10k-node tree with fuzzy filter; (b) 100k-row sortable table; (c) IME matrix: macOS Pinyin/Japanese/Hangul, Windows TSF, Linux fcitx5 and IBus on Wayland and X11; (d) 1080p60 synthetic RGBA frames to screen; (e) VoiceOver/NVDA/Orca smoke test | Budgets 20, 25, 26, RDP row; pass/fail on IME and a11y |
| P5 | SSH: russh vs OpenSSH client on the netem rig at 0.2/50/200 ms RTT; auth matrix (ed25519, RSA-SHA2, certificate, agent, keyboard-interactive, `sk-ed25519`, GSSAPI, X11 request); 60 s `yes` flood | Budgets 11, 22–24; confirms or refutes the russh gaps |

**Decision gates for B (all must hold on all three OSes, prototype-grade thresholds):** cold start ≤ 400 ms; input-to-present p99 ≤ 10 ms; no frame over 16.7 ms in a 60 s flood beyond 1%; 1-tab RSS ≤ 150 MB; IME composes correctly in terminal and text fields in at least 5 of 6 environments with a credible fix path for the sixth; NOGPU starts and types at ≤ 33 ms frames; RDP spike holds 30 fps under 50% of a core.

**If B fails:** fail on NOGPU or IME with no fix path → evaluate D (Qt) for one more week. Fail broadly → adopt A and rewrite section 3 with web-realistic numbers (throughput ≥ 20 MB/s, 1-tab RSS ≤ 300 MB, cold start ≤ 600 ms), with the owner's explicit sign-off that "superfast" has been redefined.

### 5.2 CI gates

**Reliable on GitHub-hosted runners (hard gates per PR):**

| Gate | Tool | Fail threshold |
|---|---|---|
| Instruction counts for parser, grid ops, SFTP packet codec, fuzzy search, row cache | iai-callgrind (Linux x64) | > 3% regression (warn at 1%) |
| Allocation count and bytes for steady-state frame, 100 MB parse, 1 GB SFTP loopback | Counting allocator / dhat | Any increase from zero on zero-alloc paths; > 2% elsewhere |
| Binary size per target | `ls`, `cargo bloat` | > +1% or +300 KiB without an approving label |
| Headless peak RSS for scripted scenarios (100 terminals, 100k-line scrollback) | `/usr/bin/time -v`, allocator stats | > 8% |
| Idle behavior, headless: frames requested and wakeups in 10 s | Internal counters, `strace -c`/`perf stat` | Any frame; wakeups above fixed cap |
| Functional VT conformance (esctest/vttest subsets) | Test suite | Any failure |

**Usable on hosted runners only as same-job A/B (soft gates):** criterion wall-time benches run base and head interleaved, at least 10 alternating pairs; fail only if the median ratio exceeds 1.15 with a Mann-Whitney p < 0.01; 1.05–1.15 posts a warning. Hosted runners vary 10–30% between jobs [E], so cross-job wall-time comparisons are meaningless.

**Not measurable on hosted runners:** keystroke-to-photon, real frame times and vsync behavior (no real GPU: WARP, llvmpipe, paravirtual Metal), cold start with realistic disk state, power, netem-accurate network throughput at high rates.

**Perf lab (self-hosted, nightly on `main` and on a maintainer-applied label):** one Mac mini (Apple Silicon) and one x64 mini-PC per OS, wired network, fixed display mode, Linux with `performance` governor, turbo off, two isolated cores. Runs the full section 3 budget. Results go to a time-series store (Bencher or a JSON history on a branch) with a dashboard. Do not run untrusted fork PRs on these machines.

### 5.3 Measuring keystroke-to-photon honestly

Three tiers; each catches what the one above cannot.

- **Tier 1, built-in trace (every build, every platform).** Timestamps at: OS input event (use the event's own timestamp where it has sub-millisecond resolution — `NSEvent.timestamp`; elsewhere take a monotonic clock reading at loop entry, because Windows message time and X11/Wayland key times are millisecond ticks), PTY write, echo read, parse complete, frame submit, and actual presentation (drawable presented time on macOS, DXGI frame statistics on Windows, `wp_presentation` on Wayland, Present `CompleteNotify` on X11). Reports "input-to-present" with about 1 ms accuracy. Blind to input device, compositor, scanout, and panel response. This is the regression gate.
- **Tier 2, external software (lab, X11 and Windows, macOS with permissions).** Typometer: synthetic key events plus screen capture [M]. Catches time the app does not know it is losing (compositor, an extra frame of queueing). Does not work on Wayland, which forbids global injection and capture; use tiers 1 and 3 there. On Windows add PresentMon for present-to-display timing.
- **Tier 3, hardware ground truth (lab, per release and per rendering-path change).** A microcontroller enumerating as a 1,000 Hz USB keyboard sends a key and timestamps a photodiode taped over the cursor cell. 1,000 samples per configuration, sub-millisecond resolution, under $30 of parts. A 240 fps phone camera (4.2 ms resolution, 30+ manual samples) is the acceptable stopgap in week 1.

Rules that keep it honest:

- Always report against reference terminals measured on the same machine, display, and day. Absolute numbers are dominated by the panel and the compositor; the defensible claim is "within N ms of the fastest".
- Foreground program is `cat` (kernel echo), not a shell with line-editor plugins.
- Report p50 and p99, never the mean alone; state refresh rate, VRR setting, compositor, AC or battery.
- Include loaded conditions: a flooding background tab, 100 open tabs, software rendering.

### 5.4 Statistical rules

- Latency distributions: at least 1,000 events after 100 warm-up events. Report median, p95, p99, max, with bootstrap 95% confidence intervals.
- Scenario timings (start-up, transfers, listings): 3 warm-ups, then at least 20 runs warm or 20 cold; report median and p95.
- **Noise floor:** run A/A comparisons weekly per lab machine. The per-metric gate is `max(5%, 3σ of A/A)` for medians and `max(10%, 3σ)` for p99.
- **PR fails** when a gated metric regresses beyond its threshold and the confidence interval of the difference excludes zero, or when any nightly result exceeds a "Fail" value in section 3 regardless of delta.
- **Slow drift:** compare each nightly to the median of the previous 20; alert at 3 MADs. Baselines ratchet only downward, after five consecutive nightlies better by more than 5%.
- Deterministic metrics (instructions, allocations, size) need one run and use the thresholds in 5.2.
- Every result records commit, toolchain, OS build, GPU driver, and machine id. A result without them is discarded.

## 6. Top 10 performance risks

| # | Risk | Why it is likely | Mitigation |
|---|---|---|---|
| R1 | Scrollback memory explodes at 100 tabs | 24-byte cells × full-width rows [M]; 100k lines at 80 columns is about 190 MB per tab [E] | Budget 19 from day one; hot/cold tiers (4.3); default 10k lines; engine chosen on measured bytes per line |
| R2 | No-GPU and odd-GPU environments (VDI, RDP jump boxes, old Intel, NVIDIA on Wayland) | Core habitat of the target user; GPUI's Linux fallback story unverified | NOGPU in the week-1 gate and in the lab matrix; software path budget (3.4); toolkit rejected if it cannot start there |
| R3 | GPUI churn and upstream dependence | Pre-1.0; crates.io release from 2025-10 [V]; roadmap serves Zed | Pin a git revision; UI-agnostic core with ≤ 30% toolkit-dependent code; scheduled upgrade budget; be prepared to carry a fork |
| R4 | Accessibility cannot be retrofitted | Upstream status unconfirmed; terminal a11y needs an accessible text model and live-region announcements | P4e in week 1; AccessKit integration scoped as its own milestone; if a11y is a launch requirement, that alone can flip the decision to A or D |
| R5 | IME/CJK breakage on one of six input stacks | Each of TSF, macOS input contexts, Wayland text-input, XIM/IBus/fcitx behaves differently | P4c matrix as a gate; pre-edit rendering inside the terminal grid specified up front; regression scripts per stack |
| R6 | Windows ConPTY throughput and latency | In-box conhost is slow and version-dependent [M] | Bundle current ConPTY/OpenConsole; Windows-specific floor in budget 8; measure on Windows 10 and 11 |
| R7 | SSH flow control: unbounded buffering or sluggish Ctrl-C under flood | Depends on russh window semantics that have changed between versions [M] | P5 flood test with flat-RSS assertion; consumption-tied window adjust; small windows on shell channels (4.4) |
| R8 | russh feature and throughput gaps (GSSAPI, FIDO, X11 [V]) push users to "it doesn't connect" | Enterprise environments depend on exactly these | `SshTransport` trait with OpenSSH-process fallback from the first milestone; contribute upstream; benchmark against OpenSSH continuously |
| R9 | RDP/VNC frame path costs a core or stutters | Toolkit may lack a cheap texture-update API; software decode of modern codecs is heavy | P4d spike; dirty-rect uploads; decode thread per session; consider a helper process with shared memory if the toolkit cannot take external textures |
| R10 | Performance erodes PR by PR because measurement is noisy or absent | The default outcome for every project without gates | Harness in week 1 before features; deterministic gates on hosted CI; lab nightlies; section 3 as a release-blocking contract; zero-allocation tests |

Close seconds: main-thread stalls from keychain prompts, DNS, and native file dialogs (4.11); start-up font discovery on Linux (4.8); interactive packets queued behind bulk transfer on a shared connection (4.5).

## 7. Disagreements with the brief

1. **"Superfast" is not a requirement until it has numbers.** Section 3 is my proposal; the owner should approve or change it before implementation starts. Without that, every later argument about performance is taste.
2. **Throughput is the least important of the listed metrics.** `cat` of 1 GB over SSH is network-bound, and no human reads 100 MB/s. The metrics users feel are input latency, start-up, tab-switch time, memory at 100 tabs, and whether the UI ever blocks. The budget weights them accordingly; I would not spend week-1 effort chasing parser MB/s beyond parity with Alacritty.
3. **Option C should be struck, not evaluated.** Child webviews are X11-only on Linux in the Tauri stack [V]. The brief asks whether embedding is feasible on all three OSes; with Wayland in scope the answer is no without bespoke compositing work.
4. **Option A's framing hides its real costs.** The issue is less IPC bandwidth than where terminal state lives (a JS heap we cannot compact, spill, or share), the WebGL context cap at 100 tabs, WebKitGTK as a third engine with documented GPU failures [V], and no viable path for RDP frames.
5. **"russh vs libssh vs system OpenSSH" is a false choice.** Use russh for control and scale, OpenSSH as a per-session transport for the authentication methods russh lacks. Also: do not design around ControlMaster; it is absent on Windows [M].
6. **FTS5 is the wrong tool for the 10k-session filter.** That is an in-memory fuzzy match. Keep FTS5 for full-text over notes, history, and logs.
7. **`portable-pty` as stated is not enough.** Its blocking reader model implies a thread per PTY on every OS [M]; on Unix use the reactor instead, and on Windows ship a modern ConPTY. This may mean a small in-house PTY layer or reusing the one inside `alacritty_terminal`.
8. **The project license is missing from the brief, and it decides the dependency set.** GPL-3.0 would allow borrowing from Zed's terminal crates and bundling mosh code; Apache-2.0/MIT would not. Slint, Qt, libssh, and the fuzzy matcher all have license constraints. Decide before the bake-off.
9. **The release-profile question presumes `panic=abort` is on the table.** For a process holding 100 sessions it should not be (4.10).
10. **Scope hides two large items.** (a) X11 forwarding is only useful on Windows and macOS with an X server; MobaXterm bundles one. The brief does not say whether MyXterm does. I assume not (use XQuartz, WSLg, or a third-party server). (b) mosh has no reusable library and is GPL-3.0 [M]; it also does its own terminal emulation, which conflicts with a single-engine design. Both should be explicitly late or out.
11. **Six targets cannot all be performance tier 1.** I propose gating on macOS ARM64, Windows x64, Linux x64 (Wayland and X11) with lab hardware, and treating macOS x64, Windows ARM64, and Linux ARM64 as build-and-functional tier 2 until hardware exists.
12. **"10–100 concurrent tabs" needs a defined mix and a defined default scrollback**, since 100 tabs × unlimited scrollback has no memory budget that any architecture can meet. Section 3.1 states the mix I assumed.
13. **Accessibility appears in my deliverables list but not in the product requirements.** If it is a launch requirement, say so now: it is the single criterion on which the recommended option is weakest and could reverse the ranking.

## 8. Open questions for the owner

1. Approve or amend the budget in section 3.
2. Project license (disagreement 8).
3. Is screen-reader support a launch requirement or a later milestone?
4. Is software-rendered operation on GPU-less hosts in scope for 1.0? I recommend yes.
5. Is a perf lab (three small machines) acceptable? Without it, budgets 1–8 and 12 cannot be gated, only spot-checked.

## Appendix A — Sources checked on 2026-11-27

| Claim | Status | Source |
|---|---|---|
| `libghostty-vt` 1.0 released 2026-11-06 with stable C ABI and semver | [V2] secondary coverage only; primary release post not fetched | alternativeto.net/news/2026/11/libghostty-1-0-brings-a-stable-c-abi-for-terminals/ ; runtimewire.com/article/libghostty-1-0-mitchell-hashimoto-stable-c-abi |
| `libghostty-vt` scope: parsing and terminal state; renderer and PTY supplied by the embedder; later libraries planned for input and GPU rendering; initial platforms macOS/Linux | [V] (2025 post; platform list may have grown) | mitchellh.com/writing/libghostty-is-coming |
| Rust crate `libghostty-vt` 0.2.0 is pre-1.0 and not thread-safe | [V] | docs.rs/libghostty-vt/0.2.0/libghostty_vt/ |
| `gpui` on crates.io: 0.2.2, 2025-10-22, Apache-2.0 | [V] | crates.io/api/v1/crates/gpui |
| Zed for Windows stable 2025-10-15; DirectX 11 backend, DirectWrite | [V] | zed.dev/blog/zed-for-windows-is-here ; zed.dev/blog/windows-progress-report |
| GPUI forks document AccessKit; upstream a11y status not confirmed | [V] for forks, unverified for upstream | docs.rs/crate/rgpui/0.2.2/source/src/_accessibility.rs ; docs.rs/crate/open-gpui/0.1.0/source/src/window/a11y.rs |
| russh 0.65.4 feature list; GSSAPI, `sk-` keys, X11 not listed | [V] | docs.rs/crate/russh/latest |
| xterm.js throughput 5–35 MB/s; flow-control guidance | [V] | xtermjs.org/docs/guides/flowcontrol/ |
| Tauri IPC: no official throughput benchmark found; anecdote of 10 MB in ~5 ms (macOS) vs ~200 ms (Windows) | [V] anecdotal | github.com/tauri-apps/tauri/discussions/5690 ; github.com/orgs/tauri-apps/discussions/11915 |
| WebKitGTK DMABUF/NVIDIA failures; WebGL fallback advised | [V] | v2.tauri.app/develop/debug/linux-graphics/ |
| `wry` `build_as_child`: macOS, Windows, Linux X11 only | [V] | docs.rs/wry/latest/ |
| IronRDP: Apache-2.0/MIT, codecs, production users | [V] | github.com/Devolutions/IronRDP |
| vtebench measures PTY read speed only, not rendering | [V] | github.com/alacritty/vtebench |

**From memory and not re-verified (confirm before relying on them):** `alacritty_terminal` cell size and lack of an eviction hook; xterm.js bytes per cell and Chromium's WebGL context cap; OpenSSH window, request-count, and `limits@openssh.com` values; ConPTY bundling practice and in-box performance; Zed crate licensing split; GPUI custom-surface API and Linux GPU fallback; Typometer platform support; ControlMaster absence on Windows; licenses of Slint, mosh, nucleo, libssh; portable-pty I/O model; IronRDP H.264 coverage.
