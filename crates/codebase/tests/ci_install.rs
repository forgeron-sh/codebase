//! MIS-0045, milestone J2: the generated `.github/workflows/check.yml` installs `codebase`
//! before `codebase check --strict`, from a step the organisation names with the question
//! `codebase_install`.
//!
//! - `release` (the default): the release asset of forgeron-sh/codebase at the tag the layers
//!   are read at (`gh:forgeron-sh/codebase//layers/<layer>@<tag>`), over https only, checked
//!   against its SHA-256 before it is put on the `PATH`. The step is run here with `bash` and a
//!   `curl` that serves files of the test (no network): a good asset is installed, a tampered
//!   one or a checksum file that is not one is refused and nothing goes on the `PATH`.
//! - With no such source (a `path:` policy), no version can be pinned: the step fails and says
//!   what to answer.
//! - `none`: no step (the runner has `codebase`); any other answer is the command of the step.

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use support::update::stage_all;
use support::{Scratch, Test, code, codebase, err, git, out, repo_root, sha256};

const TODAY: &str = "2026-11-23";
const TAG: &str = "v9.9.9";
const ASSET: &str = "codebase-x86_64-unknown-linux-musl";
const RELEASES: &str = "https://github.com/forgeron-sh/codebase/releases/download/";
const WORKFLOW: &str = ".github/workflows/check.yml";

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

/// A directory that stands for `https://github.com/` (see `replayable_source.rs`).
fn fake_github(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    fake_github_at(scratch, TAG)
}

/// The same, tagged `tag`.
fn fake_github_at(scratch: &Scratch, tag: &str) -> Result<PathBuf, Box<dyn Error>> {
    let github = scratch.0.join("github");
    let repo = github.join("forgeron-sh/codebase.git");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for dir in ["layers", "shapes"] {
        copy_dir(&repo_root().join(dir), &repo.join(dir))?;
    }
    stage_all(&repo)?;
    git(&repo, &["commit", "-q", "-m", "release"])?;
    git(&repo, &["tag", tag])?;
    Ok(github)
}

fn codebase_gh(dir: &Path, github: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let base = github.to_string_lossy().replace('\\', "/");
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.{}/.insteadOf", base.trim_end_matches('/')),
        )
        .env("GIT_CONFIG_VALUE_0", "https://github.com/")
        .stdin(Stdio::null())
        .output()?)
}

/// `codebase new demo --shape <shape> --policy gh:forgeron-sh/codebase@v9.9.9`, with the
/// answers of `answers` (TOML) when there are some. Returns the text of `check.yml`.
fn workflow_from_gh(
    scratch: &Scratch,
    shape: &str,
    answers: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    workflow_from_gh_at(scratch, shape, answers, TAG)
}

/// The same, with the policy read at `tag`.
fn workflow_from_gh_at(
    scratch: &Scratch,
    shape: &str,
    answers: Option<&str>,
    tag: &str,
) -> Result<String, Box<dyn Error>> {
    let github = fake_github_at(scratch, tag)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let policy = format!("gh:forgeron-sh/codebase@{tag}");
    let file = scratch.0.join("answers.toml");
    let file_text = file.to_string_lossy().into_owned();
    let mut args = vec!["new", "demo", "--shape", shape, "--policy", &policy];
    if let Some(answers) = answers {
        fs::write(&file, answers)?;
        args.extend(["--answers", &file_text]);
    } else {
        args.push("--defaults");
    }
    args.extend(["--today", TODAY]);
    let output = codebase_gh(&work, &github, &args)?;
    assert_eq!(code(&output), 0, "new: {}\n{}", out(&output), err(&output));
    Ok(fs::read_to_string(work.join("demo").join(WORKFLOW))?)
}

/// The lines of the step `- name: Install codebase`, from that line to the next step.
fn install_step(workflow: &str) -> Option<Vec<&str>> {
    let mut lines = workflow
        .lines()
        .skip_while(|line| line.trim() != "- name: Install codebase");
    let first = lines.next()?;
    let mut step = vec![first];
    step.extend(lines.take_while(|line| !line.trim_start().starts_with("- ")));
    Some(step)
}

