//! The rules of the contract that serde cannot state: they look across fields, or at the
//! shape of a value. Each finding points into the source through the locator.

use std::collections::HashSet;
use std::ops::Range;

use crate::capability::is_name;
use crate::date::Date;
use crate::diagnostic::{Diagnostic, Location, codes};
use crate::glob;
use crate::locate::{Locator, Seg, render_path};
use crate::parse::{Container, unknown_key};
use crate::schema::{Contract, Env, OneOrMany, StepEntry, Task, ToolSpec, ToolchainEntry};

/// DEC-0017: a waiver lasts 90 days at most, unless the policy of the rule says otherwise.
const DEFAULT_WAIVER_DAYS: u32 = 90;

/// The ecosystems of design/02 section 3.9.
const ECOSYSTEMS: &[&str] = &["cargo", "npm", "go", "python"];

/// More problems of the workflows, found by a caller that has what the contract crate lacks
/// (the CEL engine, for the `when` of a step): they are placed at their lines like the others.
pub type ExtraChecks<'f> = dyn Fn(&Contract) -> Vec<crate::workflow::WorkflowProblem> + 'f;

struct Checker<'c, 'a, 'i> {
    contract: &'c Contract,
    extra: Option<&'c ExtraChecks<'c>>,
    src: &'c str,
    locator: &'c Locator<'a, 'i>,
    today: Option<Date>,
    found: Vec<Diagnostic>,
}

pub(crate) fn validate(
    contract: &Contract,
    src: &str,
    locator: &Locator<'_, '_>,
    today: Option<Date>,
    extra: Option<&ExtraChecks<'_>>,
) -> Vec<Diagnostic> {
    let mut checker = Checker {
        extra,
        contract,
        src,
        locator,
        today,
        found: Vec::new(),
    };
    checker.extends();
    checker.kinds();
    checker.ecosystems();
    checker.rules();
    checker.deps_rules();
    checker.tasks();
    checker.workflows();
    checker.envs();
    checker.toolchain();
    checker.waivers();
    checker.cache();
    checker.hooks();
    checker.capabilities();
    checker.found
}

fn key(name: &str) -> Seg {
    Seg::key(name)
}

/// A duration: digits and a unit, such as `500ms`, `30s`, `5m`, `1h`.
fn is_duration(text: &str) -> bool {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let unit = text.get(digits..).unwrap_or("");
    digits > 0 && ["ms", "s", "m", "h"].contains(&unit)
}

/// An exact version: starts with a digit, no range operator, no wildcard.
pub(crate) fn is_exact_version(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        && !text.split('.').any(|part| part.eq_ignore_ascii_case("x"))
}

/// A file that holds secrets: `.env` and its variants, but not the committed examples.
fn is_secret_env_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == ".env"
        || (name.starts_with(".env.")
            && !["example", "sample", "template", "dist"]
                .iter()
                .any(|suffix| name.ends_with(&format!(".{suffix}"))))
}

/// What is wrong with a `reports` entry, if anything: an unknown kind (only `junit` is
/// known), an empty glob, an absolute one (`/`, `\`, a drive letter) or one with a `..`
/// segment.
fn report_problem(entry: &str) -> Option<&'static str> {
    let Some(("junit", glob)) = entry.split_once(':') else {
        return Some("the kind before `:` is not `junit`, the one kind of report Codebase reads");
    };
    if glob.is_empty() {
        return Some("the glob after `junit:` is empty");
    }
    let mut chars = glob.chars();
    let drive = chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':');
    if glob.starts_with(['/', '\\']) || drive {
        return Some("the glob is absolute; it is relative to the project");
    }
    if glob.split(['/', '\\']).any(|segment| segment == "..") {
        return Some("the glob has a `..` segment, which would leave the project");
    }
    None
}

