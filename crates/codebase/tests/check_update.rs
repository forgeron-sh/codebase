//! Milestone J1 acceptance check (MIS-0014): `codebase check-update` says whether an update is
//! available, with an exit code a CI policy can act on, and changes nothing.
//!
//! The policy is the git repository of `tests/fixtures/update/cli/` (tags v1.0.0, v1.1.0 and
//! v2.0.0, made by the test, no network); the repository of the developer is made at v1.0.0.
//! The tags the policy has are changed from one test to the next with `git tag`. The expected
//! listings are in `tests/expect/check-update/`, written by hand; `<POLICY>` stands for the
//! path of the policy repository, which differs on every run.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use support::update::{TODAY, new_at, repository_at_v1, snapshot};
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

fn expect(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(
        repo_root().join("tests/expect/check-update").join(name),
    )?)
}

fn schema() -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema/codebase-check-update-1.json"),
    )?)?)
}

/// The path of the policy as the command was given it and as the lock keeps it: the separators
/// of the system, `\` on Windows. The command prints it back as it is.
fn policy_text(policy: &Path) -> String {
    policy.to_string_lossy().into_owned()
}

/// The same path inside a JSON string: a `\` is written `\\`.
fn policy_json(policy: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let quoted = serde_json::to_string(&policy_text(policy))?;
    Ok(quoted
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or_default()
        .to_owned())
}

/// Runs `check-update` and checks that nothing in the repository changed: every file, and what
/// `git status --porcelain` says.
fn check(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    let before = snapshot(dir)?;
    let mut all = vec!["check-update"];
    all.extend_from_slice(args);
    let output = codebase(dir, &all)?;
    assert_eq!(
        snapshot(dir)?,
        before,
        "check-update changed the repository"
    );
    Ok(output)
}

fn text_and_json(
    dir: &Path,
    policy: &Path,
    exit: i32,
    name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let output = check(dir, &[])?;
    assert_eq!(code(&output), exit, "stderr: {}", err(&output));
    assert_eq!(out(&output), expect(&format!("{name}.txt"))?);

    let output = check(dir, &["--json"])?;
    assert_eq!(code(&output), exit, "stderr: {}", err(&output));
    let text = out(&output);
    assert_eq!(
        text,
        expect(&format!("{name}.json"))?.replace("<POLICY>", &policy_json(policy)?)
    );
    assert!(text.ends_with('\n') && text.matches('\n').count() == 1);
    let validator = jsonschema::validator_for(&schema()?)?;
    assert!(validator.is_valid(&serde_json::from_str::<Value>(&text)?));
    Ok(())
}

/// The repository at v1.0.0, and a policy that has the tags v1.0.0 and v1.1.0 only; the commit
/// of v2.0.0 is returned so that a test can tag it again.
fn repository_with_minor(
    scratch: &Scratch,
) -> Result<(PathBuf, PathBuf, String), Box<dyn std::error::Error>> {
    let (dir, policy) = repository_at_v1(scratch)?;
    let v2 = git(&policy, &["rev-parse", "v2.0.0^{commit}"])?;
    git(&policy, &["tag", "-d", "v2.0.0"])?;
    Ok((dir, policy, v2))
}

#[test]
fn a_minor_update_exits_10() -> Test {
    let scratch = Scratch::new("check-minor")?;
    let (dir, policy, _) = repository_with_minor(&scratch)?;
    text_and_json(&dir, &policy, 10, "minor")
}

#[test]
fn a_breaking_update_exits_11() -> Test {
    let scratch = Scratch::new("check-breaking")?;
    let (dir, policy, v2) = repository_with_minor(&scratch)?;
    git(&policy, &["tag", "v2.0.0", &v2])?;
    text_and_json(&dir, &policy, 11, "breaking")
}

#[test]
fn a_pre_release_tag_changes_nothing() -> Test {
    let scratch = Scratch::new("check-rc")?;
    let (dir, policy, v2) = repository_with_minor(&scratch)?;
    git(&policy, &["tag", "v2.1.0-rc.1", &v2])?;
    text_and_json(&dir, &policy, 10, "minor")
}

#[test]
fn a_repository_at_its_latest_exits_0() -> Test {
    let scratch = Scratch::new("check-current")?;
    let (dir, policy, _) = repository_with_minor(&scratch)?;
    git(&policy, &["tag", "-d", "v1.1.0"])?;
    text_and_json(&dir, &policy, 0, "current")
}

#[test]
fn a_dirty_tree_is_fine() -> Test {
    let scratch = Scratch::new("check-dirty")?;
    let (dir, _policy, _) = repository_with_minor(&scratch)?;
    let policy_file = fs::read_to_string(dir.join("POLICY.md"))?;
    fs::write(
        dir.join("POLICY.md"),
        format!("{policy_file}one more line\n"),
    )?;
    let output = check(&dir, &[])?;
    assert_eq!(code(&output), 10, "stderr: {}", err(&output));
    assert_eq!(out(&output), expect("minor.txt")?);
    Ok(())
}

