# Third-party licenses

MyXterm doesn't ship any third-party code yet. From milestone M04 on, this file is **generated at build time**
(for example with `cargo-about`/`cargo-deny` for Rust crates, plus fonts, icons and any bundled binaries), and the build fails if it
can't be generated. The same list is shown offline in the application's About screen.

| Component | Version | License | Use | Notes |
|---|---|---|---|---|
| — | — | — | — | nothing bundled yet |

Policy (enforced by `deny.toml`, drafted in T1.4): permissive licenses (Apache-2.0, MIT, BSD, ISC, Zlib, Unicode, MPL-2.0 file-level) are allowed in the binary;
GPL/LGPL components only as separate external programs (for example `mosh-client`), never linked.
