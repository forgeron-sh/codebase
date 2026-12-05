//! Milestone J1 acceptance check, end to end: `codebase rules test tests/fixtures/rules/` runs
//! each rule against its `pass` and `fail` fixtures (design/03 section 9) and exits 0; a rule
//! without both fixtures fails the self-test; every level-1 primitive has a fixture.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

type Test = Result<(), Box<dyn Error>>;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rules")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-rules-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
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

fn rules_test(dir: &Path) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["rules", "test"])
        .arg(dir)
        .output()?)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// The rule directories of the fixtures: those with a `rule.toml`.
fn rule_dirs() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(fixtures())? {
        let path = entry?.path();
        if path.join("rule.toml").is_file() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

#[test]
fn the_self_test_of_the_fixtures_passes() -> Test {
    let output = rules_test(&fixtures())?;
    let stdout = text(&output.stdout);
    assert!(
        output.status.success(),
        "stdout:\n{stdout}\nstderr:\n{}",
        text(&output.stderr)
    );
    assert!(stdout.contains("ok"), "{stdout}");
    Ok(())
}

#[test]
fn every_rule_has_pass_and_fail_fixtures() -> Test {
    let dirs = rule_dirs()?;
    assert!(dirs.len() >= 15, "{} rule directories", dirs.len());
    for dir in dirs {
        for part in ["pass", "fail"] {
            assert!(dir.join(part).is_dir(), "{} has no {part}/", dir.display());
        }
        assert!(
            dir.join("expect.toml").is_file(),
            "{} has no expect.toml",
            dir.display()
        );
    }
    Ok(())
}

#[test]
fn every_primitive_has_a_fixture() -> Test {
    let mut all = String::new();
    for dir in rule_dirs()? {
        all.push_str(&fs::read_to_string(dir.join("rule.toml"))?);
        all.push('\n');
    }
    for primitive in [
        "requires =",
        "forbids =",
        "require_mention",
        "file_contains",
        "file_matches",
        "json_path",
        "toml_path",
        "deny =",
        "allow =",
        "allow_only",
        "exact_versions",
        "[licences]",
        "[toolchain]",
        "commit_msg",
        "codeowners",
    ] {
        assert!(
            all.contains(primitive),
            "no fixture exercises `{primitive}`"
        );
    }
    Ok(())
}

/// MIS-0091: `max_size` and `forbids_content` are exercised by rules of the layer `base`, whose
/// fixtures are in `layers/base/rules/`, and a Markdown heading underline is not a conflict.
#[test]
fn the_hygiene_primitives_have_fixtures_in_the_base_layer() -> Test {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../layers/base/rules");
    let rule = |name: &str| fs::read_to_string(base.join(name).join("rule.toml"));
    assert!(rule("max-file-size")?.contains("max_size"));
    assert!(rule("no-conflict-markers")?.contains("forbids_content"));
    assert!(rule("no-private-key")?.contains("forbids_content"));
    let pass = base.join("no-conflict-markers/pass");
    let mut underline = false;
    for entry in fs::read_dir(&pass)? {
        let text = fs::read_to_string(entry?.path()).unwrap_or_default();
        underline |= text.lines().any(|line| line == "=======");
    }
    assert!(
        underline,
        "the pass fixture of no-conflict-markers has a lone `=======` line (a heading underline)"
    );
    Ok(())
}

#[test]
fn the_self_test_fails_when_a_fail_fixture_is_removed() -> Test {
    let scratch = Scratch::new("no-fail")?;
    copy_tree(&fixtures(), &scratch.0)?;
    let victim = scratch.0.join("forbids-env-files");
    assert!(victim.join("fail").is_dir());
    fs::remove_dir_all(victim.join("fail"))?;
    let output = rules_test(&scratch.0)?;
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stdout));
    let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(
        report.contains("forbids-env-files") && report.contains("fail"),
        "the report names the rule and the missing fixture:\n{report}"
    );
    Ok(())
}

#[test]
fn the_self_test_fails_when_a_pass_fixture_is_removed() -> Test {
    let scratch = Scratch::new("no-pass")?;
    copy_tree(&fixtures(), &scratch.0)?;
    fs::remove_dir_all(scratch.0.join("versions-exact").join("pass"))?;
    let output = rules_test(&scratch.0)?;
    assert_eq!(output.status.code(), Some(1));
    Ok(())
}

#[test]
fn the_self_test_fails_when_a_rule_stops_firing() -> Test {
    // A rule whose `fail` fixture is in fact conform proves nothing: the self-test says so.
    let scratch = Scratch::new("silent")?;
    copy_tree(&fixtures(), &scratch.0)?;
    let rule = scratch.0.join("required-files");
    fs::write(rule.join("fail").join("apps/web/README.md"), "# web\n")?;
    let output = rules_test(&scratch.0)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stdout).contains("required-files"));
    Ok(())
}

#[test]
fn the_self_test_fails_when_the_expectation_differs() -> Test {
    let scratch = Scratch::new("expect")?;
    copy_tree(&fixtures(), &scratch.0)?;
    let expect = scratch.0.join("package-license-apache").join("expect.toml");
    let changed = fs::read_to_string(&expect)?.replace("line = 4", "line = 3");
    fs::write(&expect, changed)?;
    let output = rules_test(&scratch.0)?;
    assert_eq!(output.status.code(), Some(1));
    Ok(())
}

#[test]
fn a_directory_without_fixtures_is_an_error() -> Test {
    let scratch = Scratch::new("empty")?;
    let output = rules_test(&scratch.0)?;
    assert_eq!(
        output.status.code(),
        Some(1),
        "no rule directory is not a pass"
    );
    Ok(())
}
