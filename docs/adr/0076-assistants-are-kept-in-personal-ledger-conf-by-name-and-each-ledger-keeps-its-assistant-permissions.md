# Assistants are kept in personal-ledger.conf by name, and each Ledger keeps its Assistant Permissions

[ADR-0067](0067-assistant-tokens-are-kept-as-hashes-in-a-restricted-config-folder.md) kept the device's Assistants in their own file, `assistants/assistants.conf`, and rejected an `[AI-Assistants]` section of `personal-ledger.conf` because that file is usually open to other users. [ADR-0070](0070-an-assistants-access-is-set-per-domain.md) kept each Assistant's level per domain in that file, so access belonged to the device. This ADR splits an Assistant in two: who it is (its name and token hash) is Configuration in `personal-ledger.conf`, and what it may do is an Assistant Permission in each Ledger. `personal-ledger.conf` must then pass the ownership check. Decided in the grilling of [keeping Assistants in personal-ledger.conf, and a Ledger listing the Assistants that may reach it](https://github.com/IanTeda/Personal-Ledger/issues/1825) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **An Assistant is a section of `personal-ledger.conf`.** Each Assistant is one section, named for the Assistant, holding its name, `token_sha256` and `created`. `assistants/assistants.conf` and its writer go, with no migration: the user adds their Assistants again.
- **The name is the Assistant's identity.** Names are unique on a device, matched trimmed and case-insensitively. A name is fixed once added: Edit assistant no longer renames, and a rename is Revoke and Add. The same name on two devices is the same Assistant to a synced Ledger, each device with its own token.
- **Assistants merge across every Configuration layer, a section as one unit.** A higher layer that names the same Assistant replaces its whole section, never key by key, so no layer can swap only a token hash. An Assistant from a layer above the user's file is an Override: the page names it and refuses Rotate token and Revoke for it. Add assistant always writes the user's file.
- **The ownership check, on Linux, at every start.** A configuration file, and its folder, is trusted when it belongs to the user running Personal Ledger, or its group is one of that user's groups and the group may read and write it, and other users have no access at all. It applies to the user's file and to every layer that holds an Assistant section. A file that fails gives no Assistants: the Client still starts and loads the rest of its Configuration, the server stays off if no Assistant is left, and an Error Toast names the file and the fix. Personal Ledger never repairs a file's mode. `ConfigWriter` creates a new file `0600` and its folder `0700`, and keeps an existing file's mode when it rewrites it.
- **Each Ledger keeps its Assistant Permissions.** An Assistant Permission names an Assistant and holds its level per domain (ADR-0070's Off, Read, Read & write), whether it asks before a change (ADR-0073), and Last used. It is Ledger data in the `.pldb` and syncs with the Ledger. It is not a Preference.
- **Deny by default.** An Assistant with no Assistant Permission on the Open Ledger has every domain Off, and its tools answer that this Ledger doesn't allow it rather than returning nothing. A new Ledger has no Assistant Permissions.
- **Last used is per Ledger.** The server records it on the Assistant Permission at most once a day, outside History.
- **Two pages.** This device › AI assistants keeps the server switch, the port, Add assistant, Rotate token and Revoke. A new This Ledger › Permissions page (`:settings permissions`) lists every Assistant on this device and every Assistant Permission whose name this device doesn't know, marked not on this device, each Off until set; it sets the levels and Approve changes, and removes an Assistant Permission. Both Clients host both pages, from `lib-assistant`.
- **Add grants nothing, and Revoke removes nothing from a Ledger.** Add assistant's token step points to the Permissions page for the Open Ledger. Revoke removes only the section from the user's file and says that each Ledger keeps its Assistant Permission, which an Assistant added later under the same name inherits.

## Considered Options

- **A random Assistant id across devices.** Rejected for the name: a person reads and sets access by name, and the same name on two devices is meant to be the same Assistant. The ownership check on every layer that holds an Assistant is what stops a file from claiming a name it shouldn't.
- **The token hash as identity.** Rejected: Rotate token would drop the Assistant from every Ledger, and every device's hash would sync.
- **Access kept on the device, or the narrower of device and Ledger.** Rejected: the Ledger is what is protected, and one Assistant may need Read & write on one Ledger and Off on another.
- **Assistants read only from the user's file.** Rejected for merging every layer, as other Configuration merges, with the ownership check and the Ledger's Assistant Permissions as the guards.
- **Refusing to start on a loose file.** Rejected: a loose file costs only the Assistants, not the Client.
- **Last used in `personal-ledger.conf` or in what a Client remembers.** Rejected: the first writes a hand-edited file every day, and the second can't show use per Ledger.

## Consequences

- **Supersedes ADR-0067** except its token rules: the Client makes each token from the OS random source, shows it once and keeps only its SHA-256 hash, and Rotate token replaces the hash at once.
- **Amends ADR-0070:** the levels per domain live in each Ledger's Assistant Permission, not in the device's file, and a new Assistant starts Off on every Ledger rather than on Read.
- **Amends GLOSSARY's Assistant:** who it is belongs to the device and never syncs; what it may do belongs to each Ledger and syncs with it.
- The user's existing `0644` `personal-ledger.conf` fails the ownership check on the first start after this change, until they run the `chmod` the Toast names.
- The MCP server reads the Open Ledger's Assistant Permissions through its read-only pool (ADR-0068) and filters each Assistant's tools by them.
