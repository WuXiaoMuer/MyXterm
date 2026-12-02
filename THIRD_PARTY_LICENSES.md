# Third-party licenses

MyXterm bundles the font below; it doesn't ship other third-party code yet. From milestone M04 on, this file is **generated at build time**
(for example with `cargo-about`/`cargo-deny` for Rust crates, plus fonts, icons and any bundled binaries), and the build fails if it
can't be generated. The same list is shown offline in the application's About screen.

| Component | Version | License | Use | Notes |
|---|---|---|---|---|
| JetBrains Mono (Regular, Medium, Bold) | 2.304 | SIL Open Font License 1.1 | default terminal and mono UI font, embedded in the binary | from the official release `JetBrainsMono-2.304.zip` (github.com/JetBrains/JetBrainsMono, SHA-256 `6f6376c6ed2960ea8a963cd7387ec9d76e3f629125bc33d1fdcd7eb7012f7bbf`); licence text in `apps/desktop/assets/fonts/JetBrainsMono-OFL.txt`; unmodified, not sold on its own |
| libxkbcommon-x11 | as in AlmaLinux 9 (`libxkbcommon-x11`) | MIT | shared library in the Linux portable archive and AppImage only (`lib/`), unmodified | absent on a stock Ubuntu desktop; licence text in `lib/licenses/libxkbcommon-LICENSE` |
| libxcb-xkb (part of libxcb) | as in AlmaLinux 9 (`libxcb`) | X11 (MIT) | shared library in the Linux portable archive and AppImage only (`lib/`), unmodified | needed by libxkbcommon-x11; licence text in `lib/licenses/libxcb-COPYING` |

Policy (enforced by `deny.toml`, drafted in T1.4): permissive licenses (Apache-2.0, MIT, BSD, ISC, Zlib, Unicode, MPL-2.0 file-level) are allowed in the binary;
GPL/LGPL components only as separate external programs (for example `mosh-client`), never linked.
