# DES-005 assessment (Claude): vault + session editor review

Fable's review: [`../design/fable/VAULT_SESSION_EDITOR_R1.md`](../design/fable/VAULT_SESSION_EDITOR_R1.md) (not edited here).
This file is Claude's response. Decisions are recorded per CLAUDE.md §6.

## Vault (blockers B1–B5): all accepted
- **B1** host scope + username move inside the keychain item value; `credentials.toml` is only an index. Sent to the vault work in progress.
- **B2/B4** askpass is an adapter of a transport-neutral auth broker; `SSH_ASKPASS_REQUIRE=force` is not set until the broker
  has cards for every prompt kind. Release conditions (client-generated password prompt, parent-pid check, `ssh -G` pre-flight,
  forced host-key confirmation) are release-gate tests, not prompt-text matching.
- **B3** at most one release per connection; a rejected credential is never re-sent automatically.
- **B5** no keychain `userPresence` ACL in unsigned builds; an app-level LocalAuthentication gate later, honestly named. A stable
  dev signing identity and a Developer ID stay owner actions.
- Majors on peer checks, `PreferredAuthentications`, no autofill to jump hops / keyboard-interactive in P0, secret type,
  clipboard and logging rules: accepted.
- Master password (VAULT-002) is not in this increment; it remains P0 for cross-platform v1.0.

## Session editor (major M9): partly accepted
| Fable | Decision | Reason |
|---|---|---|
| Inspector on the Hosts tab instead of a modal | **Deviate for now**: modal sheet kept | The owner explicitly asked for MobaXterm's structure for connection management (memory: "structure yes, look no"); MobaXterm users expect the New/Edit session dialog. Revisit with a prototype of the inspector (max 2 rounds). |
| Environment in Basic | Adopted | Shipped in v0.3. |
| PROD band in the header | Adopted | The band runs across the top of the sheet; the PROD plate sits in the title row. |
| Collapsible sections instead of tabs | Deviate for now | Same reason as the modal; pages keep the dialog short on 13" screens. |
| Drop the Credentials tab | Adopted | No credentials tab; the credential picker comes with the vault. |
| Diff confirm on risky PROD edits; remote command shown at connect | Open | Next increment (UI_SPEC §5). |
| Imported sessions arrive with agent forwarding and remote command off | Adopted | The importers never enable them. |

## Extras beyond MobaXterm (shipped)
- Live, copyable preview of the equivalent `ssh` command (control-socket plumbing hidden).
- Field-level validation with the reason shown in the footer; values go to `ssh` as structured `-o` arguments only.
- Right-click menu + menu-bar equivalents (⌘E edit, ⌘D duplicate, ⇧F10 actions) so every action is keyboard-reachable.
