//! The error standard of DEC-0039 (design/10 section 4): a code, what, why, how to fix,
//! a docs link and a location. The first line of a rendered error is self-sufficient.

use std::ops::Range;

/// The error codes of the contract (`CBK-01xx`, `CBK-0539` for the workflows and `CBK-0560`
/// for `reports`).
pub mod codes {
    /// The contract file cannot be read (reported by the caller, which does the I/O).
    pub const UNREADABLE: &str = "CBK-0100";
    /// The file is not valid TOML.
    pub const SYNTAX: &str = "CBK-0101";
    /// A key the schema does not know.
    pub const UNKNOWN_KEY: &str = "CBK-0102";
    /// Two kinds can match the same path.
    pub const OVERLAPPING_KINDS: &str = "CBK-0103";
    /// `schema` is missing.
    pub const MISSING_SCHEMA: &str = "CBK-0104";
    /// `schema` is not an integer.
    pub const SCHEMA_NOT_INTEGER: &str = "CBK-0105";
    /// `schema` is an integer this version does not read.
    pub const UNSUPPORTED_SCHEMA: &str = "CBK-0106";
    /// A value of the wrong type, or a missing required key.
    pub const INVALID_TYPE: &str = "CBK-0107";
    /// A value of the right type that is not acceptable.
    pub const INVALID_VALUE: &str = "CBK-0108";
    /// Two entries with the same id.
    pub const DUPLICATE_ID: &str = "CBK-0109";
    /// A waiver without `rule`, `expires` or `owner`.
    pub const WAIVER_INCOMPLETE: &str = "CBK-0110";
    /// A waiver whose `expires` is in the past.
    pub const WAIVER_EXPIRED: &str = "CBK-0111";
    /// A waiver that lasts longer than the policy allows.
    pub const WAIVER_TOO_LONG: &str = "CBK-0112";
    /// A waiver date that is not `YYYY-MM-DD`.
    pub const INVALID_DATE: &str = "CBK-0113";
    /// Keys that exclude each other, or none of a required group.
    pub const EXCLUSIVE_KEYS: &str = "CBK-0114";
    /// A toolchain version that is not exact.
    pub const NOT_EXACT_VERSION: &str = "CBK-0115";
    /// `[cache] enabled = true`: a repository cannot turn the task cache on (MIS-0061,
    /// DEC-0066, `docs/cache.md`).
    pub const CACHE_ON: &str = "CBK-0613";
    /// A `[hooks]` entry of `pre-commit` or `commit-msg` that is no built-in step (MIS-0090).
    pub const HOOK_STEP: &str = "CBK-0116";
    /// A step of a hook with a `scope` or `fix` that is not valid, or one of a workflow
    /// (MIS-0094).
    pub const HOOK_SCOPE: &str = "CBK-0117";
    /// A `staged` variant of a task that cannot run (MIS-0094).
    pub const STAGED_VARIANT: &str = "CBK-0118";
    /// A key locked by an earlier layer was changed.
    pub const LOCKED: &str = "CBK-0120";
    /// A locked rule was waived.
    pub const LOCKED_WAIVER: &str = "CBK-0121";
    /// A workflow with no steps, named like a task, with a step that names a workflow or a
    /// `codebase:` step that is no built-in (MIS-0033, `docs/plan.md`).
    pub const WORKFLOW: &str = "CBK-0539";
    /// A `reports` entry of a task that is not `junit:<glob>` with a relative glob that does
    /// not leave the project (MIS-0041, `docs/run.md`).
    pub const REPORTS: &str = "CBK-0560";
    /// A step table whose `id` is not valid (MIS-0050, `docs/plan.md`).
    pub const STEP_ID: &str = "CBK-0566";
    /// Two steps of a workflow with one id, or a table with the text of a string step.
    pub const STEP_DUPLICATE: &str = "CBK-0567";
    /// A `needs` entry of a step that names no step of the workflow.
    pub const STEP_UNKNOWN_NEED: &str = "CBK-0568";
    /// A step that needs itself.
    pub const STEP_SELF_NEED: &str = "CBK-0569";
    /// Steps that need each other in a cycle.
    pub const STEP_CYCLE: &str = "CBK-0570";
    /// A gate (`targets = []`) with no `needs`.
    pub const STEP_GATE: &str = "CBK-0571";
    /// An empty string in the `targets` of a step.
    pub const STEP_EMPTY_TARGET: &str = "CBK-0572";
    /// An axis of a `matrix` whose name is not valid, or a `matrix` of more than 4 axes
    /// (MIS-0051, DEC-0058).
    pub const MATRIX_AXIS: &str = "CBK-0573";
    /// The values of an axis: none, a duplicate, one that is not valid, too many, or not a
    /// list of strings.
    pub const MATRIX_VALUES: &str = "CBK-0574";
    /// The `project` axis of a `matrix` is not a selector (a string that reads as one).
    pub const MATRIX_PROJECT: &str = "CBK-0575";
    /// The `platform` axis of a `matrix` names an id that is not a platform.
    pub const MATRIX_PLATFORM: &str = "CBK-0576";
    /// A `matrix` on a gate (`targets = []`).
    pub const MATRIX_GATE: &str = "CBK-0577";
    /// A `when` that is not a CEL expression.
    pub const WHEN_SYNTAX: &str = "CBK-0578";
    /// A `matrix` on a step whose targets include a built-in step (`codebase:check`), which is
    /// planned once for the whole run (MIS-0060).
    pub const MATRIX_BUILTIN: &str = "CBK-0554";
    /// A `when` that reads a name of `env` that `[env]` does not declare, or indexes `env`
    /// with anything but a literal string.
    pub const WHEN_ENV: &str = "CBK-0579";
    /// A capability that no layer defines: named by the contract, `requires_capabilities` or an
    /// engine's `provides` (MIS-0093, `docs/capabilities.md`).
    pub const CAPABILITY_UNKNOWN: &str = "CBK-0650";
    /// A command template with a placeholder other than `{files}`, `{project}` and `{config}`,
    /// or with a brace that closes nothing.
    pub const ENGINE_PLACEHOLDER: &str = "CBK-0651";
    /// A parser that is not one of the list, or the options it needs missing or unknown.
    pub const ENGINE_PARSER: &str = "CBK-0652";
    /// A mode table the capability does not allow, for a capability the engine does not
    /// provide, or a provided capability with no mode table.
    pub const ENGINE_MODE: &str = "CBK-0653";
    /// `engine` of `[capabilities.*]` written as a list: one engine per capability for now.
    pub const ENGINE_LIST: &str = "CBK-0654";
    /// A capability or engine file whose name is not the name of the file, or that two files
    /// of one layer define.
    pub const CAPABILITY_FILE: &str = "CBK-0655";
    /// The codes of `matrix` and `when`, in order (MIS-0051).
    pub const MATRIX: [&str; 7] = [
        MATRIX_AXIS,
        MATRIX_VALUES,
        MATRIX_PROJECT,
        MATRIX_PLATFORM,
        MATRIX_GATE,
        WHEN_SYNTAX,
        WHEN_ENV,
    ];
    /// The codes of the steps of a workflow, in order (MIS-0050).
    pub const STEPS: [&str; 7] = [
        STEP_ID,
        STEP_DUPLICATE,
        STEP_UNKNOWN_NEED,
        STEP_SELF_NEED,
        STEP_CYCLE,
        STEP_GATE,
        STEP_EMPTY_TARGET,
    ];
}

