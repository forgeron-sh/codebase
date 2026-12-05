//! The configuration of the classes: `$CODEBASE_HOME/config.toml`.
//!
//! The crate depends on `std` only, so the file is read by a small reader of the forms this
//! version needs: `[resources.class.<name>]` tables holding `max_concurrent = <integer>`, and a
//! `[cache]` table holding `enabled = <bool>` and `max_size = "<size>"`, with comments and
//! blank lines. Anything else, valid TOML or not, is an error with its line: a form that is not
//! read is never guessed.

use std::collections::BTreeMap;
use std::path::Path;

use crate::class::{ClassName, InvalidClass};
use crate::codes;
use crate::error::{BrokerError, Detail};

/// The file of the configuration, in the home of Codebase.
pub const CONFIG_FILE: &str = "config.toml";

/// The slots of a class the configuration does not name.
pub const DEFAULT_MAX: u32 = 1;

/// The one key of a class table.
const MAX_KEY: &str = "max_concurrent";

const WHY: &str = "the configuration of the classes is read from `$CODEBASE_HOME/config.toml` before any task starts, and a value that is not understood is never guessed";

const ONLY_CLASSES: &str = "write only `[resources.class.<name>]` tables, each with `max_concurrent = <integer>`, a `[cache]` table with `enabled` and `max_size`, and a `[remote]` table with `endpoint`";

/// The keys of the `[cache]` table.
const ENABLED_KEY: &str = "enabled";
const MAX_SIZE_KEY: &str = "max_size";

/// The units of a size, in bytes: the decimal ones and the binary ones.
const UNITS: &[(&str, u64)] = &[
    ("B", 1),
    ("KB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
    ("TB", 1_000_000_000_000),
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("TiB", 1 << 40),
];

/// Who may write to the remote cache from this machine (`[remote] write`, DEC-0027).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteWrite {
    /// Only a run on one of `trusted_refs` writes (the default).
    Trusted,
    /// Never: this machine reads only.
    Never,
}

/// The `[remote]` table (MIS-0070): where the remote cache is and who writes to it. It is the
/// machine's: a repository cannot name a server. The secret of the server is never in the
/// file: `authorization_env` names the environment variable that holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteConfig {
    /// `grpc://host:port` or `grpcs://host:port`.
    pub endpoint: String,
    /// The REAPI instance name, empty for none.
    pub instance: String,
    /// The name of the variable holding the value of the `authorization` header.
    pub authorization_env: Option<String>,
    pub write: RemoteWrite,
    /// The full names of the refs a write is allowed from.
    pub trusted_refs: Vec<String>,
}

/// The default of `trusted_refs`.
pub const DEFAULT_TRUSTED_REF: &str = "refs/heads/main";

/// The `max_concurrent` of each class the configuration names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    classes: BTreeMap<ClassName, u32>,
    cache_enabled: Option<bool>,
    cache_max_size: Option<u64>,
    remote: Option<RemoteConfig>,
}

/// The table being read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Table {
    /// No table yet: keys are refused.
    None,
    Class(ClassName),
    Cache,
    Remote,
}

/// Control characters escaped, so that a file name or a key cannot drive the terminal.
pub(crate) fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // A byte order mark is invisible: written as an escape too.
        if c.is_control() || c == '\u{feff}' {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

struct Reader<'a> {
    file: &'a str,
    classes: BTreeMap<ClassName, u32>,
    table: Table,
    /// The classes whose `max_concurrent` was given, to refuse a second one.
    given: Vec<ClassName>,
    /// Whether `[cache]` was seen.
    cache_seen: bool,
    cache_enabled: Option<bool>,
    cache_max_size: Option<u64>,
    /// The line of `[remote]` when it was seen, and what it holds.
    remote_line: Option<usize>,
    remote_endpoint: Option<String>,
    remote_instance: Option<String>,
    remote_auth_env: Option<String>,
    remote_write: Option<RemoteWrite>,
    remote_refs: Option<Vec<String>>,
}

/// A string in double quotes with no quote, backslash or control character inside.
fn parse_string(value: &str) -> Option<&str> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    (!inner
        .chars()
        .any(|c| c == '"' || c == '\\' || c.is_control()))
    .then_some(inner)
}