/// The value of `CODEBASE_VERSION` in the `env` of the step, without its quotes.
fn version_of(step: &[&str]) -> Option<String> {
    step.iter().find_map(|line| {
        line.trim()
            .strip_prefix("CODEBASE_VERSION: ")
            .map(|value| value.trim_matches('"').to_owned())
    })
}

/// The script of the step's `run: |` block, unindented.
fn script_of(step: &[&str]) -> Option<String> {
    let start = step.iter().position(|line| line.trim() == "run: |")?;
    let body: Vec<&str> = step.iter().skip(start + 1).copied().collect();
    let indent = body
        .iter()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())?;
    let mut script = String::new();
    for line in body {
        script.push_str(line.get(indent..).unwrap_or(""));
        script.push('\n');
    }
    Some(script)
}

fn position(workflow: &str, needle: &str) -> Option<usize> {
    workflow.find(needle)
}

#[test]
fn the_default_step_installs_the_release_the_layers_are_read_at() -> Test {
    for shape in ["simple", "rust-workspace"] {
        let scratch = Scratch::new("ci-install-default")?;
        let workflow = workflow_from_gh(&scratch, shape, None)?;
        assert!(
            workflow.contains("\npermissions:\n  contents: read\n"),
            "{shape}: {workflow}"
        );
        let install = position(&workflow, "- name: Install codebase")
            .ok_or_else(|| format!("{shape}: no install step: {workflow}"))?;
        let check = position(&workflow, "- run: codebase check --strict")
            .ok_or_else(|| format!("{shape}: no check: {workflow}"))?;
        assert!(install < check, "{shape}: the install comes first");
        assert!(
            !workflow.contains("must be on the PATH of the runner"),
            "{shape}: the old comment is gone: {workflow}"
        );
        let step = install_step(&workflow).ok_or("no step")?;
        let text = step.join("\n");
        assert_eq!(version_of(&step).as_deref(), Some(TAG), "{text}");
        assert!(text.contains(RELEASES), "{text}");
        assert!(text.contains(ASSET), "{text}");
        assert!(text.contains("--proto '=https'"), "https only: {text}");
        assert!(text.contains("sha256sum"), "{text}");
        assert!(text.contains("GITHUB_PATH"), "{text}");
        assert!(!text.contains("http://"), "{text}");
        assert!(
            !text.contains("secrets.") && !text.contains("token"),
            "no token: {text}"
        );
        // MIS-0110 J1: the toolchain is installed once, by the layer `rust`'s composition only,
        // after the checkout and before the step that runs the tasks in parallel.
        let toolchain = workflow.matches("run: rustup toolchain install\n").count();
        if shape == "rust-workspace" {
            assert_eq!(toolchain, 1, "{shape}: {workflow}");
            let checkout = position(&workflow, "actions/checkout@")
                .ok_or_else(|| format!("{shape}: no checkout: {workflow}"))?;
            let rustup = position(&workflow, "run: rustup toolchain install")
                .ok_or_else(|| format!("{shape}: no toolchain step: {workflow}"))?;
            let tasks = position(&workflow, "- run: codebase run check")
                .ok_or_else(|| format!("{shape}: no tasks step: {workflow}"))?;
            assert!(checkout < rustup && rustup < tasks, "{shape}: {workflow}");
        } else {
            assert_eq!(toolchain, 0, "{shape}: {workflow}");
            assert!(!workflow.contains("rustup"), "{shape}: {workflow}");
        }
    }
    Ok(())
}

#[test]
fn the_question_is_not_asked_and_recorded_with_its_default() -> Test {
    let scratch = Scratch::new("ci-install-answer")?;
    workflow_from_gh(&scratch, "simple", None)?;
    let answers = fs::read_to_string(scratch.0.join("work/demo/.codebase/answers.toml"))?;
    assert!(
        answers.contains("codebase_install = \"release\""),
        "{answers}"
    );
    Ok(())
}

