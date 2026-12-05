//! Level 2: a rule that is a CEL expression over the workspace model (design/03 section 4.1,
//! DEC-0049).
//!
//! The expression is evaluated for each project the rule selects, and must be `true`. It sees
//! the API [`EXPR_API`] (version 1) and nothing else:
//!
//! | Name | Type |
//! | --- | --- |
//! | `project` | `{id, path, name, kind, tags, languages, aliases}` (`kind` is `""` when unclassified) |
//! | `ws.projects` | every project, the same shape as `project` |
//! | `ws.edges` | every edge, `{from, to, scope, version_req, ecosystem, source, line}` |
//! | `ws.files` | every file of the repository, as a path |
//! | `ws.exists(path)` | whether `path` is a file, or a directory with files under it |
//! | `ws.read(path)` | the text of a file of the repository |
//! | `ws.read_json(path)`, `ws.read_toml(path)` | the parsed file |
//!
//! `ws.projects`, `ws.edges` and `ws.files` are variables bound once, never functions that copy
//! a list at each call. The manifests, dependencies, licences and owners of a project are not
//! part of the model: a rule reads the manifest with `ws.read_json` or `ws.read_toml`.
//!
//! An expression cannot loop (no recursion, no user functions; the macros `all`, `exists`,
//! `filter` and `map` are the only repetition), allocate without bound or reach the machine: no
//! environment, no clock, no network, and files only through [`FileSource`]. A run is also
//! bounded by a budget of [`MAX_ITERATIONS`] comprehension iterations and by a wall-clock
//! deadline; exceeding either is a finding, not a crash. An expression that cannot be evaluated
//! is a finding at the severity of the rule, with a position in the expression when there is
//! one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use cel::Interrupt;
use cel::common::ast::{EntryExpr, Expr as Node};
use cel::common::value::{CowVal, Val};
use cel::context::VariableResolver;
use cel::parser::Expression;
use cel::{Context, Env, ExecutionError, Program, RuntimeOptions, Value, to_value};
use codebase_model::{CONTRACT_FILE, Finding, Locator, Project, Step};
use serde_json::json;

use crate::codes;
use crate::index::{Ctx, FileIndex};
use crate::meta::{Meta, Place};
use crate::{Failure, Selector};

/// The version of the API an expression sees. Rules written for `api = 1` keep their meaning
/// when a later version adds names or changes them: the version is part of the contract of the
/// engine, and there is one version today.
pub const EXPR_API: u32 = 1;

/// How many comprehension iterations (`all`, `exists`, `filter`, `map`, nested ones included)
/// one evaluation may make.
pub const MAX_ITERATIONS: u64 = 200_000;

/// How long one evaluation may take on the wall clock. The budget above is what stops a
/// runaway expression on every machine alike; this is the last guard.
const DEADLINE: Duration = Duration::from_secs(2);

/// How many times an evaluation is run again because it asked for files not loaded yet.
const MAX_ROUNDS: usize = 8;

/// A rule's expression, compiled.
pub(crate) struct Expr {
    program: Program,
    text: String,
}

impl Expr {
    pub(crate) fn program(&self) -> &Program {
        &self.program
    }

    /// `line:column` (1-based) where `node` is written, or where its `field` is for a field
    /// read.
    pub(crate) fn offset_of(
        &self,
        node: &Expression,
        field: Option<&str>,
    ) -> Option<(usize, usize)> {
        let (start, _) = self.program.source_info().offset_for(node.id)?;
        locate(&self.text, start as usize, field)
    }
}

/// The longest expression, in bytes, that is parsed: a level-2 rule and a `when` alike
/// (MIS-0060). Longer is a contract error before the parser sees it.
pub const MAX_EXPR_BYTES: usize = 8192;

