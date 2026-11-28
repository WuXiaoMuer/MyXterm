# Update signing keys: owner steps

Status 2026-11-28: **no update signing keys exist yet.** `crates/update/keys/release.pub` and `root.pub` hold a
placeholder comment, so every build says "Updates are not configured for this build (no signing keys yet)" and trusts
no update data at all. Creating the keys is an **owner decision** (ENGINEERING_RULES §8: signing keys). Nothing here
costs money.

Design: `docs/architecture/UPDATE_SYSTEM.md` ("Metadata", "Keys", "Release signing").

## The two keys

| Key | Signs | Where the secret key lives | Public key in the app |
|---|---|---|---|
| **Release key** | `latest.json` of each release (detached `latest.json.minisig`) | offline on the owner's machine (recommended), or as the CI secret `UPDATE_SIGNING_KEY` for `update-sign.yml` | `crates/update/keys/release.pub` |
| **Root key** | only "the release key is now X" rotation statements | offline only: hardware token or an encrypted file on removable media, plus a paper / second-medium backup in a different place. **Never in CI.** | `crates/update/keys/root.pub` |

The app rejects a key rotation that is signed by anything but the root key (including the outgoing release key), so a
stolen release key can sign bad metadata only until the next rotation, never take over the update channel for good.
The signature proves who published the hashes; it does not prove a binary is benign.

## 1. Generate the keys (offline, once)

