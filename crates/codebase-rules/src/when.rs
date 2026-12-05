//! The `when` of a workflow step (DEC-0058, MIS-0051): a CEL expression that decides whether a
//! step instance runs. It is evaluated by the same engine, with the same budget and deadline as
//! a level-2 rule (DEC-0049), but it sees its own API, [`WHEN_API`] (version 1), and nothing of
//! the rule API:
//!
//! | Name | Type |
//! | --- | --- |
//! | `env` | the variables named in `pass` or `hashed` of `[env]` that are set |
//! | `ci` | a bool |
//! | `git` | `{branch, sha}` (`branch` is `""` when `HEAD` is detached) |
//! | `platform` | `{id, os, arch}` of the run's platform |
//! | `workflow` | the name of the workflow |
//! | `matrix` | the values of the instance, by axis (empty without a `matrix`) |
//! | `affected` | a bool |
//! | `hook` | the git event of a hook run (`"pre-commit"`), `""` outside a hook run (MIS-0094) |
//! | `staged` | `{count}` of the staged paths, and `staged.any(glob)`, `staged.all(glob)`; empty outside a hook run |
//!
//! There is no function of the machine: no clock, no file, no network, no process. The values
//! are given by the caller ([`WhenValues`]); nothing here reads the environment. A name that is
//! not in the table is an error even where short-circuit evaluation would never reach it, and
//! so is a result that is not a bool.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cel::common::ast::{Expr as Node, LiteralValue, operators};
use cel::common::value::Val;
use cel::parser::Expression;
use cel::{Context, Env, ExecutionError, Interrupt, RuntimeOptions, Value, to_value};
use serde_json::json;

use crate::codes;
use crate::expr::{self, Expr, children, describe, position};

/// The version of the API a `when` sees.
pub const WHEN_API: u32 = 1;

/// How long one evaluation may take on the wall clock; the budget of
/// [`crate::MAX_ITERATIONS`] is what stops a runaway expression the same way on every machine.
const DEADLINE: Duration = Duration::from_secs(2);

/// How long all the `when` evaluations of one plan may take together on the wall clock
/// (MIS-0060): past it the plan stops with [`codes::WHEN_BUDGET`] (`docs/plan.md`).
pub const PLAN_DEADLINE: Duration = Duration::from_secs(10);

/// The values the caller gathers for every `when` of a run: the same for each instance.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WhenValues {
    /// The variables named in `pass` or `hashed` of `[env]` that are set in the environment,
    /// by name. Nothing else of the environment is here.
    pub env: BTreeMap<String, String>,
    /// `CI` is set and is neither empty nor `false` nor `0`.
    pub ci: bool,
    /// The short name of `HEAD`'s branch; empty when `HEAD` is detached.
    pub git_branch: String,
    /// The full id of `HEAD`; empty when there is no commit yet.
    pub git_sha: String,
    /// The id of the run's platform.
    pub platform_id: String,
    pub platform_os: String,
    pub platform_arch: String,
    /// The git event of the hook that runs the plan; empty outside a hook run (MIS-0094).
    pub hook: String,
    /// The paths staged in the index, relative to the root, sorted; empty outside a hook run.
    pub staged: Vec<String>,
}

/// What differs from one instance to the next.
#[derive(Clone, Copy, Debug)]
pub struct WhenInstance<'a> {
    /// The name of the workflow.
    pub workflow: &'a str,
    /// The values of the instance, by axis.
    pub matrix: &'a BTreeMap<String, String>,
    /// Without `--affected`, true; with it, whether the instance selects an affected task.
    pub affected: bool,
}

/// What an expression can read: the names of `env`, and which fields of the other bindings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WhenUses {
    /// The names of `env` it reads (never a value).
    pub env: BTreeSet<String>,
    pub ci: bool,
    pub affected: bool,
    pub workflow: bool,
    /// It reads `hook`.
    pub hook: bool,
    /// It reads `staged`.
    pub staged: bool,
    /// The fields of `git` it reads: `branch`, `sha`.
    pub git: BTreeSet<&'static str>,
    /// The fields of `platform` it reads: `id`, `os`, `arch`.
    pub platform: BTreeSet<&'static str>,
    /// The axes of `matrix` it reads, or `*` when it reads the whole map.
    pub matrix: BTreeSet<String>,
}

/// Why a `when` cannot be used: the code, what, and where in the expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhenError {
    pub code: &'static str,
    pub what: String,
    /// 1-based line and column in the expression, when the error is about a place of it.
    pub position: Option<(usize, usize)>,
}

