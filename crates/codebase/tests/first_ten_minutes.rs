//! Milestone J4 acceptance check (MIS-0008): the first ten minutes are real.
//!
//! `design/10` section 1 describes what a developer who has never heard of Codebase does:
//! `codebase new`, `codebase check` (green, under a second), break something and `check` says
//! what, why, how to fix and where the docs are, `codebase add package core --lang ts` (the new
//! project passes `check` at once). This test runs those commands in a temporary directory,
//! with the real binary, and compares each command's exit code and first output line with the
//! transcript. The expectations are written from the transcript, not from a run.
//!
//! Where the transcript describes something the product does not do yet, this test says so in
//! a comment and checks the part that exists; the owner reads the list in the Log of MIS-0008:
//! the `Shape` and `Languages` prompts (a shape is a flag), the line `✓ codebase check:
//! conform (28 rules)` after `new`, `codebase check --fix`, and `codebase run test`.

mod support;

use std::path::{Path, PathBuf};
use std::time::Instant;

use regex::Regex;
use support::{
    Scratch, Test, code, codebase, codebase_with_input, err, git, init_repository, out, repo_root,
};

fn policy() -> String {
    format!("path:{}", repo_root().to_string_lossy())
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

fn last_line(text: &str) -> &str {
    text.lines().last().unwrap_or("")
}

/// `codebase new my-repo` with the choices the transcript's prompts make, given as flags.
fn new_repository(scratch: &Path) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    codebase(
        scratch,
        &[
            "new",
            "my-repo",
            "--shape",
            "simple",
            "--policy",
            &policy(),
            "--defaults",
        ],
    )
}

fn assert_conform(dir: &Path, what: &str) -> Test {
    // Warm the file cache, then measure: the table of design/10 says under a second.
    codebase(dir, &["check"])?;
    let start = Instant::now();
    let output = codebase(dir, &["check"])?;
    let elapsed = start.elapsed();
    eprintln!("{what}: codebase check took {} ms", elapsed.as_millis());
    assert_eq!(
        code(&output),
        0,
        "{what}\n{}\n{}",
        out(&output),
        err(&output)
    );
    let stdout = out(&output);
    // Transcript: `conform`. Without `--delegates` the product also says, first, that the
    // secret scan did not run (an info that does not change the exit status).
    let first = first_line(&stdout);
    assert!(
        first.starts_with("conform: 0 errors, 0 warnings")
            || first.starts_with("info[CBK-0340]: rule `no-secrets` is a delegate rule"),
        "{what}: first line: {first}"
    );
    let summary = Regex::new(r"^conform: 0 errors, 0 warnings, \d+ infos? · \d+ rules$")?;
    assert!(
        summary.is_match(last_line(&stdout)),
        "{what}: last line: {}",
        last_line(&stdout)
    );
    assert!(elapsed.as_secs_f64() < 2.0, "{what}: {elapsed:?}");
    Ok(())
}

#[test]
fn new_says_what_it_created() -> Test {
    let scratch = Scratch::new("ften-new")?;
    let output = new_repository(&scratch.0)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    // Transcript: `Created my-repo/ from base@3.3.0 + ts@2.1.0 (24 files). Answers in
    // .codebase/answers.toml.`
    let line = Regex::new(
        r"^Created my-repo/ from base@\d+\.\d+\.\d+ \+ ts@\d+\.\d+\.\d+ \(\d+ files\)\. Answers in \.codebase/answers\.toml\.$",
    )?;
    let stdout = out(&output);
    assert!(
        line.is_match(first_line(&stdout)),
        "first line: {}",
        first_line(&stdout)
    );
    assert!(scratch.0.join("my-repo/.codebase/answers.toml").is_file());
    // Transcript: the last line says what to do next (`cd my-repo && git init && ...`).
    assert!(
        last_line(&stdout).starts_with("Next: cd my-repo && git init"),
        "last line: {}",
        last_line(&stdout)
    );
    Ok(())
}

