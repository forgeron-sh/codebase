//! The `[[tool]]` entries of `codebase.lock` (design/05 section 5): per tool the exact
//! version, the hash of the manifest used and, per platform, the URL, the sha256 and how the
//! entry was verified. Reading and writing are pure: the text goes in, the text comes out.

use std::ops::Range;

use sha2::{Digest, Sha256};
use toml::Spanned;
use toml::de::{DeString, DeTable, DeValue};

use crate::diagnostic::{Diagnostic, codes};
use crate::model::Platform;

/// The name of the lock, as the diagnostics of this module name it.
pub const LOCK_FILE: &str = "codebase.lock";

/// The keys of a `[[tool]]`, the ones the reader accepts.
pub const TOOL_KEYS: [&str; 4] = ["name", "version", "manifest", "platform"];

/// The keys of a `[tool.platform.<id>]`.
pub const PLATFORM_KEYS: [&str; 3] = ["url", "sha256", "verified"];

/// The kinds a `verified` value may start with, besides the lone `tofu`.
pub const VERIFIED_KINDS: [&str; 5] = ["checksums", "attestation", "sigstore", "minisign", "pgp"];

/// A line of the text a value was read from. It says where something is, not what it is, so
/// two lines are always equal: a lock built in code equals the same lock read from text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Line(pub Option<u32>);

impl PartialEq for Line {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Line {}

/// Where the parts of a tool entry are in the text, when it was read from text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolLines {
    /// The `[[tool]]` line.
    pub table: Line,
    pub name: Line,
    pub version: Line,
    pub manifest: Line,
}

/// Where the parts of a platform entry are in the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlatformLines {
    /// The `[tool.platform.<id>]` line.
    pub table: Line,
    pub url: Line,
    pub sha256: Line,
    pub verified: Line,
}

/// One tool of the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedTool {
    pub name: String,
    /// The exact version.
    pub version: String,
    /// `sha256:<hex>` of the bytes of the manifest used.
    pub manifest: String,
    pub platforms: Vec<LockedPlatform>,
    pub at: ToolLines,
}

/// One platform of a tool of the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedPlatform {
    /// A platform id. It is a string, not a [`crate::Platform`], so that a lock with an id this
    /// version does not know can be read and reported.
    pub id: String,
    pub url: String,
    /// 64 lowercase hex digits, no prefix.
    pub sha256: String,
    /// `tofu`, or `<kind>:<detail>`.
    pub verified: Vec<String>,
    pub at: PlatformLines,
}

impl LockedTool {
    /// A tool built in code, with no place in any text.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        version: impl Into<String>,
        manifest: impl Into<String>,
        platforms: Vec<LockedPlatform>,
    ) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            manifest: manifest.into(),
            platforms,
            at: ToolLines::default(),
        }
    }

    /// The entry of a platform id.
    #[must_use]
    pub fn platform(&self, id: &str) -> Option<&LockedPlatform> {
        self.platforms.iter().find(|platform| platform.id == id)
    }
}

impl LockedPlatform {
    /// A platform entry built in code, with no place in any text.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        url: impl Into<String>,
        sha256: impl Into<String>,
        verified: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            sha256: sha256.into(),
            verified,
            at: PlatformLines::default(),
        }
    }
}

/// The `[[tool]]` entries of the text of a lock, in the order of the file. The other keys of
/// the lock are not looked at here. Only the structure is checked (syntax, unknown keys,
/// missing keys, types); the values are checked by [`crate::check_lock`].
///
/// # Errors
///
/// Every structural problem found, each with its code, key path and line.
pub fn parse_lock(text: &str) -> Result<Vec<LockedTool>, Vec<Diagnostic>> {
    let root = match DeTable::parse(text) {
        Ok(root) => root,
        Err(error) => {
            let message = error.message().lines().next().unwrap_or("syntax error");
            let line = error.span().map(|span| line_of(text, span.start));
            return Err(vec![unreadable(
                "",
                line,
                format!("invalid TOML: {message}"),
                "fix the syntax at the line shown, or restore the file from git",
            )]);
        }
    };
    let mut reader = Reader {
        text,
        out: Vec::new(),
    };
    let tools = reader.tools(root.get_ref());
    if reader.out.is_empty() {
        Ok(tools)
    } else {
        reader.out.sort_by_key(|d| d.line);
        Err(reader.out)
    }
}

type Entry<'a, 'i> = (&'a Spanned<DeString<'i>>, &'a Spanned<DeValue<'i>>);