/// The deepest nesting of an expression that is parsed (MIS-0060): each open parenthesis,
/// bracket or brace, each link of a chain of field reads, calls and indexes
/// (`a.map(...).map(...)` counts one per call) and each arithmetic or comparison operator of a
/// term (`1 + 1 + 1`) is a level; `&&`, `||`, `?`, `:` and `,` start a new term. The parser and
/// the evaluator recurse once per level, so this bounds their stack; it also bounds a chain of
/// `map` calls that doubles a string at each call (4 MiB at the bound), which one
/// evaluation's deadline cannot stop since it does not interrupt one allocation.
pub const MAX_EXPR_DEPTH: usize = 24;

/// Whether `text` is within [`MAX_EXPR_BYTES`] and [`MAX_EXPR_DEPTH`], read without the parser:
/// the strings (quoted, triple-quoted, raw) and `//` comments are skipped. The error names the
/// bound and its value; a depth error starts with the `line:column` where the bound is passed.
///
/// # Errors
///
/// The text is longer than [`MAX_EXPR_BYTES`], or nests deeper than [`MAX_EXPR_DEPTH`].
pub fn bounded(text: &str) -> Result<(), String> {
    if text.len() > MAX_EXPR_BYTES {
        return Err(format!(
            "the expression is {} bytes long, over the bound of {MAX_EXPR_BYTES} bytes of an expression",
            text.len()
        ));
    }
    let bytes = text.as_bytes();
    let at = |index: usize| -> (usize, usize) {
        let before = text.get(..index).unwrap_or_default();
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |last| last.chars().count())
            + 1;
        (line, column)
    };
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    // One counter per open bracket (the first for the whole text): the levels of its current
    // term.
    let mut frames: Vec<usize> = vec![0];
    // Whether the last thing read ends an operand, so that `[` is an index and not a list.
    let mut operand = false;
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let next = bytes.get(index + 1).copied();
        let mut deeper = false;
        match byte {
            b'\'' | b'"' => {
                // A prefix `r`, `R`, `rb`, `br` (any case) makes the string raw.
                let start = bytes
                    .get(..index)
                    .unwrap_or_default()
                    .iter()
                    .rposition(|b| !ident(*b))
                    .map_or(0, |p| p + 1);
                let prefix = text.get(start..index).unwrap_or_default().to_ascii_lowercase();
                let raw = matches!(prefix.as_str(), "r" | "rb" | "br");
                let triple = next == Some(byte) && bytes.get(index + 2) == Some(&byte);
                let quote_len = if triple { 3 } else { 1 };
                let mut at_byte = index + quote_len;
                loop {
                    match bytes.get(at_byte) {
                        None => {
                            at_byte = bytes.len();
                            break;
                        }
                        Some(b'\\') if !raw => at_byte += 2,
                        Some(&b) if b == byte => {
                            if !triple {
                                at_byte += 1;
                                break;
                            }
                            if bytes.get(at_byte + 1) == Some(&byte)
                                && bytes.get(at_byte + 2) == Some(&byte)
                            {
                                at_byte += 3;
                                break;
                            }
                            at_byte += 1;
                        }
                        Some(_) => at_byte += 1,
                    }
                }
                index = at_byte;
                operand = true;
                continue;
            }
            b'/' if next == Some(b'/') => {
                index = bytes
                    .get(index..)
                    .unwrap_or_default()
                    .iter()
                    .position(|b| *b == b'\n')
                    .map_or(bytes.len(), |p| index + p);
                continue;
            }
            b'(' | b'[' | b'{' => {
                if byte == b'[' && operand
                    && let Some(term) = frames.last_mut()
                {
                    *term += 1;
                }
                frames.push(0);
                operand = false;
                deeper = true;
            }
            b')' | b']' | b'}' => {
                if frames.len() > 1 {
                    frames.pop();
                }
                operand = true;
            }
            b'.' if !next.is_some_and(|b| b.is_ascii_digit()) && !operand_is_number(bytes, index) => {
                if let Some(term) = frames.last_mut() {
                    *term += 1;
                }
                operand = false;
                deeper = true;
            }
            b',' | b'?' | b':' => {
                if let Some(term) = frames.last_mut() {
                    *term = 0;
                }
                operand = false;
            }
            b'&' | b'|' if next == Some(byte) => {
                if let Some(term) = frames.last_mut() {
                    *term = 0;
                }
                operand = false;
                index += 2;
                continue;
            }
            b'+' | b'*' | b'/' | b'%' | b'<' | b'>' | b'=' | b'!' | b'-' => {
                // A binary operator, written after an operand; `!` and `-` before one are
                // unary, `!=`, `<=`, `>=` and `==` are one operator.
                if operand {
                    if let Some(term) = frames.last_mut() {
                        *term += 1;
                    }
                    deeper = true;
                }
                operand = false;
                if matches!(byte, b'!' | b'<' | b'>' | b'=') && next == Some(b'=') {
                    index += 2;
                    if deeper {
                        check_depth(&frames, index, &at)?;
                    }
                    continue;
                }
            }
            b if ident(b) => {
                let end = bytes
                    .get(index..)
                    .unwrap_or_default()
                    .iter()
                    .position(|b| !ident(*b))
                    .map_or(bytes.len(), |p| index + p);
                let word = text.get(index..end).unwrap_or_default();
                // A string's prefix is read with its string.
                let prefix = matches!(bytes.get(end), Some(b'\'' | b'"'));
                if word == "in" && operand {
                    if let Some(term) = frames.last_mut() {
                        *term += 1;
                    }
                    operand = false;
                    check_depth(&frames, index, &at)?;
                } else if !prefix {
                    operand = true;
                }
                index = if prefix { end } else { end.max(index + 1) };
                continue;
            }
            _ => {}
        }
        if deeper {
            check_depth(&frames, index, &at)?;
        }
        index += 1;
    }
    Ok(())
}

