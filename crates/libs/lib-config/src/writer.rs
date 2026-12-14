//! Writes Configuration back to `personal-ledger.conf` (#904), for the Settings rows that edit it:
//! a device's settings (ADR-0053), each in its Settings page's section (ADR-0057), the TUI's own
//! Display keys among them. Only `[General]`, `[Display]` and `[Logs]` are written by Settings,
//! besides the device's Assistant and Price Source sections, each written whole.
//!
//! A write goes to the user's file (`~/.config/personal-ledger/personal-ledger.conf` on Linux),
//! created with its directory when it doesn't exist. It is the one file that is the person's own
//! on every install: the system file needs root, and the working-directory file is the repository's
//! example when a binary runs from a checkout. Every source above it in the hierarchy (the
//! executable-directory, working-directory and `--config` files, then the environment and the
//! flags) still wins, so the writer carries the parse's [`Overrides`], which name the one that
//! does, for Settings to say so rather than appear to save.
//!
//! The file is edited line by line rather than round-tripped through an INI parser: neither the
//! `config` crate nor `rust-ini` keeps comments on write, and the person's comments, key order and
//! other sections must survive a write untouched. Only the one key's line changes, or one line is
//! added for a new key, or one line removed.

use std::path::{Path, PathBuf};

use secrecy::{ExposeSecret as _, SecretString};

use lib_core::Date;
use lib_core::name_key::name_key;

use crate::assistant_sections::ConfAssistants;
use crate::layers::ConfLayers;
use crate::overrides::Overrides;
use crate::price_source_sections::{self, ConfPriceSource, ConfPriceSources, ConfSourceId};
use crate::{ConfigKey, ConfigValue};

/// Where Settings writes Configuration, and what outranks it there: the overrides report the parse
/// recorded as it applied precedence.
#[derive(Debug, Clone, Default)]
pub struct ConfigWriter {
    /// The user's file; `None` where nothing is written (the Sync Server, or no home directory).
    target: Option<PathBuf>,
    /// Each key a source above the target sets, recorded by the parse and the flags.
    pub(crate) overrides: Overrides,
    /// Every configuration file an Assistant may come from (ADR-0076), read afresh by
    /// [`Self::assistants`].
    assistant_layers: ConfLayers,
}

impl ConfigWriter {
    /// A writer to `target` that `overrides`' sources outrank. [`crate::Config::parse`] builds the
    /// Client's; a test builds one on a temp file.
    pub fn new(target: Option<PathBuf>, overrides: Overrides) -> Self {
        let assistant_layers =
            ConfLayers::new(target.iter().map(|user| (user.clone(), true)).collect());
        Self {
            target,
            overrides,
            assistant_layers,
        }
    }

    /// This writer reading Assistants from `layers`, as the parse found them.
    #[must_use]
    pub(crate) fn with_assistant_layers(mut self, layers: ConfLayers) -> Self {
        self.assistant_layers = layers;
        self
    }

    /// A writer to `target` whose Assistants come from `files`, lowest first, each with whether it
    /// is `target` itself: for a test that layers its own files.
    pub fn with_layer_files(target: Option<PathBuf>, files: Vec<(PathBuf, bool)>) -> Self {
        Self::new(target, Overrides::default()).with_assistant_layers(ConfLayers::new(files))
    }

    /// The device's Assistants, read afresh from every configuration file layer with the ownership
    /// check, merged by name, and every file refused (ADR-0076).
    pub fn assistants(&self) -> ConfAssistants {
        self.assistant_layers.read()
    }

    /// Adds an Assistant section to the target file for `name`, under a header made from it, every
    /// other byte kept.
    ///
    /// # Errors
    /// [`crate::Error::Validation`] for a blank or multi-line name or a hash that isn't 64 hex
    /// digits, or no target; [`crate::Error::AssistantNameInUse`] when the file already holds the
    /// name; [`crate::Error::Write`] when the file can't be read or written.
    pub fn add_assistant(
        &self,
        name: &str,
        token_sha256: &str,
        created: Date,
    ) -> crate::Result<()> {
        let name = name.trim();
        if name.is_empty() || name.contains(['\n', '\r']) {
            return Err(crate::Error::Validation(
                "an Assistant's name must be one line of text".into(),
            ));
        }
        checked_hash(token_sha256)?;
        let path = self.target_file()?;
        let text = read_target(path)?;
        if assistant_span(&text, name).is_some() {
            return Err(crate::Error::AssistantNameInUse);
        }
        write_whole(path, &add_section(&text, name, token_sha256, created))
    }

    /// Replaces `token_sha256` in the target file's section for `name`, every other byte kept.
    ///
    /// # Errors
    /// As [`Self::add_assistant`], and [`crate::Error::NoSuchAssistant`] when the file holds no
    /// section for the name.
    pub fn replace_assistant_token(&self, name: &str, token_sha256: &str) -> crate::Result<()> {
        checked_hash(token_sha256)?;
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span = assistant_span(&text, name).ok_or(crate::Error::NoSuchAssistant)?;
        let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
        let replaced: Vec<String> = lines[span.header..span.end]
            .iter()
            .map(|line| match line_key(line) {
                Some("token_sha256") => rewritten(line, &format!("token_sha256 = {token_sha256}")),
                _ => (*line).to_owned(),
            })
            .collect();
        let tail: Vec<&str> = lines.split_off(span.end);
        lines.truncate(span.header);
        let mut out: String = lines.concat();
        out.extend(replaced);
        out.push_str(&tail.concat());
        write_whole(path, &out)
    }

