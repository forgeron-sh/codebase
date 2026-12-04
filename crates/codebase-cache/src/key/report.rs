//! `codebase explain hash` as data (MIS-0054 K4, DEC-0060 8): the key of each task, every
//! component with its digest, the inputs it selected, what was left out of the key and why, and
//! the warnings. The JSON form is `codebase-key/1`; its schema is generated from these types
//! (`schema/codebase-key-1.json`). No value of a variable is ever in it: a `hashed` variable is
//! its digest, a `pass` variable only its name.

use schemars::JsonSchema;
use serde::Serialize;

/// Appends a formatted line to a string.
macro_rules! line {
    ($out:expr, $($arg:tt)*) => {{
        $out.push_str(&format!($($arg)*));
        $out.push('\n');
    }};
}

/// Appends formatted text to a string.
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {{
        $out.push_str(&format!($($arg)*));
    }};
}

/// The value of the `schema` field.
pub const SCHEMA: &str = "codebase-key/1";

/// The codes of the keys, from `CBK-0600` (the `06xx` range of the engine, `design/10` 4).
pub mod codes {
    /// No key: the task has no `inputs`, or an entry the matcher cannot read.
    pub const NO_INPUTS: &str = "CBK-0600";
    /// No key: a selected file cannot be read, or a selected link leaves the repository.
    pub const UNREADABLE: &str = "CBK-0601";
    /// Warning: an input glob matched no file.
    pub const GLOB_MATCHED_NOTHING: &str = "CBK-0602";
    /// No key: a task it needs has none.
    pub const NEEDS_KEYLESS: &str = "CBK-0603";
    /// No key: its command or an environment file cannot be read.
    pub const DEFINITION_UNREADABLE: &str = "CBK-0604";
    /// Every code, in order.
    pub const ALL: [&str; 5] = [
        NO_INPUTS,
        UNREADABLE,
        GLOB_MATCHED_NOTHING,
        NEEDS_KEYLESS,
        DEFINITION_UNREADABLE,
    ];
}

/// `text` for a terminal: every control character written `\u{..}`.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            put!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

/// What `codebase explain hash` prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase explain hash, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-key-1.json")
)]
pub struct Report {
    /// Always `codebase-key/1`.
    #[schemars(extend("const" = "codebase-key/1"))]
    pub schema: String,
    /// The `key_schema` of the keys: 1.
    #[schemars(range(min = 1))]
    pub key_schema: u32,
    /// The platform id the keys were computed for.
    pub platform: String,
    /// The targets as given.
    pub targets: Vec<String>,
    /// The toolchain identity (`codebase-identity/1` hash) of the platform, the same for every
    /// task: `sha256:` and 64 hex digits.
    #[schemars(regex(pattern = "^sha256:[0-9a-f]{64}$"))]
    pub toolchain: String,
    /// The tasks of the plan, in its order.
    pub tasks: Vec<TaskReport>,
    /// The built-in steps of the plan: never cached (DEC-0062 5); absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builtins: Vec<BuiltinReport>,
}

/// A built-in step (`codebase:check`): it has no key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct BuiltinReport {
    pub id: String,
    pub reason: String,
}

/// One task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TaskReport {
    /// `<project>#<name>`, with the matrix values of a task instance.
    pub id: String,
    /// The key, 64 lower-case hex digits; absent when the task has none (`no_key` says why).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub key: Option<String>,
    /// Why the task has no key (DEC-0060 6); absent when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_key: Option<NoKey>,
    /// Each component of the key, in the order of the preimage, with the digest of its bytes;
    /// absent when there is no key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentReport>,
    /// The files the inputs selected, by path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<FileReport>,
    /// The selected symbolic links and their targets (never followed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symlinks: Vec<LinkReport>,
    /// The keys of the tasks it needs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<DigestReport>,
    /// The projects its project depends on, each with the digest of the list of its files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_projects: Vec<DigestReport>,
    /// The manifests of its project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manifests: Vec<DigestReport>,
    /// The lockfiles of the ecosystems of its project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lockfiles: Vec<DigestReport>,
    /// `codebase.lock` and the manifests of `tools/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global: Vec<DigestReport>,
    /// The declared output globs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// The environment: what is in the key and what is not.
    pub env: EnvReport,
    /// What the key leaves out, and why.
    pub left_out: Vec<LeftOut>,
    /// The warnings of the task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// Why a task has no key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct NoKey {
    /// `CBK-0600` to `CBK-0604`.
    pub code: String,
    /// `no-inputs`, `unsupported-input`, `unreadable`, `link-leaves`, `needs`, `command` or
    /// `environment-file`.
    pub kind: String,
    pub reason: String,
}

/// A component of the key and the digest of the bytes it holds in the preimage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ComponentReport {
    pub name: String,
    /// A short account of it: the value, or how many entries.
    pub summary: String,
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub digest: String,
}

/// A selected file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct FileReport {
    pub path: String,
    pub executable: bool,
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub digest: String,
}

/// A selected link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct LinkReport {
    pub path: String,
    pub target: String,
}