#[test]
fn a_changed_path_layer_exits_10() -> Test {
    let scratch = Scratch::new("check-path")?;
    let policy = scratch.0.join("local-policy");
    fs::create_dir_all(&policy)?;
    copy(
        &repo_root().join("tests/fixtures/update/cli/v1.0.0/layers"),
        &policy.join("layers"),
    )?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("path:{}", policy.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--policy",
            &source,
            "--layer",
            "base",
            "--layer",
            "kit",
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = work.join("demo");
    init_repository(&dir)?;

    let output = check(&dir, &["--json"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let up_to_date: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(up_to_date["behind"], Value::Bool(false));

    let file = policy.join("layers/base/files/AGENTS.md");
    let text = fs::read_to_string(&file)?;
    fs::write(&file, format!("{text}\nA line the directory gained.\n"))?;
    let output = check(&dir, &["--json"])?;
    assert_eq!(code(&output), 10, "stderr: {}", err(&output));
    let behind: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(behind["behind"], Value::Bool(true));
    assert_eq!(behind["layers"][0]["name"], "base");
    assert_eq!(behind["layers"][0]["behind"], Value::Bool(true));
    assert_eq!(behind["layers"][0]["breaking"], Value::Bool(false));
    assert_eq!(behind["layers"][1]["behind"], Value::Bool(false));
    assert!(jsonschema::validator_for(&schema()?)?.is_valid(&behind));
    let output = check(&dir, &[])?;
    assert_eq!(code(&output), 10);
    assert!(
        out(&output).starts_with("base 1.0.0 → 1.0.0 available (patch).\n"),
        "{}",
        out(&output)
    );
    Ok(())
}

fn copy(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[test]
fn a_missing_lock_exits_2() -> Test {
    let scratch = Scratch::new("check-no-lock")?;
    let (dir, _policy, _) = repository_with_minor(&scratch)?;
    git(&dir, &["rm", "-q", "codebase.lock"])?;
    git(&dir, &["commit", "-q", "-m", "chore: drop the lock"])?;
    let output = check(&dir, &[])?;
    assert_eq!(code(&output), 2, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0411"), "{}", err(&output));
    assert_eq!(out(&output), "");
    Ok(())
}

#[test]
fn an_invalid_lock_exits_2() -> Test {
    let scratch = Scratch::new("check-bad-lock")?;
    let (dir, _policy, _) = repository_with_minor(&scratch)?;
    fs::write(dir.join("codebase.lock"), "version = 9\n")?;
    let output = check(&dir, &[])?;
    assert_eq!(code(&output), 2, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0411"), "{}", err(&output));
    Ok(())
}

#[test]
fn an_unreachable_source_exits_4_and_names_it() -> Test {
    let scratch = Scratch::new("check-unreachable")?;
    let (dir, policy, _) = repository_with_minor(&scratch)?;
    fs::remove_dir_all(&policy)?;
    for args in [&[][..], &["--json"][..]] {
        let output = check(&dir, args)?;
        assert_eq!(code(&output), 4, "stdout: {}", out(&output));
        assert!(
            err(&output).contains(&policy_text(&policy)),
            "the source is named: {}",
            err(&output)
        );
        assert_eq!(out(&output), "");
    }
    Ok(())
}

#[test]
fn a_layer_locked_at_a_commit_is_refused_not_guessed() -> Test {
    let scratch = Scratch::new("check-commit")?;
    let (dir, policy, _) = repository_with_minor(&scratch)?;
    let commit = git(&policy, &["rev-parse", "v1.0.0^{commit}"])?;
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    fs::write(
        dir.join("codebase.lock"),
        lock.replace("@v1.0.0\"", &format!("@{commit}\"")),
    )?;
    let output = check(&dir, &[])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0407"), "{}", err(&output));
    assert!(err(&output).contains(&commit), "{}", err(&output));
    Ok(())
}

#[test]
fn a_repository_made_at_v1_1_0_goes_to_v2() -> Test {
    // A repository made at v1.1.0: the next release is the breaking one.
    let scratch = Scratch::new("check-new")?;
    let (_dir, policy) = repository_at_v1(&scratch)?;
    let fresh = new_at(&scratch.0, "other", &policy, "v1.1.0")?;
    init_repository(&fresh)?;
    let output = check(&fresh, &[])?;
    assert_eq!(code(&output), 11, "stderr: {}", err(&output));
    assert_eq!(
        out(&output),
        "base 1.1.0 → 2.0.0 available (breaking).\nkit 1.1.0 → 2.0.0 available (breaking).\n"
    );
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(repo_root().join("schema/codebase-check-update-1.json"))?;
    // Git may check the file out with CRLF line endings on Windows.
    let committed = committed.replace("\r\n", "\n");
    assert_eq!(
        committed,
        codebase_update::check_update_schema(),
        "schema/codebase-check-update-1.json is out of date: regenerate it with \
         `cargo run -p codebase-update --example generate-check-update-schema > schema/codebase-check-update-1.json`"
    );
    Ok(())
}

#[test]
fn the_schema_is_not_vacuous() -> Test {
    let validator = jsonschema::validator_for(&schema()?)?;
    let good: Value =
        serde_json::from_str(&expect("minor.json")?.replace("<POLICY>", "/somewhere"))?;
    assert!(validator.is_valid(&good));
    let mut extra = good.clone();
    extra["surprise"] = Value::Bool(true);
    assert!(!validator.is_valid(&extra), "unknown keys are refused");
    let mut wrong = good.clone();
    wrong["schema"] = Value::String("codebase-check-update/2".to_owned());
    assert!(!validator.is_valid(&wrong), "the schema name is checked");
    let mut not_bool = good;
    not_bool["layers"][0]["breaking"] = Value::String("yes".to_owned());
    assert!(!validator.is_valid(&not_bool), "flags are booleans");
    Ok(())
}