#[test]
fn none_writes_no_step_and_a_command_is_the_step() -> Test {
    let scratch = Scratch::new("ci-install-none")?;
    let workflow = workflow_from_gh(&scratch, "simple", Some("codebase_install = \"none\"\n"))?;
    assert!(install_step(&workflow).is_none(), "{workflow}");
    assert!(!workflow.contains(RELEASES), "{workflow}");
    assert!(
        workflow.contains("- run: codebase check --strict"),
        "{workflow}"
    );

    let scratch = Scratch::new("ci-install-command")?;
    let command = "cargo install --locked --git https://example.invalid/codebase \"codebase\"";
    let workflow = workflow_from_gh(
        &scratch,
        "simple",
        Some(&format!("codebase_install = '{command}'\n")),
    )?;
    let step = install_step(&workflow).ok_or_else(|| format!("no step: {workflow}"))?;
    let text = step.join("\n");
    assert!(
        text.contains(
            "run: \"cargo install --locked --git https://example.invalid/codebase \\\"codebase\\\"\""
        ),
        "the command, quoted: {text}"
    );
    assert!(!workflow.contains(RELEASES), "{workflow}");
    let install = position(&workflow, "- name: Install codebase").ok_or("install")?;
    let check = position(&workflow, "- run: codebase check --strict").ok_or("check")?;
    assert!(install < check);
    Ok(())
}

#[test]
fn an_answer_on_two_lines_is_refused() -> Test {
    let scratch = Scratch::new("ci-install-lines")?;
    let github = fake_github(&scratch)?;
    let file = scratch.0.join("answers.toml");
    fs::write(&file, "codebase_install = \"true\\nrm -rf /\"\n")?;
    let policy = format!("gh:forgeron-sh/codebase@{TAG}");
    let output = codebase_gh(
        &scratch.0,
        &github,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--answers",
            &file.to_string_lossy(),
            "--today",
            TODAY,
        ],
    )?;
    assert_ne!(code(&output), 0, "{}", out(&output));
    assert!(
        err(&output).contains("codebase_install"),
        "{}",
        err(&output)
    );
    assert!(!scratch.0.join("demo").exists());
    Ok(())
}

#[test]
fn a_path_policy_pins_no_version_and_the_step_says_so() -> Test {
    let scratch = Scratch::new("ci-install-path")?;
    let policy = format!("path:{}", repo_root().to_string_lossy());
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let workflow = fs::read_to_string(scratch.0.join("demo").join(WORKFLOW))?;
    let step = install_step(&workflow).ok_or_else(|| format!("no step: {workflow}"))?;
    let text = step.join("\n");
    assert!(version_of(&step).is_none(), "{text}");
    assert!(!text.contains(RELEASES), "{text}");
    assert!(text.contains("::error::"), "{text}");
    assert!(text.contains("codebase_install"), "{text}");
    assert!(text.contains("exit 1"), "{text}");
    Ok(())
}

/// A tag that is not one the step can download (a character outside letters, digits and
/// `._+-`, or a first character that is not a letter or a digit) gets a step that fails and
/// names the tag and the rule, not the message of a policy with no release tag (NB-0111 N6).
/// The characters that could end the message or start an expression (`'`, `$`, `{`, `}`,
/// `\`) are shown as `?`.
#[test]
fn a_bad_tag_gets_a_message_that_names_it_and_the_rule() -> Test {
    for (tag, shown) in [
        ("v9.9.9,rc", "v9.9.9,rc"),
        ("v9.9.9!", "v9.9.9!"),
        ("_v9", "_v9"),
    ] {
        let scratch = Scratch::new("ci-install-bad-tag")?;
        let workflow = workflow_from_gh_at(&scratch, "simple", None, tag)?;
        let step = install_step(&workflow).ok_or_else(|| format!("no step: {workflow}"))?;
        let text = step.join("\n");
        assert!(version_of(&step).is_none(), "{text}");
        assert!(!text.contains(RELEASES), "{text}");
        assert!(
            text.contains(&format!(
                "::error::the layers are read at the tag \"{shown}\" of forgeron-sh/codebase, which is not a release tag of codebase:"
            )),
            "{tag}: {text}"
        );
        assert!(
            text.contains("a letter or a digit, then letters, digits and . _ + - only"),
            "{text}"
        );
        assert!(!text.contains("no layer is read from"), "{text}");
        assert!(text.contains("exit 1"), "{text}");
    }
    Ok(())
}

