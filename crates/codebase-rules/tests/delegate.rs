//! Milestone J2 acceptance check: delegate rules run an external tool as a subprocess with a
//! strict environment, map its output to findings, and are certified by the pass and fail
//! fixtures of the rule (design/03 sections 3.5 and 9). A tool that is not there is an
//! environment problem (exit 4), never a pass.
//!
//! The tool is `fake-delegate` (tests/support/fake_delegate.rs), a small program built with the
//! tests, so that nothing here depends on an installed tool or on a shell. The real tools are in
//! `delegate_depcruise.rs`.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use codebase_model::contract::{Date, Severity, parse};
use codebase_model::{Finding, MemorySource, SCHEMA, Workspace};
use codebase_rules::delegate::{Host, WINDOWS_SYSTEM_VARIABLES, certify, run_rule};
use codebase_rules::selftest::parse_expect;
use codebase_rules::{Evaluation, Failure, Input, codes, evaluate_with};

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-delegate-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn write(&self, path: &str, content: &str) -> Test {
        let full = self.0.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, content)?;
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn copy_tree(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/delegate")
}

/// The directory of the fake tool: the only entry of the `PATH` of a test.
fn fake_dir() -> Result<PathBuf, Box<dyn Error>> {
    Ok(Path::new(env!("CARGO_BIN_EXE_fake-delegate"))
        .parent()
        .ok_or("the directory of fake-delegate")?
        .to_path_buf())
}

/// A host whose whole environment is `PATH` (the fake tool) and `vars`.
fn host(root: &Path, vars: &[(&str, &str)]) -> Result<Host, Box<dyn Error>> {
    let mut environment: BTreeMap<OsString, OsString> = BTreeMap::new();
    environment.insert("PATH".into(), fake_dir()?.into_os_string());
    for (name, value) in vars {
        environment.insert((*name).into(), (*value).into());
    }
    Ok(Host {
        root: root.to_path_buf(),
        environment,
    })
}

fn today() -> Result<Date, Box<dyn Error>> {
    Date::new(2026, 11, 23).ok_or_else(|| "the test date".into())
}

/// The contract of a test: one rule `r` that delegates to the task `t`.
fn contract_of(task: &str, delegate: &str, extra: &str) -> String {
    format!(
        "schema = 1\n{extra}\n[tasks.t]\n{task}\n\n[[rule]]\nid = \"r\"\ndelegate = {{ task = \"t\"{delegate} }}\n"
    )
}

fn evaluate_with_host(
    contract: &str,
    host: Option<&Host>,
) -> Result<Result<Evaluation, Failure>, Box<dyn Error>> {
    let contract = parse(contract).map_err(|d| format!("the contract is invalid: {d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: Vec::new(),
        edges: Vec::new(),
        notices: Vec::new(),
    };
    let source = MemorySource::new();
    let input = Input {
        contract: &contract,
        contract_text: None,
        workspace: &workspace,
        source: &source,
        now: today()?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    Ok(evaluate_with(&input, host))
}

fn findings_of(contract: &str, host: &Host) -> Result<Vec<Finding>, Box<dyn Error>> {
    let evaluation = evaluate_with_host(contract, Some(host))?.map_err(|f| f.to_string())?;
    Ok(evaluation.findings)
}

fn one(findings: Vec<Finding>) -> Result<Finding, Box<dyn Error>> {
    let mut findings = findings;
    if findings.len() == 1 {
        findings.pop().ok_or_else(|| "one finding".into())
    } else {
        Err(format!("one finding expected, got {findings:#?}").into())
    }
}

// ----------------------------------------------------------------- running a task

#[test]
fn without_a_host_a_delegate_rule_is_reported_as_not_evaluated() -> Test {
    let contract = contract_of("run = \"fake-delegate lint src\"", "", "");
    let evaluation = evaluate_with_host(&contract, None)?.map_err(|f| f.to_string())?;
    let finding = one(evaluation.findings)?;
    assert_eq!(finding.code, codes::NOT_EVALUATED);
    assert_eq!(finding.severity, Severity::Info);
    Ok(())
}

#[test]
fn a_task_that_exits_0_gives_no_finding() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "nothing wrong\n")?;
    let contract = contract_of("run = \"fake-delegate lint src\"", "", "");
    let found = findings_of(&contract, &host(&repo.0, &[])?)?;
    assert!(found.is_empty(), "{found:#?}");
    Ok(())
}