    /// Sets `log_access` in the target file's section for `name` (ADR-0079): its line rewritten
    /// where the section has one, else added after its last entry, every other byte kept.
    ///
    /// # Errors
    /// As [`Self::replace_assistant_token`].
    pub fn set_assistant_log_access(&self, name: &str, log_access: bool) -> crate::Result<()> {
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span = assistant_span(&text, name).ok_or(crate::Error::NoSuchAssistant)?;
        let entry = format!("log_access = {log_access}");
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let section = &lines[span.header..span.end];
        let mut out = lines[..span.header].concat();
        if section
            .iter()
            .any(|line| line_key(line) == Some("log_access"))
        {
            for line in section {
                match line_key(line) {
                    Some("log_access") => out.push_str(&rewritten(line, &entry)),
                    _ => out.push_str(line),
                }
            }
        } else {
            out.push_str(&section.concat());
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&entry);
            out.push('\n');
        }
        out.push_str(&lines[span.end..].concat());
        write_whole(path, &out)
    }

    /// Removes the target file's section for `name`, every other byte kept.
    ///
    /// # Errors
    /// As [`Self::replace_assistant_token`].
    pub fn remove_assistant(&self, name: &str) -> crate::Result<()> {
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span = assistant_span(&text, name).ok_or(crate::Error::NoSuchAssistant)?;
        write_whole(path, &without_span(&text, &span))
    }

    /// The device's Price Sources, read afresh from every configuration file layer with the
    /// ownership check, merged by identity, and every file refused (ADR-0043).
    pub fn price_sources(&self) -> ConfPriceSources {
        self.assistant_layers.read_price_sources()
    }

    /// Adds a Price Source section to the target file, every other byte kept: a built-in's under
    /// its fixed key, a Custom source's under a header made from its name.
    ///
    /// # Errors
    /// [`crate::Error::Validation`] for a value the file can't hold or no target;
    /// [`crate::Error::PriceSourceInUse`] when the file already holds the source;
    /// [`crate::Error::Write`] when the file can't be read or written.
    pub fn add_price_source(&self, source: &ConfPriceSource) -> crate::Result<()> {
        price_source_sections::validate(source)?;
        let path = self.target_file()?;
        let text = read_target(path)?;
        if price_source_sections::find_span(&text, &source.id()).is_some() {
            return Err(crate::Error::PriceSourceInUse);
        }
        let header = price_source_sections::header_for(
            &text,
            source,
            &slug_or(&source.name, "price-source"),
        );
        write_whole(
            path,
            &appended(&text, &price_source_sections::render(source, &header)),
        )
    }

    /// Replaces the whole target-file section naming the same source as `source`, in place under
    /// its own header, every other byte kept.
    ///
    /// # Errors
    /// As [`Self::add_price_source`], and [`crate::Error::NoSuchPriceSource`] when the file holds
    /// no section for it.
    pub fn replace_price_source(&self, source: &ConfPriceSource) -> crate::Result<()> {
        price_source_sections::validate(source)?;
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span = price_source_sections::find_span(&text, &source.id())
            .ok_or(crate::Error::NoSuchPriceSource)?;
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let header = lines[span.header].trim();
        let header = header
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(header)
            .trim();
        let mut out = lines[..span.header].concat();
        out.push_str(&price_source_sections::render(source, header));
        out.push_str(&lines[span.end..].concat());
        write_whole(path, &out)
    }

    /// Removes the target file's section for `id`, every other byte kept.
    ///
    /// # Errors
    /// As [`Self::replace_price_source`].
    pub fn remove_price_source(&self, id: &ConfSourceId) -> crate::Result<()> {
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span =
            price_source_sections::find_span(&text, id).ok_or(crate::Error::NoSuchPriceSource)?;
        write_whole(path, &without_span(&text, &span))
    }

    /// Sets the `api_key` line of the target file's section for `id`: the line rewritten in
    /// place, else added after the section's last entry.
    ///
    /// # Errors
    /// As [`Self::replace_price_source`]; a blank or multi-line key is
    /// [`crate::Error::Validation`].
    pub fn set_price_source_key(&self, id: &ConfSourceId, key: &SecretString) -> crate::Result<()> {
        let key = key.expose_secret();
        if key.trim().is_empty() || key.contains(['\n', '\r']) {
            return Err(crate::Error::Validation(
                "a Price Source's API key must be one line of text".into(),
            ));
        }
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span =
            price_source_sections::find_span(&text, id).ok_or(crate::Error::NoSuchPriceSource)?;
        let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
        let entry = format!("api_key = \"{key}\"");
        match price_source_sections::key_line(&text, &span, "api_key") {
            Some(at) => lines[at] = rewritten(&lines[at], &entry),
            None => {
                // The last entry may lack its newline when it ends the file.
                if !lines[span.end - 1].ends_with('\n') {
                    lines[span.end - 1].push('\n');
                }
                lines.insert(span.end, format!("{entry}\n"));
            }
        }
        write_whole(path, &lines.concat())
    }

    /// Removes the `api_key` line of the target file's section for `id`; a section with none is
    /// left as it is.
    ///
    /// # Errors
    /// As [`Self::replace_price_source`].
    pub fn remove_price_source_key(&self, id: &ConfSourceId) -> crate::Result<()> {
        let path = self.target_file()?;
        let text = read_target(path)?;
        let span =
            price_source_sections::find_span(&text, id).ok_or(crate::Error::NoSuchPriceSource)?;
        let Some(at) = price_source_sections::key_line(&text, &span, "api_key") else {
            return Ok(());
        };
        let out: String = text
            .split_inclusive('\n')
            .enumerate()
            .filter(|(index, _)| *index != at)
            .map(|(_, line)| line)
            .collect();
        write_whole(path, &out)
    }

    /// Each key a source above the target sets, with the highest that does: what a Settings row
    /// names when its write would change nothing.
    pub fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    /// The source that outranks the target for `key` (a flag, an environment variable or a file
    /// above it), if any: the name a Settings row or Dialog shows in place of saving.
    pub fn shadow(&self, key: ConfigKey) -> Option<String> {
        self.overrides.get(key).map(crate::Shadow::source)
    }

    /// The file a write goes to.
    pub fn target(&self) -> Option<&Path> {
        self.target.as_deref()
    }

    /// The value the target file itself sets `key` to, quotes taken off, whatever outranks it;
    /// `None` when the file doesn't set it, doesn't exist or can't be read, or there is no target.
    /// Settings › General's Locale shows it, since a write goes there even while shadowed.
    pub fn value(&self, key: ConfigKey) -> Option<String> {
        let text = std::fs::read_to_string(self.target.as_deref()?).ok()?;
        key_value(&text, key)
    }

    /// Every key the target file itself sets, each value read by the parser from that file alone,
    /// with nothing above it and no environment, as a restart with only that file would read it,
    /// from one read of the file. A key whose value the parser refuses is left out, the others
    /// kept. Empty when there is no target or no file yet; a file that can't be read or isn't INI
    /// is logged at `warn` and reads as empty, so every Settings field shows its default.
    pub fn stored_all(&self) -> Vec<(ConfigKey, ConfigValue)> {
        let Some(path) = self.target.as_deref() else {
            return Vec::new();
        };
        if !path.exists() {
            return Vec::new();
        }
        crate::Config::stored_in_file(path).unwrap_or_else(|error| {
            tracing::warn!(
                path = %path.display(),
                %error,
                "Could not read the configuration file; Settings shows the defaults"
            );
            Vec::new()
        })
    }

    /// Writes `value` under its key in its section of the target file, spelt as the parser reads
    /// it back, keeping the rest of the file as it was.
    ///
    /// # Errors
    /// Returns [`crate::Error::Validation`] when there is no target,
    /// [`crate::Error::InvalidLocale`] for a Locale that isn't a well-formed tag, which the parser
    /// would refuse at the next start, and [`crate::Error::Write`] when the file or its directory
    /// can't be read or written.
    pub fn set(&self, value: ConfigValue) -> crate::Result<()> {
        let path = self.target_file()?;
        let value = match value {
            ConfigValue::Locale(tag) => {
                ConfigValue::Locale(crate::general::parse_locale_tag(&tag)?)
            }
            other => other,
        };
        let escaped = escape(&crate::keys::spelt(&value));
        edit(path, |text| Some(set_key(text, value.key(), &escaped)))
    }

    /// Removes `key`'s line from its section of the target file, keeping every other byte, so the
    /// key falls back to the sources below: Settings › General's Locale **System**. A file that
    /// doesn't exist or doesn't set the key is left alone.
    ///
    /// # Errors
    /// As [`Self::set`].
    pub fn remove(&self, key: ConfigKey) -> crate::Result<()> {
        edit(self.target_file()?, |text| remove_key(text, key))
    }

    /// Puts `key`'s line back as [`Self::value`] read it before a change, or takes it out for
    /// `None`: Undo and Redo (#1244). The value is written as it was read, not spelt or checked as
    /// [`Self::set`] does, so one the parser refuses or no page lists survives the round trip.
    ///
    /// # Errors
    /// As [`Self::set`], less the Locale's check.
    pub fn restore(&self, key: ConfigKey, value: Option<&str>) -> crate::Result<()> {
        match value {
            Some(raw) => {
                let escaped = escape(raw);
                edit(self.target_file()?, |text| {
                    Some(set_key(text, key, &escaped))
                })
            }
            None => self.remove(key),
        }
    }

    /// The file a write goes to, or why there is none.
    fn target_file(&self) -> crate::Result<&Path> {
        self.target.as_deref().ok_or_else(|| {
            crate::Error::Validation("no user configuration file to write to".into())
        })
    }
}

/// Replaces `path`'s text with what `change` makes of it, creating the file and its directory as
/// needed; `change` returning `None` leaves the file untouched.
fn edit(path: &Path, change: impl FnOnce(&str) -> Option<String>) -> crate::Result<()> {
    let text = read_target(path)?;
    let Some(changed) = change(&text) else {
        return Ok(());
    };
    write_whole(path, &changed)
}

