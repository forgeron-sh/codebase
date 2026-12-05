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

/// The deepest nesting of an expression that is parsed (MIS-0060). The depth of a place of
/// the text is the number of brackets open there (parentheses, brackets, braces) plus the
/// weight of the current term of each: a term weighs one for each link of a chain of field
/// reads, calls and indexes (`a.map(...).map(...)` counts one per call), one for each
/// arithmetic or comparison operator and each prefix `!` or `-` (a chain of them nests as deep
/// as it is long), one for each ternary open in the bracket (`?`; the rest of a right-nested
/// `a ? b : c ? d : e` is inside the first), and, for each bracket closed in it, one plus the
/// heaviest term that bracket held; `&&`, `||`, `:` and `,` start a new term (`,` also ends the ternaries open). The parser
/// and the evaluator recurse at most once per level, so this bounds their stack. Counting what
/// a closed bracket held also bounds what one term can build: a string or a list doubled by
/// `+` at each call of a chain of `map` grows at most about 7,000 times its first size (a
/// chain of 9 such calls at the bound, 34 would ask for 16 GiB), which one evaluation's deadline
/// cannot stop since it does not interrupt one allocation.
pub const MAX_EXPR_DEPTH: usize = 32;

/// An open bracket (the first for the whole text): the weight of its current term, the
/// ternaries open in it (each `?` nests the rest of the text one level deeper, as the parser
/// reads `a ? b : c ? d : e` as `a ? b : (c ? d : e)`), and the heaviest weight it held.
#[derive(Clone, Copy, Default)]
struct Frame {
    term: usize,
    ternaries: usize,
    peak: usize,
}

impl Frame {
    fn weight(&self) -> usize {
        self.term.saturating_add(self.ternaries)
    }
}

/// The open brackets of the text read so far.
struct Frames(Vec<Frame>);

impl Frames {
    /// The current term weighs `by` more.
    fn add(&mut self, by: usize) {
        if let Some(frame) = self.0.last_mut() {
            frame.term = frame.term.saturating_add(by);
            frame.peak = frame.peak.max(frame.weight());
        }
    }

    /// A new term starts.
    fn reset(&mut self) {
        if let Some(frame) = self.0.last_mut() {
            frame.term = 0;
        }
    }

    /// A `?`: a new term starts, inside one more ternary.
    fn ternary(&mut self) {
        if let Some(frame) = self.0.last_mut() {
            frame.term = 0;
            frame.ternaries = frame.ternaries.saturating_add(1);
            frame.peak = frame.peak.max(frame.weight());
        }
    }

    /// A `,`: the ternaries open in the bracket end with the element.
    fn element(&mut self) {
        if let Some(frame) = self.0.last_mut() {
            frame.term = 0;
            frame.ternaries = 0;
        }
    }

    fn open(&mut self) {
        self.0.push(Frame::default());
    }

    /// The bracket closes: the term around it weighs one more and what it held.
    fn close(&mut self) {
        if self.0.len() > 1
            && let Some(closed) = self.0.pop()
        {
            self.add(closed.peak.saturating_add(1));
        }
    }

    fn depth(&self) -> usize {
        self.0.len().saturating_sub(1) + self.0.iter().map(Frame::weight).sum::<usize>()
    }
}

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
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut frames = Frames(vec![Frame::default()]);
    // Whether the last thing read ends an operand, so that `[` is an index and not a list, and
    // `-` or `!` a binary operator and not a unary one.
    let mut operand = false;
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let next = bytes.get(index + 1).copied();
        let mut step = 1;
        match byte {
            b'\'' | b'"' => {
                step = string_end(bytes, index).saturating_sub(index);
                operand = true;
            }
            b'/' if next == Some(b'/') => {
                step = bytes
                    .get(index..)
                    .unwrap_or_default()
                    .iter()
                    .position(|b| *b == b'\n')
                    .unwrap_or(bytes.len() - index);
            }
            b'(' | b'[' | b'{' => {
                if byte == b'[' && operand {
                    frames.add(1);
                }
                frames.open();
                operand = false;
            }
            b')' | b']' | b'}' => {
                frames.close();
                operand = true;
            }
            b'.' if !next.is_some_and(|b| b.is_ascii_digit()) => {
                frames.add(1);
                operand = false;
            }
            b',' => {
                frames.element();
                operand = false;
            }
            b'?' => {
                frames.ternary();
                operand = false;
            }
            b':' => {
                frames.reset();
                operand = false;
            }
            b'&' | b'|' if next == Some(byte) => {
                frames.reset();
                operand = false;
                step = 2;
            }
            b'+' | b'*' | b'/' | b'%' | b'<' | b'>' | b'=' | b'!' | b'-' => {
                // After an operand, a binary operator; before one, `!` and `-` are unary, and
                // each of a chain of them is one more level of the parser (NB-0114 N8).
                let unary = matches!(byte, b'!' | b'-') && !(byte == b'!' && next == Some(b'='));
                if operand || unary {
                    frames.add(1);
                }
                operand = false;
                if matches!(byte, b'!' | b'<' | b'>' | b'=') && next == Some(b'=') {
                    step = 2;
                }
            }
            b if ident(b) => {
                let end = bytes
                    .get(index..)
                    .unwrap_or_default()
                    .iter()
                    .position(|b| !ident(*b))
                    .map_or(bytes.len(), |p| index + p);
                step = end.saturating_sub(index).max(1);
                if text.get(index..end) == Some("in") && operand {
                    frames.add(1);
                    operand = false;
                } else if !matches!(bytes.get(end), Some(b'\'' | b'"')) {
                    // A name or a number; a string's prefix (`r`, `b`) is read with it.
                    operand = true;
                }
            }
            _ => {}
        }
        if frames.depth() > MAX_EXPR_DEPTH {
            let before = text.get(..index).unwrap_or_default();
            let line = before.matches('\n').count() + 1;
            let column = before
                .rsplit('\n')
                .next()
                .map_or(0, |last| last.chars().count())
                + 1;
            return Err(format!(
                "{line}:{column}: the expression nests more than {MAX_EXPR_DEPTH} levels deep (brackets, chained calls and operators), over the bound of the depth of an expression"
            ));
        }
        index += step.max(1);
    }
    Ok(())
}