fn line_of(text: &str, offset: usize) -> u32 {
    let before = text.get(..offset.min(text.len())).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

fn unreadable(
    key: &str,
    line: Option<u32>,
    what: impl Into<String>,
    fix: impl Into<String>,
) -> Diagnostic {
    Diagnostic::new(
        codes::LOCK_UNREADABLE,
        what,
        "the tool entries of `codebase.lock` have one format (design/05 section 5), and the lock is the trust anchor of the tools",
        fix,
        LOCK_FILE,
        key,
        line,
    )
}

fn kind_of(value: &DeValue<'_>) -> &'static str {
    if value.is_str() {
        "a string"
    } else if value.is_integer() {
        "an integer"
    } else if value.is_float() {
        "a float"
    } else if value.is_bool() {
        "a boolean"
    } else if value.is_datetime() {
        "a date"
    } else if value.is_array() {
        "an array"
    } else {
        "a table"
    }
}

struct Reader<'s> {
    text: &'s str,
    out: Vec<Diagnostic>,
}

impl Reader<'_> {
    fn line(&self, span: &Range<usize>) -> u32 {
        line_of(self.text, span.start)
    }

    fn push(&mut self, diagnostic: Diagnostic) {
        if !self.out.contains(&diagnostic) {
            self.out.push(diagnostic);
        }
    }

    fn wrong_type(&mut self, key: &str, line: u32, value: &DeValue<'_>, expected: &str) {
        self.push(unreadable(
            key,
            Some(line),
            format!("`{key}` must be {expected}, found {}", kind_of(value)),
            format!("write `{key}` as {expected}"),
        ));
    }

    fn missing(&mut self, key: &str, line: u32) {
        self.push(unreadable(
            key,
            Some(line),
            format!("`{key}` is missing"),
            "restore the entry from git, or run `codebase tool add` again",
        ));
    }

    /// Reports the keys of `table` that are not in `known`.
    fn closed(&mut self, table: &DeTable<'_>, known: &[&str], path: &str) {
        for (key, _) in table {
            let name = key.get_ref().as_ref();
            if known.contains(&name) {
                continue;
            }
            let at = format!("{path}.{name}");
            let list: Vec<String> = known.iter().map(|k| format!("`{k}`")).collect();
            let line = self.line(&key.span());
            self.push(unreadable(
                &at,
                Some(line),
                format!("unknown key `{name}` in `{path}`"),
                format!("remove `{name}`, or use one of {}", list.join(", ")),
            ));
        }
    }

    fn string(
        &mut self,
        table: &DeTable<'_>,
        name: &str,
        path: &str,
        parent_line: u32,
    ) -> Option<(String, u32)> {
        let key = format!("{path}.{name}");
        let Some((_, value)) = find(table, name) else {
            self.missing(&key, parent_line);
            return None;
        };
        let line = self.line(&value.span());
        match value.get_ref().as_str() {
            Some(text) => Some((text.to_owned(), line)),
            None => {
                self.wrong_type(&key, line, value.get_ref(), "a string");
                None
            }
        }
    }

    fn strings(
        &mut self,
        table: &DeTable<'_>,
        name: &str,
        path: &str,
        parent_line: u32,
    ) -> Option<(Vec<String>, u32)> {
        let key = format!("{path}.{name}");
        let Some((_, value)) = find(table, name) else {
            self.missing(&key, parent_line);
            return None;
        };
        let line = self.line(&value.span());
        let Some(array) = value.get_ref().as_array() else {
            self.wrong_type(&key, line, value.get_ref(), "an array of strings");
            return None;
        };
        let mut items = Vec::new();
        let mut ok = true;
        for (index, item) in array.iter().enumerate() {
            match item.get_ref().as_str() {
                Some(text) => items.push(text.to_owned()),
                None => {
                    ok = false;
                    let at = format!("{key}[{index}]");
                    self.wrong_type(&at, line, item.get_ref(), "a string");
                }
            }
        }
        ok.then_some((items, line))
    }

    fn tools(&mut self, root: &DeTable<'_>) -> Vec<LockedTool> {
        let Some((_, value)) = find(root, "tool") else {
            return Vec::new();
        };
        let line = self.line(&value.span());
        let Some(array) = value.get_ref().as_array() else {
            self.wrong_type("tool", line, value.get_ref(), "an array of tables");
            return Vec::new();
        };
        let mut tools = Vec::new();
        for (index, item) in array.iter().enumerate() {
            let path = format!("tool[{index}]");
            let line = self.line(&item.span());
            match item.get_ref().as_table() {
                Some(table) => tools.extend(self.tool(table, &path, line)),
                None => self.wrong_type(&path, line, item.get_ref(), "a table"),
            }
        }
        tools
    }

    fn tool(&mut self, table: &DeTable<'_>, path: &str, line: u32) -> Option<LockedTool> {
        self.closed(table, &TOOL_KEYS, path);
        let name = self.string(table, "name", path, line);
        let version = self.string(table, "version", path, line);
        let manifest = self.string(table, "manifest", path, line);
        let platforms = self.platforms(table, path);
        let (name, version, manifest) = (name?, version?, manifest?);
        Some(LockedTool {
            name: name.0,
            version: version.0,
            manifest: manifest.0,
            platforms: platforms?,
            at: ToolLines {
                table: Line(Some(line)),
                name: Line(Some(name.1)),
                version: Line(Some(version.1)),
                manifest: Line(Some(manifest.1)),
            },
        })
    }

    fn platforms(&mut self, table: &DeTable<'_>, path: &str) -> Option<Vec<LockedPlatform>> {
        let Some((_, value)) = find(table, "platform") else {
            return Some(Vec::new());
        };
        let key = format!("{path}.platform");
        let line = self.line(&value.span());
        let Some(platforms) = value.get_ref().as_table() else {
            self.wrong_type(&key, line, value.get_ref(), "a table");
            return None;
        };
        let mut found = Vec::new();
        let mut ok = true;
        for (id, entry) in platforms {
            let id = id.get_ref().as_ref();
            let at = format!("{key}.{id}");
            let table_line = self.line(&entry.span());
            let Some(fields) = entry.get_ref().as_table() else {
                ok = false;
                self.wrong_type(&at, table_line, entry.get_ref(), "a table");
                continue;
            };
            match self.platform(id, fields, &at, table_line) {
                Some(platform) => found.push((table_line, platform)),
                None => ok = false,
            }
        }
        // The table hands its keys over sorted: the file's order is the one of the lines.
        found.sort_by_key(|(line, _)| *line);
        ok.then(|| found.into_iter().map(|(_, platform)| platform).collect())
    }

    fn platform(
        &mut self,
        id: &str,
        table: &DeTable<'_>,
        path: &str,
        line: u32,
    ) -> Option<LockedPlatform> {
        self.closed(table, &PLATFORM_KEYS, path);
        let url = self.string(table, "url", path, line);
        let sha256 = self.string(table, "sha256", path, line);
        let verified = self.strings(table, "verified", path, line);
        let (url, sha256, verified) = (url?, sha256?, verified?);
        Some(LockedPlatform {
            id: id.to_owned(),
            url: url.0,
            sha256: sha256.0,
            verified: verified.0,
            at: PlatformLines {
                table: Line(Some(line)),
                url: Line(Some(url.1)),
                sha256: Line(Some(sha256.1)),
                verified: Line(Some(verified.1)),
            },
        })
    }
}

