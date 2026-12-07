# Research: checking a folder and file are restricted to the running user on each OS

**Question** (#1737, map #1735). An Assistant's token is kept in a config file in a restricted folder, not the OS keychain. How does Personal Ledger check that the folder and the file are restricted to the user running it, on Linux, macOS and Windows, without `unsafe` code (`[workspace.lints.rust] unsafe_code = "forbid"` in the root `Cargo.toml`) and within `deny.toml`?

Sources were read at the versions this workspace builds with where possible: the Rust 1.98.0 standard library source (`rustup` toolchain), `rustix` 1.1.6, `windows-sys` 0.61.2 and `dirs` 6.0.0 from the local Cargo registry, the OpenSSH 10.6p2 and Git 2.56.1 man pages on this machine, and upstream source for OpenSSH, Win32-OpenSSH, Git and `go-gh`.

## 1. Unix (Linux and macOS)

### What std gives, safely

- **Mode bits and owner.** `std::os::unix::fs::MetadataExt` has `mode()` and `uid()`; `PermissionsExt` has `mode()`, `set_mode()` and `from_mode()` (`library/std/src/os/unix/fs.rs`, lines 447–469, 596, 630). All are safe.
- **Creating with a mode.** `DirBuilderExt::mode` sets "the mode to create new directories with. This option defaults to 0o777" (`os/unix/fs.rs` line 1070). `OpenOptionsExt::mode` sets the permission bits of a newly created file, default `0o666`, and "The operating system masks out bits with the system's `umask`, to produce the final permissions" (`os/unix/fs.rs` lines 480–483). The umask can only remove bits, so asking for `0o700` / `0o600` yields that or stricter. Neither changes the mode of a folder or file that already exists.
- **Handle-based metadata and chmod.** `File::metadata` queries "the underlying file" (`fstat`), and `File::set_permissions` changes the open file (`fchmod`) (`library/std/src/fs.rs` lines 1124, 1220), so both act on what was opened, not on whatever the path names later.
- **Symlinks.** `fs::symlink_metadata` corresponds to `lstat` (`fs.rs` line 2716). `fs::set_permissions` "will update the permission bits of the file pointed to by the symlink", which "can lead to privilege escalation vulnerabilities … When possible, permissions should be set at creation time instead" (`fs.rs` lines 3296–3308). `set_permissions_nofollow` is still unstable (`#[unstable(feature = "set_permissions_nofollow", issue = "141607")]`). `OpenOptionsExt::custom_flags` passes extra `open` flags, so `O_NOFOLLOW` can be added; std has no constant for it.
- **The effective uid.** std has no `geteuid`. `rustix::process::geteuid()` is a safe function (`rustix-1.1.6/src/process/id.rs` line 53), as is `nix::unistd::geteuid`. `rustix` is MIT / Apache-2.0 / Apache-2.0 WITH LLVM-exception (all allowed in `deny.toml`), already in `Cargo.lock` (1.1.6, through `gpui`'s `async-io`) and already a direct `cfg(unix)` dependency of `bin-tui` (`features = ["event"]`, "safely"). `rustix::fs::OFlags::NOFOLLOW` gives the `O_NOFOLLOW` constant (`backend/linux_raw/fs/types.rs` line 212); `rustix::fs::{openat, fstat, fchmod}` cover a fully handle-based walk if wanted.

### The check

For the folder and the file: owner uid equals `geteuid()`, it is the expected type (directory / regular file, not a symlink), and `mode & 0o077 == 0` (folder `0o700`, file `0o600`). This matches what OpenSSH does for private keys: `sshkey_perm_ok` `fstat`s the open descriptor and fails with `Permissions 0%3.3o for '%s' are too open … This private key will be ignored.` when `(st.st_uid == getuid()) && (st.st_mode & 077) != 0` ([authfile.c](https://github.com/openssh/openssh-portable/blob/master/authfile.c)).

**Linux POSIX ACLs are covered by the mode check.** acl(5): "If the ACL has an ACL_MASK entry, the group permissions correspond to the permissions of the ACL_MASK entry" (`man 5 acl`, CORRESPONDENCE BETWEEN ACL ENTRIES AND FILE PERMISSION BITS). A named-user or named-group entry is capped by the mask, so group bits of `0` mean no ACL entry grants anything.

**macOS extended ACLs are not.** macOS files carry a separate ordered ACL edited with `chmod +a` and shown as a `+` after the mode in `ls -le` ([chmod(1), macOS](https://keith.github.io/xcode-man-pages/chmod.1.html)). The mode bits do not reflect it, and std cannot read it; a `0o600` file could still have an `allow read` entry for another user. Reading it needs `acl_get_fd_np` (libc, `unsafe`) or shelling out to `ls -le`. OpenSSH's Unix checks also ignore it, so treating the mode as the check on macOS is the common practice, but it is a known gap to record in the decision.

### TOCTOU

Checking a path then reading it by path leaves a window in which the path can be swapped (for a symlink, say). The robust order, as OpenSSH's `sshkey_perm_ok(fd, …)` and `safe_path_fd()` do ([misc.c](https://github.com/openssh/openssh-portable/blob/master/misc.c)), is: open the file (with `O_NOFOLLOW` via `custom_flags`), then check `File::metadata()` on that handle, then read from the same handle. For the folder, `symlink_metadata` on the folder path then opening the file inside it leaves a small window on the folder itself; only an `openat`-style walk (rustix) closes it fully. Given the threat model (another local user who can already write in the user's home or config folder has won anyway), the folder check by path plus the file check by handle is the proportionate choice. OpenSSH's own `safe_path` canonicalises with `realpath()` and `stat`s each parent directory by path, accepting that window ([misc.c](https://github.com/openssh/openssh-portable/blob/master/misc.c)).

## 2. Windows

### What "only this user" means

Windows has no mode bits. Access is decided by the security descriptor's owner and DACL: "If the object doesn't have a DACL, the system grants full access to everyone. If the object's DACL has no ACEs, the system denies all attempts", and the system walks the ACEs in order ([Access Control Lists, Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/secauthz/access-control-lists)). std's `Permissions` on Windows is only `FILE_ATTRIBUTE_READONLY` (`fs.rs` lines 2229, 2292); std cannot read an owner or DACL.

The working definition comes from Win32-OpenSSH's `check_secure_file_permission` ([w32-sshfileperm.c](https://github.com/PowerShell/openssh-portable/blob/latestw_all/contrib/win32/win32compat/w32-sshfileperm.c)):

- **Owner** must be the current user's SID, `BUILTIN\Administrators` (`WinBuiltinAdministratorsSid`), `LocalSystem` (`WinLocalSystemSid`) or `NT SERVICE\TrustedInstaller`. Administrators is accepted because a file created from an elevated admin token can be owned by the Administrators group.
- **DACL**: every `ACCESS_ALLOWED_ACE` must name the current user, Administrators, SYSTEM or TrustedInstaller; with `read_ok` set, other trustees may hold ACEs that grant no write-class right (`FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES | FILE_WRITE_EA | FILE_APPEND_DATA | WRITE_DAC | WRITE_OWNER | DELETE`). It does not distinguish inherited from explicit ACEs: an inherited ACE counts the same.
- A NULL DACL fails (`IsValidAcl`), since it grants everyone full access.

SYSTEM and Administrators cannot be excluded meaningfully (an administrator can take ownership regardless), which is why every tool accepts them. For a token file read only by its owner, `read_ok` should be false: no other trustee may hold any allow ACE.

**Inheritance.** A new file or folder inherits its parent's inheritable ACEs. Win32-OpenSSH's own guidance for fixing a file is to "remove inherited permissions" and other users' explicit access ([Security protection of various files in Win32-OpenSSH](https://github.com/PowerShell/Win32-OpenSSH/wiki/Security-protection-of-various-files-in-Win32-OpenSSH)); `icacls <path> /inheritance:r` "Disables inheritance and removes only inherited ACEs" and `/grant:r` replaces explicit grants ([icacls, Microsoft Learn](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/icacls)). No primary Microsoft source found states the default ACL of `%APPDATA%`; it is commonly the user, SYSTEM and Administrators with Full control inherited from `C:\Users\<name>`, which would pass the Win32-OpenSSH rule, but that should be confirmed with `icacls %APPDATA%` on a real install before relying on it.

**Reading by handle.** `GetSecurityInfo` takes a handle; reading the owner or DACL needs `READ_CONTROL` on the handle, and the returned descriptor is freed with `LocalFree` ([GetSecurityInfo, Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-getsecurityinfo)). That is the Windows analogue of `fstat` on the opened file. Win32-OpenSSH uses the path-based `GetNamedSecurityInfoW` instead.

### Crates, `unsafe` and `deny.toml`

`forbid(unsafe_code)` applies to workspace crates only; a dependency may use `unsafe` internally. What matters is whether Personal Ledger's own code has to write `unsafe`.

| Crate | Latest | Licence | Safe API for owner/DACL? | Notes |
| --- | --- | --- | --- | --- |
| `windows-sys` | 0.101.0 (2026-11-30); 0.61.2 in `Cargo.lock` | MIT OR Apache-2.0 | No | Every function is a raw `extern` declaration (`windows_link::link!("advapi32.dll" "system" fn GetSecurityInfo(…))`, `windows-sys-0.61.2/src/Windows/Win32/Security/Authorization/mod.rs` line 74), so every call is `unsafe`. Feature `Win32_Security_Authorization`. |
| `windows` | 0.101.0 (2026-11-30) | MIT OR Apache-2.0 | No | Microsoft's projection; Win32 functions are `unsafe fn`, and the PSID / ACL pointers need `unsafe` to walk. |
| `windows-acl` | 0.3.0 (2021-01-11) | MIT | Mostly | Trail of Bits; depends on `winapi` 0.3, `field-offset`, `widestring` 0.4, `libc`. No release in nearly six years. |
| `windows-permissions` | 0.2.4 (2021-06-29) | MIT | Yes (safe wrappers over SIDs, ACLs, `GetSecurityInfo`) | Depends on `winapi` 0.3 and `bitflags` 1. No release in over five years. |

(Versions, dates and licences from the crates.io API, queried 2026-12-07.) Both safe wrappers pass `deny.toml`'s licence list and `[sources]` rule (crates.io only), and no RustSec advisory exists for them in the local advisory database, but `deny.toml` sets `unmaintained = "workspace"`, so if either is ever flagged unmaintained it would fail as a direct dependency. They also pull in `winapi`, which the rest of the tree has moved off.

**The safe-code alternatives:**

- A small workspace crate that is allowed `unsafe` (an `#[expect]`-style exemption of `forbid` is impossible: `forbid` cannot be overridden by an inner `allow`, so the crate would have to opt out of `[workspace.lints]` or set its own `unsafe_code = "deny"` with a local `#[allow]`). This breaks the workspace's stated rule and needs an explicit decision.
- Shell out to `icacls` (always present on Windows) to **set** the DACL at creation: `icacls <folder> /inheritance:r /grant:r *<user SID>:(OI)(CI)F *S-1-5-18:(OI)(CI)F *S-1-5-32-544:(OI)(CI)F`. Writing is robust; **reading** the display output is localised and fragile, though `/save` writes the DACL in machine-readable form for `/restore`.
- Accept a safe wrapper crate (`windows-permissions`) behind a `cfg(windows)` dependency in the adapter crate only.

## 3. How other tools treat loose permissions

| Tool | On write | On read with loose permissions | Source |
| --- | --- | --- | --- |
| OpenSSH `ssh` / `ssh-add`, private keys | `ssh-keygen` writes `0600` | **Refuses** the key: "ssh will simply ignore a private key file if it is accessible by others"; prints `WARNING: UNPROTECTED PRIVATE KEY FILE!` | `man ssh` FILES; `man ssh-add`; [authfile.c](https://github.com/openssh/openssh-portable/blob/master/authfile.c) |
| OpenSSH `~/.ssh/config` | — | **Refuses**: "this file must have strict permissions: read/write for the user, and not writable by others" | `man ssh` FILES |
| OpenSSH `sshd` `StrictModes` | — | **Refuses login**: "check file modes and ownership of the user's files and home directory before accepting login … The default is yes"; `safe_path` walks every parent up to home checking owner and `022` | `man sshd_config`; [misc.c](https://github.com/openssh/openssh-portable/blob/master/misc.c) |
| Win32-OpenSSH | Install scripts set ACLs | **Refuses**, logging `Bad permissions. Try removing permissions for user: …`; ships `OpenSSHUtils` scripts to fix | [w32-sshfileperm.c](https://github.com/PowerShell/openssh-portable/blob/latestw_all/contrib/win32/win32compat/w32-sshfileperm.c); [Win32-OpenSSH wiki](https://github.com/PowerShell/Win32-OpenSSH/wiki/Security-protection-of-various-files-in-Win32-OpenSSH) |
| `git credential-store` | `umask(077)` before writing, so new files are `0600`; creates no directory itself | **No check**: `fopen(fn, "r")`, and `ENOENT`/`EACCES` are treated as no credential | [credential-store.c](https://github.com/git/git/blob/master/builtin/credential-store.c); `man git-credential-store` ("protected only by filesystem permissions") |
| `gh` (go-gh) | Folder `os.MkdirAll(…, 0771)`, file `os.OpenFile(…, O_CREATE\|O_TRUNC, 0600)`; an existing file keeps its mode | **No check** on read (`os.Open`, `io.ReadAll`) | [go-gh pkg/config/config.go](https://github.com/cli/go-gh/blob/trunk/pkg/config/config.go) `writeFile` / `readFile` |
| `gh auth login` | Token goes to the OS credential store by default; "If a credential store is not found … gh will fallback to writing the token to a plain text file"; `--insecure-storage` forces the file | — | `gh auth login --help` (gh 2.106.0) |

So: **refuse** is the OpenSSH practice (Unix and Windows) for secrets; git and gh only **create** restrictively and never check; nobody **silently fixes** an existing file's permissions on read.

## 4. Where `lib-config` puts the folder today

- `Config`'s user config path is `dirs::config_dir()/personal-ledger/personal-ledger.conf` (`crates/libs/lib-config/src/ledger.rs`, `get_user_config_path`). `dirs` 6.0.0's `config_dir` is `$XDG_CONFIG_HOME` or `$HOME/.config` on Linux, `$HOME/Library/Application Support` on macOS and `{FOLDERID_RoamingAppData}` (`C:\Users\Alice\AppData\Roaming`) on Windows (`dirs-6.0.0/src/lib.rs` lines 89–97). The doc comment on `get_user_config_path` says `~/Library/Preferences` for macOS, which is wrong for `dirs` 6. `dirs::config_local_dir` gives `{FOLDERID_LocalAppData}` on Windows, which does not roam: likely the better home for a device-local token (ADR-0034: per-Client, never synced).
- `ConfigWriter` (`crates/libs/lib-config/src/writer.rs`, `edit`) creates the folder with `std::fs::create_dir_all` and writes `<file>.conf.partial` with `std::fs::write`, then renames it over the file. Both use default modes (`0o777`/`0o666` less the umask, typically `0755`/`0644`), and the rename carries the partial's mode onto the file. **Reusing this writer for a token file would leave it world-readable on a default umask.** `lib-config` also already has a `[Secrets]` section (`secrets.rs`, `api_key_secret`) written the same way.
- Creating restrictively is straightforward on Unix: `std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)` (`DirBuilderExt`; each newly created level gets the mode) and `OpenOptions::new().write(true).create_new(true).mode(0o600)` for the partial (`OpenOptionsExt`), then `rename`; `File::set_permissions` tightens an existing file by handle. An existing parent (such as `~/.config` at `0755`) is left alone, which is fine as long as the token's own folder is `0700`. On Windows the same calls create the folder with inherited ACEs only; restricting it needs one of the Windows options in §2.

## Recommendation

- **Use a dedicated folder for tokens**, e.g. `dirs::config_local_dir()/personal-ledger/assistants/`, separate from `personal-ledger.conf`, so the general config can stay `0644` and the restriction rule covers exactly one folder and its files.
- **Create restrictively, check on every read, refuse when loose** (the OpenSSH model). Unix: create with `DirBuilderExt::mode(0o700)` and `OpenOptionsExt::mode(0o600)` plus `create_new` and rename; on read, `symlink_metadata` the folder (directory, owner `== geteuid()`, `mode & 0o077 == 0`), open the file with `O_NOFOLLOW`, and check `File::metadata()` on the handle (regular file, owner, `mode & 0o077 == 0`) before reading from that handle. Use `rustix` (`process`, `fs` features) under `cfg(unix)` for `geteuid` and `OFlags::NOFOLLOW`; no `unsafe`, no new licence.
- **Do not auto-fix on read**; offer a fix (a Message naming the path and the `chmod 700` / `chmod 600` or `icacls` command, or an explicit "Repair" action) the way Win32-OpenSSH ships `OpenSSHUtils`.
- **Windows needs a decision**, since no maintained safe crate exists: (a) take `windows-permissions` behind `cfg(windows)` in the adapter crate (safe, MIT, but unmaintained since 2021 and on `winapi`); (b) allow `unsafe` in one tiny audited workspace crate over `windows-sys` (`GetSecurityInfo` on the handle, owner and allow-ACE walk as in Win32-OpenSSH, no other trustee); or (c) set the DACL with `icacls /inheritance:r /grant:r` at creation and accept no read-side check on Windows. (b) gives parity with Unix and with Win32-OpenSSH; (a) is the fastest that keeps the `forbid` rule.

## Facts later decisions depend on

- std alone can create `0o700`/`0o600` and read mode and owner on Unix, but cannot get the effective uid or `O_NOFOLLOW`; `rustix` (already a `cfg(unix)` dependency of `bin-tui`, licence-clean) supplies both safely.
- The Unix mode check also bounds Linux POSIX ACLs (mask maps to group bits) but not macOS extended ACLs.
- std cannot read Windows owners or DACLs; `windows-sys` and `windows` need `unsafe` for every call; the only safe wrappers (`windows-acl` 0.3.0, `windows-permissions` 0.2.4) are MIT, `deny.toml`-clean today and unreleased since 2021.
- Win32-OpenSSH's rule, the de facto Windows standard: owner in {user, Administrators, SYSTEM, TrustedInstaller}, every allow ACE for one of those, inherited ACEs counted the same, NULL DACL rejected.
- OpenSSH refuses loose secrets on both platforms; git and gh only create `0600` and never check.
- `lib-config`'s `ConfigWriter` writes with default modes and its rename carries the partial's mode, so a token writer must create the partial `0o600` itself; `dirs::config_dir()` is Roaming AppData on Windows and Application Support on macOS (the `get_user_config_path` doc comment says Preferences).
- Open: the default ACL of `%APPDATA%` / `%LOCALAPPDATA%` on a fresh Windows profile is not confirmed from a primary source; check with `icacls` on a real install.