#[test]
fn a_task_that_fails_gives_one_finding_that_keeps_the_output() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "ok\nthe FORBIDDEN word\n")?;
    let contract = contract_of("run = \"fake-delegate lint src\"", "", "");
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert_eq!(finding.rule, "r");
    assert_eq!(finding.code, codes::DELEGATE_FAILED);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.path, None);
    assert!(
        finding.message.contains("`t`") && finding.message.contains('1'),
        "{}",
        finding.message
    );
    assert_eq!(
        finding.detail.as_deref(),
        Some("src/a.txt:2: forbidden word on this line")
    );
    assert!(
        finding.fix.contains("fake-delegate lint src"),
        "the fix names the command: {}",
        finding.fix
    );
    assert_eq!(finding.docs, "https://docs.codebase.invalid/r/r");
    Ok(())
}

#[test]
fn stdout_then_stderr_are_the_detail_without_carriage_returns() -> Test {
    let repo = Scratch::new()?;
    let contract = contract_of("run = \"fake-delegate say out-text err-text 3\"", "", "");
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert!(finding.message.contains('3'), "{}", finding.message);
    assert_eq!(finding.detail.as_deref(), Some("out-text\nerr-text"));
    Ok(())
}

#[test]
fn the_severity_and_the_message_of_the_rule_apply_to_what_the_tool_found() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "FORBIDDEN\n")?;
    let contract = format!(
        "{}severity = \"warning\"\nmessage = \"words are checked by a tool\"\n",
        contract_of("run = \"fake-delegate lint src\"", "", "")
    );
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.why, "words are checked by a tool");
    Ok(())
}

#[test]
fn a_waiver_switches_off_the_findings_of_a_delegate_rule() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "FORBIDDEN\n")?;
    let contract = format!(
        "{}\n[[waiver]]\nrule = \"r\"\nexpires = \"2026-12-01\"\nowner = \"@someone\"\nreason = \"later\"\n",
        contract_of("run = \"fake-delegate lint src\"", "", "")
    );
    let evaluation =
        evaluate_with_host(&contract, Some(&host(&repo.0, &[])?))?.map_err(|f| f.to_string())?;
    assert!(evaluation.findings.is_empty(), "{:#?}", evaluation.findings);
    assert_eq!(evaluation.waived.len(), 1);
    Ok(())
}

#[test]
fn the_task_runs_at_the_root_of_the_repository() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "x")?;
    repo.write("top.txt", "x")?;
    let contract = contract_of("run = \"fake-delegate ls\"", "", "");
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert_eq!(finding.detail.as_deref(), Some("src/a.txt\ntop.txt"));
    Ok(())
}

#[test]
fn a_command_line_is_split_into_words_and_no_shell_is_involved() -> Test {
    let repo = Scratch::new()?;
    let contract = contract_of(
        "run = \"fake-delegate args 'a b' \\\"c d\\\" && $HOME *.rs\"",
        "",
        "",
    );
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert_eq!(
        finding.detail.as_deref(),
        Some("a b\nc d\n&&\n$HOME\n*.rs"),
        "quotes group words, nothing else is interpreted"
    );
    Ok(())
}

// ----------------------------------------------------------------- the environment

#[test]
fn the_environment_is_strict() -> Test {
    let repo = Scratch::new()?;
    let contract = contract_of(
        "run = \"fake-delegate env\"\nenv = { pass = [\"FROM_TASK\"] }",
        "",
        "[env]\npass = [\"FROM_CONTRACT\"]\n",
    );
    let host = host(
        &repo.0,
        &[
            ("FROM_TASK", "1"),
            ("FROM_CONTRACT", "1"),
            ("NOT_LISTED", "leak"),
            ("HOME", "/home/someone"),
            ("AWS_SECRET_ACCESS_KEY", "leak"),
        ],
    )?;
    let finding = one(findings_of(&contract, &host)?)?;
    let detail = finding.detail.ok_or("a detail")?;
    // What the operating system itself needs to start a program is allowed on Windows only:
    // exactly the names of the shared list.
    let names: Vec<&str> = detail
        .lines()
        .filter(|name| {
            !(cfg!(windows)
                && WINDOWS_SYSTEM_VARIABLES
                    .iter()
                    .any(|kept| kept.eq_ignore_ascii_case(name)))
        })
        .collect();
    assert_eq!(names, ["FROM_CONTRACT", "FROM_TASK", "PATH"], "{detail}");
    Ok(())
}

