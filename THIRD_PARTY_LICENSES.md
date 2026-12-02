# Third-party licenses

MyXterm bundles the components below. Rust crates from crates.io are not listed one by one yet; the modified russh copy is. From milestone M04 on, this file is **generated at build time**
(for example with `cargo-about`/`cargo-deny` for Rust crates, plus fonts, icons and any bundled binaries), and the build fails if it
can't be generated. The same list is shown offline in the application's About screen.

| Component | Version | License | Use | Notes |
|---|---|---|---|---|
| JetBrains Mono (Regular, Medium, Bold) | 2.304 | SIL Open Font License 1.1 | default terminal and mono UI font, embedded in the binary | from the official release `JetBrainsMono-2.304.zip` (github.com/JetBrains/JetBrainsMono, SHA-256 `6f6376c6ed2960ea8a963cd7387ec9d76e3f629125bc33d1fdcd7eb7012f7bbf`); licence text in `apps/desktop/assets/fonts/JetBrainsMono-OFL.txt`; unmodified, not sold on its own |
| russh (Rust crate) | 0.65.4 + MyXterm patch | Apache-2.0 | SSH protocol engine of the built-in SSH client, compiled into the binary | **modified, vendored** in `third_party/russh` (consumer-driven SSH window adjustment, F-COR-1); the change is `third_party/russh/myxterm.patch`, described in `third_party/russh/MYXTERM_PATCH.md`, and every modified file carries a notice; licence text in `third_party/russh/LICENSE.txt` (the same Apache-2.0 text ships with every package as `LICENSE`), attribution in `NOTICE`; upstream github.com/Eugeny/russh. CI checks that the copy equals the crates.io crate (SHA-256 `569d8c45…02fedf7`) plus that patch |
| libxkbcommon-x11 | as in AlmaLinux 9 (`libxkbcommon-x11`) | MIT | shared library in the Linux portable archive and AppImage only (`lib/`), unmodified | absent on a stock Ubuntu desktop; licence text in `lib/licenses/libxkbcommon-LICENSE` |
| libxcb-xkb (part of libxcb) | as in AlmaLinux 9 (`libxcb`) | X11 (MIT) | shared library in the Linux portable archive and AppImage only (`lib/`), unmodified | needed by libxkbcommon-x11; licence text in `lib/licenses/libxcb-COPYING` |

Policy (enforced by `deny.toml`, drafted in T1.4): permissive licenses (Apache-2.0, MIT, BSD, ISC, Zlib, Unicode, MPL-2.0 file-level) are allowed in the binary;
GPL/LGPL components only as separate external programs (for example `mosh-client`), never linked.
