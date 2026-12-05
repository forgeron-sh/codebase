//! The rule engine: level-1 primitives over the workspace model (design/03 section 3).
//!
//! A rule is a pure function of the model and of the contents of files read through
//! [`FileSource`]: no network, no environment, no clock except the `now` that the caller
//! injects. [`evaluate`] runs every rule of the contract, applies severities and waivers, and
//! returns the findings in a total order, so that the same repository gives the same bytes on
//! every operating system. Printing is the job of `codebase-report`.
//!
//! The primitives: `requires`, `forbids`, `require_mention`, `file_contains`, `file_matches`,
//! `max_size`, `forbids_content`, `json_path`, `toml_path`, `deps.rule` (`deny`, `allow`, `allow_only`), `versions.exact`,
//! `licence` per path, `toolchain.pinned`, `capability-missing` (a required capability with no
//! engine, from the lines the caller resolved), `commit-msg` and `codeowners.covers`. The levels
//! above are evaluated here: level 2, CEL expressions (`expr`, see [`EXPR_API`]), and `delegate` rules, which run
//! their tool when the caller gives [`evaluate_with`] a [`Host`] (see [`delegate`]).

mod capability;
mod codeowners;
pub mod codes;
mod commit;
mod config;
mod content;
mod datapath;
pub mod delegate;
mod deps;
mod expr;
mod index;
mod licence;
mod meta;
mod paths;
mod scan;
mod selector;
pub mod selftest;
mod toolchain;
mod versions;
mod waivers;
pub mod when;

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use codebase_model::contract::{Date, Diagnostic, ProjectLine, Severity};
use codebase_model::{CONTRACT_FILE, FileSource, Finding, Locator, Step, Workspace};

pub use codebase_model::contract::Contract;
pub use delegate::Host;
pub use expr::{
    EXPR_API, MAX_EXPR_BYTES, MAX_EXPR_DEPTH, MAX_ITERATIONS, PARSE_STACK_BYTES, bounded,
};
pub use selector::{Selector, SelectorError};

use config::Check;
use datapath::Format;
use index::Ctx;
use meta::{Meta, Place};

/// What a run looks at.
pub struct Input<'a> {
    pub contract: &'a Contract,
    /// The text the contract was parsed from, to give findings about the contract a line.
    pub contract_text: Option<&'a str>,
    pub workspace: &'a Workspace,
    pub source: &'a dyn FileSource,
    /// Today, for waivers and `becomes_error`. The caller injects it.
    pub now: Date,
    /// The staged files (`--staged`): only the projects they belong to are evaluated, and
    /// findings that belong to no project are kept when they point at one of these files.
    pub staged: Option<&'a [String]>,
    /// A commit message. When given, only the `commit-msg` rules are evaluated, on it.
    pub commit_message: Option<&'a str>,
    /// What `codebase capabilities` prints: for each project, the capabilities its kind
    /// requires and the engine each resolves to. The caller resolves them from the layers; the
    /// built-in rule `capability-missing` reads them. Empty when nothing is required.
    pub capabilities: &'a [ProjectLine],
}

/// The result of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evaluation {
    /// What is left after the waivers, in the order of [`Finding::order`].
    pub findings: Vec<Finding>,
    /// The findings an active waiver switched off.
    pub waived: Vec<Finding>,
    /// How many distinct rules ran.
    pub rules: usize,
}

/// Why a run could not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A rule of the contract is wrong (a selector, a pattern): exit 2.
    Contract(Vec<Diagnostic>),
    /// A file could not be read, or the files could not be listed: exit 3.
    Source { path: String, message: String },
    /// The tool of a delegate rule is not on the `PATH`: exit 4. `install` says how to get it.
    Environment {
        rule: String,
        program: String,
        install: String,
    },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract(diagnostics) => {
                write!(
                    f,
                    "{} problem(s) in the rules of the contract",
                    diagnostics.len()
                )
            }
            Self::Source { path, message } if path.is_empty() => f.write_str(message),
            Self::Source { path, message } => write!(f, "cannot read `{path}`: {message}"),
            Self::Environment {
                rule,
                program,
                install,
            } => write!(
                f,
                "rule `{rule}` needs `{program}`, which is not on the PATH: {install}"
            ),
        }
    }
}