/// The names `docs/exec.md` lists for Windows (MIS-0030), written out so that the shared list
/// and the documentation cannot drift apart unseen.
const WINDOWS_NAMES: [&str; 5] = ["SystemRoot", "WINDIR", "PATHEXT", "TEMP", "TMP"];

#[test]
fn the_windows_names_reach_a_task_on_windows_only_with_their_values() -> Test {
    let mut shared = WINDOWS_SYSTEM_VARIABLES.to_vec();
    let mut listed = WINDOWS_NAMES.to_vec();
    shared.sort_unstable();
    listed.sort_unstable();
    assert_eq!(
        shared, listed,
        "the shared list is not the one of docs/exec.md"
    );

    let repo = Scratch::new()?;
    let contract = contract_of(
        &format!(
            "run = \"fake-delegate show {} CANARY_OF_THE_TEST\"",
            WINDOWS_NAMES.join(" ")
        ),
        "",
        "",
    );
    // On Windows the values are the machine's own, which a program needs to start; on Unix
    // they are decoys that no task may see.
    let values: Vec<(&str, String)> = WINDOWS_NAMES
        .iter()
        .map(|name| {
            let value = if cfg!(windows) {
                std::env::var(name).unwrap_or_default()
            } else {
                "decoy-of-the-test".to_owned()
            };
            (*name, value)
        })
        .collect();
    let mut vars: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
    vars.push(("CANARY_OF_THE_TEST", "canary"));
    let host = host(&repo.0, &vars)?;
    let finding = one(findings_of(&contract, &host)?)?;
    let detail = finding.detail.unwrap_or_default();
    let shown: Vec<&str> = detail.lines().collect();
    if cfg!(windows) {
        for (name, value) in &values {
            assert!(
                !value.is_empty(),
                "{name} is not set on this Windows machine"
            );
        }
        let expected: Vec<String> = values
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        assert_eq!(shown, expected, "{detail}");
    } else {
        assert!(
            shown.is_empty(),
            "a Windows name reached a task on Unix: {detail}"
        );
    }
    Ok(())
}

// ----------------------------------------------------------------- a tool that is not there

#[test]
fn a_missing_tool_is_an_environment_failure_with_the_install_command() -> Test {
    let repo = Scratch::new()?;
    let cases = [
        (
            "depcruise src",
            "depcruise",
            "npm install",
            "dependency-cruiser",
        ),
        (
            "cargo-deny check",
            "cargo-deny",
            "cargo install cargo-deny",
            "--locked",
        ),
        ("gitleaks detect", "gitleaks", "gitleaks", "install"),
        ("frobnicate --all", "frobnicate", "frobnicate", "PATH"),
    ];
    for (command, program, hint, also) in cases {
        let contract = contract_of(&format!("run = \"{command}\""), "", "");
        let failure = evaluate_with_host(&contract, Some(&host(&repo.0, &[])?))?
            .err()
            .ok_or("a missing tool must not be a result")?;
        match failure {
            Failure::Environment {
                rule,
                program: missing,
                install,
            } => {
                assert_eq!(rule, "r");
                assert_eq!(missing, program);
                assert!(install.contains(hint), "{program}: {install}");
                assert!(install.contains(also), "{program}: {install}");
            }
            other @ (Failure::Contract(_) | Failure::Source { .. }) => {
                return Err(format!("expected an environment failure: {other:?}").into());
            }
        }
    }
    Ok(())
}

#[test]
fn a_missing_tool_is_found_again_once_it_is_on_the_path() -> Test {
    // The same contract passes when the tool is there: the failure above is about the PATH.
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "fine\n")?;
    let contract = contract_of("run = \"fake-delegate lint src\"", "", "");
    assert!(findings_of(&contract, &host(&repo.0, &[])?)?.is_empty());
    let mut no_path = host(&repo.0, &[])?;
    no_path.environment.clear();
    assert!(matches!(
        evaluate_with_host(&contract, Some(&no_path))?,
        Err(Failure::Environment { .. })
    ));
    Ok(())
}

