//! Milestone J3 acceptance check: `codebase check --contract` reports contract errors.
//! Exit 0 on a valid file, 2 on an invalid one; the first line of the report is
//! self-sufficient (code and what), per design/10 section 4.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Test = Result<(), Box<dyn Error>>;

fn fixture(kind: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/contract")
        .join(kind)
        .join(format!("{name}.toml"))
}

fn run(args: &[&str], dir: Option<&Path>) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    command.args(args);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    Ok(command.output()?)
}

fn check(path: &Path) -> Result<Output, Box<dyn Error>> {
    let path = path.to_str().ok_or("non-UTF-8 path")?;
    run(&["check", "--contract", path], None)
}

#[test]
fn a_valid_contract_exits_zero() -> Test {
    for name in ["minimal", "forgeron", "fonderie", "all-sections"] {
        let output = check(&fixture("valid", name))?;
        assert_eq!(output.status.code(), Some(0), "{name}");
        let stdout = String::from_utf8(output.stdout)?;
        assert!(stdout.contains("contract ok"), "{name}: {stdout}");
        assert!(output.stderr.is_empty(), "{name}");
    }
    Ok(())
}

#[test]
fn an_invalid_contract_exits_two_with_a_self_sufficient_first_line() -> Test {
    let path = fixture("invalid", "unknown-key-in-kind");
    let output = check(&path)?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr)?;
    let first = stderr.lines().next().ok_or("no output")?;
    assert_eq!(
        first,
        "error[CBK-0102]: unknown key `pathz` in `kinds.app`; did you mean `paths`?"
    );
    let display = path.to_str().ok_or("non-UTF-8 path")?;
    assert!(stderr.contains(&format!("--> {display}:4:1")), "{stderr}");
    assert!(stderr.contains("= why: "), "{stderr}");
    assert!(stderr.contains("= fix: "), "{stderr}");
    assert!(stderr.contains("= docs: https://"), "{stderr}");
    Ok(())
}

#[test]
fn every_invalid_fixture_exits_two_and_names_its_code() -> Test {
    let cases = [
        ("syntax-error", "CBK-0101"),
        ("overlapping-kinds", "CBK-0103"),
        ("missing-schema", "CBK-0104"),
        ("schema-not-integer", "CBK-0105"),
        ("schema-newer", "CBK-0106"),
        ("wrong-type", "CBK-0107"),
        ("invalid-extends", "CBK-0108"),
        ("duplicate-rule-id", "CBK-0109"),
        ("waiver-incomplete", "CBK-0110"),
        ("waiver-too-long", "CBK-0112"),
        ("waiver-bad-date", "CBK-0113"),
        ("rule-two-levels", "CBK-0114"),
        ("toolchain-range", "CBK-0115"),
    ];
    for (name, code) in cases {
        let output = check(&fixture("invalid", name))?;
        assert_eq!(output.status.code(), Some(2), "{name}");
        let stderr = String::from_utf8(output.stderr)?;
        let first = stderr.lines().next().ok_or("no output")?;
        assert!(
            first.starts_with(&format!("error[{code}]: ")),
            "{name}: {first}"
        );
    }
    Ok(())
}

#[test]
fn an_expired_waiver_is_reported_using_todays_date() -> Test {
    let output = check(&fixture("cli", "waiver-long-expired"))?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    let first = stderr.lines().next().ok_or("no output")?;
    assert!(first.starts_with("error[CBK-0111]: "), "{first}");
    assert!(first.contains("2000-01-01"), "{first}");
    Ok(())
}

#[test]
fn a_missing_file_is_an_error_not_a_panic() -> Test {
    let output = check(&fixture("invalid", "does-not-exist"))?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    let first = stderr.lines().next().ok_or("no output")?;
    assert!(first.starts_with("error[CBK-0100]: cannot read"), "{first}");
    Ok(())
}

#[test]
fn without_a_path_it_reads_codebase_toml_in_the_current_directory() -> Test {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("contract-cli-default");
    fs::create_dir_all(&dir)?;
    fs::copy(fixture("valid", "forgeron"), dir.join("codebase.toml"))?;
    let output = run(&["check", "--contract"], Some(&dir))?;
    assert_eq!(output.status.code(), Some(0));
    fs::copy(
        fixture("invalid", "unknown-key-in-kind"),
        dir.join("codebase.toml"),
    )?;
    let output = run(&["check", "--contract"], Some(&dir))?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("--> codebase.toml:4:1"), "{stderr}");
    Ok(())
}
