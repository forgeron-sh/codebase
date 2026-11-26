//! The error standard of DEC-0039 for tool manifests: a code, what, why, how to fix, a
//! docs link and a location (the manifest, the key path and, when known, the line).

/// The error codes of tool manifests. Every code is described once in `docs/tools.md`.
pub mod codes {
    /// The licence is a GPL, AGPL or LGPL one.
    pub const LICENCE_REFUSED: &str = "CBK-0427";
    /// A URL that is not `https://`.
    pub const INSECURE_URL: &str = "CBK-0428";
    /// The manifest is not valid TOML.
    pub const SYNTAX: &str = "CBK-0429";
    /// A key the schema does not know.
    pub const UNKNOWN_KEY: &str = "CBK-0430";
    /// A required key is missing.
    pub const MISSING_KEY: &str = "CBK-0431";
    /// A value of the wrong type.
    pub const WRONG_TYPE: &str = "CBK-0432";
    /// `schema` is missing, not an integer, or not `1`.
    pub const UNSUPPORTED_SCHEMA: &str = "CBK-0433";
    /// A value of the right type that is not acceptable.
    pub const INVALID_VALUE: &str = "CBK-0434";
    /// A platform id that does not exist.
    pub const UNKNOWN_PLATFORM: &str = "CBK-0435";
    /// A platform listed twice.
    pub const DUPLICATE_PLATFORM: &str = "CBK-0436";
    /// A placeholder that is unknown, unclosed or has no value on the platform.
    pub const TEMPLATE: &str = "CBK-0437";
    /// A path that is not relative, `/`-separated and inside the download.
    pub const UNSAFE_PATH: &str = "CBK-0438";
    /// A Windows `bin_path` without an extension.
    pub const EXE_MISSING: &str = "CBK-0439";
    /// A range where an exact version is needed.
    pub const RANGED_VERSION: &str = "CBK-0440";

    /// Every code of this crate, in order.
    pub const ALL: [&str; 14] = [
        LICENCE_REFUSED,
        INSECURE_URL,
        SYNTAX,
        UNKNOWN_KEY,
        MISSING_KEY,
        WRONG_TYPE,
        UNSUPPORTED_SCHEMA,
        INVALID_VALUE,
        UNKNOWN_PLATFORM,
        DUPLICATE_PLATFORM,
        TEMPLATE,
        UNSAFE_PATH,
        EXE_MISSING,
        RANGED_VERSION,
    ];
}

/// Where the documentation of the codes will live (a placeholder host, as for the
/// contract).
const DOCS_BASE: &str = "https://docs.codebase.invalid/e/";

/// One error, with everything DEC-0039 asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// `CBK-04xx`.
    pub code: &'static str,
    /// What failed, one line, the subject first.
    pub what: String,
    /// The rule, one line.
    pub why: String,
    /// How to fix it.
    pub fix: String,
    /// The stable documentation link of the code.
    pub docs: String,
    /// The manifest, as the caller names it.
    pub manifest: String,
    /// The TOML key path: `artifact[1].url`. Empty for the whole file.
    pub key: String,
    /// The 1-based line, when the problem has a place in the text.
    pub line: Option<u32>,
}

impl Diagnostic {
    #[must_use]
    pub fn new(
        code: &'static str,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
        manifest: impl Into<String>,
        key: impl Into<String>,
        line: Option<u32>,
    ) -> Self {
        Self {
            code,
            what: what.into(),
            why: why.into(),
            fix: fix.into(),
            docs: format!("{DOCS_BASE}{code}"),
            manifest: manifest.into(),
            key: key.into(),
            line,
        }
    }

    /// The text for a terminal. The first line is self-sufficient.
    ///
    /// ```text
    /// error[CBK-0428]: `verify.checksums.url` is `http://...`, not an https URL
    ///   --> tools/acme.toml:21
    ///    = key: verify.checksums.url
    ///    = why: ...
    ///    = fix: ...
    ///    = docs: ...
    /// ```
    #[must_use]
    pub fn render(&self) -> String {
        let place = match self.line {
            Some(line) => format!("{}:{line}", self.manifest),
            None => self.manifest.clone(),
        };
        let mut out = format!("error[{}]: {}\n  --> {place}\n", self.code, self.what);
        if !self.key.is_empty() {
            out.push_str(&format!("   = key: {}\n", self.key));
        }
        out.push_str(&format!("   = why: {}\n", self.why));
        out.push_str(&format!("   = fix: {}\n", self.fix));
        out.push_str(&format!("   = docs: {}\n", self.docs));
        out
    }
}