/// Whether the `.` at `index` is the point of a number (`1.5`, `1.`): the digits before it are
/// a number, not the end of a name.
fn operand_is_number(bytes: &[u8], index: usize) -> bool {
    let before = bytes.get(..index).unwrap_or_default();
    let digits = before
        .iter()
        .rev()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .collect::<Vec<_>>();
    !digits.is_empty() && digits.iter().all(|b| b.is_ascii_digit())
}

/// The depth now: the open brackets and the levels of the term of each.
fn check_depth(
    frames: &[usize],
    index: usize,
    at: &dyn Fn(usize) -> (usize, usize),
) -> Result<(), String> {
    let depth = frames.len().saturating_sub(1) + frames.iter().sum::<usize>();
    if depth > MAX_EXPR_DEPTH {
        let (line, column) = at(index);
        return Err(format!(
            "{line}:{column}: the expression nests more than {MAX_EXPR_DEPTH} levels deep (parentheses, brackets, braces, chained calls and operators), over the bound of the depth of an expression"
        ));
    }
    Ok(())
}

/// Compiles an expression. The error says where the syntax is wrong, as `line:column: what`.
/// A text past [`MAX_EXPR_BYTES`] or [`MAX_EXPR_DEPTH`] is refused before it is parsed.
pub(crate) fn compile(text: &str) -> Result<Expr, String> {
    bounded(text)?;
    match Program::compile(text) {
        Ok(program) => Ok(Expr {
            program,
            text: text.to_owned(),
        }),
        Err(errors) => Err(errors
            .errors
            .iter()
            .map(|e| format!("{}:{}: {}", e.pos.0, e.pos.1, e.msg))
            .collect::<Vec<_>>()
            .join("; ")),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The files an expression reads: what is loaded, and what it asked for and is not.
struct Files {
    index: FileIndex,
    /// The text of the files read so far, `None` for a file the repository does not have.
    loaded: Mutex<BTreeMap<String, Arc<String>>>,
    /// The files asked for while they were not loaded.
    wanted: Mutex<BTreeSet<String>>,
    /// The parsed form of a JSON or TOML file.
    parsed: Mutex<BTreeMap<(bool, String), Result<Value, String>>>,
}

impl Files {
    fn text(&self, function: &str, path: &str) -> Result<Arc<String>, ExecutionError> {
        if !self.index.contains(path) {
            return Err(ExecutionError::function_error(
                function,
                format!("`{path}` is not in the repository"),
            ));
        }
        if let Some(text) = lock(&self.loaded).get(path) {
            return Ok(Arc::clone(text));
        }
        lock(&self.wanted).insert(path.to_owned());
        Err(ExecutionError::function_error(
            function,
            format!("`{path}` is not loaded yet"),
        ))
    }

    fn structured(&self, function: &str, path: &str, json: bool) -> Result<Value, ExecutionError> {
        let text = self.text(function, path)?;
        let mut parsed = lock(&self.parsed);
        let entry = parsed
            .entry((json, path.to_owned()))
            .or_insert_with(|| parse_structured(path, &text, json));
        entry
            .clone()
            .map_err(|message| ExecutionError::function_error(function, message))
    }
}

fn parse_structured(path: &str, text: &str, json: bool) -> Result<Value, String> {
    let data: serde_json::Value = if json {
        serde_json::from_str(text).map_err(|e| format!("`{path}` is not valid JSON: {e}"))?
    } else {
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| format!("`{path}` is not valid TOML: {}", e.message()))?;
        serde_json::to_value(&table).map_err(|e| format!("`{path}` cannot be read: {e}"))?
    };
    to_value(&data).map_err(|e| format!("`{path}` cannot be read: {e}"))
}

/// The values an expression sees, built once for the whole run.
pub(crate) struct Engine {
    env: Arc<Env>,
    files: Arc<Files>,
    /// `project`, for each project of the model, in the order of the model.
    projects: Vec<Box<dyn Val>>,
    ws_projects: Box<dyn Val>,
    ws_edges: Box<dyn Val>,
    ws_files: Box<dyn Val>,
    /// The index of the project under evaluation.
    current: AtomicUsize,
    deadline: Mutex<Instant>,
    /// How many times the engine asked whether to stop: the clock is read once in 256.
    polls: AtomicUsize,
}

fn project_json(project: &Project) -> serde_json::Value {
    json!({
        "id": project.id,
        "path": project.id,
        "name": project.id.rsplit('/').next().unwrap_or(&project.id),
        "kind": project.kind.as_deref().unwrap_or(""),
        "tags": project.tags,
        "languages": project.languages,
        "aliases": project.aliases,
    })
}

fn boxed(value: &impl serde::Serialize) -> Result<Box<dyn Val>, Failure> {
    let internal = |what: &str, error: &dyn std::fmt::Display| Failure::Source {
        path: String::new(),
        message: format!("internal error: cannot build the expression API: {what}: {error}"),
    };
    let value = to_value(value).map_err(|e| internal("value", &e))?;
    Box::<dyn Val>::try_from(value).map_err(|e| internal("conversion", &e))
}

impl Engine {
    pub(crate) fn new(ctx: &Ctx<'_>) -> Result<Self, Failure> {
        let workspace = ctx.input.workspace;
        let mut options = RuntimeOptions::default();
        options = options.with_max_iterations(MAX_ITERATIONS);
        let mut env = Env::stdlib();
        env.set_options(options);
        let projects = workspace
            .projects
            .iter()
            .map(|p| boxed(&project_json(p)))
            .collect::<Result<Vec<_>, _>>()?;
        let all: Vec<serde_json::Value> = workspace.projects.iter().map(project_json).collect();
        let edges: Vec<serde_json::Value> = workspace
            .edges
            .iter()
            .map(|edge| {
                let (path, line) = match &edge.source {
                    codebase_model::EdgeSource::Manifest { path, line } => (path.as_str(), *line),
                    codebase_model::EdgeSource::Declared { path, line } => {
                        (path.as_str(), line.unwrap_or(0))
                    }
                };
                json!({
                    "from": edge.from,
                    "to": edge.to,
                    "scope": edge.scope.as_str(),
                    "version_req": edge.version_req.as_deref().unwrap_or(""),
                    "ecosystem": edge.ecosystem.as_deref().unwrap_or(""),
                    "source": path,
                    "line": line,
                })
            })
            .collect();
        let files: Vec<&String> = ctx.files.under(".").collect();
        Ok(Self {
            env: Arc::new(env),
            files: Arc::new(Files {
                index: ctx.files.clone(),
                loaded: Mutex::new(BTreeMap::new()),
                wanted: Mutex::new(BTreeSet::new()),
                parsed: Mutex::new(BTreeMap::new()),
            }),
            projects,
            ws_projects: boxed(&all)?,
            ws_edges: boxed(&edges)?,
            ws_files: boxed(&files)?,
            current: AtomicUsize::new(0),
            deadline: Mutex::new(Instant::now()),
            polls: AtomicUsize::new(0),
        })
    }

    /// The context of the evaluations of a run: the functions of the API, the variables, the
    /// budget and the deadline.
    pub(crate) fn session(&self) -> Result<Session<'_>, Failure> {
        let mut context = Context::with_env(Arc::clone(&self.env));
        let internal = |name: &str, error: cel::DeclarationError| Failure::Source {
            path: String::new(),
            message: format!("internal error: cannot declare `{name}`: {error}"),
        };
        let files = Arc::clone(&self.files);
        context
            .add_function("ws.read", move |path: Arc<String>| {
                files
                    .text("ws.read", &path)
                    .map(|text| Value::String(Arc::new(text.as_str().to_owned())))
            })
            .map_err(|e| internal("ws.read", e))?;
        let files = Arc::clone(&self.files);
        context
            .add_function("ws.read_json", move |path: Arc<String>| {
                files.structured("ws.read_json", &path, true)
            })
            .map_err(|e| internal("ws.read_json", e))?;
        let files = Arc::clone(&self.files);
        context
            .add_function("ws.read_toml", move |path: Arc<String>| {
                files.structured("ws.read_toml", &path, false)
            })
            .map_err(|e| internal("ws.read_toml", e))?;
        let files = Arc::clone(&self.files);
        context
            .add_function("ws.exists", move |path: Arc<String>| {
                files.index.exists(&path)
            })
            .map_err(|e| internal("ws.exists", e))?;
        context.set_variable_resolver(self);
        context.set_interrupt(self);
        Ok(Session {
            engine: self,
            context,
        })
    }
}