/// The index just after the string that starts at `start` (a quote): a prefix `r`, `R`, `rb`
/// or `br` (any case) right before it makes it raw, three quotes make it triple-quoted.
fn string_end(bytes: &[u8], start: usize) -> usize {
    let Some(&quote) = bytes.get(start) else {
        return bytes.len();
    };
    let ident = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
    let before = bytes.get(..start).unwrap_or_default();
    let prefix_start = before.iter().rposition(|b| !ident(b)).map_or(0, |p| p + 1);
    let prefix: Vec<u8> = before
        .get(prefix_start..)
        .unwrap_or_default()
        .iter()
        .map(u8::to_ascii_lowercase)
        .collect();
    let raw = matches!(prefix.as_slice(), b"r" | b"rb" | b"br");
    let triple = bytes.get(start + 1) == Some(&quote) && bytes.get(start + 2) == Some(&quote);
    let mut at = start + if triple { 3 } else { 1 };
    loop {
        match bytes.get(at) {
            None => return bytes.len(),
            Some(b'\\') if !raw => at += 2,
            Some(&b) if b == quote => {
                if !triple {
                    return at + 1;
                }
                if bytes.get(at + 1) == Some(&quote) && bytes.get(at + 2) == Some(&quote) {
                    return at + 3;
                }
                at += 1;
            }
            Some(_) => at += 1,
        }
    }
}

/// The stack, in bytes, of the thread that parses an expression (MIS-0065, NB-0114 N3). The
/// parser of the `cel` crate recurses once or more per level, and in a debug build about 12
/// nested parentheses overflow the 2 MiB of a test thread: a text at the bounds of
/// [`bounded`] (8192 bytes, 32 levels) needs between 4 and 8 MiB in a debug build (measured, so
/// 32 MiB is four times the need) and far less in a release one, so that the
/// bounds hold whatever the stack of the thread that asks (a 1 MiB main thread of Windows
/// included). The memory is reserved, not used, and the thread ends with the parse.
pub const PARSE_STACK_BYTES: usize = 32 * 1024 * 1024;

/// Parses `text` on a thread with [`PARSE_STACK_BYTES`] of stack. A thread that cannot start is
/// an error of the contract, not a panic.
fn parse(text: &str) -> Result<Program, String> {
    let started = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("codebase-cel-parse".to_owned())
            .stack_size(PARSE_STACK_BYTES)
            .spawn_scoped(scope, || Program::compile(text))
            .map(|handle| handle.join())
    });
    match started {
        Ok(Ok(Ok(program))) => Ok(program),
        Ok(Ok(Err(errors))) => Err(errors
            .errors
            .iter()
            .map(|e| format!("{}:{}: {}", e.pos.0, e.pos.1, e.msg))
            .collect::<Vec<_>>()
            .join("; ")),
        Ok(Err(_)) => Err("the parser of the expression stopped unexpectedly".to_owned()),
        Err(error) => Err(format!(
            "the thread that parses the expression could not be started: {error}"
        )),
    }
}

/// Compiles an expression. The error says where the syntax is wrong, as `line:column: what`.
/// A text past [`MAX_EXPR_BYTES`] or [`MAX_EXPR_DEPTH`] is refused before it is parsed, and
/// the parse runs on a thread with a stack of known size ([`PARSE_STACK_BYTES`]).
pub(crate) fn compile(text: &str) -> Result<Expr, String> {
    bounded(text)?;
    parse(text).map(|program| Expr {
        program,
        text: text.to_owned(),
    })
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