impl WhenError {
    fn new(code: &'static str, what: impl Into<String>, position: Option<(usize, usize)>) -> Self {
        Self {
            code,
            what: what.into(),
            position,
        }
    }

    /// `what`, with ` at line:column of the expression` when the error has a place.
    #[must_use]
    pub fn describe(&self) -> String {
        match self.position {
            Some((line, column)) => format!("{} at {line}:{column} of the expression", self.what),
            None => self.what.clone(),
        }
    }
}

impl std::fmt::Display for WhenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.describe())
    }
}

impl std::error::Error for WhenError {}

/// A read of `env` found without running the expression: the name when it is written as a
/// literal (`env.NAME`, `env["NAME"]`), `None` when it is not, and where it is.
pub type EnvRead = (Option<String>, Option<(usize, usize)>);

/// A `when` expression, compiled.
pub struct When {
    expr: Expr,
}

/// Compiles a `when`.
///
/// # Errors
///
/// [`codes::WHEN_SYNTAX`]: the text is not a CEL expression, with the first position wrong.
pub fn compile(text: &str) -> Result<When, WhenError> {
    if text.trim().is_empty() {
        return Err(WhenError::new(
            codes::WHEN_SYNTAX,
            "the expression is empty",
            None,
        ));
    }
    expr::compile(text)
        .map(|expr| When { expr })
        .map_err(|what| {
            let position = what.split_once(": ").and_then(|(place, _)| {
                let (line, column) = place.split_once(':')?;
                Some((line.parse().ok()?, column.parse().ok()?))
            });
            WhenError::new(codes::WHEN_SYNTAX, what, position)
        })
}

impl When {
    /// The reads of `env`, by name, or `None` for a read that cannot be named: `env[x]` with
    /// anything but a literal string, and `env` used as a whole. Nothing is run.
    #[must_use]
    pub fn env_reads(&self) -> Vec<EnvRead> {
        let operands = self.operands();
        let mut found = Vec::new();
        self.walk(&mut |node, _| match &node.expr {
            Node::Select(select) if is_ident(&select.operand, "env") => {
                found.push((
                    Some(select.field.clone()),
                    self.expr.offset_of(node, Some(&select.field)),
                ));
            }
            Node::Call(call)
                if call.func_name == operators::INDEX
                    && call.args.first().is_some_and(|a| is_ident(a, "env")) =>
            {
                let name = match call.args.get(1).map(|a| &a.expr) {
                    Some(Node::Literal(LiteralValue::String(key))) => Some(key.inner().to_owned()),
                    _ => None,
                };
                found.push((name, self.expr.offset_of(node, None)));
            }
            Node::Ident(name) if name == "env" && !operands.contains(&node.id) => {
                found.push((None, self.expr.offset_of(node, None)));
            }
            Node::Ident(_)
            | Node::Select(_)
            | Node::Call(_)
            | Node::Comprehension(_)
            | Node::List(_)
            | Node::Literal(_)
            | Node::Map(_)
            | Node::Struct(_)
            | Node::Unspecified => {}
        });
        found
    }

    /// What the expression reads of each binding.
    #[must_use]
    pub fn uses(&self) -> WhenUses {
        let mut uses = WhenUses::default();
        let operands = self.operands();
        self.walk(&mut |node, bound| match &node.expr {
            Node::Select(select) => {
                if let Node::Ident(name) = &select.operand.expr {
                    note_field(&mut uses, name, &select.field);
                }
            }
            Node::Call(call) if call.func_name == operators::INDEX => {
                if let Some(Node::Ident(name)) = call.args.first().map(|a| &a.expr) {
                    match call.args.get(1).map(|a| &a.expr) {
                        Some(Node::Literal(LiteralValue::String(key))) => {
                            note_field(&mut uses, name, key.inner());
                        }
                        // Indexed by something that is no literal: any field may be read.
                        _ => note_whole(&mut uses, name),
                    }
                }
            }
            Node::Ident(name) if !bound.contains(name) && !operands.contains(&node.id) => {
                note_whole(&mut uses, name);
            }
            Node::Ident(_)
            | Node::Call(_)
            | Node::Comprehension(_)
            | Node::List(_)
            | Node::Literal(_)
            | Node::Map(_)
            | Node::Struct(_)
            | Node::Unspecified => {}
        });
        uses
    }

