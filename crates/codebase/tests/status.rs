//! Milestones S2 and S3 acceptance checks (MIS-0063): `codebase status [--json] [--latest]`
//! over fixture repositories, `tests/fixtures/status/`, with the goldens of
//! `tests/expect/status/`.
//!
//! Each fixture is copied into a scratch directory and committed with the fixed committer date
//! of `support::git`, so `repo.at` is the same everywhere; the commit id is replaced by
//! `<COMMIT>` and the version of the binary by `<VERSION>` in the goldens. The `GITHUB_*`
//! variables of the machine running the tests are removed from the environment of the command.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use support::update::snapshot;
use support::{Scratch, Test, code, err, git, init_repository, out, repo_root};

const TODAY: &str = "2026-11-23";

const GITHUB_VARIABLES: [&str; 4] = [
    "GITHUB_REPOSITORY",
    "GITHUB_REPOSITORY_ID",
    "GITHUB_SERVER_URL",
    "GITHUB_RUN_ID",
];

/// `codebase status <args>` in `dir`, with only `env` of the `GITHUB_*` variables set.
fn status(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<Output, Box<dyn std::error::Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    command
        .arg("status")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // Never look for a repository above the scratch directory.
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap_or(dir));
    for name in GITHUB_VARIABLES {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    Ok(command.output()?)
}

fn json_status(dir: &Path, extra: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    let mut args = vec!["--json", "--today", TODAY];
    args.extend_from_slice(extra);
    status(dir, &args, &[])
}

fn copy_dir(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A committed git repository made of the fixture `name`; the directory and the commit id.
fn fixture(scratch: &Scratch, name: &str) -> Result<(PathBuf, String), Box<dyn std::error::Error>> {
    let dir = scratch.0.join("repo");
    copy_dir(&repo_root().join("tests/fixtures/status").join(name), &dir)?;
    init_repository(&dir)?;
    let commit = git(&dir, &["rev-parse", "HEAD"])?;
    Ok((dir, commit))
}

/// The same, with an `origin` on GitHub whose default branch is `main`.
fn fixture_with_origin(
    scratch: &Scratch,
    name: &str,
) -> Result<(PathBuf, String), Box<dyn std::error::Error>> {
    let (dir, commit) = fixture(scratch, name)?;
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/widgets.git",
        ],
    )?;
    git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"])?;
    git(
        &dir,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    )?;
    Ok((dir, commit))
}

fn golden(name: &str, commit: &str) -> Result<String, Box<dyn std::error::Error>> {
    let text = fs::read_to_string(repo_root().join("tests/expect/status").join(name))?;
    Ok(text
        .replace("\r\n", "\n")
        .replace("<COMMIT>", commit)
        .replace("<SHORT>", commit.get(..12).unwrap_or(commit))
        .replace("<VERSION>", env!("CARGO_PKG_VERSION")))
}

fn schema() -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema/codebase-status-1.json"),
    )?)?)
}

fn valid(text: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let validator = jsonschema::validator_for(&schema()?)?;
    Ok(validator.is_valid(&serde_json::from_str::<Value>(text)?))
}

fn json(output: &Output) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(&out(output))?)
}

#[test]
fn each_fixture_gives_its_golden_and_changes_nothing() -> Test {
    for name in ["conform", "violating", "invalid", "tofu"] {
        let scratch = Scratch::new(name)?;
        let (dir, commit) = if name == "conform" {
            fixture_with_origin(&scratch, name)?
        } else {
            fixture(&scratch, name)?
        };
        let before = snapshot(&dir)?;
        let output = json_status(&dir, &[])?;
        // The report is data: exit 0 whatever the conformance, and nothing on standard error.
        assert_eq!(code(&output), 0, "{name}: {}", err(&output));
        assert_eq!(err(&output), "", "{name}");
        let text = out(&output);
        assert_eq!(text, golden(&format!("{name}.json"), &commit)?, "{name}");
        assert!(valid(&text)?, "{name}");
        // Two runs, the same bytes.
        assert_eq!(out(&json_status(&dir, &[])?), text, "{name} twice");
        assert_eq!(snapshot(&dir)?, before, "{name} changed the repository");
        assert!(!dir.join(".codebase").exists(), "{name}: .codebase");
    }
    Ok(())
}