/// Where the documentation of the codes will live. A placeholder host until the product
/// has a domain (`design/10` section 4 writes `https://<domain>/e/CBK-nnnn`).
const DOCS_BASE: &str = "https://docs.codebase.invalid/e/";

/// A place in the source: 1-based line and column (in characters) and the length of the
/// marked text (in characters, on the first line).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub line: u32,
    pub column: u32,
    pub length: u32,
}

impl Location {
    /// The location of a byte range of `source`. The range is clamped to the source.
    #[must_use]
    pub fn of_span(source: &str, span: &Range<usize>) -> Self {
        let start = span.start.min(source.len());
        let end = span.end.clamp(start, source.len());
        let before = source.get(..start).unwrap_or("");
        let line = before.matches('\n').count() + 1;
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let column = before.get(line_start..).map_or(0, |s| s.chars().count()) + 1;
        let marked = source.get(start..end).unwrap_or("");
        let length = marked
            .chars()
            .take_while(|c| *c != '\n' && *c != '\r')
            .count()
            .max(1);
        Self {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: u32::try_from(column).unwrap_or(u32::MAX),
            length: u32::try_from(length).unwrap_or(u32::MAX),
        }
    }
}

/// One error, with everything DEC-0039 asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// `CBK-01xx`.
    pub code: &'static str,
    /// What failed, one line, the subject first.
    pub what: String,
    /// The rule or invariant, one line.
    pub why: String,
    /// How to fix it: an edit, a command, or both.
    pub fix: String,
    /// The stable documentation link of the code.
    pub docs: String,
    /// Where, when there is a place in the source.
    pub location: Option<Location>,
}

impl Diagnostic {
    #[must_use]
    pub fn new(
        code: &'static str,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
        location: Option<Location>,
    ) -> Self {
        Self {
            code,
            what: what.into(),
            why: why.into(),
            fix: fix.into(),
            docs: format!("{DOCS_BASE}{code}"),
            location,
        }
    }

    /// The text for a terminal. `file` is the name to show; `source` is the text the
    /// location points into.
    ///
    /// ```text
    /// error[CBK-0102]: unknown key `pathz` in `kinds.app`; did you mean `paths`?
    ///   --> codebase.toml:4:1
    ///    |
    ///  4 | pathz = ["apps/*"]
    ///    | ^^^^^
    ///    = why: ...
    ///    = fix: ...
    ///    = docs: ...
    /// ```
    #[must_use]
    pub fn render(&self, file: &str, source: &str) -> String {
        let mut out = format!("error[{}]: {}\n", self.code, self.what);
        let mut pad = String::from(" ");
        if let Some(location) = self.location {
            let number = location.line.to_string();
            pad = " ".repeat(number.len() + 2);
            let text = source
                .lines()
                .nth(usize::try_from(location.line.saturating_sub(1)).unwrap_or(usize::MAX))
                .unwrap_or("");
            let indent =
                " ".repeat(usize::try_from(location.column.saturating_sub(1)).unwrap_or(0));
            let marks = "^".repeat(usize::try_from(location.length).unwrap_or(1));
            out.push_str(&format!(
                "{pad}--> {file}:{}:{}\n{pad}|\n {number} | {text}\n{pad}| {indent}{marks}\n",
                location.line, location.column
            ));
        }
        out.push_str(&format!("{pad}= why: {}\n", self.why));
        out.push_str(&format!("{pad}= fix: {}\n", self.fix));
        out.push_str(&format!("{pad}= docs: {}\n", self.docs));
        out
    }
}
