//! From the contract to rules ready to run: selectors parsed, regular expressions compiled,
//! arguments checked. A mistake here is a mistake in the contract (exit 2), reported once, with
//! its place, before any file is read.

use codebase_model::contract::{
    Contract, Diagnostic, OneOrMany, PathCheck, RequireMention, Rule, Scalar,
};
use codebase_model::{Locator, Step};
use regex::Regex;

use crate::codes;
use crate::commit::CommitConfig;
use crate::delegate::Spec;
use crate::meta::Meta;
use crate::scan::Globs;
use crate::{Input, Selector};

/// What a rule checks.
pub(crate) enum Check {
    Requires(Vec<String>),
    Forbids(Vec<String>),
    Mention {
        file: String,
        of: Of,
    },
    Contains {
        file: String,
        text: String,
    },
    Matches {
        file: String,
        pattern: Regex,
    },
    MaxSize {
        bytes: u64,
        paths: Globs,
    },
    ForbidsContent {
        pattern: regex::bytes::Regex,
        paths: Globs,
    },
    Json(PathSpec),
    Toml(PathSpec),
    Codeowners {
        file: Option<String>,
    },
    CommitMsg(CommitConfig),
    /// A rule an external tool owns.
    Delegate(Spec),
    /// A level-2 rule: a CEL expression.
    Expr(crate::expr::Expr),
}

/// What of a project a file must mention.
#[derive(Clone, Copy)]
pub(crate) enum Of {
    Path,
    Name,
}

/// A value at a path of a JSON or TOML file.
pub(crate) struct PathSpec {
    pub(crate) file: String,
    pub(crate) path: String,
    pub(crate) segments: Vec<String>,
    pub(crate) expect: Expect,
}

pub(crate) enum Expect {
    Equals(Scalar),
    Matches(Regex),
    Exists(bool),
}

/// A `[[rule]]`, compiled.
pub(crate) struct CompiledRule {
    pub(crate) meta: Meta,
    pub(crate) selector: Option<Selector>,
    pub(crate) check: Check,
    /// The index in `[[rule]]`, for the place of the rule in the contract.
    pub(crate) index: usize,
}

/// The two ends of an edge, compiled: each side is any of its selectors.
pub(crate) struct EdgeSel {
    pub(crate) from: Vec<Selector>,
    pub(crate) to: Vec<Selector>,
    /// The `to` as written, for messages.
    pub(crate) to_text: String,
}

/// A `[[deps.rule]]`, compiled.
pub(crate) struct DepsRule {
    pub(crate) meta: Meta,
    pub(crate) deny: Option<EdgeSel>,
    pub(crate) allow_only: Option<EdgeSel>,
    pub(crate) allow: Option<EdgeSel>,
}

pub(crate) struct Compiled {
    pub(crate) rules: Vec<CompiledRule>,
    pub(crate) deps: Vec<DepsRule>,
}

struct Builder<'a> {
    locator: Locator<'a>,
    errors: Vec<Diagnostic>,
}