impl Error for Failure {}

/// The exit status of a run (design/03 section 6): 0 conform, 1 when a finding is an error, or
/// a warning under `strict`. 2, 3 and 4 are for the caller: invalid contract, internal error,
/// environment.
#[must_use]
pub fn exit_code(findings: &[Finding], strict: bool) -> u8 {
    let failing = findings.iter().any(|f| match f.severity {
        Severity::Error => true,
        Severity::Warning => strict,
        Severity::Info => false,
    });
    u8::from(failing)
}

/// The ids of the rules that need no `[[rule]]`: the contract's own sections are rules.
const BUILT_IN: &[&str] = &[
    "required-files",
    "versions-exact",
    "licence",
    "toolchain-pinned",
    "capability-missing",
    "commit-msg",
    "unclassified",
];

/// Runs every rule of the contract over the model and the files.
///
/// # Errors
///
/// [`Failure::Contract`] when a selector or a pattern of a rule is wrong, [`Failure::Source`]
/// when a file cannot be read.
pub fn evaluate(input: &Input<'_>) -> Result<Evaluation, Failure> {
    evaluate_with(input, None)
}

/// [`evaluate`], and with a [`Host`] the delegate rules run their tools. Without one they are
/// reported as not evaluated (CBK-0340), because running a tool is the only thing a rule does
/// that touches the machine.
///
/// # Errors
///
/// As [`evaluate`], and [`Failure::Environment`] when a tool is not on the `PATH`.
pub fn evaluate_with(input: &Input<'_>, host: Option<&Host>) -> Result<Evaluation, Failure> {
    let contract = input.contract;
    let compiled = config::compile(contract, input).map_err(Failure::Contract)?;
    let ctx = Ctx::new(input)?;
    let engine = compiled
        .rules
        .iter()
        .any(|rule| matches!(rule.check, Check::Expr(_)))
        .then(|| expr::Engine::new(&ctx))
        .transpose()?;
    let session = engine.as_ref().map(expr::Engine::session).transpose()?;
    let policy = contract.policy.as_ref().and_then(|p| p.severity_default);
    let mut out: Vec<Finding> = Vec::new();
    let mut ran: BTreeSet<String> = BTreeSet::new();

    if let Some(message) = input.commit_message {
        return Ok(commit_message(&ctx, &compiled, message, policy));
    }

    // The sections of the contract that are rules by themselves.
    let all = ctx.selected(None);
    let required: Vec<_> = contract
        .kinds
        .iter()
        .filter(|(_, kind)| !kind.requires.is_empty())
        .collect();
    if !required.is_empty() {
        ran.insert("required-files".to_owned());
        let meta = Meta::built_in("required-files", policy, input.now);
        for (name, kind) in required {
            let of_kind: Vec<_> = all
                .iter()
                .copied()
                .filter(|p| p.kind.as_deref() == Some(name.as_str()))
                .collect();
            paths::requires(&ctx, &meta, &of_kind, &kind.requires, &mut out);
        }
    }
    if contract
        .ecosystems
        .values()
        .any(|e| e.exact_versions.is_some())
    {
        ran.insert("versions-exact".to_owned());
        versions::run(&ctx, &all, policy, &mut out)?;
    }
    let has_licence = contract.licences.is_some()
        || contract.kinds.values().any(|k| k.licence.is_some())
        || contract.project.values().any(|p| p.licence.is_some());
    if has_licence {
        ran.insert("licence".to_owned());
        licence::run(&ctx, &all, policy, &mut out)?;
    }
    if contract.toolchain.is_some() {
        ran.insert("toolchain-pinned".to_owned());
        toolchain::run(&ctx, policy, &mut out)?;
    }

    if input
        .capabilities
        .iter()
        .any(|line| !line.capabilities.is_empty())
    {
        ran.insert(capability::ID.to_owned());
        let meta = Meta::new(
            capability::ID,
            None,
            policy,
            Some(capability::BECOMES_ERROR),
            input.now,
        );
        capability::run(&meta, &all, input.capabilities, &mut out);
    }

    // The rules of the contract.
    for rule in &compiled.rules {
        let projects = ctx.selected(rule.selector.as_ref());
        let meta = &rule.meta;
        match &rule.check {
            Check::CommitMsg(_) => continue,
            Check::Delegate(spec) => match host {
                Some(host) => {
                    let location = Locator::new(input.contract_text).location(&[
                        Step::Key("rule"),
                        Step::Index(rule.index),
                        Step::Key("delegate"),
                    ]);
                    out.extend(delegate::run(contract, meta, spec, host, location)?);
                }
                None => out.push(not_evaluated(input, rule.index, meta, "a delegate rule")),
            },
            Check::Expr(expression) => {
                if let Some(session) = &session {
                    expr::run(
                        session,
                        &ctx,
                        meta,
                        rule.selector.as_ref(),
                        expression,
                        rule.index,
                        &mut out,
                    )?;
                }
            }
            Check::Requires(patterns) => paths::requires(&ctx, meta, &projects, patterns, &mut out),
            Check::Forbids(patterns) => paths::forbids(&ctx, meta, &projects, patterns, &mut out),
            Check::Mention { file, of } => {
                content::mention(&ctx, meta, &projects, file, *of, &mut out)?;
            }
            Check::Contains { file, text } => {
                content::contains(&ctx, meta, &projects, file, text, &mut out)?;
            }
            Check::Matches { file, pattern } => {
                content::matches(&ctx, meta, &projects, file, pattern, &mut out)?;
            }
            Check::MaxSize { bytes, paths } => {
                scan::max_size(&ctx, meta, &projects, *bytes, paths, &mut out)?;
            }
            Check::ForbidsContent { pattern, paths } => {
                scan::forbids_content(&ctx, meta, &projects, pattern, paths, &mut out)?;
            }
            Check::Json(spec) => {
                datapath::run(&ctx, meta, &projects, spec, Format::Json, &mut out)?;
            }
            Check::Toml(spec) => {
                datapath::run(&ctx, meta, &projects, spec, Format::Toml, &mut out)?;
            }
            Check::Codeowners { file } => {
                codeowners::run(&ctx, meta, &projects, file.as_deref(), &mut out)?;
            }
        }
        ran.insert(meta.id.clone());
    }
    for rule in &compiled.deps {
        deps::run(&ctx, rule, &mut out);
        ran.insert(rule.meta.id.clone());
    }

    // Facts of the model and of the contract.
    for notice in &workspace_notices(input.workspace) {
        if ctx.is_affected(&notice.project) {
            out.push(
                Finding::new(
                    "unclassified",
                    &notice.code,
                    notice.severity,
                    notice.message.clone(),
                    "a project matches a kind, so that the rules of that kind apply to it",
                    format!(
                        "add a kind whose `paths` match `{}` to codebase.toml, for example `[kinds.<name>] paths = [\"{}\"]`",
                        notice.project, notice.project
                    ),
                )
                .in_project(&notice.project),
            );
        }
    }
    if !contract.extends.is_empty() {
        let line = Locator::new(input.contract_text).line(&[Step::Key("extends")]);
        out.push(
            Finding::new(
                "extends",
                codes::EXTENDS,
                Severity::Info,
                "`extends` is not resolved by this version: the rules of the layers are not part of the result",
                "the layers named by `extends` carry rules that a conform result must include",
                "none yet: resolving layers comes with a later version of codebase",
            )
            .at(CONTRACT_FILE, line),
        );
    }

    // Waivers, then the restriction to the staged files.
    let locked: BTreeSet<String> = compiled
        .rules
        .iter()
        .map(|r| &r.meta)
        .chain(compiled.deps.iter().map(|r| &r.meta))
        .filter(|meta| meta.locked)
        .map(|meta| meta.id.clone())
        .collect();
    let mut known: BTreeSet<String> = BUILT_IN.iter().map(|id| (*id).to_owned()).collect();
    known.extend(ran.iter().cloned());
    known.extend(compiled.rules.iter().map(|r| r.meta.id.clone()));
    let applied = waivers::apply(input, &locked, &known, out, input.staged.is_none());
    let mut findings = applied.kept;
    findings.extend(applied.issues);
    if input.staged.is_some() {
        findings.retain(|f| in_scope(&ctx, f));
    }
    findings.sort_by(|a, b| a.order().cmp(&b.order()));
    findings.dedup();
    let mut waived = applied.waived;
    waived.sort_by(|a, b| a.order().cmp(&b.order()));
    waived.dedup();
    Ok(Evaluation {
        findings,
        waived,
        rules: ran.len(),
    })
}