// ----------------------------------------------------------------- mistakes in the contract

fn contract_codes(failure: Failure) -> Result<Vec<String>, Box<dyn Error>> {
    match failure {
        Failure::Contract(diagnostics) => {
            Ok(diagnostics.into_iter().map(|d| d.code.to_owned()).collect())
        }
        other @ (Failure::Source { .. } | Failure::Environment { .. }) => {
            Err(format!("a contract failure expected, got {other:?}").into())
        }
    }
}

#[test]
fn a_delegate_whose_task_does_not_exist_is_a_contract_error() -> Test {
    let repo = Scratch::new()?;
    let contract =
        "schema = 1\n[[rule]]\nid = \"r\"\ndelegate = { task = \"nowhere\" }\n".to_owned();
    let failure = evaluate_with_host(&contract, Some(&host(&repo.0, &[])?))?
        .err()
        .ok_or("an error")?;
    assert_eq!(contract_codes(failure)?, ["CBK-0302"]);
    Ok(())
}

#[test]
fn a_script_task_and_a_task_without_a_command_are_contract_errors() -> Test {
    let repo = Scratch::new()?;
    for task in ["script = \"echo hi\"", "timeout = \"1s\""] {
        let contract = contract_of(task, "", "");
        let failure = evaluate_with_host(&contract, Some(&host(&repo.0, &[])?))?
            .err()
            .ok_or("an error")?;
        assert_eq!(contract_codes(failure)?, ["CBK-0302"], "{task}");
    }
    Ok(())
}

#[test]
fn an_unknown_parse_mode_is_a_contract_error() -> Test {
    let repo = Scratch::new()?;
    let contract = contract_of("run = \"fake-delegate lint src\"", ", parse = \"yaml\"", "");
    let failure = evaluate_with_host(&contract, Some(&host(&repo.0, &[])?))?
        .err()
        .ok_or("an error")?;
    assert_eq!(contract_codes(failure)?, ["CBK-0302"]);
    Ok(())
}

// ----------------------------------------------------------------- mapping the output

#[test]
fn sarif_results_become_findings_with_their_locations() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/b.txt", "FORBIDDEN\n")?;
    repo.write("src/a.txt", "fine\nFORBIDDEN\nFORBIDDEN\n")?;
    let contract = contract_of(
        "run = \"fake-delegate sarif src\"",
        ", parse = \"sarif\"",
        "",
    );
    let found = findings_of(&contract, &host(&repo.0, &[])?)?;
    let places: Vec<(Option<&str>, Option<u32>)> =
        found.iter().map(|f| (f.path.as_deref(), f.line)).collect();
    assert_eq!(
        places,
        [
            (Some("src/a.txt"), Some(2)),
            (Some("src/a.txt"), Some(3)),
            (Some("src/b.txt"), Some(1)),
        ],
        "in the order of the report"
    );
    for finding in &found {
        assert_eq!(
            finding.rule, "r",
            "the finding belongs to the Codebase rule"
        );
        assert_eq!(finding.code, codes::DELEGATE_FINDING);
        assert_eq!(finding.severity, Severity::Error);
        assert!(
            finding.message.contains("forbidden word"),
            "{}",
            finding.message
        );
        let detail = finding.detail.as_deref().ok_or("a detail")?;
        assert!(
            detail.contains("no-forbidden-word") && detail.contains("fake-lint"),
            "the tool and its rule are kept: {detail}"
        );
    }
    Ok(())
}

#[test]
fn a_sarif_tool_that_finds_nothing_passes() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "fine\n")?;
    let contract = contract_of(
        "run = \"fake-delegate sarif src\"",
        ", parse = \"sarif\"",
        "",
    );
    assert!(findings_of(&contract, &host(&repo.0, &[])?)?.is_empty());
    Ok(())
}

#[test]
fn output_that_is_not_sarif_is_a_finding_and_not_a_pass() -> Test {
    let repo = Scratch::new()?;
    // `lint` prints plain text, and exits 0 here: a structured mode must not call that a pass.
    repo.write("src/a.txt", "fine\n")?;
    repo.write("say.txt", "")?;
    let contract = contract_of(
        "run = \"fake-delegate say not-json-at-all nothing 0\"",
        ", parse = \"sarif\"",
        "",
    );
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert_eq!(finding.code, codes::DELEGATE_OUTPUT);
    assert_eq!(finding.severity, Severity::Error);
    assert!(
        finding
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("not-json-at-all")),
        "{finding:#?}"
    );
    Ok(())
}

