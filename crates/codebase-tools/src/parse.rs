//! From text to a checked [`Manifest`], or to every problem found.
//!
//! The text is read table by table so that one run reports everything: an unknown key, a
//! wrong type and a bad value in different places are three diagnostics, not one.

use std::collections::BTreeMap;
use std::ops::Range;

use toml::Spanned;
use toml::de::{DeString, DeTable, DeValue};

use crate::diagnostic::{Diagnostic, codes};
use crate::licence;
use crate::model::{
    Archive, Artifact, ChecksumFormat, Checksums, Manifest, Platform, Provenance, Verify, Versions,
};
use crate::template::{self, ExpandError, Piece, SyntaxError, Var};

type Entry<'a, 'i> = (&'a Spanned<DeString<'i>>, &'a Spanned<DeValue<'i>>);

/// A version without dots, used to check what a template makes of a path: a dot in the
/// version must not stand for the extension of a file.
const PROBE_VERSION: &str = "0";

const TOP_KEYS: &[&str] = &[
    "schema", "name", "homepage", "licence", "bins", "versions", "artifact", "verify",
];
const ARTIFACT_KEYS: &[&str] = &[
    "platforms",
    "url",
    "archive",
    "bin_path",
    "os",
    "arch",
    "libc",
];
const OS_WORDS: &[&str] = &["darwin", "linux", "windows"];
const ARCH_WORDS: &[&str] = &["arm64", "x64"];
const LIBC_WORDS: &[&str] = &["gnu", "musl"];
const SOURCES: &[&str] = &["github-releases", "json-index", "git-tags"];
const KINDS: &[&str] = &[
    "github-attestation",
    "sigstore",
    "minisign",
    "pgp-checksums",
];
const ARCHIVES: &[&str] = &["tar.gz", "tar.xz", "zip", "none"];

pub(crate) fn analyse(manifest: &str, src: &str) -> Result<Manifest, Vec<Diagnostic>> {
    let root = match DeTable::parse(src) {
        Ok(root) => root,
        Err(error) => {
            let message = error.message().lines().next().unwrap_or("syntax error");
            let line = error.span().map(|span| line_of(src, span.start));
            return Err(vec![Diagnostic::new(
                codes::SYNTAX,
                format!("invalid TOML: {message}"),
                "a tool manifest is a TOML file",
                "fix the syntax at the line shown (https://toml.io)",
                manifest,
                "",
                line,
            )]);
        }
    };
    let mut cx = Cx {
        manifest,
        src,
        out: Vec::new(),
    };
    let built = cx.root(root.get_ref());
    cx.out.sort_by_key(|d| d.line);
    match built {
        Some(built) if cx.out.is_empty() => Ok(built),
        _ => Err(cx.out),
    }
}

fn line_of(src: &str, offset: usize) -> u32 {
    let before = src.get(..offset.min(src.len())).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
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

fn entry<'a, 'i>(table: &'a DeTable<'i>, name: &str) -> Option<Entry<'a, 'i>> {
    table.iter().find(|(key, _)| key.get_ref().as_ref() == name)
}

fn join(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_owned()
    } else {
        format!("{parent}.{key}")
    }
}