/// The info that says a rule was not part of the result.
fn not_evaluated(input: &Input<'_>, index: usize, meta: &Meta, what: &str) -> Finding {
    let line = Locator::new(input.contract_text).line(&[Step::Key("rule"), Step::Index(index)]);
    Finding::new(
        &meta.id,
        codes::NOT_EVALUATED,
        Severity::Info,
        format!(
            "rule `{}` is {what}, which this version does not evaluate",
            meta.id
        ),
        "only level-1 rules are evaluated here; this one is not part of the result",
        "none yet: level 2 and delegate rules come with a later version of codebase",
    )
    .at(CONTRACT_FILE, line)
}

fn workspace_notices(workspace: &Workspace) -> Vec<codebase_model::Notice> {
    workspace.notices.clone()
}

/// With staged files: the findings of the affected projects, and those that belong to no
/// project but point at a staged file.
fn in_scope(ctx: &Ctx<'_>, finding: &Finding) -> bool {
    match (&finding.project, &finding.path) {
        (Some(project), _) => ctx.is_affected(project),
        (None, Some(path)) => ctx.is_staged(path),
        (None, None) => false,
    }
}

/// Evaluates a commit message: the `commit-msg` rules of the contract, or the built-in one.
fn commit_message(
    ctx: &Ctx<'_>,
    compiled: &config::Compiled,
    message: &str,
    policy: Option<Severity>,
) -> Evaluation {
    let ids: Vec<&str> = ctx
        .input
        .workspace
        .projects
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    let defined: Vec<(&Meta, &commit::CommitConfig)> = compiled
        .rules
        .iter()
        .filter_map(|rule| match &rule.check {
            Check::CommitMsg(config) => Some((&rule.meta, config)),
            Check::Requires(_)
            | Check::Forbids(_)
            | Check::Mention { .. }
            | Check::Contains { .. }
            | Check::Matches { .. }
            | Check::MaxSize { .. }
            | Check::ForbidsContent { .. }
            | Check::Json(_)
            | Check::Toml(_)
            | Check::Codeowners { .. }
            | Check::Delegate(_)
            | Check::Expr(_) => None,
        })
        .collect();
    let builtin = (
        Meta::built_in("commit-msg", policy, ctx.input.now),
        commit::CommitConfig::new(None),
    );
    let rules: Vec<(&Meta, &commit::CommitConfig)> = if defined.is_empty() {
        vec![(&builtin.0, &builtin.1)]
    } else {
        defined
    };
    let mut findings = Vec::new();
    for (meta, config) in &rules {
        for problem in commit::check(message, config, &ids) {
            findings.push(meta.finding(
                codes::COMMIT_MSG,
                problem.what,
                "commit messages follow Conventional Commits (conventionalcommits.org)",
                problem.fix,
                Place {
                    project: None,
                    path: None,
                    line: Some(problem.line),
                },
            ));
        }
    }
    findings.sort_by(|a, b| a.order().cmp(&b.order()));
    findings.dedup();
    Evaluation {
        findings,
        waived: Vec::new(),
        rules: rules.len(),
    }
}