#[test]
fn dependency_cruiser_json_is_mapped() -> Test {
    let repo = Scratch::new()?;
    fs::copy(
        fixtures().join("outputs/depcruise-violations.json"),
        repo.0.join("out.json"),
    )?;
    let contract = contract_of(
        "run = \"fake-delegate print out.json\"",
        ", parse = \"json:depcruise\"",
        "",
    );
    let found = findings_of(&contract, &host(&repo.0, &[])?)?;
    // Five violations in the file: `ignore` is dropped, `info` and `warn` keep their level.
    let summary: Vec<(Option<&str>, Severity)> = found
        .iter()
        .map(|f| (f.path.as_deref(), f.severity))
        .collect();
    assert_eq!(
        summary,
        [
            (Some("src/a/x.js"), Severity::Error),
            (Some("src/a/x.js"), Severity::Error),
            (Some("src/a/z.js"), Severity::Info),
            (Some("src/orphan.js"), Severity::Warning),
        ],
        "{found:#?}"
    );
    let dependency = found.first().ok_or("a finding")?;
    assert_eq!(dependency.code, codes::DELEGATE_FINDING);
    assert!(
        dependency.message.contains("src/a/x.js")
            && dependency.message.contains("src/b/y.js")
            && dependency.message.contains("a-not-b"),
        "{}",
        dependency.message
    );
    assert_eq!(dependency.line, None, "dependency-cruiser reports no line");
    let cycle = found.get(1).ok_or("a finding")?;
    assert!(cycle.message.contains("circular") || cycle.message.contains("cycle"));
    assert!(
        cycle
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("src/a/z.js")
                && d.contains("src/a/x.js")
                && d.contains("no-circular")),
        "the cycle is kept: {:?}",
        cycle.detail
    );
    Ok(())
}

// ----------------------------------------------------------------- self-test and time

#[test]
fn a_selftest_that_fails_is_a_finding_and_one_that_passes_is_not() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "fine\n")?;
    let make = |selftest: &str| {
        format!(
            "schema = 1\n[tasks.t]\nrun = \"fake-delegate lint src\"\n[tasks.st]\nrun = \"{selftest}\"\n\n[[rule]]\nid = \"r\"\ndelegate = {{ task = \"t\", selftest = \"st\" }}\n"
        )
    };
    let passing = findings_of(&make("fake-delegate print src/a.txt"), &host(&repo.0, &[])?)?;
    assert!(passing.is_empty(), "{passing:#?}");
    let failing = one(findings_of(
        &make("fake-delegate say out err 1"),
        &host(&repo.0, &[])?,
    )?)?;
    assert_eq!(failing.code, codes::DELEGATE_SELFTEST);
    assert_eq!(failing.severity, Severity::Error);
    assert!(failing.message.contains("self-test"), "{}", failing.message);
    assert_eq!(failing.detail.as_deref(), Some("out\nerr"));
    Ok(())
}

#[test]
fn a_selftest_whose_task_does_not_exist_is_a_contract_error() -> Test {
    let repo = Scratch::new()?;
    let contract = "schema = 1\n[tasks.t]\nrun = \"fake-delegate print x\"\n[[rule]]\nid = \"r\"\ndelegate = { task = \"t\", selftest = \"nowhere\" }\n";
    let failure = evaluate_with_host(contract, Some(&host(&repo.0, &[])?))?
        .err()
        .ok_or("an error")?;
    assert_eq!(contract_codes(failure)?, ["CBK-0302"]);
    Ok(())
}

#[test]
fn a_task_that_runs_too_long_is_stopped() -> Test {
    let repo = Scratch::new()?;
    let contract = contract_of(
        "run = \"fake-delegate sleep 30000\"\ntimeout = \"300ms\"",
        "",
        "",
    );
    let started = Instant::now();
    let finding = one(findings_of(&contract, &host(&repo.0, &[])?)?)?;
    assert!(
        started.elapsed().as_secs() < 20,
        "the task was not stopped: {:?}",
        started.elapsed()
    );
    assert_eq!(finding.code, codes::DELEGATE_FAILED);
    assert!(finding.message.contains("timed out"), "{}", finding.message);
    Ok(())
}