/// A name and a digest: a task and its key, a path and its content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct DigestReport {
    pub name: String,
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub digest: String,
}

/// The environment of the key (DEC-0062).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct EnvReport {
    /// The variables of `hashed` and of `CODEBASE_MATRIX_*`, by name: whether the variable is
    /// set and the digest of its value. The value itself is never printed.
    pub hashed: Vec<HashedReport>,
    /// The names of `pass`: in the key by name, their values are not.
    pub passed: Vec<String>,
    /// The environment files, in the order they are applied.
    pub files: Vec<DigestReport>,
    /// Text only: the names of the allowlist of the strict environment that are set in this
    /// process. Not in the JSON form, which does not depend on the machine.
    #[serde(skip)]
    pub allowlist_set: Vec<String>,
}

/// A hashed variable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct HashedReport {
    pub name: String,
    /// False when the variable is not set (which is not the same as set and empty).
    pub set: bool,
    /// The SHA-256 of the value, when it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub digest: Option<String>,
}

/// Something the key leaves out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct LeftOut {
    pub what: String,
    pub why: String,
}

/// A warning of a task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Warning {
    /// `CBK-0602`.
    pub code: String,
    pub message: String,
    /// The entry of `inputs` it is about.
    pub entry: String,
}

/// The JSON Schema (2020-12) of [`Report::to_json`], with a final newline. It is committed at
/// `schema/codebase-key-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Report);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

impl Report {
    /// The JSON form: two-space indentation, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// The text form: one block per task, a blank line between.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        line!(
            out,
            "keys for {} (key_schema {}, toolchain {})",
            escape(&self.platform),
            self.key_schema,
            self.toolchain
        );
        for builtin in &self.builtins {
            put!(
                out,
                "\n{}\n  no key: {}\n",
                escape(&builtin.id),
                escape(&builtin.reason)
            );
        }
        for task in &self.tasks {
            out.push('\n');
            task.write_text(&mut out);
        }
        out
    }
}

/// `name  sha256:...` columns.
fn digest_lines(out: &mut String, title: &str, entries: &[DigestReport]) {
    if entries.is_empty() {
        return;
    }
    line!(out, "  {title}");
    for entry in entries {
        line!(out, "    sha256:{}  {}", entry.digest, escape(&entry.name));
    }
}

impl TaskReport {
    fn write_text(&self, out: &mut String) {
        line!(out, "{}", escape(&self.id));
        match (&self.key, &self.no_key) {
            (Some(key), _) => {
                line!(out, "  key {key}");
            }
            (None, Some(no_key)) => {
                line!(
                    out,
                    "  no key ({}): {}",
                    no_key.code,
                    escape(&no_key.reason)
                );
            }
            (None, None) => {
                line!(out, "  no key");
            }
        }
        for component in &self.components {
            line!(
                out,
                "  {:<15} {:<34} sha256:{}",
                component.name,
                escape(&component.summary),
                component.digest
            );
        }
        if !self.inputs.is_empty() {
            line!(out, "  inputs");
            for file in &self.inputs {
                line!(
                    out,
                    "    {} sha256:{}  {}",
                    if file.executable { "x" } else { "-" },
                    file.digest,
                    escape(&file.path)
                );
            }
        }
        if !self.symlinks.is_empty() {
            line!(out, "  symlinks");
            for link in &self.symlinks {
                line!(
                    out,
                    "    {} -> {}",
                    escape(&link.path),
                    escape(&link.target)
                );
            }
        }
        if !self.needs.is_empty() {
            line!(out, "  needs");
            for need in &self.needs {
                line!(out, "    {}  {}", need.digest, escape(&need.name));
            }
        }
        digest_lines(out, "dependency projects", &self.dependency_projects);
        digest_lines(out, "manifests", &self.manifests);
        digest_lines(out, "lockfiles", &self.lockfiles);
        digest_lines(out, "global", &self.global);
        if !self.outputs.is_empty() {
            line!(out, "  outputs");
            for glob in &self.outputs {
                line!(out, "    {}", escape(glob));
            }
        }
        line!(out, "  environment");
        for var in &self.env.hashed {
            match &var.digest {
                Some(digest) if var.set => {
                    line!(
                        out,
                        "    hashed {} sha256:{digest} (the value is not printed)",
                        escape(&var.name)
                    );
                }
                Some(_) | None => {
                    line!(out, "    hashed {} not set", escape(&var.name));
                }
            }
        }
        for name in &self.env.passed {
            line!(out, "    passed {} (value not hashed)", escape(name));
        }
        for file in &self.env.files {
            line!(
                out,
                "    file sha256:{}  {}",
                file.digest,
                escape(&file.name)
            );
        }
        for name in &self.env.allowlist_set {
            line!(out, "    allowlist {} (not hashed)", escape(name));
        }
        line!(out, "  not in the key");
        for left in &self.left_out {
            line!(out, "    {}: {}", escape(&left.what), escape(&left.why));
        }
        for warning in &self.warnings {
            line!(
                out,
                "  warning {}: {}",
                warning.code,
                escape(&warning.message)
            );
        }
    }
}
