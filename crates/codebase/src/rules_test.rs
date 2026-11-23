//! `codebase rules test [DIR]`: the self-test of the rules (design/03 section 9).
//!
//! Each rule directory holds `rule.toml` (the rule, as a fragment of a contract), `pass/` and
//! `fail/` (two repositories, with an optional `codebase.toml` of their own, merged over the
//! rule) and `expect.toml` (what `fail` must give). The rule passes the self-test when `pass`
//! gives no finding of the rule and `fail` gives exactly the expected ones. A rule without
//! both fixtures fails. A `COMMIT_EDITMSG` file in a fixture is the commit message the
//! `commit-msg` rule is run on.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_contract::{Contract, Date, merge, parse};
use codebase_ecosystems::build_workspace;
use codebase_model::{FileSource, Finding, SourceError};
use codebase_rules::delegate::certify;
use codebase_rules::selftest::{compare, parse_expect};
use codebase_rules::{Failure, Input, evaluate};

/// The date every self-test runs at, so that it never depends on the clock.
fn fixed_today() -> Option<Date> {
    Date::new(2026, 11, 23)
}

/// A directory as a `FileSource`: every regular file under it, `/`-separated.
struct DirSource {
    root: PathBuf,
}

impl DirSource {
    fn walk(&self, dir: &Path, prefix: &str, out: &mut Vec<String>) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let kind = entry.file_type()?;
            if kind.is_dir() {
                self.walk(&entry.path(), &path, out)?;
            } else if kind.is_file() {
                out.push(path);
            }
        }
        Ok(())
    }
}

impl FileSource for DirSource {
    fn files(&self) -> Result<Vec<String>, SourceError> {
        let mut out = Vec::new();
        self.walk(&self.root, "", &mut out).map_err(|error| {
            SourceError::new(format!("cannot list `{}`: {error}", self.root.display()))
        })?;
        out.sort();
        Ok(out)
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        fs::read(self.root.join(path)).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                SourceError::not_found(path)
            } else {
                SourceError::new(format!("cannot read `{path}`: {error}"))
            }
        })
    }
}

/// The ids a rule directory may be named after besides the `[[rule]]` and `[[deps.rule]]` ids
/// of its `rule.toml`: the rules that are sections of the contract.
const BUILT_IN: &[&str] = &[
    "required-files",
    "versions-exact",
    "licence",
    "toolchain-pinned",
    "commit-msg",
];

fn is_rule_dir(dir: &Path) -> bool {
    ["rule.toml", "pass", "fail", "expect.toml"]
        .iter()
        .any(|name| dir.join(name).exists())
}