#[test]
fn the_text_form_is_its_golden() -> Test {
    let scratch = Scratch::new("text")?;
    let (dir, commit) = fixture_with_origin(&scratch, "conform")?;
    let output = status(&dir, &["--today", TODAY], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), golden("conform.txt", &commit)?);
    Ok(())
}

#[test]
fn nothing_free_form_is_in_the_report() -> Test {
    let scratch = Scratch::new("canary")?;
    let (dir, _) = fixture(&scratch, "violating")?;
    for args in [vec!["--json", "--today", TODAY], vec!["--today", TODAY]] {
        let output = status(&dir, &args, &[])?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        let text = out(&output);
        assert!(!text.contains("CANARY"), "{text}");
        assert!(text.contains("@alice"), "{text}");
    }
    Ok(())
}

#[test]
fn without_a_contract_the_exit_is_2_with_a_code() -> Test {
    let scratch = Scratch::new("not-enrolled")?;
    fs::write(scratch.0.join("README.md"), "# nothing\n")?;
    init_repository(&scratch.0)?;
    let output = json_status(&scratch.0, &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert_eq!(out(&output), "");
    let message = err(&output);
    assert!(message.starts_with("error[CBK-0707]: "), "{message}");
    for part in ["= why: ", "= fix: ", "= docs: "] {
        assert!(message.contains(part), "{message}");
    }
    Ok(())
}

#[test]
fn outside_a_git_repository_the_exit_is_4_with_a_code() -> Test {
    let scratch = Scratch::new("no-git")?;
    let dir = scratch.0.join("plain");
    copy_dir(&repo_root().join("tests/fixtures/status/conform"), &dir)?;
    let output = json_status(&dir, &[])?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    assert_eq!(out(&output), "");
    assert!(
        err(&output).starts_with("error[CBK-0708]: "),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn the_github_variables_say_who_and_where() -> Test {
    let scratch = Scratch::new("env")?;
    let (dir, _) = fixture_with_origin(&scratch, "conform")?;
    let all = [
        ("GITHUB_REPOSITORY", "other/repo"),
        ("GITHUB_REPOSITORY_ID", "99"),
        ("GITHUB_SERVER_URL", "https://github.example"),
        ("GITHUB_RUN_ID", "7"),
    ];
    let output = status(&dir, &["--json", "--today", TODAY], &all)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let report = json(&output)?;
    assert_eq!(report["repo"]["owner"], "other");
    assert_eq!(report["repo"]["name"], "repo");
    assert_eq!(report["repo"]["id"], "99");
    assert_eq!(
        report["ci"]["run_url"],
        "https://github.example/other/repo/actions/runs/7"
    );
    assert!(valid(&out(&output))?);

    // A variable missing: no run URL.
    for missing in 0..all.len() {
        if all
            .get(missing)
            .is_some_and(|(name, _)| *name == "GITHUB_REPOSITORY_ID")
        {
            continue;
        }
        let some: Vec<_> = all
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != missing)
            .map(|(_, pair)| *pair)
            .collect();
        let report = json(&status(&dir, &["--json", "--today", TODAY], &some)?)?;
        assert!(report["ci"].get("run_url").is_none(), "{some:?}");
    }

    // No origin: the forge is not known; GITHUB_REPOSITORY tells it.
    let other = Scratch::new("env-no-origin")?;
    let (bare, _) = fixture(&other, "conform")?;
    let report = json(&status(&bare, &["--json", "--today", TODAY], &[])?)?;
    assert_eq!(report["repo"]["forge"], "unknown");
    assert!(report["repo"].get("owner").is_none());
    let report = json(&status(
        &bare,
        &["--json", "--today", TODAY],
        &[("GITHUB_REPOSITORY", "acme/widgets")],
    )?)?;
    assert_eq!(report["repo"]["forge"], "github");
    assert_eq!(report["repo"]["name"], "widgets");
    Ok(())
}

#[test]
fn an_ssh_origin_and_a_foreign_one_are_read() -> Test {
    let scratch = Scratch::new("origins")?;
    let (dir, _) = fixture(&scratch, "conform")?;
    git(
        &dir,
        &["remote", "add", "origin", "git@github.com:acme/widgets.git"],
    )?;
    let report = json(&json_status(&dir, &[])?)?;
    assert_eq!(report["repo"]["forge"], "github");
    assert_eq!(report["repo"]["owner"], "acme");
    assert_eq!(report["repo"]["name"], "widgets");
    git(
        &dir,
        &[
            "remote",
            "set-url",
            "origin",
            "https://git.example.com/acme/widgets.git",
        ],
    )?;
    let report = json(&json_status(&dir, &[])?)?;
    assert_eq!(report["repo"]["forge"], "unknown");
    Ok(())
}

#[test]
fn the_date_is_the_committer_date_in_utc() -> Test {
    let scratch = Scratch::new("date")?;
    let (dir, _) = fixture(&scratch, "conform")?;
    let amended = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["commit", "--amend", "--no-edit", "-q", "--allow-empty"])
        .current_dir(&dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_COMMITTER_DATE", "2026-03-04T05:06:07+02:00")
        .output()?;
    assert!(amended.status.success(), "{}", err(&amended));
    let report = json(&json_status(&dir, &[])?)?;
    assert_eq!(report["repo"]["at"], "2026-03-04T03:06:07Z");
    Ok(())
}

// ------------------------------------------------------------------------ S3: --latest

/// A repository made from a copy of the fixture policy with `base` and `ts` as `path:` layers,
/// committed; the directory and the policy.
fn with_path_layers(scratch: &Scratch) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let policy = scratch.0.join("policy");
    copy_dir(&repo_root().join("tests/fixtures/layers"), &policy)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let output = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["new", "demo", "--policy"])
        .arg(format!("path:{}", policy.to_string_lossy()))
        .args([
            "--layer",
            "base",
            "--layer",
            "ts",
            "--defaults",
            "--today",
            TODAY,
        ])
        .current_dir(&work)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = work.join("demo");
    init_repository(&dir)?;
    Ok((dir, policy))
}