fn list(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| format!("`{word}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A string read from the manifest, with its key path and line.
struct Text {
    value: String,
    key: String,
    line: u32,
}

struct Cx<'s> {
    manifest: &'s str,
    src: &'s str,
    out: Vec<Diagnostic>,
}

impl Cx<'_> {
    fn line(&self, span: &Range<usize>) -> u32 {
        line_of(self.src, span.start)
    }

    fn err(
        &mut self,
        code: &'static str,
        key: &str,
        line: Option<u32>,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
    ) {
        let diagnostic = Diagnostic::new(code, what, why, fix, self.manifest, key, line);
        if !self.out.contains(&diagnostic) {
            self.out.push(diagnostic);
        }
    }

    /// Reports the keys of `table` that are not in `known`.
    fn closed(&mut self, table: &DeTable<'_>, known: &[&str], path: &str) {
        for (key, _) in table {
            let name = key.get_ref().as_ref();
            if known.contains(&name) {
                continue;
            }
            let at = join(path, name);
            let line = Some(self.line(&key.span()));
            let place = if path.is_empty() {
                "at the top level".to_owned()
            } else {
                format!("in `{path}`")
            };
            self.err(
                codes::UNKNOWN_KEY,
                &at,
                line,
                format!("unknown key `{name}` {place}"),
                "unknown keys are errors: a typo in a manifest must never be silently ignored",
                format!("remove `{name}`, or use one of {}", list(known)),
            );
        }
    }

    fn missing(&mut self, key: &str, parent_line: Option<u32>) {
        self.err(
            codes::MISSING_KEY,
            key,
            parent_line,
            format!("`{key}` is missing"),
            "it is a required key of a tool manifest of schema 1",
            format!("add `{}`", key.rsplit('.').next().unwrap_or(key)),
        );
    }

    fn wrong_type(&mut self, key: &str, line: u32, value: &DeValue<'_>, expected: &str) {
        self.err(
            codes::WRONG_TYPE,
            key,
            Some(line),
            format!("`{key}` must be {expected}, found {}", kind_of(value)),
            "every key of a manifest has one type",
            format!("write `{key}` as {expected}"),
        );
    }

    fn string(
        &mut self,
        table: &DeTable<'_>,
        name: &str,
        path: &str,
        parent_line: Option<u32>,
        required: bool,
    ) -> Option<Text> {
        let key = join(path, name);
        let Some((_, value)) = entry(table, name) else {
            if required {
                self.missing(&key, parent_line);
            }
            return None;
        };
        let line = self.line(&value.span());
        match value.get_ref().as_str() {
            Some(text) => Some(Text {
                value: text.to_owned(),
                key,
                line,
            }),
            None => {
                self.wrong_type(&key, line, value.get_ref(), "a string");
                None
            }
        }
    }

    /// A non-empty array of strings.
    fn strings(
        &mut self,
        table: &DeTable<'_>,
        name: &str,
        path: &str,
        parent_line: Option<u32>,
    ) -> Option<Vec<Text>> {
        let key = join(path, name);
        let Some((_, value)) = entry(table, name) else {
            self.missing(&key, parent_line);
            return None;
        };
        let line = self.line(&value.span());
        let Some(array) = value.get_ref().as_array() else {
            self.wrong_type(&key, line, value.get_ref(), "an array of strings");
            return None;
        };
        let mut texts = Vec::new();
        let mut ok = true;
        for (index, item) in array.iter().enumerate() {
            let item_key = format!("{key}[{index}]");
            let item_line = self.line(&item.span());
            match item.get_ref().as_str() {
                Some(text) => texts.push(Text {
                    value: text.to_owned(),
                    key: item_key,
                    line: item_line,
                }),
                None => {
                    ok = false;
                    self.wrong_type(&item_key, item_line, item.get_ref(), "a string");
                }
            }
        }
        if array.is_empty() {
            self.err(
                codes::INVALID_VALUE,
                &key,
                Some(line),
                format!("`{key}` is empty"),
                "an empty list says nothing",
                format!("list at least one entry in `{key}`"),
            );
            return None;
        }
        ok.then_some(texts)
    }

    /// A table, with the line it starts at.
    fn table<'a, 'i>(
        &mut self,
        table: &'a DeTable<'i>,
        name: &str,
        path: &str,
        parent_line: Option<u32>,
        required: bool,
    ) -> Option<(&'a DeTable<'i>, u32)> {
        let key = join(path, name);
        let Some((_, value)) = entry(table, name) else {
            if required {
                self.missing(&key, parent_line);
            }
            return None;
        };
        let line = self.line(&value.span());
        match value.get_ref().as_table() {
            Some(found) => Some((found, line)),
            None => {
                self.wrong_type(&key, line, value.get_ref(), "a table");
                None
            }
        }
    }

    fn invalid(&mut self, text: &Text, what: String, why: &str, fix: String) {
        self.err(
            codes::INVALID_VALUE,
            &text.key,
            Some(text.line),
            what,
            why,
            fix,
        );
    }

    fn root(&mut self, table: &DeTable<'_>) -> Option<Manifest> {
        if !self.schema(table) {
            return None;
        }
        self.closed(table, TOP_KEYS, "");
        let name = self.string(table, "name", "", None, true);
        if let Some(name) = &name {
            self.name(name);
        }
        let homepage = self.string(table, "homepage", "", None, true);
        if let Some(homepage) = &homepage
            && homepage.value.trim().is_empty()
        {
            self.invalid(
                homepage,
                "`homepage` is empty".to_owned(),
                "the home page says where the tool comes from",
                "write the URL of the tool's home page".to_owned(),
            );
        }
        let licence = self.string(table, "licence", "", None, true);
        if let Some(licence) = &licence {
            self.licence(licence);
        }
        let bins = self.strings(table, "bins", "", None).map(|bins| {
            for bin in &bins {
                self.path(&bin.value, &bin.key, bin.line);
            }
            bins.into_iter().map(|bin| bin.value).collect::<Vec<_>>()
        });
        let versions = self
            .table(table, "versions", "", None, true)
            .and_then(|(versions, line)| self.versions(versions, line));
        let artifact = self.artifacts(table);
        let verify = self
            .table(table, "verify", "", None, false)
            .map(|(verify, line)| self.verify(verify, line));
        Some(Manifest {
            schema: 1,
            name: name?.value,
            homepage: homepage?.value,
            licence: licence?.value,
            bins: bins?,
            versions: versions?,
            artifact: artifact?,
            verify: verify.flatten(),
        })
        .filter(|_| self.out.is_empty())
    }

    /// `schema` is required, an integer, and `1`. Any other schema may mean other keys, so
    /// nothing else is checked then.
    fn schema(&mut self, table: &DeTable<'_>) -> bool {
        let Some((_, value)) = entry(table, "schema") else {
            self.err(
                codes::UNSUPPORTED_SCHEMA,
                "schema",
                None,
                "`schema` is missing",
                "a manifest states the schema it follows, so that the tool can tell an old file from a new one",
                "add `schema = 1` as the first line",
            );
            return false;
        };
        let line = Some(self.line(&value.span()));
        let Some(integer) = value.get_ref().as_integer() else {
            self.err(
                codes::UNSUPPORTED_SCHEMA,
                "schema",
                line,
                format!(
                    "`schema` must be the integer 1, found {}",
                    kind_of(value.get_ref())
                ),
                "the schema version is a number, never a string",
                "write `schema = 1`",
            );
            return false;
        };
        let number = i64::from_str_radix(&integer.as_str().replace('_', ""), integer.radix());
        if number == Ok(1) {
            return true;
        }
        let found = number.map_or_else(|_| integer.as_str().to_owned(), |n| n.to_string());
        self.err(
            codes::UNSUPPORTED_SCHEMA,
            "schema",
            line,
            format!("`schema = {found}` is not a schema this version of codebase reads (schema 1)"),
            "a manifest of another schema may mean something this version does not know",
            "write `schema = 1`, or use a version of codebase that reads that schema",
        );
        false
    }

    fn name(&mut self, name: &Text) {
        let ok = !name.value.is_empty()
            && !name.value.starts_with('.')
            && name
                .value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !ok {
            self.invalid(
                name,
                format!("`name` is `{}`, not a plain tool name", name.value),
                "the name is a folder name in the tool store: letters, digits, `.`, `_` and `-`, not starting with `.`",
                "write a name like `acme-scan`".to_owned(),
            );
        }
    }

    fn licence(&mut self, licence: &Text) {
        match licence::check(&licence.value) {
            Ok(()) => {}
            Err(licence::Problem::Syntax(problem)) => self.invalid(
                licence,
                format!("`licence` is `{}`, not an SPDX expression: {problem}", licence.value),
                "the licence is an SPDX identifier or expression, such as `MIT` or `Apache-2.0 OR MIT`",
                "write the SPDX expression of the tool's licence".to_owned(),
            ),
            Err(licence::Problem::Refused(refused)) => self.err(
                codes::LICENCE_REFUSED,
                &licence.key,
                Some(licence.line),
                format!(
                    "licence `{}` is refused: {} is GPL, AGPL or LGPL",
                    licence.value,
                    refused
                        .iter()
                        .map(|id| format!("`{id}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                "the manifests of this registry accept no tool whose own licence is GPL, AGPL or LGPL, a choice of the registry, distinct from the rule on the dependencies built into Codebase",
                "use a tool under another licence, or an expression with a permissive side (`MIT OR GPL-2.0-only`)",
            ),
        }
    }

    /// A relative, `/`-separated path inside the download.
    fn path(&mut self, path: &str, key: &str, line: u32) -> bool {
        let problem = if path.is_empty() {
            Some("is empty")
        } else if path.contains('\\') {
            Some("contains `\\`; paths are `/`-separated")
        } else if path.starts_with('/') {
            Some("is absolute")
        } else if path.as_bytes().get(1) == Some(&b':')
            && path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        {
            Some("starts with a drive letter")
        } else if path.split('/').any(|segment| segment == "..") {
            Some("contains `..`")
        } else if path.split('/').any(str::is_empty) {
            Some("has an empty segment (`//` or a trailing `/`)")
        } else {
            None
        };
        if let Some(problem) = problem {
            self.err(
                codes::UNSAFE_PATH,
                key,
                Some(line),
                format!("`{key}` is `{path}`, which {problem}"),
                "a path in a manifest is relative, `/`-separated and stays inside the download",
                "write it like `bin/acme-scan`",
            );
        }
        problem.is_none()
    }

    /// A URL: `https://` only.
    fn https(&mut self, url: &Text) {
        if !url.value.starts_with("https://") || url.value.len() == "https://".len() {
            self.err(
                codes::INSECURE_URL,
                &url.key,
                Some(url.line),
                format!("`{}` is `{}`, not an `https://` URL", url.key, url.value),
                "what a tool downloads or reads travels over https, never http or a local file",
                "use an `https://` URL",
            );
        }
    }

    /// Checks the placeholders of `text`: only `allowed` ones.
    fn placeholders(&mut self, text: &Text, allowed: &[Var]) -> bool {
        let pieces = match template::parse(&text.value) {
            Ok(pieces) => pieces,
            Err(error) => {
                self.syntax(text, &error);
                return false;
            }
        };
        let names = || {
            if allowed.is_empty() {
                "none".to_owned()
            } else {
                allowed
                    .iter()
                    .map(|var| format!("`{{{}}}`", var.name()))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        let mut ok = true;
        for piece in pieces {
            if let Piece::Var(var) = piece
                && !allowed.contains(&var)
            {
                ok = false;
                self.err(
                    codes::TEMPLATE,
                    &text.key,
                    Some(text.line),
                    format!("`{{{}}}` cannot be used in `{}`", var.name(), text.key),
                    format!("only these placeholders have a value here: {}", names()),
                    "remove it",
                );
            }
        }
        ok
    }

    fn syntax(&mut self, text: &Text, error: &SyntaxError) {
        let (what, fix) = match error {
            SyntaxError::Unclosed(at) => (
                format!(
                    "`{}` has a `{{` at character {at} that is not closed",
                    text.key
                ),
                "close it with `}`".to_owned(),
            ),
            SyntaxError::Stray(at) => (
                format!("`{}` has a `}}` at character {at} without a `{{`", text.key),
                "remove it, or open the placeholder with `{`".to_owned(),
            ),
            SyntaxError::Unknown(name) => (
                format!(
                    "`{}` uses `{{{name}}}`, which is not a placeholder",
                    text.key
                ),
                format!(
                    "use one of {}",
                    list(&Var::ALL.map(|var| match var {
                        Var::Version => "{version}",
                        Var::Os => "{os}",
                        Var::Arch => "{arch}",
                        Var::Libc => "{libc}",
                        Var::Ext => "{ext}",
                    }))
                ),
            ),
        };
        self.err(
            codes::TEMPLATE,
            &text.key,
            Some(text.line),
            what,
            "templates have five placeholders and no expression, no condition",
            fix,
        );
    }

    fn versions(&mut self, table: &DeTable<'_>, line: u32) -> Option<Versions> {
        let source = self.string(table, "source", "versions", Some(line), true)?;
        let (known, build): (&[&str], _) = match source.value.as_str() {
            "github-releases" => (&["source", "repo", "tag"], 0),
            "json-index" => (&["source", "url", "path"], 1),
            "git-tags" => (&["source", "url", "tag"], 2),
            other => {
                self.invalid(
                    &source,
                    format!("`versions.source` is `{other}`, which is not a source of versions"),
                    "versions come from the releases of GitHub, a JSON index or git tags",
                    format!("use one of {}", list(SOURCES)),
                );
                return None;
            }
        };
        self.closed(table, known, "versions");
        match build {
            0 => {
                let repo = self.string(table, "repo", "versions", Some(line), true);
                if let Some(repo) = &repo {
                    self.repo(repo);
                }
                let tag = self.string(table, "tag", "versions", Some(line), true);
                if let Some(tag) = &tag {
                    self.read_back_tag(tag, "github-releases");
                }
                Some(Versions::GithubReleases {
                    repo: repo?.value,
                    tag: tag?.value,
                })
            }
            1 => {
                let url = self.string(table, "url", "versions", Some(line), true);
                if let Some(url) = &url {
                    self.https(url);
                    self.placeholders(url, &[]);
                }
                let path = self.string(table, "path", "versions", Some(line), true);
                if let Some(path) = &path
                    && path.value.trim().is_empty()
                {
                    self.invalid(
                        path,
                        "`versions.path` is empty".to_owned(),
                        "the path says where the version is in each entry of the index",
                        "name the key that holds the version".to_owned(),
                    );
                }
                Some(Versions::JsonIndex {
                    url: url?.value,
                    path: path?.value,
                })
            }
            _ => {
                let url = self.string(table, "url", "versions", Some(line), true);
                if let Some(url) = &url {
                    self.https(url);
                    self.placeholders(url, &[]);
                }
                // Optional: without it, a tag is taken whole.
                let tag = self.string(table, "tag", "versions", Some(line), false);
                if let Some(tag) = &tag {
                    self.read_back_tag(tag, "git-tags");
                }
                Some(Versions::GitTags {
                    url: url?.value,
                    tag: tag.map(|tag| tag.value),
                })
            }
        }
    }

    /// `owner/name`.
    fn repo(&mut self, repo: &Text) {
        let mut parts = repo.value.split('/');
        let plain = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        };
        let ok = matches!(
            (parts.next(), parts.next(), parts.next()),
            (Some(owner), Some(name), None) if plain(owner) && plain(name)
        );
        if !ok {
            self.invalid(
                repo,
                format!("`{}` is `{}`, not `owner/name`", repo.key, repo.value),
                "a GitHub repository is written `owner/name`",
                "write it like `acme/acme-scan`".to_owned(),
            );
        }
    }

    /// The tag template of a `source` (`git-tags` since MIS-0032, `github-releases` since
    /// MIS-0036): the rule of [`Self::tag`], and exactly one `{version}`, since the version is
    /// read back from each tag through it.
    fn read_back_tag(&mut self, tag: &Text, source: &str) {
        if self.tag(tag) && tag.value.matches("{version}").count() > 1 {
            let why = match source {
                "git-tags" => {
                    "the version of a `git-tags` source is read back from each tag through the template, and one `{version}` says where it is"
                }
                _ => {
                    "the version of a `github-releases` source is read back from its tag through the template, and one `{version}` says where it is"
                }
            };
            self.invalid(
                tag,
                format!(
                    "`{}` is `{}`, which has `{{version}}` more than once",
                    tag.key, tag.value
                ),
                why,
                "write `{version}` once, as in `v{version}`".to_owned(),
            );
        }
    }

    /// The tag of a version: a template of `{version}`, not a range. Whether it passed.
    fn tag(&mut self, tag: &Text) -> bool {
        if !self.placeholders(tag, &[Var::Version]) {
            return false;
        }
        if tag.value.chars().any(|c| {
            c.is_whitespace() || matches!(c, '^' | '~' | '*' | '<' | '>' | '=' | '|' | ',')
        }) {
            self.err(
                codes::RANGED_VERSION,
                &tag.key,
                Some(tag.line),
                format!("`{}` is `{}`, which reads as a range of versions", tag.key, tag.value),
                "a manifest names the tag of one exact version, `{version}` is replaced by it; ranges are never resolved",
                "write the tag as a template such as `v{version}`",
            );
            false
        } else if !tag.value.contains("{version}") {
            self.invalid(
                tag,
                format!(
                    "`{}` is `{}`, which has no `{{version}}`",
                    tag.key, tag.value
                ),
                "the tag of a version is built from the version",
                "write the tag as a template such as `v{version}`".to_owned(),
            );
            false
        } else {
            true
        }
    }

    fn artifacts(&mut self, table: &DeTable<'_>) -> Option<Vec<Artifact>> {
        let Some((_, value)) = entry(table, "artifact") else {
            self.missing("artifact", None);
            return None;
        };
        let line = self.line(&value.span());
        let Some(array) = value.get_ref().as_array() else {
            self.wrong_type(
                "artifact",
                line,
                value.get_ref(),
                "an array of tables, written `[[artifact]]`",
            );
            return None;
        };
        if array.is_empty() {
            self.missing("artifact", Some(line));
            return None;
        }
        let mut seen: BTreeMap<Platform, usize> = BTreeMap::new();
        let mut artifacts = Vec::new();
        let mut ok = true;
        for (index, item) in array.iter().enumerate() {
            let path = format!("artifact[{index}]");
            let item_line = self.line(&item.span());
            let Some(item_table) = item.get_ref().as_table() else {
                self.wrong_type(&path, item_line, item.get_ref(), "a table");
                ok = false;
                continue;
            };
            match self.one_artifact(item_table, &path, item_line, index, &mut seen) {
                Some(artifact) => artifacts.push(artifact),
                None => ok = false,
            }
        }
        ok.then_some(artifacts)
    }

    fn one_artifact(
        &mut self,
        table: &DeTable<'_>,
        path: &str,
        line: u32,
        index: usize,
        seen: &mut BTreeMap<Platform, usize>,
    ) -> Option<Artifact> {
        self.closed(table, ARTIFACT_KEYS, path);
        let platforms = self.platforms(table, path, line, index, seen);
        let url = self.string(table, "url", path, Some(line), true);
        let archive = self.string(table, "archive", path, Some(line), true);
        let bin_path = self.string(table, "bin_path", path, Some(line), true);
        let os = self.mapping(table, "os", path, line, OS_WORDS);
        let arch = self.mapping(table, "arch", path, line, ARCH_WORDS);
        let libc = self.mapping(table, "libc", path, line, LIBC_WORDS);
        if let Some(url) = &url {
            self.https(url);
        }
        let archive_value = archive.as_ref().and_then(|archive| {
            let parsed = Archive::parse(&archive.value);
            if parsed.is_none() {
                self.invalid(
                    archive,
                    format!(
                        "`{}` is `{}`, which is not an archive kind",
                        archive.key, archive.value
                    ),
                    "a download is a tar.gz, a tar.xz, a zip, or the executable itself (`none`)",
                    format!("use one of {}", list(ARCHIVES)),
                );
            }
            parsed
        });
        let artifact = Artifact {
            platforms: platforms.clone()?,
            url: url.as_ref()?.value.clone(),
            archive: archive_value?,
            bin_path: bin_path.as_ref()?.value.clone(),
            os: os?,
            arch: arch?,
            libc: libc?,
        };
        let (url, bin_path) = (url?, bin_path?);
        let url_ok = self.placeholders(&url, &Var::ALL);
        let bin_ok = self.placeholders(&bin_path, &Var::ALL);
        for platform in &artifact.platforms {
            if url_ok {
                self.fill(&artifact, *platform, &url);
            }
            if bin_ok {
                self.bin_path(&artifact, *platform, &bin_path);
            }
        }
        Some(artifact)
    }

    /// The platforms of an artifact; each is checked, and none may be listed twice.
    fn platforms(
        &mut self,
        table: &DeTable<'_>,
        path: &str,
        line: u32,
        index: usize,
        seen: &mut BTreeMap<Platform, usize>,
    ) -> Option<Vec<Platform>> {
        let texts = self.strings(table, "platforms", path, Some(line))?;
        let mut platforms = Vec::new();
        let mut ok = true;
        for text in texts {
            let Some(platform) = Platform::from_id(&text.value) else {
                ok = false;
                self.err(
                    codes::UNKNOWN_PLATFORM,
                    &text.key,
                    Some(text.line),
                    format!(
                        "`{}` is `{}`, which is not a platform",
                        text.key, text.value
                    ),
                    "the platforms are fixed, so that a lock can name them",
                    format!("use one of {}", list(&Platform::ALL.map(Platform::id))),
                );
                continue;
            };
            match seen.get(&platform) {
                Some(first) => {
                    ok = false;
                    self.err(
                        codes::DUPLICATE_PLATFORM,
                        &text.key,
                        Some(text.line),
                        format!(
                            "platform `{}` is listed in `artifact[{first}]` and in `artifact[{index}]`",
                            platform.id()
                        ),
                        "a platform downloads one artifact",
                        format!("remove `{}` from one of the two", platform.id()),
                    );
                }
                None => {
                    seen.insert(platform, index);
                    platforms.push(platform);
                }
            }
        }
        ok.then_some(platforms)
    }

    /// An `os`, `arch` or `libc` table: known words to the word of the URL.
    fn mapping(
        &mut self,
        table: &DeTable<'_>,
        name: &str,
        path: &str,
        line: u32,
        words: &[&str],
    ) -> Option<BTreeMap<String, String>> {
        let Some((found, _)) = self.table(table, name, path, Some(line), false) else {
            return if entry(table, name).is_some() {
                None
            } else {
                Some(BTreeMap::new())
            };
        };
        let at = join(path, name);
        self.closed(found, words, &at);
        let mut map = BTreeMap::new();
        for (key, value) in found {
            let word = key.get_ref().as_ref();
            if !words.contains(&word) {
                continue;
            }
            let value_line = self.line(&value.span());
            let value_key = join(&at, word);
            match value.get_ref().as_str() {
                Some(text)
                    if !text.is_empty()
                        && text != "."
                        && text != ".."
                        && text.chars().all(|c| {
                            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+')
                        }) =>
                {
                    map.insert(word.to_owned(), text.to_owned());
                }
                Some(text) => self.err(
                    codes::INVALID_VALUE,
                    &value_key,
                    Some(value_line),
                    format!("`{value_key}` is `{text}`, not a word for a URL or a path"),
                    "a mapped word is made of letters, digits, `.`, `_`, `-` and `+`",
                    "write the word the vendor uses",
                ),
                None => self.wrong_type(&value_key, value_line, value.get_ref(), "a string"),
            }
        }
        Some(map)
    }

    /// Fills the URL for one platform: every placeholder must have a value there.
    fn fill(&mut self, artifact: &Artifact, platform: Platform, text: &Text) -> Option<String> {
        match template::expand(&text.value, artifact, platform, PROBE_VERSION) {
            Ok(filled) => Some(filled),
            Err(ExpandError::Syntax(error)) => {
                self.syntax(text, &error);
                None
            }
            Err(ExpandError::NoValue(var)) => {
                self.no_value(artifact, platform, text, var);
                None
            }
        }
    }

    fn no_value(&mut self, artifact: &Artifact, platform: Platform, text: &Text, var: Var) {
        let (why, fix) = match var {
            Var::Libc => (
                "`{libc}` is `gnu` or `musl`, known on the Linux platforms that name a libc".to_owned(),
                "list the Linux platforms with `-gnu` and `-musl` in their own `[[artifact]]`, or write the word in the URL".to_owned(),
            ),
            Var::Ext => (
                format!(
                    "`{{ext}}` is the extension of the archive, and `archive = \"{}\"` has none",
                    artifact.archive.id()
                ),
                "write the extension in the URL".to_owned(),
            ),
            Var::Version | Var::Os | Var::Arch => (
                "this placeholder always has a value".to_owned(),
                "this is a bug in codebase".to_owned(),
            ),
        };
        self.err(
            codes::TEMPLATE,
            &text.key,
            Some(text.line),
            format!(
                "`{{{}}}` has no value for `{}` in `{}`",
                var.name(),
                platform.id(),
                text.key
            ),
            why,
            fix,
        );
    }

    /// The path inside the download, for one platform: safe, and on Windows with its
    /// extension.
    fn bin_path(&mut self, artifact: &Artifact, platform: Platform, text: &Text) {
        let Some(path) = self.fill(artifact, platform, text) else {
            return;
        };
        if !self.path(&path, &text.key, text.line) {
            return;
        }
        let file = path.rsplit('/').next().unwrap_or(&path);
        let has_extension = file
            .rfind('.')
            .is_some_and(|dot| dot > 0 && dot + 1 < file.len());
        if platform.os() == "windows" && !has_extension {
            self.err(
                codes::EXE_MISSING,
                &text.key,
                Some(text.line),
                format!(
                    "`{}` is `{path}`, with no extension, for `{}`",
                    text.key,
                    platform.id()
                ),
                "on Windows the `.exe` is part of the name and is written out",
                format!("write `{path}.exe`"),
            );
        }
    }

    fn verify(&mut self, table: &DeTable<'_>, line: u32) -> Option<Verify> {
        self.closed(table, &["checksums", "provenance"], "verify");
        let checksums = self
            .table(table, "checksums", "verify", Some(line), false)
            .and_then(|(checksums, line)| self.checksums(checksums, line));
        let provenance = self
            .table(table, "provenance", "verify", Some(line), false)
            .and_then(|(provenance, line)| self.provenance(provenance, line));
        Some(Verify {
            checksums,
            provenance,
        })
    }

    fn checksums(&mut self, table: &DeTable<'_>, line: u32) -> Option<Checksums> {
        self.closed(table, &["url", "format"], "verify.checksums");
        let url = self.string(table, "url", "verify.checksums", Some(line), true);
        if let Some(url) = &url {
            self.https(url);
            self.placeholders(url, &[Var::Version]);
        }
        let format = self.string(table, "format", "verify.checksums", Some(line), true);
        let format_value = format.as_ref().and_then(|format| {
            if format.value == "sha256sum" {
                Some(ChecksumFormat::Sha256sum)
            } else {
                self.invalid(
                    format,
                    format!(
                        "`{}` is `{}`, which is not a format of checksums",
                        format.key, format.value
                    ),
                    "only the output of `sha256sum` is read",
                    "write `format = \"sha256sum\"`".to_owned(),
                );
                None
            }
        });
        Some(Checksums {
            url: url?.value,
            format: format_value?,
        })
    }

    fn provenance(&mut self, table: &DeTable<'_>, line: u32) -> Option<Provenance> {
        let kind = self.string(table, "kind", "verify.provenance", Some(line), true)?;
        match kind.value.as_str() {
            "github-attestation" => {
                self.closed(
                    table,
                    &["kind", "repo", "signer_workflow"],
                    "verify.provenance",
                );
                let repo = self.string(table, "repo", "verify.provenance", Some(line), true);
                if let Some(repo) = &repo {
                    self.repo(repo);
                }
                let signer = self.string(
                    table,
                    "signer_workflow",
                    "verify.provenance",
                    Some(line),
                    false,
                );
                Some(Provenance::GithubAttestation {
                    repo: repo?.value,
                    signer_workflow: signer.map(|signer| signer.value),
                })
            }
            "sigstore" => {
                self.closed(table, &["kind"], "verify.provenance");
                Some(Provenance::Sigstore {})
            }
            "minisign" => {
                self.closed(table, &["kind"], "verify.provenance");
                Some(Provenance::Minisign {})
            }
            "pgp-checksums" => {
                self.closed(table, &["kind"], "verify.provenance");
                Some(Provenance::PgpChecksums {})
            }
            other => {
                self.invalid(
                    &kind,
                    format!(
                        "`{}` is `{other}`, which is not a kind of provenance",
                        kind.key
                    ),
                    "the kinds of provenance are the ones codebase can verify",
                    format!("use one of {}", list(KINDS)),
                );
                None
            }
        }
    }
}
