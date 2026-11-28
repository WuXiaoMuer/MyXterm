# Where MyXterm keeps your files

MyXterm never writes a password to a file. Everything else lives in one folder per user, or, in portable mode, in a
`data` folder next to the program. The About page and Settings › Security show which applies and the exact path;
`myxterm --paths` prints it.

## Installed (the .msi, .deb, .rpm, AppImage, .dmg, and the macOS .zip)

| What | macOS | Windows | Linux |
|---|---|---|---|
| Settings, saved sessions, tunnels, credential list (`settings.toml`, `sessions.toml`, `tunnels.toml`, `credentials.toml`) | `~/Library/Application Support/MyXterm` | `%APPDATA%\MyXterm` | `$XDG_CONFIG_HOME/myxterm` (`~/.config/myxterm`) |
| Session logs (default folder) | `…/MyXterm/logs` | `%APPDATA%\MyXterm\logs` | `~/.config/myxterm/logs` |
| Temporary files (RDP launch files) | `~/Library/Caches/MyXterm` | `%LOCALAPPDATA%\MyXterm` | `$XDG_CACHE_HOME/myxterm` (`~/.cache/myxterm`) |
| Known SSH hosts | `~/.ssh/known_hosts` | `%USERPROFILE%\.ssh\known_hosts` | `~/.ssh/known_hosts` |
| Saved passwords | macOS Keychain | Windows Credential Manager | Secret Service (GNOME Keyring, KWallet, KeePassXC) |

Uninstalling never removes these. To remove your settings as well, delete the first and third folders and the
`org.myxterm.MyXterm` entries in your keychain after uninstalling.

## Portable (the Windows .zip and the Linux .tar.gz)

These archives contain a file named `MyXterm.portable` next to the program. While it is there, MyXterm keeps
everything in `data` beside it and writes nothing to the computer's user profile:

```
MyXterm\
  myxterm.exe            (myxterm on Linux)
  MyXterm.portable       the switch; its contents don't matter
  data\
    config\              settings.toml, sessions.toml, tunnels.toml, credentials.toml
    logs\                session logs (default folder)
    cache\               temporary RDP launch files
    ssh\known_hosts      hosts trusted by MyXterm's own SSH engine
```

- Copy the whole folder to a USB stick or another PC and your sessions, settings, logs and trusted hosts come along.
- **Saved passwords stay on the PC they were saved on**: they are in that PC's keychain, never in `data`. On another PC
  the sessions are there and ask for their password (or use a password manager source such as KeePassXC). The opt-in
  encrypted vault file, planned, will make passwords portable.
- A portable copy trusts only its own `data\ssh\known_hosts`, never the PC's `~/.ssh/known_hosts`. Sessions that use the
  system OpenSSH client still use OpenSSH's own files.
- If `data` can't be written (a write-protected stick, a read-only folder), MyXterm says so in a banner and the status
  bar shows **PORTABLE · READ-ONLY**: it shows what is in `data` but saves nothing, and never falls back to the profile.
- To switch a portable copy to the normal per-user folder, delete `MyXterm.portable`. To move your data between the
  two, copy the contents of `data\config` to or from the installed settings folder above.
- A log folder you type yourself in Settings › Logging is used as typed, even in portable mode.
- Windows may still note that a program ran (Explorer's recent-programs lists, Prefetch); no program can prevent that.
  MyXterm itself writes nothing to the registry.