impl Interrupt for Engine {
    fn is_interrupted(&self) -> bool {
        self.polls
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(256)
            && Instant::now() >= *lock(&self.deadline)
    }
}

impl VariableResolver for Engine {
    fn resolve<'b>(&'b self, variable: &str) -> Option<CowVal<'b, 'b>> {
        let value: &'b (dyn Val + 'b) = match variable {
            "project" => self
                .projects
                .get(self.current.load(Ordering::Relaxed))?
                .as_ref(),
            "ws.projects" => self.ws_projects.as_ref(),
            "ws.edges" => self.ws_edges.as_ref(),
            "ws.files" => self.ws_files.as_ref(),
            _ => return None,
        };
        Some(CowVal::Borrowed(value))
    }
}

/// What came out of one evaluation.
pub(crate) enum Outcome {
    Pass,
    Fail,
    /// The expression could not be evaluated, or is not a bool: what, and where in the text.
    Error {
        what: String,
        position: Option<(usize, usize)>,
    },
}

/// The evaluations of a run.
pub(crate) struct Session<'e> {
    engine: &'e Engine,
    context: Context<'e, 'e>,
}

impl Session<'_> {
    fn evaluate(&self, ctx: &Ctx<'_>, expr: &Expr, index: usize) -> Result<Outcome, Failure> {
        let engine = self.engine;
        engine.current.store(index, Ordering::Relaxed);
        *lock(&engine.deadline) = Instant::now()
            .checked_add(DEADLINE)
            .unwrap_or_else(Instant::now);
        for _ in 0..MAX_ROUNDS {
            let result = expr.program.execute(&self.context);
            let wanted = std::mem::take(&mut *lock(&engine.files.wanted));
            if wanted.is_empty() {
                return Ok(outcome(expr, result));
            }
            for path in wanted {
                let text = ctx.read(&path)?;
                if let Some(text) = text {
                    lock(&engine.files.loaded).insert(path, Arc::new(text.as_str().to_owned()));
                }
            }
        }
        Ok(Outcome::Error {
            what: "the expression reads files that depend on files it reads, too many times"
                .to_owned(),
            position: None,
        })
    }
}