/// An array of strings on one line: `["a", "b"]`.
fn parse_strings(value: &str) -> Option<Vec<String>> {
    let inner = value.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| parse_string(part.trim()).map(str::to_owned))
        .collect()
}

/// Whether `name` can be the name of an environment variable.
fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A size such as `"10GiB"`: digits with no leading zero, then a unit, in double quotes, at
/// least 1 byte and at most what a `u64` holds.
fn parse_size(value: &str) -> Option<u64> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let digits = inner.len() - inner.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, unit) = inner.split_at(digits);
    if number.is_empty() || number.starts_with('0') {
        return None;
    }
    let (_, factor) = UNITS.iter().find(|(name, _)| *name == unit)?;
    number
        .parse::<u64>()
        .ok()?
        .checked_mul(*factor)
        .filter(|bytes| *bytes >= 1)
}

impl Reader<'_> {
    fn error(&self, what: &str, fix: &str, key: &str, line: usize) -> BrokerError {
        Detail {
            code: codes::CONFIG,
            what: format!("{}, line {line}: {what}", shown(self.file)),
            why: WHY,
            fix: fix.to_owned(),
            file: self.file.to_owned(),
            key: shown(key),
            line: Some(line),
        }
        .into()
    }

    fn header(&mut self, inner: &str, line: usize) -> Result<(), BrokerError> {
        let parts: Vec<&str> = inner.split('.').map(str::trim).collect();
        if parts.as_slice() == ["cache"] {
            if self.cache_seen {
                return Err(self.error(
                    "the table `[cache]` is written twice",
                    "write the `[cache]` table once",
                    inner,
                    line,
                ));
            }
            self.cache_seen = true;
            self.table = Table::Cache;
            return Ok(());
        }
        if parts.as_slice() == ["remote"] {
            if self.remote_line.is_some() {
                return Err(self.error(
                    "the table `[remote]` is written twice",
                    "write the `[remote]` table once",
                    inner,
                    line,
                ));
            }
            self.remote_line = Some(line);
            self.table = Table::Remote;
            return Ok(());
        }
        let ["resources", "class", rest @ ..] = parts.as_slice() else {
            return Err(self.error(
                &format!("the table `[{}]` is not read by this version", shown(inner)),
                ONLY_CLASSES,
                inner,
                line,
            ));
        };
        if rest.is_empty() {
            return Err(self.error(
                "the table `[resources.class]` is not read by this version: each class has a table of its own, `[resources.class.<name>]`",
                "write `[resources.class.<name>]` with `max_concurrent = <integer>` under it, one table per class",
                inner,
                line,
            ));
        }
        let name = rest.join(".");
        let class = match rest {
            [one] => ClassName::new(one),
            _ => Err(InvalidClass("it is not one unquoted name")),
        };
        let class = class.map_err(|why| {
            self.error(
                &format!("`{}` is not a valid class name: {why}", shown(&name)),
                "name a class with lower-case ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting with `-`, not a device name of Windows, unquoted",
                inner,
                line,
            )
        })?;
        if self.classes.contains_key(&class) {
            return Err(self.error(
                &format!("the table `[{}]` is written twice", shown(inner)),
                "write each class table once",
                inner,
                line,
            ));
        }
        self.classes.insert(class.clone(), DEFAULT_MAX);
        self.table = Table::Class(class);
        Ok(())
    }

    /// A key of the `[cache]` table.
    fn cache_pair(&mut self, key: &str, value: &str, line: usize) -> Result<(), BrokerError> {
        let full = format!("cache.{key}");
        match key {
            ENABLED_KEY => {
                if self.cache_enabled.is_some() {
                    return Err(self.error(
                        &format!("`{}` is written twice", shown(&full)),
                        "write `enabled` once",
                        &full,
                        line,
                    ));
                }
                self.cache_enabled = Some(match value {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(self.error(
                            &format!(
                                "`{}` is `{}`, not `true` or `false`",
                                shown(&full),
                                shown(value)
                            ),
                            "write `enabled = true` or `enabled = false`, with no quotes",
                            &full,
                            line,
                        ));
                    }
                });
            }
            MAX_SIZE_KEY => {
                if self.cache_max_size.is_some() {
                    return Err(self.error(
                        &format!("`{}` is written twice", shown(&full)),
                        "write `max_size` once",
                        &full,
                        line,
                    ));
                }
                let Some(bytes) = parse_size(value) else {
                    return Err(self.error(
                        &format!(
                            "`{}` is `{}`, not a size of at least 1 byte that fits in 64 bits",
                            shown(&full),
                            shown(value)
                        ),
                        "write a size in double quotes: digits with no leading zero and a unit, `B`, `KB`, `MB`, `GB`, `TB`, `KiB`, `MiB`, `GiB` or `TiB`, such as `max_size = \"10GiB\"`",
                        &full,
                        line,
                    ));
                };
                self.cache_max_size = Some(bytes);
            }
            _ => {
                return Err(self.error(
                    &format!("the key `{}` is not read by this version", shown(&full)),
                    "the `[cache]` table holds `enabled = <bool>` and `max_size = \"<size>\"` only",
                    &full,
                    line,
                ));
            }
        }
        Ok(())
    }

    /// A key of the `[remote]` table.
    fn remote_pair(&mut self, key: &str, value: &str, line: usize) -> Result<(), BrokerError> {
        let full = format!("remote.{key}");
        let twice = |this: &Self| {
            this.error(
                &format!("`{}` is written twice", shown(&full)),
                &format!("write `{}` once", shown(key)),
                &full,
                line,
            )
        };
        let bad = |this: &Self, expected: &str, fix: &str| {
            this.error(
                &format!("`{}` is `{}`, not {expected}", shown(&full), shown(value)),
                fix,
                &full,
                line,
            )
        };
        match key {
            "endpoint" => {
                if self.remote_endpoint.is_some() {
                    return Err(twice(self));
                }
                let found = parse_string(value).filter(|text| {
                    ["grpc://", "grpcs://"].iter().any(|scheme| {
                        text.strip_prefix(scheme).is_some_and(|rest| {
                            rest.contains(':') && !rest.contains(['/', '?', '@', '#'])
                        })
                    })
                });
                let Some(text) = found else {
                    return Err(bad(
                        self,
                        "`grpc://host:port` or `grpcs://host:port` in double quotes",
                        "write `endpoint = \"grpcs://cache.example.com:443\"`: a scheme, a host and a port, no path",
                    ));
                };
                self.remote_endpoint = Some(text.to_owned());
            }
            "instance" => {
                if self.remote_instance.is_some() {
                    return Err(twice(self));
                }
                let Some(text) = parse_string(value) else {
                    return Err(bad(
                        self,
                        "a string in double quotes",
                        "write `instance = \"main\"`",
                    ));
                };
                self.remote_instance = Some(text.to_owned());
            }
            "authorization_env" => {
                if self.remote_auth_env.is_some() {
                    return Err(twice(self));
                }
                let Some(text) = parse_string(value).filter(|text| is_env_name(text)) else {
                    return Err(bad(
                        self,
                        "the name of an environment variable in double quotes",
                        "write `authorization_env = \"CODEBASE_REMOTE_AUTH\"`: the secret is in that variable, never in the file",
                    ));
                };
                self.remote_auth_env = Some(text.to_owned());
            }
            "write" => {
                if self.remote_write.is_some() {
                    return Err(twice(self));
                }
                self.remote_write = Some(match parse_string(value) {
                    Some("trusted") => RemoteWrite::Trusted,
                    Some("never") => RemoteWrite::Never,
                    _ => {
                        return Err(bad(
                            self,
                            "`\"trusted\"` or `\"never\"`",
                            "write `write = \"trusted\"` or `write = \"never\"`",
                        ));
                    }
                });
            }
            "trusted_refs" => {
                if self.remote_refs.is_some() {
                    return Err(twice(self));
                }
                let found = parse_strings(value)
                    .filter(|refs| refs.iter().all(|r| r.starts_with("refs/") && r.len() > 5));
                let Some(refs) = found else {
                    return Err(bad(
                        self,
                        "a list of full ref names in double quotes",
                        "write `trusted_refs = [\"refs/heads/main\"]` on one line, each name starting with `refs/`",
                    ));
                };
                self.remote_refs = Some(refs);
            }
            _ => {
                return Err(self.error(
                    &format!("the key `{}` is not read by this version", shown(&full)),
                    "the `[remote]` table holds `endpoint`, `instance`, `authorization_env`, `write` and `trusted_refs` only",
                    &full,
                    line,
                ));
            }
        }
        Ok(())
    }

    fn pair(&mut self, text: &str, line: usize) -> Result<(), BrokerError> {
        let (key, value) = text.split_once('=').unwrap_or((text, ""));
        let (key, value) = (key.trim(), value.trim());
        let class = match self.table.clone() {
            Table::Class(class) => class,
            Table::Cache => return self.cache_pair(key, value, line),
            Table::Remote => return self.remote_pair(key, value, line),
            Table::None => {
                return Err(self.error(
                    &format!("the key `{}` is not read by this version", shown(key)),
                    ONLY_CLASSES,
                    key,
                    line,
                ));
            }
        };
        let full = format!("resources.class.{class}.{key}");
        if key != MAX_KEY {
            return Err(self.error(
                &format!("the key `{}` is not read by this version", shown(&full)),
                "a class table holds `max_concurrent = <integer>` only",
                &full,
                line,
            ));
        }
        if self.given.contains(&class) {
            return Err(self.error(
                &format!("`{}` is written twice", shown(&full)),
                "write `max_concurrent` once per class",
                &full,
                line,
            ));
        }
        // Plain digits, no leading zero (TOML refuses them).
        let max = (!value.is_empty()
            && !value.starts_with('0')
            && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse::<u32>().ok())
        .flatten()
        .filter(|n| *n >= 1);
        let Some(max) = max else {
            return Err(self.error(
                &format!(
                    "`{}` is `{}`, not an integer from 1 to {}",
                    shown(&full),
                    shown(value),
                    u32::MAX
                ),
                "write `max_concurrent = 1` or more, in plain digits",
                &full,
                line,
            ));
        };
        self.classes.insert(class.clone(), max);
        self.given.push(class);
        Ok(())
    }
}