/// The whole file from a `gh:` policy, with the layer `rust`: the golden that `actionlint` reads
/// (`docs/release.md`) and that the reviewer can read whole.
#[test]
fn the_workflow_of_a_gh_policy_is_the_golden_one() -> Test {
    let scratch = Scratch::new("ci-install-golden")?;
    let workflow = workflow_from_gh(&scratch, "rust-workspace", None)?.replace("\r\n", "\n");
    let golden = fs::read_to_string(repo_root().join("tests/golden/ci/check-from-release.yml"))?
        .replace("\r\n", "\n");
    assert_eq!(workflow, golden);
    Ok(())
}

#[cfg(unix)]
mod run {
    //! The step run as the runner runs it: `bash --noprofile --norc -eo pipefail`, with a
    //! `curl` first on the `PATH` that serves the files of a directory for the URLs of the
    //! release, refuses any other URL, and logs its arguments.

    use super::{
        ASSET, Error, Path, RELEASES, Scratch, TAG, Test, fs, install_step, repo_root, script_of,
        sha256, version_of, workflow_from_gh,
    };
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Output};

    const CURL: &str = r#"#!/usr/bin/env bash
printf '%s\n' "$*" >> "$SHIM_LOG"
out=""; url=""; proto=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o|--output) out="$2"; shift 2 ;;
    --proto) proto="$2"; shift 2 ;;
    http://*|https://*|file://*) url="$1"; shift ;;
    *) shift ;;
  esac