fn outcome(expr: &Expr, result: Result<Value, ExecutionError>) -> Outcome {
    match result {
        Ok(Value::Bool(true)) => Outcome::Pass,
        Ok(Value::Bool(false)) => Outcome::Fail,
        Ok(other) => Outcome::Error {
            what: format!("the expression gave a {}, not a bool", other.type_of()),
            position: None,
        },
        Err(error) => Outcome::Error {
            what: describe(&error),
            position: position(expr, &error),
        },
    }
}

/// A message that is the same on every machine: the text of the error, without the values the
/// engine prints with it (their order is not stable).
#[expect(clippy::wildcard_enum_match_arm)]
pub(crate) fn describe(error: &ExecutionError) -> String {
    match error {
        ExecutionError::NoSuchKey(key) => format!("no such key `{key}`"),
        ExecutionError::UndeclaredReference(name) => {
            format!("`{name}` is not part of the API of the expressions")
        }
        ExecutionError::NoSuchOverload(overload) => overload.to_string(),
        ExecutionError::IterationBudgetExceeded { limit } => {
            format!("the budget of {limit} iterations is exceeded")
        }
        ExecutionError::Interrupted => "the evaluation took too long and was stopped".to_owned(),
        ExecutionError::FunctionError { function, message } => format!("{function}: {message}"),
        ExecutionError::DivisionByZero(_) => "division by zero".to_owned(),
        ExecutionError::RemainderByZero(_) => "remainder by zero".to_owned(),
        ExecutionError::UnsupportedBinaryOperator(operator, _, _) => {
            format!("the operator `{operator}` does not apply to these types")
        }
        ExecutionError::UnexpectedType { want, .. } => format!("a {want} was expected"),
        ExecutionError::InvalidArgumentCount { expected, actual } => {
            format!("a function takes {expected} argument(s), not {actual}")
        }
        ExecutionError::IndexOutOfBounds(_) => "index out of bounds".to_owned(),
        ExecutionError::Overflow(operator, _, _) => format!("overflow in `{operator}`"),
        _ => "the expression cannot be evaluated".to_owned(),
    }
}