/// The findings of `rule` on one fixture repository.
fn findings_of(
    rule: &str,
    rule_contract: &Contract,
    fixture: &Path,
    today: Date,
) -> Result<Vec<Finding>, String> {
    let source = DirSource {
        root: fixture.to_path_buf(),
    };
    let own = fixture.join("codebase.toml");
    let contract = if own.is_file() {
        let text = fs::read_to_string(&own)
            .map_err(|e| format!("cannot read `{}`: {e}", own.display()))?;
        let own = parse(&text).map_err(|d| {
            format!(
                "{}/codebase.toml is invalid: {}",
                fixture.display(),
                d.iter()
                    .map(|d| d.what.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })?;
        merge(rule_contract, &own).map_err(|d| {
            format!(
                "rule.toml and codebase.toml do not merge: {}",
                d.iter()
                    .map(|d| d.what.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })?
    } else {
        rule_contract.clone()
    };
    let workspace = build_workspace(&contract, None, &source).map_err(|d| {
        format!(
            "the model of the fixture cannot be built: {}",
            d.iter()
                .map(|d| d.what.clone())
                .collect::<Vec<_>>()
                .join("; ")
        )
    })?;
    let message = fs::read_to_string(fixture.join("COMMIT_EDITMSG")).ok();
    let input = Input {
        contract: &contract,
        contract_text: None,
        workspace: &workspace,
        source: &source,
        now: today,
        staged: None,
        commit_message: message.as_deref(),
    };
    let evaluation = evaluate(&input).map_err(|failure| match failure {
        Failure::Contract(d) => format!(
            "the rule is invalid: {}",
            d.iter()
                .map(|d| d.what.clone())
                .collect::<Vec<_>>()
                .join("; ")
        ),
        Failure::Source { .. } | Failure::Environment { .. } => {
            format!("internal error: {failure}")
        }
    })?;
    Ok(evaluation
        .findings
        .into_iter()
        .filter(|finding| finding.rule == rule)
        .collect())
}

/// Every problem of one rule directory; empty when the rule passes its self-test.
fn test_rule(dir: &Path, today: Date) -> Result<Vec<String>, Failure> {
    let name = dir
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut problems = Vec::new();
    for required in ["rule.toml", "expect.toml"] {
        if !dir.join(required).is_file() {
            problems.push(format!("{required} is missing"));
        }
    }
    for fixture in ["pass", "fail"] {
        if !dir.join(fixture).is_dir() {
            problems.push(format!(
                "the `{fixture}` fixture is missing: a rule needs a pass and a fail fixture"
            ));
        }
    }
    if !problems.is_empty() {
        return Ok(problems);
    }
    let rule_text = match fs::read_to_string(dir.join("rule.toml")) {
        Ok(text) => text,
        Err(error) => return Ok(vec![format!("cannot read rule.toml: {error}")]),
    };
    let rule_contract = match parse(&rule_text) {
        Ok(contract) => contract,
        Err(diagnostics) => {
            return Ok(diagnostics
                .iter()
                .map(|d| format!("rule.toml is invalid: {}", d.what))
                .collect());
        }
    };
    let defined = rule_contract.rule.iter().any(|r| r.id == name)
        || rule_contract
            .deps
            .iter()
            .flat_map(|d| d.rule.iter())
            .any(|r| r.id == name)
        || BUILT_IN.contains(&name.as_str());
    if !defined {
        problems.push(format!(
            "rule.toml defines no rule named `{name}`: the directory is named after the rule"
        ));
        return Ok(problems);
    }
    let expect = match fs::read_to_string(dir.join("expect.toml"))
        .map_err(|e| e.to_string())
        .and_then(|text| parse_expect(&text))
    {
        Ok(expect) => expect,
        Err(error) => return Ok(vec![format!("expect.toml: {error}")]),
    };
    if rule_contract
        .rule
        .iter()
        .any(|rule| rule.id == name && rule.delegate.is_some())
    {
        // A delegate rule runs its tool on the two trees: the tool has the last word.
        let environment = std::env::vars_os().collect();
        problems.extend(certify(
            &rule_contract,
            &name,
            &dir.join("pass"),
            &dir.join("fail"),
            &expect,
            &environment,
            today,
        )?);
        return Ok(problems);
    }
    match findings_of(&name, &rule_contract, &dir.join("pass"), today) {
        Ok(found) if found.is_empty() => {}
        Ok(found) => {
            for finding in found {
                problems.push(format!(
                    "pass: the rule fires on the conform fixture: {}",
                    finding.message
                ));
            }
        }
        Err(error) => problems.push(format!("pass: {error}")),
    }
    match findings_of(&name, &rule_contract, &dir.join("fail"), today) {
        Ok(found) => {
            let refs: Vec<&Finding> = found.iter().collect();
            if let Err(differences) = compare(&expect, &refs) {
                problems.extend(differences.into_iter().map(|d| format!("fail: {d}")));
            }
        }
        Err(error) => problems.push(format!("fail: {error}")),
    }
    Ok(problems)
}

/// The rule directories to test: `(label, directory)`, sorted by label.
///
/// `DIR` is a rule directory, a directory of rule directories, a layer (`layer.toml`, its rules
/// are in `rules/`) or a directory of layers (`layers/`): the rules of a layer are labelled
/// `<layer>/<rule>`.
fn collect(root: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let name_of = |path: &Path| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let layer_rules = |layer: &Path, out: &mut Vec<(String, PathBuf)>| -> std::io::Result<()> {
        let rules = layer.join("rules");
        if !rules.is_dir() {
            return Ok(());
        }
        for entry in fs::read_dir(&rules)?.flatten() {
            let path = entry.path();
            if path.is_dir() && is_rule_dir(&path) {
                out.push((format!("{}/{}", name_of(layer), name_of(&path)), path));
            }
        }
        Ok(())
    };
    let mut dirs = Vec::new();
    if root.join("rule.toml").is_file() {
        dirs.push((name_of(root), root.to_path_buf()));
    } else if root.join("layer.toml").is_file() {
        layer_rules(root, &mut dirs)?;
    } else {
        for entry in fs::read_dir(root)?.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path.join("layer.toml").is_file() {
                layer_rules(&path, &mut dirs)?;
            } else if is_rule_dir(&path) {
                dirs.push((name_of(&path), path));
            }
        }
    }
    dirs.sort();
    Ok(dirs)
}

/// `codebase rules test [DIR]`.
pub(crate) fn run(dir: &str) -> ExitCode {
    let Some(today) = fixed_today() else {
        eprintln!("internal error: the date of the self-test is invalid");
        return ExitCode::from(3);
    };
    let dirs = match collect(&PathBuf::from(dir)) {
        Ok(dirs) => dirs,
        Err(error) => {
            eprintln!("error: cannot read `{dir}`: {error}");
            return ExitCode::from(4);
        }
    };
    if dirs.is_empty() {
        println!(
            "FAIL no rule directory in `{dir}`: a rule directory holds rule.toml, pass/, fail/ and expect.toml"
        );
        return ExitCode::from(1);
    }
    // A tool that is not installed is a notice, unless CI says it must be there.
    let tools_required = std::env::var_os("CODEBASE_REQUIRE_DELEGATE_TOOLS").is_some();
    let mut failed = 0;
    for (name, rule) in &dirs {
        let problems = match test_rule(rule, today) {
            Ok(problems) => problems,
            Err(Failure::Environment {
                rule: id,
                program,
                install,
            }) => {
                if tools_required {
                    eprintln!("error: rule `{id}` needs `{program}`, which is not on the PATH");
                    eprintln!("   = fix: {install}");
                    return ExitCode::from(4);
                }
                println!("SKIP {name} (needs `{program}`, which is not on the PATH: {install})");
                continue;
            }
            Err(failure) => {
                eprintln!("error: {failure}");
                return ExitCode::from(3);
            }
        };
        if problems.is_empty() {
            println!("ok   {name}");
        } else {
            failed += 1;
            println!("FAIL {name}");
            for problem in problems {
                println!("       {problem}");
            }
        }
    }
    println!(
        "{} rule{}, {failed} failed",
        dirs.len(),
        if dirs.len() == 1 { "" } else { "s" }
    );
    ExitCode::from(u8::from(failed > 0))
}
