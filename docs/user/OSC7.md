# Let the Files panel follow your terminal folder (OSC 7)

The Files panel can follow the folder your remote shell is in ("Follow terminal folder", off by default) and offers a
one-click "Go to terminal folder". For that the shell on the server has to tell the terminal where it is, with the
standard OSC 7 sequence. MyXterm never changes remote shells by itself: add one of the snippets below to your shell's
start-up file **on the server** if you want this.

The report names the host (`$HOSTNAME` / `hostname`). The Files panel only follows it when that host is the one the
panel is bound to; after a nested `ssh` to another machine the panel says "terminal is on a different host" and stays
where it is.

## bash (`~/.bashrc` on the server)

```bash
__myxterm_osc7() {
  local p=${PWD// /%20}
  printf '\033]7;file://%s%s\033\\' "${HOSTNAME:-$(hostname)}" "$p"
}
PROMPT_COMMAND="__myxterm_osc7${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
```

## zsh (`~/.zshrc` on the server)

```zsh
__myxterm_osc7() {
  printf '\033]7;file://%s%s\033\\' "${HOST:-$(hostname)}" "${PWD// /%20}"
}
autoload -Uz add-zsh-hook
add-zsh-hook chpwd __myxterm_osc7
__myxterm_osc7
```

## fish

fish 3.x already sends OSC 7 on every directory change; nothing to add.

## What MyXterm accepts

- `file://host/absolute/path`, terminated by BEL or ST; at most 4096 bytes.
- Percent-encoding is decoded (`%20` → space; UTF-8 names work). Spaces may also be sent unencoded.
- Ignored: relative paths, `..` segments, control characters (also when percent-encoded), invalid UTF-8, an empty or
  odd host name, other URL schemes. Ignored reports change nothing.
- The host is compared with the bound host's name (and with what `hostname` reports on it), ignoring case; a short
  name matches its fully-qualified form (`web01` = `web01.example.com`).
