//! The configuration of the classes: `$CODEBASE_HOME/config.toml`.
//!
//! The crate depends on `std` only, so the file is read by a small reader of the one form this
//! version needs, `[resources.class.<name>]` tables holding `max_concurrent = <integer>`, with
//! comments and blank lines. Anything else, valid TOML or not, is an error with its line: a
//! form that is not read is never guessed.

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

const ONLY_CLASSES: &str =
    "write only `[resources.class.<name>]` tables, each with `max_concurrent = <integer>`";

/// The `max_concurrent` of each class the configuration names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    classes: BTreeMap<ClassName, u32>,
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
    /// The class of the table being read.
    table: Option<ClassName>,
    /// The classes whose `max_concurrent` was given, to refuse a second one.
    given: Vec<ClassName>,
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
        self.table = Some(class);
        Ok(())
    }

    fn pair(&mut self, text: &str, line: usize) -> Result<(), BrokerError> {
        let (key, value) = text.split_once('=').unwrap_or((text, ""));
        let (key, value) = (key.trim(), value.trim());
        let Some(class) = self.table.clone() else {
            return Err(self.error(
                &format!("the key `{}` is not read by this version", shown(key)),
                ONLY_CLASSES,
                key,
                line,
            ));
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

    /// The configuration in `text`, the content of `file` (as it is shown in errors).
    ///
    /// # Errors
    ///
    /// What this version does not read, with its key and line.
    pub fn parse(text: &str, file: &str) -> Result<Self, BrokerError> {
        let mut reader = Reader {
            file,
            classes: BTreeMap::new(),
            table: None,
            given: Vec::new(),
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
                    "write a table as `[resources.class.<name>]`",
                    "",
                    line,
                ));
            };
            reader.header(inner.trim(), line)?;
        }
        Ok(Self {
            classes: reader.classes,
        })
    }

    /// `[cache] enabled`, when the file gives it.
    #[must_use]
    pub fn cache_enabled(&self) -> Option<bool> {
        None
    }

    /// `[cache] max_size` in bytes, when the file gives it.
    #[must_use]
    pub fn cache_max_size(&self) -> Option<u64> {
        None
    }

    /// The slots of `class`.
    #[must_use]
    pub fn max_concurrent(&self, class: &ClassName) -> u32 {
        self.classes.get(class).copied().unwrap_or(DEFAULT_MAX)
    }
}