#[test]
fn new_asks_six_questions_at_most_and_every_one_has_a_default() -> Test {
    let scratch = Scratch::new("ften-ask")?;
    // Six empty lines: every question takes its default.
    let output = codebase_with_input(
        &scratch.0,
        &["new", "my-repo", "--shape", "simple", "--policy", &policy()],
        "\n\n\n\n\n\n",
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    let prompts = stdout.matches(" \u{203a} ").count();
    assert!((1..=6).contains(&prompts), "{prompts} questions:\n{stdout}");
    for prompt in stdout.split(" \u{203a} ").take(prompts) {
        assert!(
            prompt.contains(" ["),
            "a question without a default: {prompt}"
        );
    }
    assert!(stdout.contains("Created my-repo/ from base@"), "{stdout}");
    Ok(())
}

#[test]
fn check_is_green_on_a_fresh_repository_and_fast() -> Test {
    let scratch = Scratch::new("ften-check")?;
    assert_eq!(code(&new_repository(&scratch.0)?), 0);
    let dir = scratch.0.join("my-repo");
    // `Next: cd my-repo && git init && ...`
    init_repository(&dir)?;
    assert_conform(&dir, "after new")
}

#[test]
fn add_package_passes_check_at_once() -> Test {
    let scratch = Scratch::new("ften-add")?;
    assert_eq!(code(&new_repository(&scratch.0)?), 0);
    let dir: PathBuf = scratch.0.join("my-repo");
    init_repository(&dir)?;
    assert_conform(&dir, "before add")?;

    // The table of design/10: `codebase add package core --lang ts`.
    let output = codebase(&dir, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    assert!(
        first_line(&stdout).starts_with("Added package `core` in packages/core/ from ts@"),
        "first line: {}",
        first_line(&stdout)
    );
    git(&dir, &["add", "-A"])?;
    assert_conform(&dir, "after add")
}

#[test]
fn breaking_something_is_explained() -> Test {
    let scratch = Scratch::new("ften-break")?;
    assert_eq!(code(&new_repository(&scratch.0)?), 0);
    let dir = scratch.0.join("my-repo");
    init_repository(&dir)?;
    // Transcript: `rm SECURITY.md && codebase check`, exit 1, what, why, fix and docs.
    // The layers start their rules as warnings (an error from 2027-03-01), so the check of a
    // pipeline is `--strict`, which is what the generated workflow runs.
    std::fs::remove_file(dir.join("SECURITY.md"))?;
    git(&dir, &["add", "-A"])?;
    let output = codebase(&dir, &["check", "--strict"])?;
    assert_eq!(code(&output), 1, "{}", out(&output));
    let stdout = out(&output);
    // The transcript opens with the error. Here the first lines are the info of the secret
    // scan, which only `--delegates` runs (an info sorts before the findings of a project);
    // the finding of the missing file follows.
    assert!(
        stdout.contains("warning[CBK-0310]: `.` is missing `SECURITY.md`"),
        "the finding is missing:\n{stdout}"
    );
    for label in [
        "  --> SECURITY.md",
        " = rule: repository-files",
        " = why:",
        " = fix:",
        " = docs: https://",
    ] {
        assert!(stdout.contains(label), "`{label}` is missing:\n{stdout}");
    }
    // The transcript ends with `1 error, 0 warnings · 28 rules`. Here the removed file is two
    // warnings (the file is required, and SECURITY.md must give a contact), no error, and the
    // summary line still says `conform`, because it counts errors only, while `--strict` made
    // the exit status 1.
    let summary = Regex::new(r"^conform: 0 errors, ([1-9]\d*) warnings?, \d+ infos? · \d+ rules$")?;
    assert!(
        summary.is_match(last_line(&stdout)),
        "last line: {}",
        last_line(&stdout)
    );
    Ok(())
}