impl Builder<'_> {
    fn selector(&mut self, text: &str, id: &str, at: &[Step<'_>]) -> Option<Selector> {
        match Selector::parse(text) {
            Ok(selector) => Some(selector),
            Err(error) => {
                self.errors.push(Diagnostic::new(
                    codes::SELECTOR,
                    format!("selector `{text}` of rule `{id}` is invalid: {error}"),
                    "a selector says which projects a rule applies to",
                    "write terms such as `kind:app`, `tag:x`, `lang:rust`, `path:apps/*` or `npm:@org/name`, joined with `|` and `&`, with `!` and parentheses",
                    self.locator.location(at),
                ));
                None
            }
        }
    }

    fn pattern(&mut self, text: &str, id: &str, at: &[Step<'_>]) -> Option<Regex> {
        match Regex::new(&format!(r"\A(?:{text})\z")) {
            Ok(regex) => Some(regex),
            Err(error) => {
                let first = error.to_string();
                let reason = first.lines().last().unwrap_or("invalid").trim().to_owned();
                self.errors.push(Diagnostic::new(
                    codes::PATTERN,
                    format!("pattern `{text}` of rule `{id}` is not a regular expression: {reason}"),
                    "patterns use the syntax of the Rust `regex` crate and match the whole value",
                    "fix the expression; write a literal `.` as `\\\\.` in a TOML basic string, or use a TOML literal string with single quotes",
                    self.locator.location(at),
                ));
                None
            }
        }
    }

    /// A regular expression that may match anywhere in a file's bytes.
    fn unanchored(&mut self, text: &str, id: &str, at: &[Step<'_>]) -> Option<regex::bytes::Regex> {
        match regex::bytes::Regex::new(text) {
            Ok(regex) => Some(regex),
            Err(error) => {
                let first = error.to_string();
                let reason = first.lines().last().unwrap_or("invalid").trim().to_owned();
                self.errors.push(Diagnostic::new(
                    codes::PATTERN,
                    format!("regex `{text}` of rule `{id}` is not a regular expression: {reason}"),
                    "regular expressions use the syntax of the Rust `regex` crate and may match anywhere in a file",
                    "fix the expression; write a literal `.` as `\\\\.` in a TOML basic string, or use a TOML literal string with single quotes",
                    self.locator.location(at),
                ));
                None
            }
        }
    }

    /// One of `deny`, `allow_only`, `allow`: `Err` when it has a mistake (already reported).
    fn side(
        &mut self,
        edge: Option<&codebase_model::contract::Edge>,
        id: &str,
        at: &[Step<'_>],
        key: &'static str,
    ) -> Result<Option<EdgeSel>, ()> {
        let Some(edge) = edge else {
            return Ok(None);
        };
        let mut path: Vec<Step<'_>> = at.iter().map(clone_step).collect();
        path.push(Step::Key(key));
        self.edge(edge, id, &path).map(Some).ok_or(())
    }

    fn edge(
        &mut self,
        edge: &codebase_model::contract::Edge,
        id: &str,
        at: &[Step<'_>],
    ) -> Option<EdgeSel> {
        let side =
            |this: &mut Self, selectors: &OneOrMany, key: &'static str| -> Option<Vec<Selector>> {
                let mut path: Vec<Step<'_>> = at.iter().map(clone_step).collect();
                path.push(Step::Key(key));
                let mut compiled = Vec::new();
                let mut ok = true;
                for text in selectors.to_vec() {
                    match this.selector(text, id, &path) {
                        Some(selector) => compiled.push(selector),
                        None => ok = false,
                    }
                }
                ok.then_some(compiled)
            };
        let from = side(self, &edge.from, "from");
        let to = side(self, &edge.to, "to");
        Some(EdgeSel {
            from: from?,
            to: to?,
            to_text: edge.to.to_vec().join(", "),
        })
    }

    fn path_check(&mut self, check: &PathCheck, id: &str, at: &[Step<'_>]) -> Option<PathSpec> {
        let expect = if let Some(value) = &check.equals {
            Some(Expect::Equals(value.clone()))
        } else if let Some(pattern) = &check.matches {
            self.pattern(pattern, id, at).map(Expect::Matches)
        } else {
            check.exists.map(Expect::Exists)
        };
        if check.path.trim().is_empty() {
            self.errors.push(Diagnostic::new(
                codes::ARGUMENT,
                format!("rule `{id}` has an empty `path`"),
                "a path names a value of the file: keys separated by dots",
                "write the path, for example `license` or `lints.workspace`",
                self.locator.location(at),
            ));
            return None;
        }
        Some(PathSpec {
            file: check.file.clone(),
            path: check.path.clone(),
            segments: check.path.split('.').map(str::to_owned).collect(),
            expect: expect?,
        })
    }

    fn mention(
        &mut self,
        mention: &RequireMention,
        id: &str,
        at: &[Step<'_>],
    ) -> Option<(String, Of)> {
        let of = match mention.of.as_str() {
            "project.path" | "project.id" => Of::Path,
            "project.name" => Of::Name,
            other => {
                self.errors.push(Diagnostic::new(
                    codes::ARGUMENT,
                    format!("rule `{id}` asks for the mention of `{other}`, which is not a property of a project"),
                    "`of` names what the file must mention",
                    "use `project.path` or `project.name`",
                    self.locator.location(at),
                ));
                return None;
            }
        };
        let file = mention.file.strip_prefix('/').unwrap_or(&mention.file);
        Some((file.to_owned(), of))
    }
}

fn clone_step<'a>(step: &Step<'a>) -> Step<'a> {
    match step {
        Step::Key(key) => Step::Key(key),
        Step::Index(index) => Step::Index(*index),
    }
}

fn check_of(builder: &mut Builder<'_>, rule: &Rule, at: &[Step<'_>]) -> Option<Check> {
    let key = |name: &'static str| -> Vec<Step<'_>> {
        let mut path: Vec<Step<'_>> = at.iter().map(clone_step).collect();
        path.push(Step::Key(name));
        path
    };
    let id = rule.id.as_str();
    if !rule.requires.is_empty() {
        return Some(Check::Requires(rule.requires.clone()));
    }
    if !rule.forbids.is_empty() {
        return Some(Check::Forbids(rule.forbids.clone()));
    }
    if let Some(mention) = &rule.require_mention {
        let (file, of) = builder.mention(mention, id, &key("require_mention"))?;
        return Some(Check::Mention { file, of });
    }
    if let Some(contains) = &rule.file_contains {
        return Some(Check::Contains {
            file: contains.file.clone(),
            text: contains.text.clone(),
        });
    }
    if let Some(matches) = &rule.file_matches {
        let pattern = builder.pattern(&matches.pattern, id, &key("file_matches"))?;
        return Some(Check::Matches {
            file: matches.file.clone(),
            pattern,
        });
    }
    if let Some(size) = &rule.max_size {
        return Some(Check::MaxSize {
            bytes: size.bytes,
            paths: Globs::new(&size.paths),
        });
    }
    if let Some(content) = &rule.forbids_content {
        let pattern = builder.unanchored(&content.regex, id, &key("forbids_content"))?;
        return Some(Check::ForbidsContent {
            pattern,
            paths: Globs::new(&content.paths),
        });
    }
    if let Some(check) = &rule.json_path {
        return builder
            .path_check(check, id, &key("json_path"))
            .map(Check::Json);
    }
    if let Some(check) = &rule.toml_path {
        return builder
            .path_check(check, id, &key("toml_path"))
            .map(Check::Toml);
    }
    if let Some(owners) = &rule.codeowners {
        return Some(Check::Codeowners {
            file: owners.file.clone(),
        });
    }
    if let Some(commit) = &rule.commit_msg {
        return Some(Check::CommitMsg(CommitConfig::new(Some(commit))));
    }
    if let Some(text) = &rule.expr {
        return match crate::expr::compile(text) {
            Ok(expr) => Some(Check::Expr(expr)),
            Err(problem) => {
                builder.errors.push(Diagnostic::new(
                    codes::EXPRESSION,
                    format!("the expression of rule `{id}` is not valid: {problem}"),
                    "an expression is CEL, written for the API of version 1; each error is `line:column: what`",
                    "fix the syntax of `expr`; strings use single or double quotes, `&&` and `||` join conditions",
                    builder.locator.location(&key("expr")),
                ));
                None
            }
        };
    }
    match Spec::of(rule) {
        Some(Ok(spec)) => return Some(Check::Delegate(spec)),
        Some(Err(problem)) => {
            builder.errors.push(Diagnostic::new(
                codes::ARGUMENT,
                problem,
                "`parse` says how the output of the tool becomes findings",
                "use `exit-code`, `sarif` or `json:depcruise`",
                builder.locator.location(&key("delegate")),
            ));
            return None;
        }
        None => {}
    }
    None
}

/// Compiles every rule of the contract, or reports every mistake.
pub(crate) fn compile(contract: &Contract, input: &Input<'_>) -> Result<Compiled, Vec<Diagnostic>> {
    let mut builder = Builder {
        locator: Locator::new(input.contract_text),
        errors: Vec::new(),
    };
    let policy = contract.policy.as_ref().and_then(|p| p.severity_default);
    let mut rules = Vec::new();
    for (index, rule) in contract.rule.iter().enumerate() {
        let at = [Step::Key("rule"), Step::Index(index)];
        let selector = rule.r#for.as_deref().and_then(|text| {
            let mut path: Vec<Step<'_>> = at.iter().map(clone_step).collect();
            path.push(Step::Key("for"));
            builder.selector(text, &rule.id, &path)
        });
        let invalid_selector = rule.r#for.is_some() && selector.is_none();
        let check = check_of(&mut builder, rule, &at);
        if let (Some(check), false) = (check, invalid_selector) {
            rules.push(CompiledRule {
                meta: Meta::of_rule(rule, policy, input.now),
                selector,
                check,
                index,
            });
        }
    }
    let mut deps = Vec::new();
    for (index, rule) in contract.deps.iter().flat_map(|d| d.rule.iter()).enumerate() {
        let at = [Step::Key("deps"), Step::Key("rule"), Step::Index(index)];
        let deny = builder.side(rule.deny.as_ref(), &rule.id, &at, "deny");
        let allow_only = builder.side(rule.allow_only.as_ref(), &rule.id, &at, "allow_only");
        let allow = builder.side(rule.allow.as_ref(), &rule.id, &at, "allow");
        if let (Ok(deny), Ok(allow_only), Ok(allow)) = (deny, allow_only, allow) {
            let mut meta = Meta::new(
                &rule.id,
                rule.severity,
                policy,
                rule.becomes_error.as_deref(),
                input.now,
            );
            meta.message = rule.message.clone();
            meta.locked = rule.locked == Some(true);
            deps.push(DepsRule {
                meta,
                deny,
                allow_only,
                allow,
            });
        }
    }
    if builder.errors.is_empty() {
        Ok(Compiled { rules, deps })
    } else {
        Err(builder.errors)
    }
}