    /// The ids of the nodes that are the operand of a field read or the first argument of an
    /// index: those identifiers are read field by field, not as a whole.
    fn operands(&self) -> BTreeSet<u64> {
        let mut ids = BTreeSet::new();
        self.walk(&mut |node, _| match &node.expr {
            Node::Select(select) => {
                ids.insert(select.operand.id);
            }
            Node::Call(call) if call.func_name == operators::INDEX => {
                if let Some(first) = call.args.first() {
                    ids.insert(first.id);
                }
            }
            Node::Ident(_)
            | Node::Call(_)
            | Node::Comprehension(_)
            | Node::List(_)
            | Node::Literal(_)
            | Node::Map(_)
            | Node::Struct(_)
            | Node::Unspecified => {}
        });
        ids
    }

    /// Calls `visit` for every node, with the names bound by the comprehensions around it.
    fn walk(&self, visit: &mut dyn FnMut(&Expression, &[String])) {
        let mut bound: Vec<String> = Vec::new();
        walk(self.expr.program().expression(), &mut bound, visit);
    }

    /// Evaluates the expression for one instance.
    ///
    /// # Errors
    ///
    /// [`codes::WHEN_ERROR`] when it cannot be evaluated or names something the API does not
    /// have, [`codes::WHEN_NOT_BOOL`] when the result is not a bool, [`codes::WHEN_BUDGET`]
    /// when the budget of iterations or the deadline is exceeded.
    pub fn evaluate(
        &self,
        values: &WhenValues,
        instance: &WhenInstance<'_>,
    ) -> Result<bool, WhenError> {
        self.evaluate_until(values, instance, None)
    }

    /// [`When::evaluate`], stopped at `until` too when it comes before the deadline of one
    /// evaluation: the total deadline of the `when` of a plan (MIS-0060).
    ///
    /// # Errors
    ///
    /// As [`When::evaluate`]; past `until`, [`codes::WHEN_BUDGET`].
    pub fn evaluate_until(
        &self,
        values: &WhenValues,
        instance: &WhenInstance<'_>,
        until: Option<Instant>,
    ) -> Result<bool, WhenError> {
        // A name outside the API is an error even where evaluation would never reach it.
        let mut unknown: Option<(String, Option<(usize, usize)>)> = None;
        self.walk(&mut |node, bound| {
            if let Node::Ident(name) = &node.expr
                && unknown.is_none()
                && !bound.contains(name)
                && !BINDINGS.contains(&name.as_str())
            {
                unknown = Some((name.clone(), self.expr.offset_of(node, None)));
            }
        });
        if let Some((name, position)) = unknown {
            return Err(WhenError::new(
                codes::WHEN_ERROR,
                format!("`{name}` is not part of the API of `when` (version {WHEN_API})"),
                position,
            ));
        }
        let internal = |what: &str, error: &dyn std::fmt::Display| {
            WhenError::new(
                codes::WHEN_ERROR,
                format!("internal error: cannot build the `when` API: {what}: {error}"),
                None,
            )
        };
        let mut options = RuntimeOptions::default();
        options = options.with_max_iterations(crate::MAX_ITERATIONS);
        let mut env = Env::stdlib();
        env.set_options(options);
        let own = Instant::now()
            .checked_add(DEADLINE)
            .unwrap_or_else(Instant::now);
        let deadline = Deadline {
            until: until.map_or(own, |until| until.min(own)),
            polls: AtomicUsize::new(0),
        };
        let mut context = Context::with_env(Arc::new(env));
        let bindings = [
            ("env", json!(values.env)),
            ("ci", json!(values.ci)),
            (
                "git",
                json!({"branch": values.git_branch, "sha": values.git_sha}),
            ),
            (
                "platform",
                json!({
                    "id": values.platform_id,
                    "os": values.platform_os,
                    "arch": values.platform_arch,
                }),
            ),
            ("hook", json!(values.hook)),
            ("staged", json!({"count": values.staged.len()})),
            ("workflow", json!(instance.workflow)),
            ("matrix", json!(instance.matrix)),
            ("affected", json!(instance.affected)),
        ];
        for (name, value) in &bindings {
            let value = to_value(value).map_err(|e| internal(name, &e))?;
            let value = Box::<dyn Val>::try_from(value).map_err(|e| internal(name, &e))?;
            context.add_variable_as_val(*name, value);
        }
        for (name, all) in [("staged.any", false), ("staged.all", true)] {
            let staged = values.staged.clone();
            context
                .add_function(name, move |glob: Arc<String>| {
                    let matching = |path: &String| codebase_model::glob_matches(&glob, path);
                    // `all` of nothing is false: a hook with nothing staged has no file for
                    // an expression to say "every file is".
                    if all {
                        !staged.is_empty() && staged.iter().all(matching)
                    } else {
                        staged.iter().any(matching)
                    }
                })
                .map_err(|e| internal(name, &e))?;
        }
        context.set_interrupt(&deadline);
        match self.expr.program().execute(&context) {
            Ok(Value::Bool(value)) => Ok(value),
            Ok(other) => Err(WhenError::new(
                codes::WHEN_NOT_BOOL,
                format!("the expression gave a {}, not a bool", other.type_of()),
                None,
            )),
            Err(error) => Err(self.failure(&error, values)),
        }
    }