/// What to look for in the expression to say where an error is.
enum Seek<'a> {
    Field(&'a str),
    Call(&'a str),
    Name(&'a str),
}

/// `line:column` (1-based) of the node the error is about, when the error names one.
#[expect(clippy::wildcard_enum_match_arm)]
pub(crate) fn position(expr: &Expr, error: &ExecutionError) -> Option<(usize, usize)> {
    let seek = match error {
        ExecutionError::NoSuchKey(key) => Seek::Field(key.as_str()),
        ExecutionError::UndeclaredReference(name) => Seek::Name(name.as_str()),
        ExecutionError::NoSuchOverload(overload) => Seek::Call(overload.function()),
        ExecutionError::FunctionError { function, .. } => Seek::Call(function.as_str()),
        _ => return None,
    };
    let root = expr.program.expression();
    let mut best: Option<(u32, u32)> = None;
    let mut stack: Vec<&Expression> = vec![root];
    while let Some(node) = stack.pop() {
        let hit = match (&node.expr, &seek) {
            (Node::Select(select), Seek::Field(field)) => select.field == *field,
            (Node::Call(call), Seek::Call(name)) => call.func_name == *name,
            (Node::Call(call), Seek::Name(name)) => call.func_name == *name,
            (Node::Ident(ident), Seek::Name(name)) => ident == name,
            _ => false,
        };
        if hit
            && let Some(offset) = expr.program.source_info().offset_for(node.id)
            && best.is_none_or(|b| offset.0 < b.0)
        {
            best = Some(offset);
        }
        children(node, &mut stack);
    }
    let (start, _) = best?;
    let field = match seek {
        Seek::Field(field) => Some(field),
        Seek::Call(_) | Seek::Name(_) => None,
    };
    locate(&expr.text, start as usize, field)
}

/// The sub-expressions of a node.
pub(crate) fn children<'a>(node: &'a Expression, out: &mut Vec<&'a Expression>) {
    match &node.expr {
        Node::Call(call) => {
            out.extend(call.target.as_deref());
            out.extend(call.args.iter());
        }
        Node::Comprehension(c) => {
            out.extend([
                &c.iter_range,
                &c.accu_init,
                &c.loop_cond,
                &c.loop_step,
                &c.result,
            ]);
        }
        Node::List(list) => out.extend(list.elements.iter()),
        Node::Map(map) => {
            for entry in &map.entries {
                match &entry.expr {
                    EntryExpr::MapEntry(e) => out.extend([&e.key, &e.value]),
                    EntryExpr::StructField(f) => out.push(&f.value),
                }
            }
        }
        Node::Select(select) => out.push(&select.operand),
        Node::Struct(s) => {
            for entry in &s.entries {
                match &entry.expr {
                    EntryExpr::MapEntry(e) => out.extend([&e.key, &e.value]),
                    EntryExpr::StructField(f) => out.push(&f.value),
                }
            }
        }
        Node::Ident(_) | Node::Literal(_) | Node::Unspecified => {}
    }
}

/// The line and column (1-based) of the character offset `start`; for a field, of its name.
fn locate(text: &str, start: usize, field: Option<&str>) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = start.min(chars.len());
    if let Some(field) = field {
        // The node of a selection starts at its dot: the field name is the first one after it.
        let wanted: Vec<char> = field.chars().collect();
        let found = (at..chars.len()).find(|&i| {
            chars
                .get(i..i + wanted.len())
                .is_some_and(|window| window == wanted.as_slice())
        });
        at = found.unwrap_or(at);
    }
    let before = chars.get(..at)?;
    let line = before.iter().filter(|c| **c == '\n').count() + 1;
    let column = before.iter().rev().take_while(|c| **c != '\n').count() + 1;
    Some((line, column))
}