/// The target file's text, empty when it doesn't exist yet.
fn read_target(path: &Path) -> crate::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(crate::Error::Write {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// The mode a new configuration file is made with: the user's alone, as the ownership check
/// trusts it (ADR-0076).
#[cfg(unix)]
const NEW_FILE_MODE: u32 = 0o600;

/// Writes `text` over `path`: beside it, then renamed over it, so a failed write never leaves half
/// a file. A new file is made `0600` and a missing folder `0700`; an existing file keeps its mode,
/// whatever the umask, so a group-shared `0660` file stays shared (ADR-0076).
fn write_whole(path: &Path, text: &str) -> crate::Result<()> {
    use std::io::Write as _;
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| crate::Error::Write { path, source }
    };
    if let Some(dir) = path.parent() {
        create_folder(dir)?;
    }
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt as _;
        match std::fs::metadata(path) {
            Ok(metadata) => metadata.permissions().mode() & 0o7777,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => NEW_FILE_MODE,
            Err(source) => return Err(io(path)(source)),
        }
    };
    let partial = path.with_extension("conf.partial");
    match std::fs::remove_file(&partial) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(io(&partial)(error));
        }
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode);
    let mut file = options.open(&partial).map_err(io(&partial))?;
    // The umask may have taken bits off the mode asked for; the file keeps the one it had.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        file.set_permissions(std::fs::Permissions::from_mode(mode))
            .map_err(io(&partial))?;
    }
    file.write_all(text.as_bytes()).map_err(io(&partial))?;
    file.sync_all().map_err(io(&partial))?;
    std::fs::rename(&partial, path).map_err(io(path))
}

/// Makes `folder` `0700`, and its parents with the default mode, unless it is there already.
fn create_folder(folder: &Path) -> crate::Result<()> {
    let io = |source| crate::Error::Write {
        path: folder.to_path_buf(),
        source,
    };
    if folder.as_os_str().is_empty() || folder.exists() {
        return Ok(());
    }
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(io(error)),
        _ => Ok(()),
    }
}

/// The lines, counted from 0 in `split_inclusive('\n')`, of one device-held section (an
/// Assistant's or a Price Source's): its header, and the line after its last entry, so a trailing
/// blank or comment, which more likely heads the next section, stays.
pub(crate) struct Span {
    pub(crate) header: usize,
    pub(crate) end: usize,
}

/// Refuses a token hash that isn't 64 hex digits, before any file is read or written.
fn checked_hash(token_sha256: &str) -> crate::Result<()> {
    if crate::assistant_sections::token_hash(token_sha256) {
        Ok(())
    } else {
        Err(crate::Error::Validation(
            "an Assistant's token hash must be 64 hex digits".into(),
        ))
    }
}

fn assistant_span(text: &str, name: &str) -> Option<Span> {
    let key = name_key(name);
    let mut open: Option<Span> = None;
    let mut matched = false;
    for (at, line) in text.split_inclusive('\n').enumerate() {
        if header_name(line).is_some() {
            if matched {
                return open;
            }
            open = crate::assistant_sections::is_assistant_header(line).then_some(Span {
                header: at,
                end: at + 1,
            });
            continue;
        }
        let Some(span) = open.as_mut() else {
            continue;
        };
        if line_key(line).is_some() {
            span.end = at + 1;
            if let Some((key_text, value)) = line.trim().split_once('=')
                && key_text.trim() == "name"
                && name_key(crate::assistant_sections::unquoted(value)) == key
            {
                matched = true;
            }
        }
    }
    if matched { open } else { None }
}

/// `text` with a new Assistant section appended, after a blank line, under a header made from the
/// name: its slug, with a number added when another section already normalises the same.
fn add_section(text: &str, name: &str, token_sha256: &str, created: Date) -> String {
    let header = numbered_header(
        text,
        crate::assistant_sections::HEADER_PREFIX,
        &slug(name),
        |_| true,
    );
    // Quoted, so a name a hand edit could misread keeps its spaces; the reader takes one pair of
    // quotes off and nothing else.
    appended(
        text,
        &format!(
            "[{header}]\nname = \"{name}\"\ntoken_sha256 = {}\ncreated = {created}\n",
            token_sha256.to_ascii_lowercase()
        ),
    )
}

/// The first of `{prefix}{base}`, `{prefix}{base}-2`, … that no header in `text` already
/// normalises to and `allowed` takes, given in its normalised form.
pub(crate) fn numbered_header(
    text: &str,
    prefix: &str,
    base: &str,
    allowed: impl Fn(&str) -> bool,
) -> String {
    let taken: Vec<String> = text.lines().filter_map(header_name).collect();
    (1..)
        .map(|number| {
            if number == 1 {
                format!("{prefix}{base}")
            } else {
                format!("{prefix}{base}-{number}")
            }
        })
        .find(|header| {
            let normal = header.to_lowercase().replace('-', "_");
            !taken.contains(&normal) && allowed(&normal)
        })
        .unwrap_or_default()
}

/// `text` with `block` appended after a blank line, the last line given its newline first.
fn appended(text: &str, block: &str) -> String {
    let mut out = text.to_owned();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str(block);
    out
}

/// `text` without the section at `span`, every other byte kept: the blank line Add put before
/// the header goes with it.
fn without_span(text: &str, span: &Span) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let from = if span.header > 0 && lines[span.header - 1].trim().is_empty() {
        span.header - 1
    } else {
        span.header
    };
    let mut out = lines[..from].concat();
    out.push_str(&lines[span.end..].concat());
    out
}

/// `line` rewritten as `entry` (`key = value`), its indent and line ending kept.
fn rewritten(line: &str, entry: &str) -> String {
    let indent = &line[..line.len() - line.trim_start().len()];
    let ending = if line.ends_with('\n') { "\n" } else { "" };
    format!("{indent}{entry}{ending}")
}

/// A header label from a name: its ASCII letters and digits lower-cased, every other run made one
/// `-`, or `assistant` when nothing is left.
fn slug(name: &str) -> String {
    slug_or(name, "assistant")
}

/// [`slug`] with the label to use when nothing is left.
fn slug_or(name: &str, fallback: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        fallback.to_owned()
    } else {
        slug.to_owned()
    }
}

/// `text` with `key = value` in the key's section: every line setting the key rewritten in place,
/// else one line added after the section's last entry, else the section appended. Every other line
/// is kept as it was.
fn set_key(text: &str, key: ConfigKey, value: &str) -> String {
    let section = key.section();
    set_entry(
        text,
        crate::keys::normalised(section),
        section.header(),
        key.name(),
        value,
    )
}

/// [`set_key`] for `name` in the section normalised as `section`, headed `header` when appended.
fn set_entry(text: &str, section: &str, header: &str, name: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let entry = format!("{name} = {value}");

    let mut in_section = false;
    let mut found = false;
    // The index after the section's header or last entry, where a new key goes: not after a
    // trailing comment, which more likely heads the next section.
    let mut insert_at = None;
    for (index, line) in lines.iter_mut().enumerate() {
        if let Some(header) = header_name(line) {
            in_section = header == section;
            if in_section {
                insert_at = Some(index + 1);
            }
            continue;
        }
        if !in_section {
            continue;
        }
        let Some(key) = line_key(line) else {
            continue;
        };
        if key.eq_ignore_ascii_case(name) {
            let indent = &line[..line.len() - line.trim_start().len()];
            *line = format!("{indent}{entry}");
            found = true;
        }
        insert_at = Some(index + 1);
    }

    if !found {
        match insert_at {
            Some(index) => lines.insert(index, entry),
            None => {
                if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{header}]"));
                lines.push(entry);
            }
        }
    }

    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// `text` without the lines setting `key` in its section, every other byte kept, or `None` when