impl Checker<'_, '_, '_> {
    fn at(&self, span: Option<Range<usize>>) -> Option<Location> {
        span.map(|s| Location::of_span(self.src, &s))
    }

    /// The key, or the value when the path ends in an index.
    fn at_path(&self, path: &[Seg]) -> Option<Location> {
        self.at(self.locator.span(path))
    }

    fn at_value(&self, path: &[Seg]) -> Option<Location> {
        self.at(self.locator.value_span(path))
    }

    /// The later in the file of the given keys of one table.
    fn at_latest(&self, base: &[Seg], names: &[&str]) -> Option<Location> {
        let spans = names.iter().filter_map(|name| {
            let mut path = base.to_vec();
            path.push(key(name));
            self.locator.span(&path)
        });
        self.at(spans.max_by_key(|s| s.start))
    }

    fn push(
        &mut self,
        code: &'static str,
        what: String,
        why: &str,
        fix: String,
        at: Option<Location>,
    ) {
        self.found.push(Diagnostic::new(code, what, why, fix, at));
    }

    fn extends(&mut self) {
        for (index, source) in self.contract.extends.iter().enumerate() {
            let known = ["gh:", "git:", "path:"].iter().any(|prefix| {
                source
                    .strip_prefix(prefix)
                    .is_some_and(|rest| !rest.is_empty())
            });
            if !known {
                let at = self.at_value(&[key("extends"), Seg::Index(index)]);
                self.push(
                    codes::INVALID_VALUE,
                    format!("`{source}` is not a source `extends` understands"),
                    "layers are fetched from GitHub, a git remote or a local directory, and pinned in codebase.lock",
                    "use `gh:<owner>/<repo>[//<subdir>]@<ref>`, `git:<url>[//<subdir>]@<ref>` or `path:<dir>`"
                        .to_owned(),
                    at,
                );
            }
        }
    }

    fn kinds(&mut self) {
        let kinds: Vec<_> = self.contract.kinds.iter().collect();
        for (i, (first_name, first)) in kinds.iter().enumerate() {
            for (second_name, second) in kinds.iter().skip(i + 1) {
                let clash = first
                    .paths
                    .iter()
                    .flat_map(|a| second.paths.iter().map(move |b| (a, b)))
                    .find(|(a, b)| glob::overlap(a, b));
                let Some((a, b)) = clash else { continue };
                let paths_of = |name: &str| vec![key("kinds"), key(name), key("paths")];
                let spans = [
                    self.locator.span(&paths_of(first_name)),
                    self.locator.span(&paths_of(second_name)),
                ];
                let at = self.at(spans.into_iter().flatten().max_by_key(|s| s.start));
                self.push(
                    codes::OVERLAPPING_KINDS,
                    format!(
                        "kinds `{first_name}` and `{second_name}` overlap: `{a}` and `{b}` can match the same path"
                    ),
                    "a path may match at most one kind",
                    "narrow one of the globs, or merge the two kinds".to_owned(),
                    at,
                );
            }
        }
    }

    fn ecosystems(&mut self) {
        for name in self.contract.ecosystems.keys() {
            if !ECOSYSTEMS.contains(&name.as_str()) {
                let at = self.at_path(&[key("ecosystems"), key(name)]);
                let diagnostic = unknown_key(
                    name,
                    &Container::Table("ecosystems".to_owned()),
                    ECOSYSTEMS,
                    at,
                );
                self.found.push(diagnostic);
            }
        }
    }

    fn duplicate(&mut self, table: &str, ids: &[&str], base: &[&str]) {
        let mut seen = HashSet::new();
        for (index, id) in ids.iter().enumerate() {
            if !seen.insert(*id) {
                let mut path: Vec<Seg> = base.iter().map(|b| key(b)).collect();
                path.push(Seg::Index(index));
                path.push(key("id"));
                let at = self.at_value(&path);
                self.push(
                    codes::DUPLICATE_ID,
                    format!("duplicate id `{id}` in `{table}`"),
                    "ids are unique: layers merge rules by id, and waivers name a rule by id",
                    "rename one of them, or delete the duplicate".to_owned(),
                    at,
                );
            }
        }
    }

    /// Exactly one of `names` must be set; `present` says which are.
    fn exactly_one(
        &mut self,
        subject: &str,
        base: &[Seg],
        names: &[&str],
        present: &[bool],
        required: bool,
    ) {
        let mut set: Vec<(&str, usize)> = names
            .iter()
            .zip(present)
            .filter(|(_, is_set)| **is_set)
            .filter_map(|(name, _)| {
                let mut path = base.to_vec();
                path.push(key(name));
                self.locator.span(&path).map(|s| (*name, s.start))
            })
            .collect();
        set.sort_by_key(|(_, start)| *start);
        let list = |items: &[&str]| {
            items
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if set.len() > 1 {
            let used: Vec<&str> = set.iter().map(|(n, _)| *n).collect();
            let at = self.at_latest(base, &used);
            self.push(
                codes::EXCLUSIVE_KEYS,
                format!(
                    "{subject} sets {} together; exactly one of {} is allowed",
                    used.iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(" and "),
                    list(names)
                ),
                "these keys are alternatives, they do not combine",
                format!("keep one of {} and delete the other(s)", list(&used)),
                at,
            );
        } else if set.is_empty() && required {
            let at = self.at_value(base);
            self.push(
                codes::EXCLUSIVE_KEYS,
                format!(
                    "{subject} has none of {}; give exactly one of them",
                    list(names)
                ),
                "a rule must say how it is checked",
                format!("add one of {}", list(names)),
                at,
            );
        }
    }

    fn rules(&mut self) {
        let ids: Vec<&str> = self.contract.rule.iter().map(|r| r.id.as_str()).collect();
        self.duplicate("rule", &ids, &["rule"]);
        for (index, rule) in self.contract.rule.iter().enumerate() {
            let base = [key("rule"), Seg::Index(index)];
            let present = [
                !rule.requires.is_empty(),
                !rule.forbids.is_empty(),
                rule.require_mention.is_some(),
                rule.file_contains.is_some(),
                rule.file_matches.is_some(),
                rule.max_size.is_some(),
                rule.forbids_content.is_some(),
                rule.json_path.is_some(),
                rule.toml_path.is_some(),
                rule.codeowners.is_some(),
                rule.commit_msg.is_some(),
                rule.expr.is_some(),
                rule.delegate.is_some(),
            ];
            self.exactly_one(
                &format!("rule `{}`", rule.id),
                &base,
                &[
                    "requires",
                    "forbids",
                    "require_mention",
                    "file_contains",
                    "file_matches",
                    "max_size",
                    "forbids_content",
                    "json_path",
                    "toml_path",
                    "codeowners",
                    "commit_msg",
                    "expr",
                    "delegate",
                ],
                &present,
                true,
            );
            for (name, check) in [
                ("json_path", &rule.json_path),
                ("toml_path", &rule.toml_path),
            ] {
                if let Some(check) = check {
                    let present = [
                        check.equals.is_some(),
                        check.matches.is_some(),
                        check.exists.is_some(),
                    ];
                    let at = [base[0].clone(), base[1].clone(), key(name)];
                    self.exactly_one(
                        &format!("`{name}` of rule `{}`", rule.id),
                        &at,
                        &["equals", "matches", "exists"],
                        &present,
                        true,
                    );
                }
            }
            if let Some(date) = &rule.becomes_error {
                self.date(date, &base, "becomes_error");
            }
        }
    }

    fn deps_rules(&mut self) {
        let Some(deps) = &self.contract.deps else {
            return;
        };
        let ids: Vec<&str> = deps.rule.iter().map(|r| r.id.as_str()).collect();
        self.duplicate("deps.rule", &ids, &["deps", "rule"]);
        for (index, rule) in deps.rule.iter().enumerate() {
            let base = [key("deps"), key("rule"), Seg::Index(index)];
            let present = [rule.deny.is_some(), rule.allow_only.is_some()];
            self.exactly_one(
                &format!("dependency rule `{}`", rule.id),
                &base,
                &["deny", "allow_only"],
                &present,
                true,
            );
            if rule.allow.is_some() && rule.deny.is_none() {
                let at = self.at_latest(&base, &["allow"]);
                self.push(
                    codes::EXCLUSIVE_KEYS,
                    format!("dependency rule `{}` has `allow` without `deny`", rule.id),
                    "`allow` lists exceptions to a `deny`; alone it states nothing",
                    "add a `deny` to the rule, or delete `allow`".to_owned(),
                    at,
                );
            }
            if let Some(date) = &rule.becomes_error {
                self.date(date, &base, "becomes_error");
            }
        }
    }

    fn tasks(&mut self) {
        let mut all: Vec<(Vec<Seg>, &Task)> = self
            .contract
            .tasks
            .iter()
            .map(|(name, task)| (vec![key("tasks"), key(name)], task))
            .collect();
        for (project, over) in &self.contract.project {
            for (name, task) in &over.tasks {
                all.push((
                    vec![key("project"), key(project), key("tasks"), key(name)],
                    task,
                ));
            }
        }
        for (path, task) in all {
            let shown = render_path(&path);
            self.exactly_one(
                &format!("task `{shown}`"),
                &path,
                &["run", "script"],
                &[task.run.is_some(), task.script.is_some()],
                false,
            );
            if let Some(timeout) = &task.timeout
                && !is_duration(timeout)
            {
                let mut at = path.clone();
                at.push(key("timeout"));
                let location = self.at_value(&at);
                self.push(
                    codes::INVALID_VALUE,
                    format!("`{timeout}` is not a duration for `{shown}.timeout`"),
                    "a timeout is a number and a unit",
                    "write a duration such as `500ms`, `30s`, `5m` or `1h`".to_owned(),
                    location,
                );
            }
            if let Some(ready) = &task.ready_when {
                for problem in ready.problems() {
                    let mut at = path.clone();
                    at.push(key("ready_when"));
                    if problem.key != "ready_when" {
                        at.push(key(problem.key));
                    }
                    let location = self.at_value(&at);
                    self.push(
                        codes::INVALID_VALUE,
                        format!("{} (`{shown}`)", problem.what),
                        "`ready_when` says when a persistent task is ready, with a probe the scheduler can run (DEC-0080)",
                        problem.fix,
                        location,
                    );
                }
            }
            if let Some(env) = &task.env {
                let mut env_path = path.clone();
                env_path.push(key("env"));
                self.env_files(env, &env_path);
            }
            self.reports(task, &path);
            self.staged(task, &path);
        }
    }

    /// `staged = { glob, run }` (MIS-0094): a glob inside the project and a command that takes
    /// the files.
    fn staged(&mut self, task: &Task, base: &[Seg]) {
        let Some(variant) = &task.staged else {
            return;
        };
        let shown = render_path(base);
        let mut problem = |field: &str, what: String, why: &str, fix: &str| {
            let mut path = base.to_vec();
            path.push(key("staged"));
            path.push(key(field));
            let at = self.at_value(&path);
            self.push(codes::STAGED_VARIANT, what, why, fix.to_owned(), at);
        };
        let glob = variant.glob.as_str();
        let drive = glob.chars().nth(1) == Some(':');
        if glob.trim().is_empty()
            || glob.starts_with(['/', '\\'])
            || drive
            || glob.split(['/', '\\']).any(|segment| segment == "..")
        {
            problem(
                "glob",
                format!(
                    "`{shown}.staged.glob` is `{glob}`, which is not a glob inside the project"
                ),
                "the variant is for the staged files of a project that match its glob, relative to the project",
                "write a glob such as `**/*.rs`",
            );
        }
        if variant.run.trim().is_empty() || !variant.run.contains("{files}") {
            problem(
                "run",
                format!("`{shown}.staged.run` has no `{{files}}`"),
                "the variant runs once with the staged paths that match the glob, so its command says where they go",
                "write a command such as `rustfmt --check {files}`",
            );
        }
    }

    /// `reports = ["junit:<glob>", ...]` (MIS-0041): the one kind is `junit`; the glob is
    /// relative to the project and stays in it.
    fn reports(&mut self, task: &Task, base: &[Seg]) {
        for (index, entry) in task.reports.iter().enumerate() {
            let Some(problem) = report_problem(entry) else {
                continue;
            };
            let mut path = base.to_vec();
            path.push(key("reports"));
            let shown = render_path(&path);
            path.push(Seg::Index(index));
            let at = self.at_value(&path);
            self.push(
                codes::REPORTS,
                format!("`{entry}` in `{shown}`: {problem}"),
                "a report is read after each attempt from the project's directory, and never from outside it",
                "write `junit:<glob>`, the glob relative to the project, such as `junit:reports/*.xml`"
                    .to_owned(),
                at,
            );
        }
    }

    fn workflows(&mut self) {
        // A text with `extends` is only a part of its workflows: a table here replaces a
        // layer's whole, and the steps and tasks of the layers are not in it. What needs the
        // whole workflow (an unknown need, a cycle, no steps, the names and targets) is found
        // on the merged contract (`codebase/src/extends.rs`); what depends on the text alone
        // (ids, duplicates, self needs, gates, empty targets) is found here.
        let partial = !self.contract.extends.is_empty();
        let mut problems = crate::workflow::workflow_problems(self.contract);
        if let Some(extra) = self.extra {
            problems.extend(extra(self.contract));
        }
        // A `codebase:` target that is no built-in depends on the text alone (MIS-0060).
        let per_text = if partial {
            crate::workflow::unknown_builtins(self.contract)
        } else {
            Vec::new()
        };
        for problem in problems {
            if partial
                && [codes::WORKFLOW, codes::STEP_UNKNOWN_NEED, codes::STEP_CYCLE]
                    .contains(&problem.code)
                && !per_text.contains(&problem)
            {
                continue;
            }
            let mut path = vec![key("workflows"), key(&problem.workflow)];
            let at = match problem.step {
                Some(index) => {
                    path.push(key("steps"));
                    path.push(Seg::Index(index));
                    let step = self.at_value(&path);
                    match problem.key {
                        Some(name) => {
                            path.push(key(name));
                            self.at_value(&path)
                        }
                        None => step,
                    }
                }
                None => self.at(self.locator.span(&path)),
            };
            self.push(problem.code, problem.what, problem.why, problem.fix, at);
        }
    }

    fn envs(&mut self) {
        if let Some(env) = &self.contract.env {
            self.env_files(env, &[key("env")]);
        }
    }

    fn env_files(&mut self, env: &Env, base: &[Seg]) {
        for (index, file) in env.files.iter().enumerate() {
            if is_secret_env_file(file) {
                let mut path = base.to_vec();
                path.push(key("files"));
                path.push(Seg::Index(index));
                let at = self.at_value(&path);
                self.push(
                    codes::INVALID_VALUE,
                    format!(
                        "`{file}` is listed in `{}.files`: secrets are never inputs",
                        render_path(base)
                    ),
                    "an environment file that holds secrets would end up in cache keys and logs",
                    "list a committed example such as `.env.example` instead".to_owned(),
                    at,
                );
            }
        }
    }

    /// `[cache] enabled = true`: a repository can turn the cache off, never on (DEC-0066).
    fn cache(&mut self) {
        if self.contract.cache.as_ref().and_then(|c| c.enabled) != Some(true) {
            return;
        }
        let at = self.at_value(&[key("cache"), key("enabled")]);
        self.push(
            codes::CACHE_ON,
            "`cache.enabled = true`: a repository cannot turn the task cache on".to_owned(),
            "the cache is the machine's: on by default and turned off by its user; a repository may only turn it off (DEC-0066)",
            "remove the key, or write `enabled = false` to turn the cache off for this repository".to_owned(),
            at,
        );
    }

    /// The steps of `pre-commit` and `commit-msg` (MIS-0090, MIS-0094): built-in steps, or
    /// tasks and workflows as the steps of a workflow. What needs the tasks of the layers is
    /// found where the contract is merged. The `pre-push` entries are not read before MIS-0095.
    fn hooks(&mut self) {
        let partial = !self.contract.extends.is_empty();
        for problem in crate::workflow::hook_problems(self.contract, !partial) {
            if partial && problem.code == codes::WORKFLOW {
                continue;
            }
            let Some(index) = problem.step else {
                continue;
            };
            let table = matches!(
                self.contract.hooks.as_ref().map(|h| h.spec(problem.event)),
                Some(crate::schema::HookSpec::Table(_))
            );
            let mut path = vec![key("hooks"), key(problem.event.name())];
            if table {
                path.push(key("steps"));
            }
            path.push(Seg::Index(index));
            let mut at = self.at_value(&path);
            if let Some(name) = problem.key {
                path.push(key(name));
                at = self.at_value(&path).or(at);
            }
            self.push(problem.code, problem.what, &problem.why, problem.fix, at);
        }
        // `scope` and `fix` belong to the steps of a hook.
        for (name, workflow) in &self.contract.workflows {
            for (index, entry) in workflow.steps.iter().enumerate() {
                let StepEntry::Table(table) = entry else {
                    continue;
                };
                for (field, present) in [
                    ("scope", table.scope.is_some()),
                    ("fix", table.fix.is_some()),
                ] {
                    if !present {
                        continue;
                    }
                    let path = [
                        key("workflows"),
                        key(name),
                        key("steps"),
                        Seg::Index(index),
                        key(field),
                    ];
                    let at = self.at_value(&path);
                    self.push(
                        codes::HOOK_SCOPE,
                        format!("step {} (`{}`) of workflow `{name}` has `{field}`", index + 1, table.id),
                        "`scope` and `fix` are keys of the steps of a git hook: a workflow run by `codebase run` has no staged files",
                        format!("remove `{field}`, or move the step to `[hooks.pre-commit]`"),
                        at,
                    );
                }
            }
        }
    }

    fn toolchain(&mut self) {
        let Some(toolchain) = &self.contract.toolchain else {
            return;
        };
        let named = [
            ("node", &toolchain.node),
            ("bun", &toolchain.bun),
            ("rust", &toolchain.rust),
            ("go", &toolchain.go),
            ("python", &toolchain.python),
        ];
        let mut entries: Vec<(Vec<Seg>, &ToolchainEntry)> = named
            .iter()
            .filter_map(|(name, entry)| {
                entry
                    .as_ref()
                    .map(|e| (vec![key("toolchain"), key(name)], e))
            })
            .collect();
        for (name, entry) in &toolchain.tools {
            entries.push((vec![key("toolchain"), key("tools"), key(name)], entry));
        }
        for (path, entry) in entries {
            match entry {
                ToolchainEntry::Version(version) => self.exact(version, &path),
                ToolchainEntry::Spec(spec) => self.spec(spec, &path),
            }
        }
        self.platforms(&toolchain.platforms);
    }

    /// `[toolchain] platforms`: ids of `codebase-tools`, at least one, none twice.
    fn platforms(&mut self, platforms: &[String]) {
        let base = [key("toolchain"), key("platforms")];
        if platforms.is_empty() {
            // The key is a list that defaults to empty: it is only wrong when it was written.
            if self.locator.span(&base).is_some() {
                let at = self.at_value(&base);
                self.push(
                    codes::INVALID_VALUE,
                    "`toolchain.platforms` is empty".to_owned(),
                    "the lock records the platforms listed here: an empty list would record none",
                    "list the platforms, or remove the key for the default five".to_owned(),
                    at,
                );
            }
            return;
        }
        for (index, id) in platforms.iter().enumerate() {
            let mut path = base.to_vec();
            path.push(Seg::Index(index));
            if codebase_tools::Platform::from_id(id).is_none() {
                let at = self.at_value(&path);
                let known: Vec<String> = codebase_tools::Platform::ALL
                    .iter()
                    .map(|platform| format!("`{}`", platform.id()))
                    .collect();
                self.push(
                    codes::INVALID_VALUE,
                    format!("`{id}` is not a platform id (`toolchain.platforms`)"),
                    "tools are locked for the platforms of the platform list, nothing else",
                    format!("use one of {}", known.join(", ")),
                    at,
                );
            } else if platforms.iter().take(index).any(|earlier| earlier == id) {
                let at = self.at_value(&path);
                self.push(
                    codes::DUPLICATE_ID,
                    format!("`{id}` is listed twice in `toolchain.platforms`"),
                    "a platform has one entry in the lock",
                    format!("remove one of the two `{id}`"),
                    at,
                );
            }
        }
    }

    fn spec(&mut self, spec: &ToolSpec, path: &[Seg]) {
        self.exactly_one(
            &format!("`{}`", render_path(path)),
            path,
            &["from", "version"],
            &[spec.from.is_some(), spec.version.is_some()],
            false,
        );
        if let Some(version) = &spec.version {
            let mut at = path.to_vec();
            at.push(key("version"));
            self.exact(version, &at);
        }
    }

    fn exact(&mut self, version: &str, path: &[Seg]) {
        if !is_exact_version(version) {
            let at = self.at_value(path);
            self.push(
                codes::NOT_EXACT_VERSION,
                format!(
                    "`{version}` is not an exact version for `{}`",
                    render_path(path)
                ),
                "toolchain pins are exact: ranges belong in native manifests, if anywhere",
                "pin one exact version such as `24.21.0`, or read a native pin with `from`"
                    .to_owned(),
                at,
            );
        }
    }

    fn waivers(&mut self) {
        for (index, waiver) in self.contract.waiver.iter().enumerate() {
            let base = [key("waiver"), Seg::Index(index)];
            let missing: Vec<&str> = [
                ("rule", waiver.rule.is_none()),
                ("expires", waiver.expires.is_none()),
                ("owner", waiver.owner.is_none()),
            ]
            .iter()
            .filter(|(_, absent)| *absent)
            .map(|(name, _)| *name)
            .collect();
            if !missing.is_empty() {
                let at = self.at_value(&base);
                self.push(
                    codes::WAIVER_INCOMPLETE,
                    format!(
                        "waiver `waiver[{index}]` is missing {}",
                        missing
                            .iter()
                            .map(|n| format!("`{n}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    "a waiver names its rule, says when it ends and who answers for it (DEC-0017)",
                    format!(
                        "add {} to the waiver",
                        missing
                            .iter()
                            .map(|n| format!("`{n}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    at,
                );
            }
            let created = waiver
                .created
                .as_deref()
                .and_then(|text| self.date(text, &base, "created"));
            let expires = waiver
                .expires
                .as_deref()
                .and_then(|text| self.date(text, &base, "expires"));
            let Some(expires) = expires else { continue };
            let rule = waiver.rule.as_deref().unwrap_or("?");
            let limit = self
                .contract
                .rule
                .iter()
                .find(|r| Some(r.id.as_str()) == waiver.rule.as_deref())
                .and_then(|r| r.waiver_max_days)
                .or_else(|| {
                    self.contract
                        .policy
                        .as_ref()
                        .and_then(|p| p.waiver_max_days)
                })
                .unwrap_or(DEFAULT_WAIVER_DAYS);
            let start = match (created, self.today) {
                (Some(date), _) => Some((date, "created")),
                (None, Some(today)) => Some((today, "today")),
                (None, None) => None,
            };
            if let Some((from, label)) = start {
                let days = from.days_until(expires);
                if days > i64::from(limit) {
                    let mut at = base.to_vec();
                    at.push(key("expires"));
                    let location = self.at_value(&at);
                    self.push(
                        codes::WAIVER_TOO_LONG,
                        format!(
                            "waiver for `{rule}` lasts {days} days (from {label} {from} to {expires}); the limit is {limit} days"
                        ),
                        "a waiver is a loan, not a decision: it ends, and then the rule applies again (DEC-0017)",
                        format!("set `expires` at most {limit} days after {label}, or raise `waiver_max_days` in the policy of the rule"),
                        location,
                    );
                }
            }
            if let Some(today) = self.today
                && expires < today
            {
                let mut at = base.to_vec();
                at.push(key("expires"));
                let location = self.at_value(&at);
                self.push(
                    codes::WAIVER_EXPIRED,
                    format!("waiver for `{rule}` expired on {expires}"),
                    "an expired waiver no longer switches the rule off",
                    format!("fix what `{rule}` reports, or renew the waiver with a new `expires` and a reason"),
                    location,
                );
            }
        }
    }

    /// `[capabilities.*]` of the repository, of the kinds and of the projects, and
    /// `requires_capabilities` (DEC-0071).
    fn capabilities(&mut self) {
        let contract = self.contract;
        for (name, choice) in &contract.capabilities {
            let base = [key("capabilities"), key(name)];
            self.capability_choice(&base, name, choice.engine.as_ref(), &choice.native_file);
        }
        for (kind_name, kind) in &contract.kinds {
            let base = [key("kinds"), key(kind_name)];
            let mut seen = HashSet::new();
            for (index, name) in kind.requires_capabilities.iter().enumerate() {
                let mut path = base.to_vec();
                path.push(key("requires_capabilities"));
                path.push(Seg::Index(index));
                if !is_name(name) {
                    let at = self.at_value(&path);
                    self.bad_capability_name(name, at);
                } else if !seen.insert(name.as_str()) {
                    let at = self.at_value(&path);
                    self.push(
                        codes::DUPLICATE_ID,
                        format!(
                            "`{name}` is listed twice in `kinds.{kind_name}.requires_capabilities`"
                        ),
                        "a kind requires a capability once",
                        format!("remove the second `{name}`"),
                        at,
                    );
                }
            }
            for (name, choice) in &kind.capabilities {
                let mut path = base.to_vec();
                path.push(key("capabilities"));
                path.push(key(name));
                self.capability_choice(&path, name, choice.engine.as_ref(), &choice.native_file);
            }
        }
        for (project, over) in &contract.project {
            for (name, choice) in &over.capabilities {
                let path = [key("project"), key(project), key("capabilities"), key(name)];
                self.capability_choice(&path, name, choice.engine.as_ref(), &choice.native_file);
                self.capability_waiver(&path, name, choice);
            }
        }
    }

    fn bad_capability_name(&mut self, name: &str, at: Option<Location>) {
        self.push(
            codes::INVALID_VALUE,
            format!("`{name}` is not a capability name"),
            "a name is a lowercase word with digits and dashes, at most 40 characters, starting with a letter",
            "write a name such as `format` or `static-analysis`".to_owned(),
            at,
        );
    }

    /// The name, the engine and the native file of one `capabilities` table.
    fn capability_choice(
        &mut self,
        base: &[Seg],
        name: &str,
        engine: Option<&OneOrMany>,
        native_file: &Option<String>,
    ) {
        if !is_name(name) {
            let at = self.at_path(base);
            self.bad_capability_name(name, at);
        }
        let mut path = base.to_vec();
        path.push(key("engine"));
        match engine {
            Some(OneOrMany::Many(_)) => {
                let at = self.at_value(&path);
                self.push(
                    codes::ENGINE_LIST,
                    format!("`engine` of `{}` is a list", render_path(base)),
                    "one engine per capability and project for now (Q-C2 of design/19); a list comes when a use appears",
                    "name one engine, or `recommended`".to_owned(),
                    at,
                );
            }
            Some(OneOrMany::One(engine)) if engine != "recommended" && !is_name(engine) => {
                let at = self.at_value(&path);
                self.push(
                    codes::INVALID_VALUE,
                    format!("`{engine}` is not an engine name"),
                    "an engine is a lowercase word with digits and dashes, or `recommended`",
                    "write the name of an engine of a layer, or `recommended`".to_owned(),
                    at,
                );
            }
            Some(OneOrMany::One(_)) | None => {}
        }
        if native_file
            .as_deref()
            .is_some_and(|file| file.trim().is_empty())
        {
            let mut path = base.to_vec();
            path.push(key("native_file"));
            let at = self.at_value(&path);
            self.push(
                codes::INVALID_VALUE,
                "`native_file` is empty".to_owned(),
                "it names the engine's own configuration file",
                "write a path, or remove the key".to_owned(),
                at,
            );
        }
    }

    /// The waiver of a capability of a project: `waive`, `expires` and `owner` come together,
    /// the date is a date, it is not past and not further than the policy allows (DEC-0017).
    fn capability_waiver(
        &mut self,
        base: &[Seg],
        name: &str,
        choice: &crate::schema::ProjectCapability,
    ) {
        let missing: Vec<&str> = [
            ("waive", choice.waive.is_none()),
            ("expires", choice.expires.is_none()),
            ("owner", choice.owner.is_none()),
        ]
        .iter()
        .filter(|(_, absent)| *absent)
        .map(|(name, _)| *name)
        .collect();
        let any = choice.waive.is_some() || choice.expires.is_some() || choice.owner.is_some();
        if any && !missing.is_empty() {
            let list = missing
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ");
            let at = self.at_value(base);
            self.push(
                codes::WAIVER_INCOMPLETE,
                format!(
                    "the waiver of `{name}` in `{}` is missing {list}",
                    render_path(base)
                ),
                "a waiver says why, when it ends and who answers for it (DEC-0017)",
                format!("add {list}"),
                at,
            );
        }
        let Some(expires) = choice
            .expires
            .as_deref()
            .and_then(|text| self.date(text, base, "expires"))
        else {
            return;
        };
        let limit = self
            .contract
            .policy
            .as_ref()
            .and_then(|p| p.waiver_max_days)
            .unwrap_or(DEFAULT_WAIVER_DAYS);
        let Some(today) = self.today else { return };
        let mut at = base.to_vec();
        at.push(key("expires"));
        let days = today.days_until(expires);
        if days > i64::from(limit) {
            let location = self.at_value(&at);
            self.push(
                codes::WAIVER_TOO_LONG,
                format!(
                    "the waiver of `{name}` lasts {days} days (from today {today} to {expires}); the limit is {limit} days"
                ),
                "a waiver is a loan, not a decision: it ends, and then the capability is required again (DEC-0017)",
                format!("set `expires` at most {limit} days from today, or raise `waiver_max_days` in the policy"),
                location,
            );
        }
        if expires < today {
            let location = self.at_value(&at);
            self.push(
                codes::WAIVER_EXPIRED,
                format!("the waiver of `{name}` expired on {expires}"),
                "an expired waiver no longer excuses the project",
                format!("give the project the capability `{name}`, or renew the waiver with a new `expires`"),
                location,
            );
        }
    }

    /// A waiver date, or a diagnostic.
    fn date(&mut self, text: &str, base: &[Seg], field: &str) -> Option<Date> {
        let parsed = Date::parse(text);
        if parsed.is_none() {
            let mut path = base.to_vec();
            path.push(key(field));
            let at = self.at_value(&path);
            self.push(
                codes::INVALID_DATE,
                format!("`{text}` is not a date: `{field}` must be written `YYYY-MM-DD`"),
                "dates are ISO 8601 calendar dates, so that they compare and never depend on a locale",
                "write the date as `2027-01-31`".to_owned(),
                at,
            );
        }
        parsed
    }
}