/// Runs a rule: one evaluation for each project the selector picks.
pub(crate) fn run(
    session: &Session<'_>,
    ctx: &Ctx<'_>,
    meta: &Meta,
    selector: Option<&Selector>,
    expr: &Expr,
    rule_index: usize,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    let input = ctx.input;
    // Parsing the contract to find a line is for the findings only: most evaluations have none.
    let line = std::cell::OnceCell::new();
    let line_of = || {
        *line.get_or_init(|| {
            Locator::new(input.contract_text).line(&[
                Step::Key("rule"),
                Step::Index(rule_index),
                Step::Key("expr"),
            ])
        })
    };
    for (index, project) in input.workspace.projects.iter().enumerate() {
        if !selector.is_none_or(|s| s.matches(project)) || !ctx.is_affected(&project.id) {
            continue;
        }
        match session.evaluate(ctx, expr, index)? {
            Outcome::Pass => {}
            Outcome::Fail => out.push(meta.finding(
                codes::EXPR_FALSE,
                format!("`{}` does not satisfy rule `{}`", project.id, meta.id),
                "the expression of this rule must be true for every project it selects",
                format!(
                    "change `{}` so that the expression of rule `{}` in `{CONTRACT_FILE}` is true",
                    project.id, meta.id
                ),
                Place::file(Some(&project.id), CONTRACT_FILE, line_of()),
            )),
            Outcome::Error { what, position } => {
                let at = position.map_or_else(String::new, |(line, column)| {
                    format!(" at {line}:{column} of the expression")
                });
                out.push(meta.finding(
                    codes::EXPR_ERROR,
                    format!(
                        "the expression of rule `{}` cannot be evaluated for `{}`: {what}{at}",
                        meta.id, project.id
                    ),
                    "an expression that cannot be evaluated is a failure of the rule, not a pass",
                    format!(
                        "fix the `expr` of rule `{}` in `{CONTRACT_FILE}`; the API is version {EXPR_API}",
                        meta.id
                    ),
                    Place::file(Some(&project.id), CONTRACT_FILE, line_of()),
                ));
            }
        }
    }
    Ok(())
}
