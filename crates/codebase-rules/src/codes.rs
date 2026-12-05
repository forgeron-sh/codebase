//! The error codes of the rules (`CBK-03xx`, design/10 section 4). `CBK-030x` are mistakes in
//! the way a rule is written (the contract is invalid, exit 2); `CBK-031x` and after are
//! findings.

/// A selector (`for`, `from`, `to`) that cannot be parsed.
pub const SELECTOR: &str = "CBK-0300";
/// A regular expression that does not compile.
pub const PATTERN: &str = "CBK-0301";
/// An argument of a primitive that means nothing (`of = "project.colour"`).
pub const ARGUMENT: &str = "CBK-0302";
/// An expression (`expr`) with a syntax error.
pub const EXPRESSION: &str = "CBK-0303";

/// A file a project must have is missing.
pub const REQUIRES: &str = "CBK-0310";
/// A file a project must not have is present.
pub const FORBIDS: &str = "CBK-0311";
/// A project is not mentioned where it must be.
pub const MENTION: &str = "CBK-0312";
/// A file does not contain the text it must.
pub const FILE_CONTAINS: &str = "CBK-0313";
/// A file does not match the expression it must.
pub const FILE_MATCHES: &str = "CBK-0314";
/// A value of a JSON file is not what it must be.
pub const JSON_PATH: &str = "CBK-0315";
/// A value of a TOML file is not what it must be.
pub const TOML_PATH: &str = "CBK-0316";
/// A dependency a `deny` rule forbids.
pub const DEPS_DENY: &str = "CBK-0317";
/// A dependency an `allow_only` rule does not list.
pub const DEPS_ALLOW_ONLY: &str = "CBK-0318";
/// A version that is not exact.
pub const VERSIONS: &str = "CBK-0319";
/// An outbound licence that is not the one declared.
pub const LICENCE: &str = "CBK-0320";
/// A toolchain pin that is not exact or not consistent.
pub const TOOLCHAIN: &str = "CBK-0321";
/// A commit message that is not a Conventional Commit.
pub const COMMIT_MSG: &str = "CBK-0322";
/// A project without an owner in CODEOWNERS.
pub const CODEOWNERS: &str = "CBK-0323";
/// A required capability that no engine provides (MIS-0099, `docs/capabilities.md`).
pub const CAPABILITY_MISSING: &str = "CBK-0326";
/// A file over the size a `max_size` rule allows.
pub const MAX_SIZE: &str = "CBK-0324";
/// A file with a text a `forbids_content` rule forbids.
pub const FORBIDS_CONTENT: &str = "CBK-0325";

/// A waiver that has expired (an error that names its owner).
pub const WAIVER_EXPIRED: &str = "CBK-0330";
/// A waiver that matches nothing.
pub const WAIVER_UNUSED: &str = "CBK-0331";
/// A waiver of a locked rule.
pub const WAIVER_LOCKED: &str = "CBK-0332";

/// A rule of a level this version does not evaluate.
pub const NOT_EVALUATED: &str = "CBK-0340";
/// `extends` is not resolved by this version.
pub const EXTENDS: &str = "CBK-0341";

/// A finding a delegated tool reported, mapped from its output.
pub const DELEGATE_FINDING: &str = "CBK-0350";
/// A delegated task that failed, with nothing in its output to map (or that timed out).
pub const DELEGATE_FAILED: &str = "CBK-0351";
/// The self-test of a delegate rule fails: the rule is not certified.
pub const DELEGATE_SELFTEST: &str = "CBK-0352";
/// The output of a delegated task is not what `parse` expects.
pub const DELEGATE_OUTPUT: &str = "CBK-0353";

/// A project for which the expression of a level-2 rule is false.
pub const EXPR_FALSE: &str = "CBK-0360";
/// An expression that cannot be evaluated for a project (an error, a budget exceeded, a value
/// that is not a bool): a failure of the rule, never a pass.
pub const EXPR_ERROR: &str = "CBK-0361";

/// A `when` of a workflow step that cannot be evaluated, or that names something the `when`
/// API does not bind (MIS-0051, `docs/plan.md`).
pub const WHEN_ERROR: &str = "CBK-0362";
/// A `when` whose result is not a bool.
pub const WHEN_NOT_BOOL: &str = "CBK-0363";
/// A `when` that exceeds the budget of iterations or the deadline of an evaluation.
pub const WHEN_BUDGET: &str = "CBK-0364";
/// A `when` that is not CEL: a code of the contract, here for the one place that reports it.
pub use codebase_model::contract::codes::WHEN_SYNTAX;
/// The codes of the evaluation of a `when`, in order.
pub const WHEN: [&str; 3] = [WHEN_ERROR, WHEN_NOT_BOOL, WHEN_BUDGET];