impl Config {
    /// Reads `<home>/config.toml`; a file that does not exist is the defaults.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or holds what this version does not read.
    pub fn load(home: &Path) -> Result<Self, BrokerError> {
        let path = home.join(CONFIG_FILE);
        let file = path.to_string_lossy().into_owned();
        let unreadable = |what: String| -> BrokerError {
            Detail {
                code: codes::CONFIG,
                what,
                why: WHY,
                fix: "make the file readable UTF-8 text, or remove it to use the defaults"
                    .to_owned(),
                file: file.clone(),
                key: String::new(),
                line: None,
            }
            .into()
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(unreadable(format!(
                    "{} cannot be read: {error}",
                    shown(&file)
                )));
            }
        };
        let text = String::from_utf8(bytes)
            .map_err(|_| unreadable(format!("{} is not valid UTF-8", shown(&file))))?;
        Self::parse(&text, &file)
    }

    /// The configuration, as a run that has no class reads it only to know about the cache: a
    /// file that is not understood is the defaults unless it has a `[cache]` table, so that a run
    /// that uses no class and does not ask for the cache reads `config.toml` as it always did
    /// (not at all). The error of such a file is told when a class needs it.
    ///
    /// # Errors
    ///
    /// The file has a `[cache]` table and it is not understood.
    pub fn load_for_cache(home: &Path) -> Result<Self, BrokerError> {
        match Self::load(home) {
            Ok(config) => Ok(config),
            Err(error) => {
                let text = std::fs::read_to_string(home.join(CONFIG_FILE)).unwrap_or_default();
                if text
                    .lines()
                    .any(|line| matches!(line.trim(), "[cache]" | "[remote]"))
                {
                    Err(error)
                } else {
                    Ok(Self::default())
                }
            }
        }
    }

    /// As [`Config::load_for_cache`] for a run whose flag decided the local cache: the file is
    /// read only for its `[remote]` table, so a file that is not understood is the defaults
    /// unless it has one.
    ///
    /// # Errors
    ///
    /// The file has a `[remote]` table and it is not understood.
    pub fn load_for_remote(home: &Path) -> Result<Self, BrokerError> {
        match Self::load(home) {
            Ok(config) => Ok(config),
            Err(error) => {
                let text = std::fs::read_to_string(home.join(CONFIG_FILE)).unwrap_or_default();
                if text.lines().any(|line| line.trim() == "[remote]") {
                    Err(error)
                } else {
                    Ok(Self::default())
                }
            }
        }
    }

    /// The configuration in `text`, the content of `file` (as it is shown in errors).
    ///
    /// # Errors
    ///
    /// What this version does not read, with its key and line.
    pub fn parse(text: &str, file: &str) -> Result<Self, BrokerError> {
        let mut reader = Reader {
            file,
            classes: BTreeMap::new(),
            table: Table::None,
            given: Vec::new(),
            cache_seen: false,
            cache_enabled: None,
            cache_max_size: None,
            remote_line: None,
            remote_endpoint: None,
            remote_instance: None,
            remote_auth_env: None,
            remote_write: None,
            remote_refs: None,
        };
        if text.starts_with('\u{feff}') {
            return Err(reader.error(
                "the file starts with a byte order mark (U+FEFF)",
                "save the file as UTF-8 without a byte order mark",
                "",
                1,
            ));
        }
        for (index, raw) in text.split('\n').enumerate() {
            let line = index + 1;
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            // No string is read, so a `#` always starts a comment.
            let content = raw.split_once('#').map_or(raw, |(before, _)| before).trim();
            if content.is_empty() {
                continue;
            }
            let Some(inner) = content.strip_prefix('[') else {
                reader.pair(content, line)?;
                continue;
            };
            let inner = inner
                .strip_suffix(']')
                .filter(|inner| !inner.starts_with('[') && !inner.ends_with(']'));
            let Some(inner) = inner else {
                return Err(reader.error(
                    &format!("`{}` is not a table this version reads", shown(content)),
                    "write a table as `[resources.class.<name>]` or `[cache]`",
                    "",
                    line,
                ));
            };
            reader.header(inner.trim(), line)?;
        }
        let remote = match (reader.remote_line, reader.remote_endpoint.take()) {
            (Some(_), Some(endpoint)) => Some(RemoteConfig {
                endpoint,
                instance: reader.remote_instance.take().unwrap_or_default(),
                authorization_env: reader.remote_auth_env.take(),
                write: reader.remote_write.unwrap_or(RemoteWrite::Trusted),
                trusted_refs: reader
                    .remote_refs
                    .take()
                    .unwrap_or_else(|| vec![DEFAULT_TRUSTED_REF.to_owned()]),
            }),
            (Some(line), None) => {
                return Err(reader.error(
                    "the table `[remote]` has no `endpoint`",
                    "write `endpoint = \"grpcs://host:port\"` under `[remote]`, or remove the table",
                    "remote.endpoint",
                    line,
                ));
            }
            (None, _) => None,
        };
        Ok(Self {
            classes: reader.classes,
            cache_enabled: reader.cache_enabled,
            cache_max_size: reader.cache_max_size,
            remote,
        })
    }

    /// The `[remote]` table, when the file has one.
    #[must_use]
    pub fn remote(&self) -> Option<&RemoteConfig> {
        self.remote.as_ref()
    }

    /// `[cache] enabled`, when the file gives it.
    #[must_use]
    pub fn cache_enabled(&self) -> Option<bool> {
        self.cache_enabled
    }

    /// `[cache] max_size` in bytes, when the file gives it.
    #[must_use]
    pub fn cache_max_size(&self) -> Option<u64> {
        self.cache_max_size
    }

    /// The slots of `class`.
    #[must_use]
    pub fn max_concurrent(&self, class: &ClassName) -> u32 {
        self.classes.get(class).copied().unwrap_or(DEFAULT_MAX)
    }
}