fn find<'a, 'i>(table: &'a DeTable<'i>, name: &str) -> Option<Entry<'a, 'i>> {
    table.iter().find(|(key, _)| key.get_ref().as_ref() == name)
}

/// A TOML basic string.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A key as a bare key when TOML allows it, quoted otherwise.
fn key(text: &str) -> String {
    let bare = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if bare { text.to_owned() } else { quote(text) }
}

/// Known ids in the order of [`Platform::ALL`], then the others by id.
fn rank(id: &str) -> (usize, &str) {
    let known = Platform::from_id(id)
        .and_then(|platform| Platform::ALL.iter().position(|p| *p == platform));
    (known.unwrap_or(Platform::ALL.len()), id)
}

/// The text of the entries: the `[[tool]]` blocks in the order of the names, the platforms of
/// each in the order of the platform list, blocks separated by one empty line, every line
/// ending with LF. Nothing for no tool.
#[must_use]
pub fn write_lock(tools: &[LockedTool]) -> String {
    let mut ordered: Vec<&LockedTool> = tools.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    let mut blocks: Vec<String> = Vec::new();
    for tool in ordered {
        blocks.push(format!(
            "[[tool]]\nname = {}\nversion = {}\nmanifest = {}\n",
            quote(&tool.name),
            quote(&tool.version),
            quote(&tool.manifest)
        ));
        let mut platforms: Vec<&LockedPlatform> = tool.platforms.iter().collect();
        platforms.sort_by(|a, b| rank(&a.id).cmp(&rank(&b.id)));
        for platform in platforms {
            let verified: Vec<String> = platform.verified.iter().map(|v| quote(v)).collect();
            blocks.push(format!(
                "[tool.platform.{}]\nurl = {}\nsha256 = {}\nverified = [{}]\n",
                key(&platform.id),
                quote(&platform.url),
                quote(&platform.sha256),
                verified.join(", ")
            ));
        }
    }
    blocks.join("\n")
}

/// `sha256:<hex>` of the bytes of a manifest, as the lock records it.
#[must_use]
pub fn manifest_digest(bytes: &[u8]) -> String {
    let mut out = String::from("sha256:");
    for byte in Sha256::digest(bytes).iter() {
        out.push(hex(byte >> 4));
        out.push(hex(byte & 0x0f));
    }
    out
}

fn hex(nibble: u8) -> char {
    char::from(if nibble < 10 {
        b'0' + nibble
    } else {
        b'a' + nibble - 10
    })
}