done
[ "$proto" = "=https" ] || { echo "curl: no --proto =https" >&2; exit 2; }
prefix="https://github.com/forgeron-sh/codebase/releases/download/"
case "$url" in "$prefix"*) ;; *) echo "curl: refused $url" >&2; exit 22 ;; esac
file="$SHIM_ROOT/${url#"$prefix"}"
[ -f "$file" ] || { echo "curl: 404 $url" >&2; exit 22; }
cp "$file" "$out"
"#;

    const BINARY: &str = "#!/bin/sh\necho \"fake codebase $*\"\n";

    fn executable(path: &Path, text: &str) -> Test {
        fs::write(path, text)?;
        let mut permissions = fs::metadata(path)?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)?;
        Ok(())
    }

    struct Release<'a> {
        binary: &'a [u8],
        checksum: String,
    }

    /// Runs the install step of a workflow made from the gh: policy, against `release`.
    fn run_step(
        scratch: &Scratch,
        release: &Release<'_>,
    ) -> Result<(Output, String, String), Box<dyn Error>> {
        let workflow = workflow_from_gh(scratch, "simple", None)?;
        let step = install_step(&workflow).ok_or("no step")?;
        let script = script_of(&step).ok_or("no script")?;
        let version = version_of(&step).ok_or("no version")?;

        let served = scratch.0.join("served").join(TAG);
        fs::create_dir_all(&served)?;
        fs::write(served.join(ASSET), release.binary)?;
        fs::write(served.join(format!("{ASSET}.sha256")), &release.checksum)?;
        let shims = scratch.0.join("shims");
        fs::create_dir_all(&shims)?;
        executable(&shims.join("curl"), CURL)?;
        let script_file = scratch.0.join("step.sh");
        fs::write(&script_file, &script)?;
        let runner_temp = scratch.0.join("runner-temp");
        fs::create_dir_all(&runner_temp)?;
        let github_path = scratch.0.join("github-path");
        let log = scratch.0.join("curl.log");
        let path = format!(
            "{}:{}",
            shims.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-eo", "pipefail"])
            .arg(&script_file)
            .env("PATH", path)
            .env("CODEBASE_VERSION", &version)
            .env("RUNNER_TEMP", &runner_temp)
            .env("GITHUB_PATH", &github_path)
            .env("SHIM_ROOT", scratch.0.join("served"))
            .env("SHIM_LOG", &log)
            .output()?;
        let added = fs::read_to_string(&github_path).unwrap_or_default();
        let calls = fs::read_to_string(&log).unwrap_or_default();
        Ok((output, added, calls))
    }

    fn checksum_of(bytes: &[u8]) -> String {
        format!("{}  {ASSET}\n", sha256(bytes))
    }

    /// The `run` script of the step `name` of `.github/workflows/release.yml`, unindented.
    fn release_script(name: &str) -> Result<String, Box<dyn Error>> {
        let text = fs::read_to_string(repo_root().join(".github/workflows/release.yml"))?;
        let lines: Vec<&str> = text.lines().collect();
        let start = lines
            .iter()
            .position(|line| line.trim() == format!("- name: {name}"))
            .ok_or_else(|| format!("release.yml has no step {name}"))?;
        let first = lines.get(start).copied().unwrap_or_default();
        let mut step = vec![first];
        step.extend(
            lines
                .iter()
                .skip(start + 1)
                .take_while(|line| !line.trim_start().starts_with("- "))
                .copied(),
        );
        script_of(&step).ok_or_else(|| format!("the step {name} has no run block").into())
    }

    /// The two files that the release workflow writes are the ones the install step accepts:
    /// its script `Write the asset and its SHA-256` is run on a binary, and the step installs
    /// what it wrote.
    #[test]
    fn the_files_of_the_release_workflow_are_installed() -> Test {
        let scratch = Scratch::new("ci-install-run-release")?;
        let build = scratch.0.join("build");
        let target = build.join("target/x86_64-unknown-linux-musl/release");
        fs::create_dir_all(&target)?;
        executable(&target.join("codebase"), BINARY)?;
        let script = release_script("Write the asset and its SHA-256")?;
        let script_file = scratch.0.join("write.sh");
        fs::write(&script_file, &script)?;
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-eo", "pipefail"])
            .arg(&script_file)
            .current_dir(&build)
            .env("ASSET", ASSET)
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let checksum = fs::read_to_string(build.join("dist").join(format!("{ASSET}.sha256")))?;
        let binary = fs::read(build.join("dist").join(ASSET))?;
        assert_eq!(checksum, checksum_of(&binary));
        let release = Release {
            binary: &binary,
            checksum,
        };
        let (output, added, _) = run_step(&scratch, &release)?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(added.lines().count(), 1, "{added}");
        Ok(())
    }

    #[test]
    fn a_good_asset_is_installed_on_the_path() -> Test {
        let scratch = Scratch::new("ci-install-run-good")?;
        let release = Release {
            binary: BINARY.as_bytes(),
            checksum: checksum_of(BINARY.as_bytes()),
        };
        let (output, added, calls) = run_step(&scratch, &release)?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        // Two downloads, both of the pinned tag, both https only.
        let lines: Vec<&str> = calls.lines().collect();
        assert_eq!(lines.len(), 2, "{calls}");
        for line in &lines {
            assert!(line.contains("--proto =https"), "{line}");
            assert!(line.contains(&format!("{RELEASES}{TAG}/{ASSET}")), "{line}");
        }
        // One directory on the PATH, holding `codebase`, which runs.
        let dirs: Vec<&str> = added.lines().collect();
        assert_eq!(dirs.len(), 1, "{added}");
        let installed = Path::new(dirs.first().copied().unwrap_or_default()).join("codebase");
        let ran = Command::new(&installed).arg("--version").output()?;
        assert!(ran.status.success());
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout).trim_end(),
            "fake codebase --version"
        );
        Ok(())
    }

    #[test]
    fn a_tampered_asset_is_refused_and_nothing_goes_on_the_path() -> Test {
        let scratch = Scratch::new("ci-install-run-tampered")?;
        let tampered = b"#!/bin/sh\necho owned\n";
        let release = Release {
            binary: tampered,
            checksum: checksum_of(BINARY.as_bytes()),
        };
        let (output, added, _) = run_step(&scratch, &release)?;
        assert!(!output.status.success());
        // The message is a workflow command (`::error::`), on standard output.
        let printed = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(printed.contains("::error::the SHA-256 of"), "{printed}");
        assert!(added.is_empty(), "{added}");
        Ok(())
    }

    #[test]
    fn a_checksum_file_that_is_not_one_is_refused() -> Test {
        for checksum in [
            String::new(),
            format!("{}  {ASSET}\n", "0".repeat(63)),
            format!("{}  other-file\n", sha256(BINARY.as_bytes())),
        ] {
            let scratch = Scratch::new("ci-install-run-bad-sum")?;
            let release = Release {
                binary: BINARY.as_bytes(),
                checksum: checksum.clone(),
            };
            let (output, added, _) = run_step(&scratch, &release)?;
            assert!(!output.status.success(), "{checksum:?}");
            assert!(added.is_empty(), "{checksum:?}: {added}");
        }
        Ok(())
    }

    /// `sha256sum -b` writes `<hex> *<name>`: accepted, as `<hex>  <name>` is (NB-0111 N4).
    #[test]
    fn the_binary_spelling_of_sha256sum_is_accepted() -> Test {
        let scratch = Scratch::new("ci-install-run-binary-mode")?;
        let release = Release {
            binary: BINARY.as_bytes(),
            checksum: format!("{} *{ASSET}\n", sha256(BINARY.as_bytes())),
        };
        let (output, added, _) = run_step(&scratch, &release)?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(added.lines().count(), 1, "{added}");
        Ok(())
    }

    /// A checksum file of more than one line that is not empty is refused, even when its first
    /// line is right; another name, in either spelling, is refused (NB-0111 N4).
    #[test]
    fn a_checksum_file_of_two_lines_or_of_another_name_is_refused() -> Test {
        let sum = sha256(BINARY.as_bytes());
        for checksum in [
            format!("{sum}  {ASSET}\n{sum}  {ASSET}\n"),
            format!("{sum}  {ASSET}\n{sum}  other-file\n"),
            format!("{sum}  {ASSET}\nnot a line\n"),
            format!("{sum} *other-file\n"),
            format!("{sum}  *{ASSET}\n"),
            format!("{sum}\t{ASSET}\n"),
        ] {
            let scratch = Scratch::new("ci-install-run-two-lines")?;
            let release = Release {
                binary: BINARY.as_bytes(),
                checksum: checksum.clone(),
            };
            let (output, added, _) = run_step(&scratch, &release)?;
            assert!(!output.status.success(), "{checksum:?}");
            assert!(added.is_empty(), "{checksum:?}: {added}");
            let printed = String::from_utf8_lossy(&output.stdout);
            assert!(
                printed.contains("is not one SHA-256 line of"),
                "{checksum:?}: {printed}"
            );
        }
        // Empty lines around the one line are not lines.
        let scratch = Scratch::new("ci-install-run-blank-lines")?;
        let release = Release {
            binary: BINARY.as_bytes(),
            checksum: format!("\n{sum}  {ASSET}\n\n"),
        };
        let (output, added, _) = run_step(&scratch, &release)?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(added.lines().count(), 1, "{added}");
        Ok(())
    }

    #[test]
    fn a_version_that_is_not_a_tag_is_refused_before_any_download() -> Test {
        let scratch = Scratch::new("ci-install-run-version")?;
        let workflow = workflow_from_gh(&scratch, "simple", None)?;
        let step = install_step(&workflow).ok_or("no step")?;
        let script = script_of(&step).ok_or("no script")?;
        let shims = scratch.0.join("shims");
        fs::create_dir_all(&shims)?;
        executable(&shims.join("curl"), CURL)?;
        let script_file = scratch.0.join("step.sh");
        fs::write(&script_file, &script)?;
        let log = scratch.0.join("curl.log");
        for version in ["", "../../evil", "v1 2", "v1;id"] {
            let output = Command::new("bash")
                .args(["--noprofile", "--norc", "-eo", "pipefail"])
                .arg(&script_file)
                .env(
                    "PATH",
                    format!(
                        "{}:{}",
                        shims.display(),
                        std::env::var("PATH").unwrap_or_default()
                    ),
                )
                .env("CODEBASE_VERSION", version)
                .env("RUNNER_TEMP", &scratch.0)
                .env("GITHUB_PATH", scratch.0.join("github-path"))
                .env("SHIM_ROOT", scratch.0.join("served"))
                .env("SHIM_LOG", &log)
                .output()?;
            assert!(!output.status.success(), "{version:?}");
        }
        assert!(!log.exists(), "nothing was downloaded");
        Ok(())
    }
}
