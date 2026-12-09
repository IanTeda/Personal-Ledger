# Assistant tokens are kept as hashes in a restricted config folder, not the OS keychain

[ADR-0034](0034-ai-connections-are-per-client-and-assistant-access-starts-read-only.md) put Assistant tokens in the OS keychain. The [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735) dropped the keychain: a token is kept in a config file in a restricted folder, checked to belong to the user running Personal Ledger. Decided in the grilling of [how an Assistant's token is kept](https://github.com/IanTeda/Personal-Ledger/issues/1738), on the findings of [checking a folder and file are restricted to the running user](https://github.com/IanTeda/Personal-Ledger/issues/1737) and [serving MCP over loopback HTTP](https://github.com/IanTeda/Personal-Ledger/issues/1736).

*Superseded by [ADR-0076](0076-assistants-are-kept-in-personal-ledger-conf-by-name-and-each-ledger-keeps-its-assistant-permissions.md), except the token rules (made from the OS random source, shown once, kept only as a SHA-256 hash, replaced at once by Rotate token): Assistants are sections of `personal-ledger.conf`, named, behind the ownership check, and each Ledger keeps its Assistant Permissions.*

## Decision

- **The Client makes the token, and keeps only its hash.** Create in Add assistant (Desktop 16y, the TUI's overlay) generates `plk_` followed by 32 bytes from the OS random number generator, base64url without padding. The token is shown once, and the bin hashes it with SHA-256 and writes only the hash. The user never types a token. A random 256-bit token needs no salt, and reading the hash gives nothing to log in with.
- **Assistants live in their own file.** `dirs::config_local_dir()/personal-ledger/assistants/assistants.conf`, an INI file. Each Assistant has an id, `name`, `access` (Read only for now), `token_sha256` and `created`. *Superseded for `access` by [ADR-0070](0070-an-assistants-access-is-set-per-domain.md): one level per domain.* *Each entry also holds `last_used`, a date, set by [what Last used records](https://github.com/IanTeda/Personal-Ledger/issues/1743): a request that passes the bearer check writes it, at most once per Assistant per day, and a failed write is logged at `warn` without failing the request.* Revoke removes its entry. *Rotate token replaces only `token_sha256` with a new token's hash, decided in [revoking and rotating an Assistant's token](https://github.com/IanTeda/Personal-Ledger/issues/1793): the old token stops at once with no grace period, requests running with it are cancelled, and the name, `created`, access, `approve` and `last_used` are kept. There is no tokenless entry: a leaked token is rotated, and an Assistant kept but stopped has every domain Off.* The server's own settings (on or off, port 7421) stay in `personal-ledger.conf`'s `[AI-Assistants]` section (ADR-0057). That section's comment in the shipped example config tells users that Assistants are not kept there, and that the Client writes `assistants.conf` and creates each token's hash itself.
- **Its own writer, restrictive from creation.** `ConfigWriter` writes with default modes, so the Assistants file has its own atomic writer: the folder is created `0o700`, and the partial file is created `0o600` with `create_new` and then renamed over the file.
- **Assistants belong to the device.** The Desktop and the TUI share the one file, so an Assistant added in one works when the other serves. ADR-0034's "per Client" reads as per device, never synced.
- **The check, on Unix (Linux and macOS), on every read.** The folder and the file must be owned by the effective user (`rustix::process::geteuid`), must be a directory and a regular file and not symlinks, and must pass `mode & 0o077 == 0`. The file is opened with `O_NOFOLLOW` and checked through the open handle before it is read, as OpenSSH checks a private key.
- **A failed check refuses, and never repairs.** The server doesn't start and Add assistant is unavailable. The page names the path and the `chmod 700` / `chmod 600` that fixes it. Personal Ledger never loosens or silently tightens an existing file's permissions.
- **No check on Windows** or any other non-Unix OS. The folder is LocalAppData, which doesn't roam.

## Considered Options

- **The OS keychain** (ADR-0034's consequence). Dropped when charting the map: there's no keychain dependency in either Client, and a keychain adds a platform service the TUI may not have.
- **Store the token itself.** Rejected: the server only checks tokens, and 16y already shows a token once. A stored token can be stolen by reading the file; a stored hash can't be used to log in.
- **A token the user types.** Rejected: a weak token makes an unsalted hash worthless.
- **An `[AI-Assistants]` section of `personal-ledger.conf` holding the hashes.** Rejected: that file is usually `0644`, written by `ConfigWriter` and edited by hand, so the restriction would have to cover the whole config or not hold for Assistants.
- **Check only `0o022`.** With hashes stored, only writing matters. Rejected for `0o077`, which matches OpenSSH and is simpler to state.
- **A Windows check:** `windows-permissions` (safe, but unmaintained since 2021, on `winapi`), one small audited `unsafe` crate over `windows-sys`, or `icacls` at creation. Rejected for now: no maintained safe crate exists, and with only hashes stored the remaining risk is another local user who can write to the user's LocalAppData.

## Consequences

- **Partly supersedes ADR-0034's "Secrets live in the OS keychain"**, for Assistant tokens only. Model Provider keys are out of scope for this effort, and the Sync Server's token is not touched.
- An Assistant's token lives in plain text only in the Assistant's own config (`~/.claude.json`, `claude_desktop_config.json`), so per-Assistant Rotate token (or Revoke) is how a leak is contained.
- **Known gaps:** macOS extended ACLs aren't seen by a mode check, and Windows isn't checked at all. Revisit both when Read & write access gets its ADR.
- The adapter crate takes `rustix` (`process`, `fs`) under `cfg(unix)` and a SHA-256 crate. No workspace `unsafe` code is needed.