fn layer_with<'a>(report: &'a Value, part: &str) -> Result<&'a Value, Box<dyn std::error::Error>> {
    report["layers"]
        .as_array()
        .and_then(|layers| {
            layers
                .iter()
                .find(|layer| layer["source"].as_str().is_some_and(|s| s.contains(part)))
        })
        .ok_or_else(|| format!("no layer with `{part}`").into())
}

#[test]
fn latest_is_only_there_with_the_flag() -> Test {
    let scratch = Scratch::new("no-latest")?;
    let (dir, _) = with_path_layers(&scratch)?;
    let report = json(&json_status(&dir, &[])?)?;
    assert_eq!(report["layers"].as_array().map(Vec::len), Some(2));
    for layer in report["layers"].as_array().into_iter().flatten() {
        assert!(layer.get("latest").is_none() && layer.get("behind").is_none());
        assert!(layer["tree"].is_string() && layer["version"].is_string());
    }
    Ok(())
}

#[test]
fn latest_tells_the_layer_that_is_behind_and_the_one_that_is_not() -> Test {
    let scratch = Scratch::new("latest")?;
    let (dir, policy) = with_path_layers(&scratch)?;
    let layer = policy.join("layers/ts/layer.toml");
    let text = fs::read_to_string(&layer)?;
    fs::write(
        &layer,
        text.replacen("version = \"1.0.0\"", "version = \"1.1.0\"", 1),
    )?;

    let before = snapshot(&dir)?;
    let output = json_status(&dir, &["--latest"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(err(&output), "");
    assert_eq!(snapshot(&dir)?, before);
    assert!(valid(&out(&output))?);
    let report = json(&output)?;
    let base = layer_with(&report, "layers/base")?;
    assert_eq!(base["latest"], "1.0.0");
    assert_eq!(base["behind"]["minor"], false);
    assert_eq!(base["behind"]["major"], false);
    let ts = layer_with(&report, "layers/ts")?;
    assert_eq!(ts["version"], "1.0.0");
    assert_eq!(ts["latest"], "1.1.0");
    assert_eq!(ts["behind"]["minor"], true);
    assert_eq!(ts["behind"]["major"], false);

    // The same answer as `check-update`.
    let check = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["check-update", "--json"])
        .current_dir(&dir)
        .output()?;
    assert_eq!(code(&check), 10);
    let check = json(&check)?;
    for status_layer in [base, ts] {
        let name = if status_layer["source"]
            .as_str()
            .is_some_and(|s| s.contains("layers/ts"))
        {
            "ts"
        } else {
            "base"
        };
        let other = check["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["name"] == name))
            .ok_or("a layer of check-update")?;
        assert_eq!(other["latest"], status_layer["latest"]);
        assert_eq!(
            other["behind"],
            status_layer["behind"]["minor"].as_bool().unwrap_or(false)
                || status_layer["behind"]["major"].as_bool().unwrap_or(false)
        );
    }

    // A major version.
    fs::write(
        &layer,
        text.replacen("version = \"1.0.0\"", "version = \"2.0.0\"", 1),
    )?;
    let report = json(&json_status(&dir, &["--latest"])?)?;
    let ts = layer_with(&report, "layers/ts")?;
    assert_eq!(ts["behind"]["minor"], false);
    assert_eq!(ts["behind"]["major"], true);
    Ok(())
}

#[test]
fn an_unreachable_source_leaves_its_fields_absent_and_the_exit_at_0() -> Test {
    let scratch = Scratch::new("unreachable")?;
    let (dir, _) = fixture(&scratch, "tofu")?;
    let missing = scratch.0.join("no-such-policy");
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    fs::write(
        dir.join("codebase.lock"),
        lock.replace(
            "gh:acme/policy//layers/base@v1",
            &format!(
                "git:{}@v1.0.0",
                missing.to_string_lossy().replace('\\', "/")
            ),
        ),
    )?;
    git(&dir, &["add", "-A"])?;
    git(&dir, &["commit", "-q", "-m", "chore: another source"])?;
    let output = json_status(&dir, &["--latest"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(valid(&out(&output))?);
    let report = json(&output)?;
    let layer = report["layers"]
        .as_array()
        .and_then(|layers| layers.first())
        .ok_or("a layer")?;
    assert!(layer.get("latest").is_none() && layer.get("behind").is_none());
    assert_eq!(layer["version"], "1.0.0");
    // One line on standard error, naming the layer.
    let message = err(&output);
    assert_eq!(message.lines().count(), 1, "{message}");
    assert!(message.contains("`base`"), "{message}");
    Ok(())
}

// ------------------------------------------------------------------------ S4: the docs

/// Each code is described once in `docs/status.md`, and is the one the command prints.
#[test]
fn the_codes_are_described_once_in_the_docs() -> Test {
    let docs = fs::read_to_string(repo_root().join("docs/status.md"))?;
    for code in [codebase_status::NOT_ENROLLED, codebase_status::ENVIRONMENT] {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(described, 1, "{code} is described {described} times");
    }
    assert_eq!(codebase_status::NOT_ENROLLED, "CBK-0707");
    assert_eq!(codebase_status::ENVIRONMENT, "CBK-0708");
    let cli = fs::read_to_string(repo_root().join("docs/cli.md"))?;
    assert!(
        cli.contains("## `codebase status"),
        "docs/cli.md has no section"
    );
    Ok(())
}