    /// The error of an evaluation; a key of `env` that is declared but not set says how to
    /// test it (MIS-0060).
    fn failure(&self, error: &ExecutionError, values: &WhenValues) -> WhenError {
        let mut found = failure(&self.expr, error);
        if let ExecutionError::NoSuchKey(key) = error
            && !values.env.contains_key(key.as_str())
            && self
                .env_reads()
                .iter()
                .any(|(name, _)| name.as_deref() == Some(key.as_str()))
        {
            found.what = format!(
                "{}: `env.{key}` is declared but not set: use has(env.{key})",
                found.what
            );
        }
        found
    }
}

fn is_ident(node: &Expression, wanted: &str) -> bool {
    matches!(&node.expr, Node::Ident(name) if name == wanted)
}

/// The names the API binds.
const BINDINGS: [&str; 9] = [
    "env", "ci", "git", "platform", "workflow", "matrix", "affected", "hook", "staged",
];

struct Deadline {
    until: Instant,
    polls: AtomicUsize,
}

impl Interrupt for Deadline {
    fn is_interrupted(&self) -> bool {
        self.polls
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(256)
            && Instant::now() >= self.until
    }
}

#[expect(clippy::wildcard_enum_match_arm)]
fn failure(expr: &Expr, error: &ExecutionError) -> WhenError {
    let at = position(expr, error);
    match error {
        ExecutionError::IterationBudgetExceeded { limit } => WhenError::new(
            codes::WHEN_BUDGET,
            format!("the budget of {limit} iterations is exceeded"),
            at,
        ),
        ExecutionError::Interrupted => WhenError::new(
            codes::WHEN_BUDGET,
            "the evaluation took too long and was stopped",
            at,
        ),
        ExecutionError::UndeclaredReference(name) => WhenError::new(
            codes::WHEN_ERROR,
            format!("`{name}` is not part of the API of `when` (version {WHEN_API})"),
            at,
        ),
        other => WhenError::new(codes::WHEN_ERROR, describe(other), at),
    }
}

fn walk(node: &Expression, bound: &mut Vec<String>, visit: &mut dyn FnMut(&Expression, &[String])) {
    visit(node, bound);
    if let Node::Comprehension(c) = &node.expr {
        walk(&c.iter_range, bound, visit);
        walk(&c.accu_init, bound, visit);
        let before = bound.len();
        bound.push(c.iter_var.clone());
        bound.extend(c.iter_var2.clone());
        bound.push(c.accu_var.clone());
        for inner in [&c.loop_cond, &c.loop_step, &c.result] {
            walk(inner, bound, visit);
        }
        bound.truncate(before);
        return;
    }
    let mut kids: Vec<&Expression> = Vec::new();
    children(node, &mut kids);
    for kid in kids {
        walk(kid, bound, visit);
    }
}

fn note_field(uses: &mut WhenUses, binding: &str, field: &str) {
    match binding {
        "env" => {
            uses.env.insert(field.to_owned());
        }
        "git" => match field {
            "branch" => {
                uses.git.insert("branch");
            }
            "sha" => {
                uses.git.insert("sha");
            }
            _ => {}
        },
        "platform" => match field {
            "id" => {
                uses.platform.insert("id");
            }
            "os" => {
                uses.platform.insert("os");
            }
            "arch" => {
                uses.platform.insert("arch");
            }
            _ => {}
        },
        "matrix" => {
            uses.matrix.insert(field.to_owned());
        }
        "ci" => uses.ci = true,
        "affected" => uses.affected = true,
        "workflow" => uses.workflow = true,
        "hook" => uses.hook = true,
        "staged" => uses.staged = true,
        _ => {}
    }
}

fn note_whole(uses: &mut WhenUses, binding: &str) {
    match binding {
        "git" => uses.git.extend(["branch", "sha"]),
        "platform" => uses.platform.extend(["id", "os", "arch"]),
        "matrix" => {
            uses.matrix.insert("*".to_owned());
        }
        "ci" => uses.ci = true,
        "affected" => uses.affected = true,
        "workflow" => uses.workflow = true,
        "hook" => uses.hook = true,
        "staged" => uses.staged = true,
        _ => {}
    }
}
