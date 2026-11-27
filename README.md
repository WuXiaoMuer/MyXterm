# MyXterm

**A free, open-source, cross-platform workstation for people who manage infrastructure**: terminals, SSH, SFTP, tunnels,
serial consoles and more, in one fast, keyboard-first application for macOS, Windows and Linux.

> **Status: pre-alpha, design stage.** There is no application to download yet. This repository currently contains the
> engineering plan, the UI/UX specification, the performance budget and the reviews behind them. Code starts with milestone M02.

## Why
Network, security and systems engineers spend all day in terminals, often on production devices. Existing tools are
Windows-only, paid, slow, cluttered, or unsafe in small ways that cause outages: a file browser showing the wrong host, duplicate MFA prompts,
frozen sessions, tab chaos at 100 tabs. MyXterm's goals:

- **Fast**: latency within a couple of milliseconds of the fastest terminals; 0 % CPU when idle; responsive with 100 tabs and 10,000 saved sessions. ([budget](docs/performance/PERFORMANCE_BUDGET.md))
- **Safe**: you always see which host, through which hops, in which environment your keystrokes go to; production is marked by more than colour; host-key changes are never "accept once". ([UI spec](docs/design/UI_SPEC.md))
- **Everywhere**: one product on macOS, Windows and Linux (x64 and ARM64).
- **Yours**: local-first, no accounts, no telemetry, no cloud required, works offline and in air-gapped networks.

## Free forever
MyXterm is and will remain **free and open source** under the [Apache License 2.0](LICENSE).
No paid editions, no premium features, no license keys, no subscriptions, no ads, no mandatory accounts, no telemetry.
Companies can use it at no cost, with every feature, enterprise features included.

## Planned platforms
macOS (Apple Silicon, Intel) · Windows 10/11 (x64, ARM64) · Linux (x64, ARM64; Wayland and X11).
Nothing is verified on any platform yet: support claims appear here only after a platform actually passes tests.

## Planned features (v1.0)
Local terminals · SSH with jump hosts, agent, MFA, certificates · SFTP/SCP file browser bound to the right host, with verified transfers ·
SSH tunnels · serial consoles · saved sessions (10k+, folders, tags, environments, shareable TOML folders) · workspaces ·
session logging · keyword highlighting · command palette · import from MobaXterm, PuTTY and OpenSSH config · signed, privacy-respecting update checks.
Later: RDP/VNC, X11, Telnet, mosh, network toolbox, Run-on-N-hosts, log viewer, monitoring, plugins. See [ROADMAP](ROADMAP.md).

## How it's built
Rust core, GPU-rendered terminal, a UI stack to be chosen by a measured bake-off (native Rust GPU UI vs alternatives).
Engineering rules: [CLAUDE.md](CLAUDE.md) · task plan: [prompts/](prompts/README.md) · architecture and reviews: [docs/](docs/).
Development uses Claude Code as the implementer, and Fable as an independent design/architecture reviewer whose reviews are kept verbatim in `docs/`.

## Contributing
The project is in its design phase; issues and discussion are welcome. See [CONTRIBUTING](CONTRIBUTING.md), [Code of Conduct](CODE_OF_CONDUCT.md) and [Security policy](SECURITY.md).

## Author
Developed by **Pavel Stegnii** · p.s.adramelech@gmail.com · https://myxterm.org

MyXterm is an independent project, not affiliated with Mobatek or MobaXterm.