/// no line sets it.
fn remove_key(text: &str, key: ConfigKey) -> Option<String> {
    let mut removed = false;
    let mut out = String::with_capacity(text.len());
    for (line, sets) in marking_key(text.split_inclusive('\n'), key) {
        if sets {
            removed = true;
        } else {
            out.push_str(line);
        }
    }
    removed.then_some(out)
}

/// The value `text` sets `key` to in its section, the last line winning as the parser reads it,
/// with surrounding quotes taken off.
fn key_value(text: &str, key: ConfigKey) -> Option<String> {
    marking_key(text.lines(), key)
        .filter(|(_, sets)| *sets)
        .filter_map(|(line, _)| {
            let (_, raw) = line.split_once(['=', ':'])?;
            let raw = raw.trim();
            let unquoted = raw
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(raw);
            Some(unescape(unquoted))
        })
        .last()
}

/// `value` as the parser reads it back: the INI parser takes `\` as an escape, so a Windows
/// path's `C:\Users\me\new` would otherwise come back with a newline in it.
fn escape(value: &str) -> String {
    value.replace('\\', "\\\\")
}

/// `raw` with the parser's escapes undone, the way `rust-ini` reads them, so [`ConfigWriter::value`]
/// shows what the parser takes: `\0`, `\a`, `\b`, `\t`, `\r`, `\n`, `\xHHHH`, and any other
/// escaped character as itself.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            None => out.push('\\'),
            Some('0') => out.push('\0'),
            Some('a') => out.push('\x07'),
            Some('b') => out.push('\x08'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some('x') => {
                let code: String = chars.by_ref().take(4).collect();
                if let Some(decoded) = u32::from_str_radix(&code, 16).ok().and_then(char::from_u32)
                {
                    out.push(decoded);
                }
            }
            Some(other) => out.push(other),
        }
    }
    out
}

/// `key`'s own lines in an already-normalised `text`, under its section's header and nothing
/// else, so the parser can read the key when another key of the file fails it.
pub(crate) fn only_key(text: &str, key: ConfigKey) -> String {
    let mut out = format!("[{}]\n", crate::keys::normalised(key.section()));
    for (line, _) in marking_key(text.lines(), key).filter(|(_, sets)| *sets) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Each of `lines` with whether it sets `key` in `key`'s section: the one walk [`remove_key`],
/// [`key_value`] and [`only_key`] read the file's sections by.
fn marking_key<'t>(
    lines: impl Iterator<Item = &'t str>,
    key: ConfigKey,
) -> impl Iterator<Item = (&'t str, bool)> {
    let section = crate::keys::normalised(key.section());
    let mut in_section = false;
    lines.map(move |line| {
        if let Some(name) = header_name(line) {
            in_section = name == section;
            return (line, false);
        }
        let sets =
            in_section && line_key(line).is_some_and(|name| name.eq_ignore_ascii_case(key.name()));
        (line, sets)
    })
}

/// A header line's name as `normalise_ini` reads it, or `None` for any other line. Read for any
/// section, not only an Assistant's, so `assistant_sections` shares it from here.
pub(crate) fn header_name(line: &str) -> Option<String> {
    let inner = line.trim().strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.trim().to_lowercase().replace('-', "_"))
}