On a trusted machine (ideally offline), with [minisign](https://jedisct1.github.io/minisign/) 0.11+ (`brew install
minisign`, `apt install minisign`, or the official release):

```sh
mkdir -p ~/myxterm-keys && cd ~/myxterm-keys
minisign -G -p root.pub    -s root.key    -c "MyXterm root key"      # choose a strong, separate password
minisign -G -p release.pub -s release.key -c "MyXterm release key"   # another strong password
```

Each `.pub` file is two lines: `untrusted comment: minisign public key <ID>` and the key line starting with `RW`.
The `.key` files are password-encrypted secret keys: back up `root.key` (and its password) to two separate offline
places; keep `release.key` where you sign releases.

## 2. Put the public keys in the repository

Replace the placeholder text of `crates/update/keys/root.pub` and `crates/update/keys/release.pub` with the two lines
of each `.pub` file (the files may keep `#` comment lines above them). Commit through a PR as usual. From that
build on, the app:
- verifies `latest.json` against `release.pub`, and rotation statements against `root.pub`;
- shows both fingerprints on the Updates page (Signing keys). Publish the same fingerprints on the website and in
  the release notes so users can compare them.

`cargo test -p myxterm-update` keeps passing: the test `the_committed_key_files_are_placeholders_until_the_owner_adds_keys`
checks that the app trusts exactly what the files hold.

## 3. Sign each release

`release-build.yml` attaches an **unsigned** `latest.json` to every draft release (and as a workflow artifact on
manual runs). It lists every package with its URL, SHA-256 and size, and expires 120 days after the build. Apps
ignore it until `latest.json.minisig` exists next to it.

**Recommended: sign offline (one manual step per release).**

```sh
gh release download v0.5.0 --repo adramelech/MyXterm --pattern latest.json --pattern SHA256SUMS
# Check what you sign: every target's sha256 must match SHA256SUMS (the files CI built).
minisign -S -s ~/myxterm-keys/release.key -m latest.json -t "myxterm latest.json v0.5.0"
minisign -V -p crates/update/keys/release.pub -m latest.json      # verify before uploading
gh release upload v0.5.0 latest.json.minisig --repo adramelech/MyXterm
```

Then publish the release. Stable clients read `releases/latest/download/latest.json` (GitHub's "latest" release, never
a pre-release); clients with "Include preview builds" on read the newest release through the releases API. A
pre-release tag (`v1.3.0-rc.1`) produces `"channel": "preview"`, a plain one `"stable"`.

**Fallback: sign in CI** (`.github/workflows/update-sign.yml`, started by hand with the tag). It has no build steps
and no third-party actions; it cross-checks every target hash against `SHA256SUMS`, signs with minisign from the
Ubuntu archive, verifies with the committed `release.pub`, and uploads `latest.json.minisig`. To enable it:
1. Settings → Environments → New environment `update-signing`; add yourself as a **required reviewer** (every run
   then waits for your approval) and limit it to protected branches/tags.
2. Settings → Secrets and variables → Actions → in that environment, add
   - `UPDATE_SIGNING_KEY`: the full text of `release.key`,
   - `UPDATE_SIGNING_PASSWORD`: its password.
3. Actions → update-sign → Run workflow → tag `v0.5.0`.

Without the two secrets the workflow ends with a notice "Update signing not configured" and signs nothing.
Not verified yet: minisign reading the password from standard input on the runner; check it on the first real run.

## 4. Mirrors and firewalls

A check fetches `latest.json` and `latest.json.minisig` (GET, no cookies, no query string, `User-Agent:
MyXterm-Update`) from `github.com`, following redirects only to `objects.githubusercontent.com` and
`release-assets.githubusercontent.com` (at most 3 hops), then `myxterm.org`. With previews on, `api.github.com` is
read first. Downloads come from the same hosts.

Organisations can serve the identical signed files from a mirror: `[updates] mirrors = ["https://mirror.corp/myxterm/"]`
in the machine policy file (macOS `/Library/Application Support/MyXterm/policy.toml`, Windows
`%ProgramData%\MyXterm\policy.toml`, Linux `/etc/myxterm/policy.toml`). The mirror folder holds `latest.json`,
`latest.json.minisig` and the package files under their release names. **A configured mirror never falls back to the
public internet.** Other keys: `checks = "off" | "manual" | "on"`, `allow_previews = false`, `contact = "…"`.

## 5. Rotating the release key (planned)

1. Generate a new release key pair (step 1).
2. Write the rotation statement, with `N` one higher than the current sequence (the first key is 0):
   ```sh
   printf 'myxterm-release-key-rotation-v1\nseq: N\nkey: RW…new key line…\n' > rotation.txt
   minisign -S -s ~/myxterm-keys/root.key -m rotation.txt -t "myxterm release key rotation N"
   ```
3. From then on, every `latest.json` carries the statement until all users run a build with the new key compiled in:
   `"key_rotations": [{ "statement": "<rotation.txt text>", "signature": "<rotation.txt.minisig text>" }]`, and is
   signed with the **new** release key. Apps that see it persist the new key and stop trusting the old one.
4. In the next app release put the new key in `release.pub` and set `RELEASE_KEY_SEQ = N` in `crates/update/src/keys.rs`.
5. Replace `UPDATE_SIGNING_KEY` / `UPDATE_SIGNING_PASSWORD` if CI signing is used; destroy the old release key.

Adding the statement to `latest.json` is not automated in `cargo xtask update-metadata` yet (it is rare and
owner-only): edit the generated file before signing.

## 6. If a key is lost or stolen

- **Release key lost**: rotate (section 5) with the root key. Nothing else changes.
- **Release key stolen**: rotate at once (section 5), publish an advisory with the old and new fingerprints, and
  ship a release with the new key compiled in. Until users have seen the rotation, the thief could sign metadata;
  it can't change the root key, and every download is still checked against the signed SHA-256.
- **Root key lost** (both copies): the app can't accept a rotation any more. Ship a new app version with a new root key
  and release key compiled in; users on old versions must update by hand once (announce it on the website and in the
  release notes).
- **Root key stolen**: treat as the worst case: new root and release keys in a new app version, advisory, manual
  update for everyone; the old root key's rotations must be distrusted (a version with the new keys compiled in
  ignores them).

## Test keys

Tests generate throw-away keys at test time (`crates/update/src/keys.rs` tests, the `dev_fixture` example for looking
at the UI locally). No test secret key is committed; no test key is in any shipped build.
