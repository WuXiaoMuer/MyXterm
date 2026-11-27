# M12 — Enterprise, automation API, plugins, optional AI (P2, all free)

## T12.1 Managed configuration & policies
**Do** Policy file (signed optional) + OS-native channels (macOS MDM profiles, Windows GPO/registry, Linux /etc): shared session catalogs without passwords, defaults, credential/host-key policies, disabled legacy protocols, restricted tools/listeners, plugin policy, offline deployment, config backups.
**Gate** Policy precedence tests; user cannot silently override locked settings.

## T12.2 Local automation API & CLI
**Do** `myxterm` CLI + local IPC (Unix socket / named pipe, per-user permissions, token handshake): open session/workspace, list sessions, start/stop tunnels, import/export, authorized snippets. No network listener.
**Gate** Security tests: other local users cannot connect; no remote execution path.

## T12.3 Plugin system  · Fable gate
**Do** ADR first: WASM component model (wasmtime) with capability-based permissions vs. out-of-process plugins. Versioned interfaces, manifest permissions, compat checks, enable/disable/uninstall, failure isolation, no unrestricted native code by default.
**Gate** Fable security review; sample plugins: theme, importer, monitoring provider.

## T12.4 Optional local AI
**Do** Off by default; local endpoints only by default (Ollama/llama.cpp/OpenAI-compatible localhost); explain error, summarize logs, compare outputs; every suggested command shown for review, never auto-executed; explicit consent before any data leaves the machine.
**Gate** Network test: with AI on and a localhost endpoint, zero external connections.