/// The key an entry line sets, or `None` for a comment, a blank or anything else.
pub(crate) fn line_key(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    if trimmed.starts_with(['#', ';']) {
        return None;
    }
    let (key, _) = trimmed.split_once(['=', ':'])?;
    let key = key.trim();
    (!key.is_empty()).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tempfile::TempDir;

    /// The value `writer`'s target file stores for `key`, from [`ConfigWriter::stored_all`].
    fn stored_value(writer: &ConfigWriter, key: ConfigKey) -> Option<ConfigValue> {
        writer
            .stored_all()
            .into_iter()
            .find_map(|(read, value)| (read == key).then_some(value))
    }

    const WRITTEN: &str = "\
# The person's own notes, kept.
[General]
toasts = false
  on_start = reopen

[Display]
date_style = iso
  terminal_colours = false

[Logs]
log = \"debug\"

; Another section, untouched.
[keybindings]
back = \"esc\"
";

    /// A key from each section, with a value it takes.
    const ONE_PER_SECTION: [(ConfigKey, &str); 3] = [
        (ConfigKey::Locale, "en-GB"),
        (ConfigKey::HintBar, "false"),
        (ConfigKey::LogFilePath, "/tmp/ledger.log"),
    ];

    #[test]
    fn an_existing_key_is_rewritten_in_place_in_each_section_and_nothing_else_changes() {
        assert_eq!(
            set_key(WRITTEN, ConfigKey::OnStart, "none"),
            WRITTEN.replace("  on_start = reopen", "  on_start = none")
        );
        assert_eq!(
            set_key(WRITTEN, ConfigKey::TerminalColours, "true"),
            WRITTEN.replace("  terminal_colours = false", "  terminal_colours = true")
        );
        assert_eq!(
            set_key(WRITTEN, ConfigKey::Log, "warn"),
            WRITTEN.replace("log = \"debug\"", "log = warn")
        );
    }

    #[test]
    fn a_new_key_joins_the_end_of_its_own_section() {
        let [(general, g), (display, d), (logs, l)] = ONE_PER_SECTION;
        assert_eq!(
            set_key(WRITTEN, general, g),
            WRITTEN.replace(
                "  on_start = reopen\n",
                "  on_start = reopen\nlocale = en-GB\n"
            )
        );
        assert_eq!(
            set_key(WRITTEN, display, d),
            WRITTEN.replace(
                "  terminal_colours = false\n",
                "  terminal_colours = false\nhint_bar = false\n"
            )
        );
        assert_eq!(
            set_key(WRITTEN, logs, l),
            WRITTEN.replace(
                "log = \"debug\"\n",
                "log = \"debug\"\nlog_file_path = /tmp/ledger.log\n"
            )
        );
    }

    #[test]
    fn a_missing_section_is_appended_under_its_header_keeping_the_rest() {
        let text = "# notes\n[keybindings]\nback = \"esc\"";
        for (key, value) in ONE_PER_SECTION {
            let header = key.section().header();
            assert_eq!(
                set_key(text, key, value),
                format!("{text}\n\n[{header}]\n{} = {value}\n", key.name()),
                "{header}"
            );
            assert_eq!(
                set_key("", key, value),
                format!("[{header}]\n{} = {value}\n", key.name())
            );
        }
    }

    #[test]
    fn any_spelling_of_a_section_header_counts() {
        assert_eq!(
            set_key("[general]\n", ConfigKey::Data, "/tmp"),
            "[general]\ndata = /tmp\n"
        );
        assert_eq!(
            set_key("[DISPLAY]\n", ConfigKey::HintBar, "true"),
            "[DISPLAY]\nhint_bar = true\n"
        );
    }

    #[test]
    fn a_commented_out_key_or_one_in_another_section_is_left_alone() {
        let text = "[Display]\n# hint_bar = true\n[Personal-Ledger]\nhint_bar = true\n";
        assert_eq!(
            set_key(text, ConfigKey::HintBar, "false"),
            "[Display]\nhint_bar = false\n# hint_bar = true\n[Personal-Ledger]\nhint_bar = true\n"
        );
    }

    #[test]
    fn a_missing_file_is_created_with_its_directory_and_read_back() {
        let dir = TempDir::new().unwrap();
        let path = dir
            .path()
            .join("personal-ledger")
            .join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        writer.set(ConfigValue::HintBar(false)).unwrap();
        writer.set(ConfigValue::Toasts(false)).unwrap();
        writer
            .set(ConfigValue::StatusGlyphs(
                crate::StatusGlyphs::AsciiFallback,
            ))
            .unwrap();
        writer
            .set(ConfigValue::Log(lib_tracing::Levels::WARN))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Display]\nhint_bar = false\nstatus_glyphs = ascii\n\n\
             [General]\ntoasts = false\n\n[Logs]\nlog = warn\n"
        );
        assert!(!path.with_extension("conf.partial").exists());

        let config =
            crate::Config::parse_with_detector(Some(&path), Some(HashMap::new()), || None).unwrap();
        assert!(!config.display_config().hint_bar());
        assert_eq!(
            config.display_config().status_glyphs(),
            crate::StatusGlyphs::AsciiFallback
        );
        assert!(!config.general_config().toasts());
        assert_eq!(config.logs_config().log(), lib_tracing::Levels::WARN);
    }

    /// Every value each key Settings writes can take, open-ended ones by example: a Windows path
    /// among the folders, and every built-in Colour Theme.
    fn every_value() -> Vec<ConfigValue> {
        use lib_colour_theme::{ColourAppearance, ColourTheme};
        use lib_core::StartView;
        let mut values = Vec::new();
        for on in [true, false] {
            values.extend([
                ConfigValue::Toasts(on),
                ConfigValue::StartSidebarMinimised(on),
                ConfigValue::HintBar(on),
                ConfigValue::TerminalColours(on),
                ConfigValue::AiAssistantsEnabled(on),
            ]);
        }
        values.extend([1024, 7421, 65535].map(ConfigValue::AiAssistantsPort));
        values.extend(crate::ON_STARTS.map(ConfigValue::OnStart));
        values.extend(
            [
                StartView::Dashboard,
                StartView::Last,
                StartView::Settings,
                StartView::Noun("units".into()),
            ]
            .map(ConfigValue::StartView),
        );
        values.extend(["en-GB", "en-US", "en-AU"].map(|tag| ConfigValue::Locale(tag.into())));
        for folder in [
            "/tmp/ledgers",
            r"C:\Users\me\new",
            "/tmp/with space/ledgers",
        ] {
            values.push(ConfigValue::Data(folder.into()));
            values.push(ConfigValue::LogFilePath(folder.into()));
        }
        values.extend(
            ColourTheme::built_in()
                .iter()
                .map(|theme| ConfigValue::ColourTheme(theme.id.into())),
        );
        values.extend(
            [
                ColourAppearance::Light,
                ColourAppearance::Dark,
                ColourAppearance::System,
            ]
            .map(ConfigValue::ColourAppearance),
        );
        values.extend(crate::DATE_STYLES.map(ConfigValue::DateStyle));
        values.extend(crate::RowDensity::ALL.map(ConfigValue::RowDensity));
        values.extend(crate::StatusGlyphs::ALL.map(ConfigValue::StatusGlyphs));
        values.extend(
            [
                lib_tracing::Levels::OFF,
                lib_tracing::Levels::ERROR,
                lib_tracing::Levels::WARN,
                lib_tracing::Levels::INFO,
                lib_tracing::Levels::DEBUG,
                lib_tracing::Levels::TRACE,
            ]
            .map(ConfigValue::Log),
        );
        values
    }

    #[test]
    fn every_value_of_every_key_is_written_and_read_back_by_the_parser() {
        let values = every_value();
        for key in ConfigKey::ALL {
            assert!(
                values.iter().any(|value| value.key() == key),
                "{key:?} has no value in the round trip"
            );
        }
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        for value in values {
            writer.set(value.clone()).unwrap();
            let config =
                crate::Config::parse_with_detector(Some(&path), Some(HashMap::new()), || None)
                    .unwrap();
            assert_eq!(
                crate::keys::read_value(value.key(), &config),
                Some(value.clone()),
                "read back through the parser"
            );
            assert_eq!(
                stored_value(&writer, value.key()),
                Some(value),
                "read back as stored"
            );
        }
    }

    #[test]
    fn a_locale_the_parser_would_refuse_is_not_written_and_a_tag_is_written_canonically() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        assert!(matches!(
            writer.set(ConfigValue::Locale("not a tag!".into())),
            Err(crate::Error::InvalidLocale { .. })
        ));
        assert!(!path.exists());
        writer.set(ConfigValue::Locale("en-gb".into())).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[General]\nlocale = en-GB\n"
        );
    }

    #[test]
    fn stored_reads_only_the_key_s_own_section_of_the_target() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        assert_eq!(
            stored_value(&writer, ConfigKey::Toasts),
            None,
            "no file yet"
        );
        std::fs::write(
            &path,
            "[Display]\ntoasts = false\n[General]\non_start = none\n",
        )
        .unwrap();
        assert_eq!(stored_value(&writer, ConfigKey::Toasts), None);
        assert_eq!(
            stored_value(&writer, ConfigKey::OnStart),
            Some(ConfigValue::OnStart(lib_core::OnStart::NoLedger))
        );
    }

    #[test]
    fn a_target_that_cannot_be_read_as_a_file_stores_nothing() {
        let dir = TempDir::new().unwrap();
        let writer = ConfigWriter::new(Some(dir.path().to_path_buf()), Overrides::default());
        assert!(dir.path().is_dir());
        assert_eq!(writer.stored_all(), []);
        assert_eq!(stored_value(&writer, ConfigKey::Toasts), None);
    }

    #[test]
    fn a_key_the_parser_refuses_costs_only_its_own_stored_value() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        std::fs::write(
            &path,
            "[General]\nlocale = en-GB\ndata = /ledgers\n[Logs]\nlog = verbose\n",
        )
        .unwrap();

        assert_eq!(
            writer.stored_all(),
            [
                (ConfigKey::Locale, ConfigValue::Locale("en-GB".into())),
                (ConfigKey::Data, ConfigValue::Data("/ledgers".into())),
            ]
        );
        assert_eq!(stored_value(&writer, ConfigKey::Log), None);
    }

    #[test]
    fn a_windows_data_folder_survives_the_parser_and_reads_back() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        let folder = r"C:\Users\me\new";
        writer.set(ConfigValue::Data(folder.into())).unwrap();

        let config =
            crate::Config::parse_with_detector(Some(&path), Some(HashMap::new()), || None).unwrap();
        assert_eq!(config.general_config().data(), Path::new(folder));
        assert_eq!(writer.value(ConfigKey::Data).as_deref(), Some(folder));
    }

    #[test]
    fn value_undoes_the_parser_s_escapes_as_the_parser_does() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        std::fs::write(&path, "[General]\ndata = C:\\Users\\x0041\\\\b\n").unwrap();
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        let config =
            crate::Config::parse_with_detector(Some(&path), Some(HashMap::new()), || None).unwrap();
        let parsed = config.general_config().data().display().to_string();
        assert_eq!(writer.value(ConfigKey::Data), Some(parsed));
    }

    #[test]
    fn removing_the_locale_deletes_its_line_and_leaves_every_other_byte() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let before = "# notes\r\n[General]\r\ntoasts = false\r\n  locale = en-GB\r\n\
                      # locale = en-AU\r\non_start = none\r\n\r\n[Other]\r\nlocale = fr\r\n";
        std::fs::write(&path, before).unwrap();
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        writer.remove(ConfigKey::Locale).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before.replace("  locale = en-GB\r\n", "")
        );

        // Once gone, removing it again, or from a file with no newline at the end, changes nothing.
        let after = std::fs::read_to_string(&path).unwrap();
        writer.remove(ConfigKey::Locale).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
        std::fs::write(&path, "[General]\ntoasts = false\nlocale = en-GB").unwrap();
        writer.remove(ConfigKey::Locale).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[General]\ntoasts = false\n"
        );
    }

    #[test]
    fn value_reads_the_key_from_its_own_section_of_the_target_only() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        assert_eq!(writer.value(ConfigKey::Locale), None, "no file yet");

        std::fs::write(
            &path,
            "[Other]\nlocale = fr\n[General]\n# locale = en-AU\n  locale = \"en-GB\"\n",
        )
        .unwrap();
        assert_eq!(writer.value(ConfigKey::Locale).as_deref(), Some("en-GB"));
        assert_eq!(writer.value(ConfigKey::Toasts), None);
        assert_eq!(ConfigWriter::default().value(ConfigKey::Locale), None);
    }

    #[test]
    fn removing_from_a_missing_file_creates_nothing_and_with_no_target_is_refused() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        ConfigWriter::new(Some(path.clone()), Overrides::default())
            .remove(ConfigKey::Locale)
            .unwrap();
        assert!(!path.exists());
        assert!(matches!(
            ConfigWriter::default().remove(ConfigKey::Locale),
            Err(crate::Error::Validation(_))
        ));
    }

    #[test]
    fn an_existing_file_keeps_its_comments_and_other_sections() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        std::fs::write(&path, WRITTEN).unwrap();
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        writer.set(ConfigValue::TerminalColours(true)).unwrap();
        writer
            .set(ConfigValue::StartView(lib_core::StartView::Last))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            WRITTEN
                .replace("  terminal_colours = false", "  terminal_colours = true")
                .replace(
                    "  on_start = reopen\n",
                    "  on_start = reopen\nstart_view = last\n"
                )
        );
    }

    #[test]
    fn restore_puts_a_value_the_parser_refuses_back_byte_for_byte() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let before = "# mine\n[General]\n  start_view = cash\ntoasts = false\n";
        std::fs::write(&path, before).unwrap();
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        let raw = writer.value(ConfigKey::StartView);

        writer
            .set(ConfigValue::StartView(lib_core::StartView::Dashboard))
            .unwrap();
        writer
            .restore(ConfigKey::StartView, raw.as_deref())
            .unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn restore_of_none_takes_the_key_out_and_of_a_value_adds_it_back() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        writer.set(ConfigValue::Toasts(false)).unwrap();

        writer.restore(ConfigKey::Toasts, None).unwrap();
        assert_eq!(writer.value(ConfigKey::Toasts), None);

        writer.restore(ConfigKey::Toasts, Some("false")).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[General]\ntoasts = false\n"
        );
    }

    #[test]
    fn restore_keeps_a_windows_folder_as_the_parser_reads_it() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), Overrides::default());
        let folder = r"C:\Users\me\new";

        writer.restore(ConfigKey::Data, Some(folder)).unwrap();

        assert_eq!(writer.value(ConfigKey::Data).as_deref(), Some(folder));
    }

    #[test]
    fn with_no_target_a_restore_is_refused() {
        assert!(matches!(
            ConfigWriter::default().restore(ConfigKey::Toasts, Some("true")),
            Err(crate::Error::Validation(_))
        ));
    }

    #[test]
    fn with_no_target_a_write_is_refused() {
        assert!(matches!(
            ConfigWriter::default().set(ConfigValue::HintBar(true)),
            Err(crate::Error::Validation(_))
        ));
    }

    mod price_sources {
        use super::*;
        use crate::price_source_sections::{
            ConfBuiltIn, ConfCustomSource, ConfHistory, ConfHistoryShape, ConfKeyField,
            ConfKeyPlacement, ConfSourceKind, ConfUpdates,
        };

        const MINE: &str = "# my notes\n[General]\ntoasts = false\n\n# the server\n[AI-Assistants]\nenabled = true\n";

        fn writer() -> (TempDir, PathBuf, ConfigWriter) {
            let home = TempDir::new().unwrap();
            let path = home.path().join("pl").join("personal-ledger.conf");
            let writer =
                ConfigWriter::with_layer_files(Some(path.clone()), vec![(path.clone(), true)]);
            (home, path, writer)
        }

        fn hand_written(path: &Path, text: &str) {
            let folder = path.parent().unwrap();
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(path, text).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }
        }

        fn built_in(name: &str) -> ConfPriceSource {
            ConfPriceSource {
                name: name.into(),
                updates: ConfUpdates::Hourly,
                kind: ConfSourceKind::BuiltIn(ConfBuiltIn::YahooFinance),
                api_key: None,
                source: None,
            }
        }

        fn custom(name: &str) -> ConfPriceSource {
            ConfPriceSource {
                name: name.into(),
                updates: ConfUpdates::Daily,
                kind: ConfSourceKind::Custom {
                    note: None,
                    request: Some(Box::new(ConfCustomSource {
                        address: "https://example.com".into(),
                        request: "/p?s={symbol}".into(),
                        price_path: "/price".into(),
                        key_field: Some(ConfKeyField {
                            placement: ConfKeyPlacement::Param,
                            name: "apikey".into(),
                        }),
                        headers: vec!["A: 1".into(), "B: 2".into()],
                        history: Some(ConfHistory {
                            request: "/h".into(),
                            series_path: "/s".into(),
                            date_path: "/d".into(),
                            price_path: "/p".into(),
                            shape: ConfHistoryShape::Points,
                        }),
                    })),
                },
                api_key: Some("secret".to_owned().into()),
                source: None,
            }
        }

        fn text(path: &Path) -> String {
            std::fs::read_to_string(path).unwrap()
        }

        #[test]
        fn a_header_without_a_colon_is_refused_and_the_file_keeps_its_bytes() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);
            let mut source = custom("My Feed");
            if let ConfSourceKind::Custom {
                request: Some(endpoint),
                ..
            } = &mut source.kind
            {
                endpoint.headers = vec!["X-Token".into()];
            }

            assert!(matches!(
                writer.add_price_source(&source),
                Err(crate::Error::Validation(_))
            ));
            assert_eq!(text(&path), MINE);
        }

        #[test]
        fn add_appends_sections_keeping_every_other_byte_and_reads_back() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);

            writer.add_price_source(&built_in("Yahoo")).unwrap();
            writer.add_price_source(&custom(" My Feed ")).unwrap();

            let written = text(&path);
            assert!(written.starts_with(MINE));
            assert!(written.contains("\n[Price-Source-yahoo-finance]\nname = \"Yahoo\"\nupdates = hourly\n\n[Price-Source-my-feed]\n"));
            assert!(written.contains("headers = \"A: 1\\nB: 2\"\n"));
            let read = writer.price_sources();
            assert_eq!(read.refused, Vec::new());
            assert_eq!(read.sources.len(), 2);
            let mut expected = custom("My Feed");
            expected.source = None;
            assert_eq!(read.sources[1], expected);
            let parsed = crate::ledger::parsed_for_test(&written, &[]);
            assert!(
                parsed.ai_assistants_config().enabled(),
                "the rest still parses"
            );
        }

        #[test]
        fn a_request_less_custom_source_with_a_note_round_trips() {
            let (_home, path, writer) = writer();
            let mut house = custom("House");
            house.api_key = None;
            house.kind = ConfSourceKind::Custom {
                note: Some("https://valuer.example/house".into()),
                request: None,
            };

            writer.add_price_source(&house).unwrap();

            assert_eq!(
                text(&path),
                "[Price-Source-house]\nname = \"House\"\nupdates = daily\nnote = \"https://valuer.example/house\"\n"
            );
            assert_eq!(writer.price_sources().sources, vec![house]);
        }

        #[test]
        fn a_keyed_history_at_the_answers_root_reads_back_with_its_blank_paths() {
            let (_home, _path, writer) = writer();
            let mut keyed = custom("Rates");
            if let ConfSourceKind::Custom {
                request: Some(custom),
                ..
            } = &mut keyed.kind
            {
                custom.history = Some(ConfHistory {
                    request: "/h".into(),
                    series_path: String::new(),
                    date_path: String::new(),
                    price_path: "/{quote}".into(),
                    shape: ConfHistoryShape::Keyed,
                });
            }

            writer.add_price_source(&keyed).unwrap();

            assert_eq!(writer.price_sources().sources, vec![keyed]);
        }

        #[test]
        fn a_source_already_in_the_file_is_refused_by_identity() {
            let (_home, path, writer) = writer();
            writer.add_price_source(&custom("My Feed")).unwrap();
            writer.add_price_source(&built_in("Yahoo")).unwrap();
            let before = text(&path);

            assert!(matches!(
                writer.add_price_source(&custom(" my feed")),
                Err(crate::Error::PriceSourceInUse)
            ));
            assert!(matches!(
                writer.add_price_source(&built_in("Renamed")),
                Err(crate::Error::PriceSourceInUse)
            ));
            assert_eq!(text(&path), before);
        }

        #[test]
        fn a_custom_slug_never_takes_a_built_ins_or_a_taken_header() {
            let (_home, path, writer) = writer();
            writer.add_price_source(&custom("Frankfurter")).unwrap();
            writer.add_price_source(&custom("Manual")).unwrap();
            writer.add_price_source(&custom("my feed")).unwrap();
            writer.add_price_source(&custom("My-Feed!")).unwrap();

            let written = text(&path);
            let headers: Vec<&str> = written.lines().filter(|l| l.starts_with('[')).collect();
            assert_eq!(
                headers,
                [
                    "[Price-Source-frankfurter-2]",
                    "[Price-Source-manual]",
                    "[Price-Source-my-feed]",
                    "[Price-Source-my-feed-2]"
                ]
            );
            assert_eq!(writer.price_sources().sources.len(), 4);
        }

        #[test]
        fn replace_swaps_the_whole_section_in_place_and_remove_drops_only_it() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);
            writer.add_price_source(&custom("My Feed")).unwrap();
            writer.add_price_source(&built_in("Yahoo")).unwrap();
            let both = text(&path);

            let mut changed = custom("my feed");
            changed.updates = ConfUpdates::ManualOnly;
            changed.api_key = None;
            writer.replace_price_source(&changed).unwrap();
            let replaced = text(&path);
            assert!(replaced.starts_with(MINE));
            assert!(
                replaced.ends_with(
                    "[Price-Source-yahoo-finance]\nname = \"Yahoo\"\nupdates = hourly\n"
                )
            );
            assert!(replaced.contains("updates = manual_only"));
            assert!(!replaced.contains("secret"));
            assert_eq!(writer.price_sources().sources[0].name, "my feed");

            writer
                .remove_price_source(&ConfSourceId::Custom("MY FEED".into()))
                .unwrap();
            writer
                .remove_price_source(&ConfSourceId::BuiltIn(ConfBuiltIn::YahooFinance))
                .unwrap();
            assert_eq!(text(&path), MINE);
            assert_ne!(both, MINE);

            assert!(matches!(
                writer.remove_price_source(&ConfSourceId::Custom("x".into())),
                Err(crate::Error::NoSuchPriceSource)
            ));
            assert!(matches!(
                writer.replace_price_source(&built_in("Y")),
                Err(crate::Error::NoSuchPriceSource)
            ));
        }

        #[test]
        fn a_hand_written_section_keeps_its_comments_when_another_is_removed() {
            let (_home, path, writer) = writer();
            let hand = "[price-source-mine]\n# by hand\nname = Mine\nupdates = daily\naddress = a\nrequest = r\nprice_path = p\n# heads the next\n[Price-Source-coingecko]\nname = \"G\"\nupdates = daily\n[General]\ntoasts = true\n";
            hand_written(&path, hand);

            writer
                .remove_price_source(&ConfSourceId::BuiltIn(ConfBuiltIn::CoinGecko))
                .unwrap();

            assert_eq!(
                text(&path),
                "[price-source-mine]\n# by hand\nname = Mine\nupdates = daily\naddress = a\nrequest = r\nprice_path = p\n# heads the next\n[General]\ntoasts = true\n"
            );
        }

        #[test]
        fn a_key_is_set_in_place_added_or_removed_keeping_every_other_byte() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);
            writer.add_price_source(&built_in("Yahoo")).unwrap();
            writer.add_price_source(&custom("My Feed")).unwrap();
            let id = ConfSourceId::BuiltIn(ConfBuiltIn::YahooFinance);
            let before = text(&path);

            writer
                .set_price_source_key(&id, &"k1".to_owned().into())
                .unwrap();
            let added = text(&path);
            assert_eq!(
                added,
                before.replacen(
                    "updates = hourly\n",
                    "updates = hourly\napi_key = \"k1\"\n",
                    1
                )
            );
            assert_eq!(
                writer.price_sources().sources[0]
                    .api_key
                    .as_ref()
                    .unwrap()
                    .expose_secret(),
                "k1"
            );

            writer
                .set_price_source_key(&id, &"k2".to_owned().into())
                .unwrap();
            assert_eq!(text(&path), added.replacen("k1", "k2", 1));

            writer.remove_price_source_key(&id).unwrap();
            assert_eq!(text(&path), before);
            writer.remove_price_source_key(&id).unwrap();
            assert_eq!(text(&path), before, "no key, nothing to remove");

            // The last section of a file with no final newline.
            std::fs::write(
                &path,
                "[Price-Source-frankfurter]\nname = F\nupdates = daily",
            )
            .unwrap();
            let id = ConfSourceId::BuiltIn(ConfBuiltIn::Frankfurter);
            writer
                .set_price_source_key(&id, &"k".to_owned().into())
                .unwrap();
            assert_eq!(
                text(&path),
                "[Price-Source-frankfurter]\nname = F\nupdates = daily\napi_key = \"k\"\n"
            );

            assert!(matches!(
                writer.set_price_source_key(
                    &ConfSourceId::Custom("none".into()),
                    &"k".to_owned().into()
                ),
                Err(crate::Error::NoSuchPriceSource)
            ));
            assert!(matches!(
                writer.set_price_source_key(&id, &"a\nb".to_owned().into()),
                Err(crate::Error::Validation(_))
            ));
        }

        #[test]
        fn a_value_the_file_cant_hold_is_refused_writing_nothing() {
            let (_home, path, writer) = writer();
            assert!(matches!(
                writer.add_price_source(&custom("two\nlines")),
                Err(crate::Error::Validation(_))
            ));
            let mut bad = custom("x");
            if let ConfSourceKind::Custom {
                request: Some(c), ..
            } = &mut bad.kind
            {
                c.address = " ".into();
            }
            assert!(matches!(
                writer.add_price_source(&bad),
                Err(crate::Error::Validation(_))
            ));
            assert!(!path.exists());
        }
    }

    mod assistants {
        use super::*;

        const HASH_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        const HASH_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

        fn day() -> Date {
            "2026-12-07".parse().expect("an ISO date in a test")
        }

        /// A writer to `personal-ledger.conf` in a folder under a temporary home, not yet made.
        fn writer() -> (TempDir, PathBuf, ConfigWriter) {
            let home = TempDir::new().unwrap();
            let path = home
                .path()
                .join("personal-ledger")
                .join("personal-ledger.conf");
            let writer =
                ConfigWriter::with_layer_files(Some(path.clone()), vec![(path.clone(), true)]);
            (home, path, writer)
        }

        /// `text` written by hand, its folder and file restricted as the ownership check wants.
        fn hand_written(path: &Path, text: &str) {
            let folder = path.parent().unwrap();
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(path, text).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }
        }

        const MINE: &str = "# my notes\n[General]\ntoasts = false\n\n# the server\n[AI-Assistants]\nenabled = true\n";

        #[test]
        fn add_appends_a_section_keeping_every_other_byte_and_reads_back() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);

            writer
                .add_assistant(" Claude Code ", HASH_A, day())
                .unwrap();

            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                text,
                format!(
                    "{MINE}\n[AI-Assistant-claude-code]\nname = \"Claude Code\"\ntoken_sha256 = {HASH_A}\ncreated = 2026-12-07\n"
                )
            );
            let read = writer.assistants();
            assert_eq!(read.refused, Vec::new());
            assert_eq!(read.assistants.len(), 1);
            assert_eq!(read.assistants[0].name, "Claude Code");
            assert_eq!(read.assistants[0].source, None);
            let parsed = crate::ledger::parsed_for_test(&text, &[]);
            assert!(
                parsed.ai_assistants_config().enabled(),
                "the rest still parses"
            );
        }

        #[test]
        fn a_name_already_in_the_file_is_refused_trimmed_and_case_folded() {
            let (_home, path, writer) = writer();
            writer.add_assistant("Claude Code", HASH_A, day()).unwrap();
            let before = std::fs::read_to_string(&path).unwrap();

            assert!(matches!(
                writer.add_assistant(" claude code", HASH_B, day()),
                Err(crate::Error::AssistantNameInUse)
            ));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        }

        #[test]
        fn a_slug_clash_is_numbered() {
            let (_home, path, writer) = writer();
            writer.add_assistant("Claude Code", HASH_A, day()).unwrap();
            writer
                .add_assistant("Claude: code!", HASH_B, day())
                .unwrap();
            writer.add_assistant("claude_code", HASH_B, day()).unwrap();

            let text = std::fs::read_to_string(&path).unwrap();
            let headers: Vec<&str> = text.lines().filter(|line| line.starts_with('[')).collect();
            assert_eq!(
                headers,
                [
                    "[AI-Assistant-claude-code]",
                    "[AI-Assistant-claude-code-2]",
                    "[AI-Assistant-claude-code-3]"
                ]
            );
            assert_eq!(writer.assistants().assistants.len(), 3);
        }

        #[test]
        fn replace_changes_only_the_token_line_and_remove_only_the_section() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);
            writer.add_assistant("Claude Code", HASH_A, day()).unwrap();
            writer.add_assistant("Desk", HASH_A, day()).unwrap();
            let both = std::fs::read_to_string(&path).unwrap();

            writer
                .replace_assistant_token("CLAUDE CODE", HASH_B)
                .unwrap();
            let replaced = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                replaced,
                both.replacen(
                    &format!("token_sha256 = {HASH_A}"),
                    &format!("token_sha256 = {HASH_B}"),
                    1
                )
            );

            writer.remove_assistant("claude code").unwrap();
            writer.remove_assistant("Desk").unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), MINE);

            assert!(matches!(
                writer.remove_assistant("Desk"),
                Err(crate::Error::NoSuchAssistant)
            ));
            assert!(matches!(
                writer.replace_assistant_token("Desk", HASH_A),
                Err(crate::Error::NoSuchAssistant)
            ));
        }

        #[test]
        fn log_access_is_added_then_rewritten_in_its_section_alone_and_reads_back() {
            let (_home, path, writer) = writer();
            hand_written(&path, MINE);
            writer.add_assistant("Claude Code", HASH_A, day()).unwrap();
            writer.add_assistant("Desk", HASH_A, day()).unwrap();
            let both = std::fs::read_to_string(&path).unwrap();
            assert!(
                !writer.assistants().assistants[0].log_access,
                "off when missing"
            );

            writer
                .set_assistant_log_access("claude code", true)
                .unwrap();
            let on = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                on,
                both.replacen(
                    "created = 2026-12-07\n",
                    "created = 2026-12-07\nlog_access = true\n",
                    1
                )
            );
            let read = writer.assistants().assistants;
            assert_eq!(
                read.iter()
                    .map(|kept| (kept.name.as_str(), kept.log_access))
                    .collect::<Vec<_>>(),
                [("Claude Code", true), ("Desk", false)]
            );

            writer
                .set_assistant_log_access("Claude Code", false)
                .unwrap();
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                on.replacen("log_access = true", "log_access = false", 1)
            );
            assert!(!writer.assistants().assistants[0].log_access);
            assert!(matches!(
                writer.set_assistant_log_access("Nobody", true),
                Err(crate::Error::NoSuchAssistant)
            ));
        }

        #[test]
        fn a_hand_written_section_keeps_its_comments_when_another_is_removed() {
            let (_home, path, writer) = writer();
            let text = format!(
                "[ai-assistant-mine]\n# by hand\nname = Mine\ntoken_sha256 = {HASH_A}\ncreated = 2026-12-01\n# heads the next\n[AI-Assistant-desk]\nname = \"Desk\"\ntoken_sha256 = {HASH_A}\ncreated = 2026-12-01\n[General]\ntoasts = true\n"
            );
            hand_written(&path, &text);

            writer.remove_assistant("desk").unwrap();

            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!(
                    "[ai-assistant-mine]\n# by hand\nname = Mine\ntoken_sha256 = {HASH_A}\ncreated = 2026-12-01\n# heads the next\n[General]\ntoasts = true\n"
                )
            );
        }

        #[test]
        fn a_name_or_hash_the_file_cant_hold_is_refused() {
            let (_home, path, writer) = writer();
            for (name, hash) in [("two\nlines", HASH_A), ("  ", HASH_A), ("a", "abc")] {
                assert!(matches!(
                    writer.add_assistant(name, hash, day()),
                    Err(crate::Error::Validation(_))
                ));
            }
            assert!(!path.exists());
        }

        #[cfg(unix)]
        mod modes {
            use std::os::unix::fs::PermissionsExt as _;

            use super::*;

            fn mode(path: &Path) -> u32 {
                std::fs::metadata(path).unwrap().permissions().mode() & 0o777
            }

            #[test]
            fn a_new_file_is_0600_in_a_new_0700_folder() {
                let (_home, path, writer) = writer();
                writer.add_assistant("a", HASH_A, day()).unwrap();
                assert_eq!(mode(&path), 0o600);
                assert_eq!(mode(path.parent().unwrap()), 0o700);

                let (_home, path, writer) = writer_for_a_setting();
                writer.set(ConfigValue::HintBar(true)).unwrap();
                assert_eq!(mode(&path), 0o600, "every write, not only an Assistant's");
                assert_eq!(mode(path.parent().unwrap()), 0o700);
            }

            fn writer_for_a_setting() -> (TempDir, PathBuf, ConfigWriter) {
                writer()
            }

            #[test]
            fn an_existing_0660_file_stays_0660_after_any_write() {
                let (_home, path, writer) = writer();
                writer.add_assistant("a", HASH_A, day()).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660)).unwrap();

                writer.add_assistant("b", HASH_A, day()).unwrap();
                assert_eq!(mode(&path), 0o660, "add");
                writer.replace_assistant_token("a", HASH_B).unwrap();
                assert_eq!(mode(&path), 0o660, "replace");
                writer.remove_assistant("b").unwrap();
                assert_eq!(mode(&path), 0o660, "remove");
                writer.set(ConfigValue::HintBar(true)).unwrap();
                assert_eq!(mode(&path), 0o660, "a setting");
                assert_eq!(
                    writer.assistants().assistants.len(),
                    1,
                    "0660 passes the check"
                );
            }
        }
    }
}