#[test]
fn the_same_run_gives_the_same_findings() -> Test {
    let repo = Scratch::new()?;
    repo.write("src/a.txt", "FORBIDDEN\n")?;
    let contract = contract_of(
        "run = \"fake-delegate sarif src\"",
        ", parse = \"sarif\"",
        "",
    );
    let first = findings_of(&contract, &host(&repo.0, &[])?)?;
    let second = findings_of(&contract, &host(&repo.0, &[])?)?;
    assert_eq!(first, second);
    Ok(())
}

// ----------------------------------------------------------------- certification

fn certify_fixture(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let contract = parse(&fs::read_to_string(dir.join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let expected = parse_expect(&fs::read_to_string(dir.join("expect.toml"))?)?;
    let environment = host(dir, &[])?.environment;
    certify(
        &contract,
        "no-forbidden-word",
        &dir.join("pass"),
        &dir.join("fail"),
        &expected,
        &environment,
        today()?,
    )
    .map_err(|f| f.to_string().into())
}

#[test]
fn run_rule_runs_one_rule_in_a_directory() -> Test {
    let fixture = fixtures().join("no-forbidden-word");
    let contract = parse(&fs::read_to_string(fixture.join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let found = run_rule(
        &contract,
        "no-forbidden-word",
        &host(&fixture.join("fail"), &[])?,
        today()?,
    )
    .map_err(|f| f.to_string())?;
    assert_eq!(found.len(), 2);
    Ok(())
}

#[test]
fn a_rule_is_certified_when_pass_is_clean_and_fail_gives_the_expected_findings() -> Test {
    let problems = certify_fixture(&fixtures().join("no-forbidden-word"))?;
    assert!(problems.is_empty(), "{problems:#?}");
    Ok(())
}

#[test]
fn a_rule_that_fires_on_the_pass_tree_is_not_certified() -> Test {
    let scratch = Scratch::new()?;
    copy_tree(&fixtures().join("no-forbidden-word"), &scratch.0)?;
    scratch.write("pass/src/oops.txt", "FORBIDDEN in the clean tree\n")?;
    let problems = certify_fixture(&scratch.0)?;
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("pass:") && p.contains("src/oops.txt")),
        "{problems:#?}"
    );
    Ok(())
}

#[test]
fn a_rule_that_finds_nothing_on_the_fail_tree_is_not_certified() -> Test {
    // A tool that no longer catches what it should: the fail tree is now clean.
    let scratch = Scratch::new()?;
    copy_tree(&fixtures().join("no-forbidden-word"), &scratch.0)?;
    scratch.write("fail/src/bad.txt", "now clean\n")?;
    scratch.write("fail/src/deep/worse.txt", "now clean\n")?;
    let problems = certify_fixture(&scratch.0)?;
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(
        problems.iter().all(|p| p.starts_with("fail:")),
        "{problems:#?}"
    );
    Ok(())
}

#[test]
fn a_rule_that_finds_something_else_is_not_certified() -> Test {
    let scratch = Scratch::new()?;
    copy_tree(&fixtures().join("no-forbidden-word"), &scratch.0)?;
    scratch.write("fail/src/extra.txt", "FORBIDDEN\n")?;
    let problems = certify_fixture(&scratch.0)?;
    assert!(
        problems
            .iter()
            .any(|p| p.contains("unexpected") && p.contains("src/extra.txt")),
        "{problems:#?}"
    );
    Ok(())
}

#[test]
fn certification_with_a_tool_that_is_missing_is_an_environment_failure() -> Test {
    let fixture = fixtures().join("no-forbidden-word");
    let contract = parse(&fs::read_to_string(fixture.join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let expected = parse_expect(&fs::read_to_string(fixture.join("expect.toml"))?)?;
    let result = certify(
        &contract,
        "no-forbidden-word",
        &fixture.join("pass"),
        &fixture.join("fail"),
        &expected,
        &BTreeMap::new(),
        today()?,
    );
    assert!(
        matches!(result, Err(Failure::Environment { .. })),
        "{result:?}"
    );
    Ok(())
}
