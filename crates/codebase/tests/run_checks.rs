//! MIS-0052, milestones J2 and J3: a workflow run reported as checks. Real runs of the real
//! binary on fixture tasks.
//!
//! - Live mode (a debug build takes it with `CODEBASE_TEST_TERMINAL=1`): the bytes written hold
//!   the redraws, each frame a golden one once the durations are masked, the task lines apart,
//!   and end with the final block.
//! - Anywhere else (a pipe, `--plain`): one line on standard error when an instance starts and
//!   when it ends, no escape byte, the final block on standard output.
//! - `--report-md <file>` appends the Markdown of the final block.
//! - A run with no workflow, and a workflow of strings, print what they printed before.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

const ERASE: &str = "\u{1b}[1A\u{1b}[2K";

/// Two projects; `build` of both, then `test` of both, then the gate `ready`.
fn contract(build: &str, test: &str) -> String {
    format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{build}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{test}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"build\", targets = [\"build\"] }},\n  {{ id = \"test\", targets = [\"test\"], needs = [\"build\"] }},\n  {{ id = \"ready\", targets = [], needs = [\"test\"] }},\n]\n\n[workflows.plain]\nsteps = [\"build\", \"test\"]\n"
    )
}

fn repo(label: &str, build: &str, test: &str) -> Result<RunRepo, Box<dyn Error>> {
    RunRepo::new(label, &contract(build, test), &["a", "b"])
}

/// The durations of a text masked: the one thing that changes between two runs.
fn masked(text: &str) -> Result<String, Box<dyn Error>> {
    Ok(Regex::new(r"[0-9]+\.[0-9]s")?
        .replace_all(text, "<d>")
        .into_owned())
}

/// The lines of the report: a mark, then ` ci / `.
fn is_check_line(line: &str) -> bool {
    let mut chars = line.chars();
    matches!(chars.next(), Some('✓' | '✗' | '!' | '*' | '.' | '-'))
        && chars.as_str().starts_with(" ci / ")
}

fn after_summary(stdout: &str) -> Result<&str, Box<dyn Error>> {
    let at = stdout
        .rmatch_indices("tasks: ")
        .map(|(at, _)| at)
        .next()
        .ok_or("no totals line")?;
    let rest = stdout.get(at..).ok_or("bad cut")?;
    let end = rest.find('\n').ok_or("no end of line")? + 1;
    Ok(rest.get(end..).unwrap_or_default())
}

const FINAL_BLOCK: &str = "✓ ci / build  successful in <d>\n✓ ci / test  successful in <d>\n✓ ci / ready  successful\n3 checks: 3 successful, 0 failing, 0 skipped, 0 cancelled\n";

#[test]
fn a_pipe_gets_transition_lines_on_stderr_and_the_final_block_on_stdout() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo("checks-pipe", &fx("sleep:150,out:build"), &fx("out:test"))?;
    let output = repo.run(&["run", "ci", "--jobs", "4"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(
        !stdout.contains('\u{1b}') && !stderr.contains('\u{1b}'),
        "{stderr}"
    );
    let lines: Vec<String> = stderr
        .lines()
        .filter(|line| line.starts_with("codebase: ci / "))
        .map(masked)
        .collect::<Result<_, _>>()?;
    assert_eq!(
        lines,
        [
            "codebase: ci / build: in progress",
            "codebase: ci / build: successful in <d>",
            "codebase: ci / test: in progress",
            "codebase: ci / test: successful in <d>",
            "codebase: ci / ready: successful",
        ]
    );
    // After the per-task summary and its totals: the final block, the last thing written.
    assert!(stdout.contains("4 tasks: 4 ok, 0 flaky"), "{stdout}");
    assert_eq!(masked(after_summary(&stdout)?)?, FINAL_BLOCK);
    Ok(())
}

#[test]
fn plain_gives_the_pipe_form_even_when_a_terminal_is_taken() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo("checks-plain", &fx("out:build"), &fx("out:test"))?;
    let output = repo.run(
        &["run", "ci", "--plain"],
        &[("CODEBASE_TEST_TERMINAL", "1"), ("TERM", "xterm")],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(!stdout.contains('\u{1b}') && !stderr.contains('\u{1b}'));
    assert!(
        stderr.contains("codebase: ci / build: in progress"),
        "{stderr}"
    );
    assert_eq!(masked(after_summary(&stdout)?)?, FINAL_BLOCK);
    // Without the variable and with a pipe, the same.
    let again = repo.run(&["run", "ci"], &[])?;
    assert_eq!(masked(after_summary(&out(&again))?)?, FINAL_BLOCK);
    Ok(())
}

/// The frames of a live run: the maximal runs of lines of the report that come before the
/// per-task summary, in order.
fn frames(live: &str) -> Vec<Vec<String>> {
    let mut frames: Vec<Vec<String>> = Vec::new();
    let mut inside = false;
    for line in live.lines() {
        let line = line.replace(ERASE, "");
        if is_check_line(&line) {
            if !inside {
                frames.push(Vec::new());
            }
            inside = true;
            if let Some(frame) = frames.last_mut() {
                frame.push(line);
            }
        } else if !line.is_empty() {
            inside = false;
        }
    }
    frames
}

#[test]
fn live_mode_redraws_in_place_and_ends_with_the_final_block() -> Test {
    if !cfg!(unix) || !has_git() {
        eprintln!("skipped: live mode is Unix only, or git is not available");
        return Ok(());
    }
    let repo = repo(
        "checks-live",
        &fx("sleep:400,out:build"),
        &fx("sleep:200,out:test"),
    )?;
    let live = [
        ("CODEBASE_TEST_TERMINAL", "1"),
        ("TERM", "xterm"),
        ("COLUMNS", "100"),
        ("NO_COLOR", "1"),
    ];
    let output = repo.run(&["run", "ci", "--jobs", "4"], &live)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(
        !stderr.contains("codebase: ci / "),
        "no transition line in live mode: {stderr}"
    );
    // Everything before the per-task summary is the live part; the block is erased before the
    // summary starts, so the last thing before it is a run of erase sequences.
    let summary = Regex::new(r"ok {2,}packages/")?
        .find(&stdout)
        .ok_or("no summary line")?
        .start();
    let live_part = stdout.get(..summary).ok_or("bad cut")?;
    assert!(live_part.contains(ERASE), "no redraw:\n{live_part:?}");
    assert!(
        live_part.ends_with(ERASE),
        "the block is not erased before the summary:\n{live_part:?}"
    );
    // Every run of erase sequences is as long as the block it erases (3 lines).
    let runs = Regex::new(r"(?:\x1b\[1A\x1b\[2K)+")?;
    for run in runs.find_iter(live_part) {
        let erased = run.as_str().matches(ERASE).count();
        assert_eq!(erased, 3, "{erased} lines erased at once");
    }
    let frames = frames(live_part);
    assert!(!frames.is_empty(), "no frame:\n{live_part:?}");
    for frame in &frames {
        assert_eq!(frame.len(), 3, "{frame:?}");
        let masked: Vec<String> = frame.iter().map(|l| masked(l)).collect::<Result<_, _>>()?;
        let first_ok = [
            ". ci / build  queued",
            "* ci / build  in progress: 0 of 2 tasks, <d>",
            "* ci / build  in progress: 1 of 2 tasks, <d>",
            "✓ ci / build  successful in <d>",
        ];
        let second_ok = [
            ". ci / test  waiting for build",
            ". ci / test  queued",
            "* ci / test  in progress: 0 of 2 tasks, <d>",
            "* ci / test  in progress: 1 of 2 tasks, <d>",
            "✓ ci / test  successful in <d>",
        ];
        let third_ok = [". ci / ready  waiting for test", "✓ ci / ready  successful"];
        assert!(first_ok.contains(&masked[0].as_str()), "{masked:?}");
        assert!(second_ok.contains(&masked[1].as_str()), "{masked:?}");
        assert!(third_ok.contains(&masked[2].as_str()), "{masked:?}");
    }
    // The task lines are written once each.
    for line in [
        "packages/a#build | build",
        "packages/b#build | build",
        "packages/a#test | test",
        "packages/b#test | test",
    ] {
        assert_eq!(stdout.matches(line).count(), 1, "{line} in {stdout}");
    }
    assert_eq!(masked(after_summary(&stdout)?)?, FINAL_BLOCK);
    Ok(())
}

#[test]
fn a_frame_is_cut_to_the_width_without_a_wrap() -> Test {
    if !cfg!(unix) || !has_git() {
        return Ok(());
    }
    let repo = repo("checks-width", &fx("sleep:300,out:build"), &fx("out:test"))?;
    let output = repo.run(
        &["run", "ci", "--jobs", "4"],
        &[
            ("CODEBASE_TEST_TERMINAL", "1"),
            ("TERM", "xterm"),
            ("COLUMNS", "24"),
            ("NO_COLOR", "1"),
        ],
    )?;
    let stdout = out(&output);
    let live = stdout.split("tasks: ").next().unwrap_or_default();
    let mut seen = 0;
    for line in live.lines() {
        let line = line.replace(ERASE, "");
        if is_check_line(&line) {
            seen += 1;
            assert!(line.chars().count() <= 23, "`{line}` would wrap");
        }
    }
    assert!(seen > 0, "{live:?}");
    Ok(())
}

#[test]
fn colour_follows_no_color_and_clicolor_force() -> Test {
    if !cfg!(unix) || !has_git() {
        return Ok(());
    }
    let repo = repo("checks-colour", &fx("sleep:200,out:build"), &fx("out:test"))?;
    let base = [("CODEBASE_TEST_TERMINAL", "1"), ("TERM", "xterm")];
    let coloured = out(&repo.run(&["run", "ci"], &base)?);
    assert!(coloured.contains("\u{1b}[32m"), "{coloured:?}");
    let mut plain = base.to_vec();
    plain.push(("NO_COLOR", "1"));
    let plain = out(&repo.run(&["run", "ci"], &plain)?);
    assert!(!plain.contains("\u{1b}[32m"), "{plain:?}");
    assert!(
        plain.contains("✓ ci / ready  successful"),
        "the marks and words stay"
    );
    Ok(())
}

#[test]
fn a_failure_is_in_the_final_block_and_the_exit_code_is_the_runs() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-fail", &fx("out:build,exit:3"), &fx("out:test"))?;
    for args in [
        &["run", "ci", "--jobs", "4"][..],
        &["run", "ci", "--plain"][..],
    ] {
        let output = repo.run(args, &[])?;
        let stdout = masked(&out(&output))?;
        assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
        let block = after_summary(&stdout)?;
        assert!(
            block.starts_with("✗ ci / build  failing after <d>: packages/a#build exit 3\n"),
            "{block}"
        );
        assert!(
            block.contains("- ci / test  skipped: blocked by build\n"),
            "{block}"
        );
        assert!(
            block.contains("✗ ci / ready  failing: build failure\n"),
            "{block}"
        );
        assert!(
            block.ends_with("3 checks: 0 successful, 2 failing, 1 skipped, 0 cancelled\n"),
            "{block}"
        );
    }
    Ok(())
}

#[test]
fn a_run_of_tasks_and_a_workflow_of_strings_print_what_they_printed() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-before", &fx("out:build"), &fx("out:test"))?;
    let terminal = [("CODEBASE_TEST_TERMINAL", "1"), ("TERM", "xterm")];
    for target in ["build", "plain"] {
        let with = repo.run(&["run", target, "--jobs", "1"], &terminal)?;
        let without = repo.run(&["run", target, "--jobs", "1", "--plain"], &[])?;
        let (a, b) = (out(&with), out(&without));
        assert_eq!(masked(&a)?, masked(&b)?);
        assert_eq!(err(&with), err(&without));
        assert!(!a.contains('\u{1b}') && !a.contains(" checks: "), "{a}");
        assert!(!err(&with).contains("codebase: ci / "), "{}", err(&with));
        assert_eq!(code(&with), 0);
    }
    Ok(())
}

fn golden(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/expect/run")
            .join(name),
    )?)
}

#[test]
fn report_md_appends_the_markdown_of_the_final_block() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md", &fx("out:build"), &fx("out:test"))?;
    let file = repo.dir.join("summary.md");
    fs::write(&file, "# earlier\n\n")?;
    let path = file.to_string_lossy().into_owned();
    let first = repo.run(&["run", "ci", "--jobs", "1", "--report-md", &path], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let once = fs::read_to_string(&file)?;
    assert_eq!(
        masked(&once)?,
        format!("# earlier\n\n{}", golden("step-summary.md")?)
    );
    // The stdout and the exit code are those of a run without it.
    let bare = repo.run(&["run", "ci", "--jobs", "1"], &[])?;
    assert_eq!(masked(&out(&first))?, masked(&out(&bare))?);
    // A second run appends: two headings, two tables, the first unchanged.
    let second = repo.run(&["run", "ci", "--jobs", "1", "--report-md", &path], &[])?;
    assert_eq!(code(&second), 0);
    let twice = fs::read_to_string(&file)?;
    assert!(twice.starts_with(&once), "the first report changed");
    assert_eq!(twice.matches("### ci").count(), 2);
    assert_eq!(
        twice
            .lines()
            .filter(|line| line.starts_with("| --- |"))
            .count(),
        2
    );
    assert_eq!(
        masked(&twice)?,
        format!("# earlier\n\n{0}{0}", golden("step-summary.md")?)
    );
    // No target is a workflow: nothing is written.
    let tasks = repo.dir.join("tasks.md");
    let output = repo.run(
        &["run", "build", "--report-md", &tasks.to_string_lossy()],
        &[],
    )?;
    assert_eq!(code(&output), 0);
    assert!(!tasks.exists() || fs::read_to_string(&tasks)?.is_empty());
    Ok(())
}

#[test]
fn a_report_over_the_limit_is_cut_with_a_last_row_that_says_how_many() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md-cut", &fx("out:build"), &fx("out:test"))?;
    let file = repo.dir.join("cut.md");
    let path = file.to_string_lossy().into_owned();
    // A debug build reads the limit from the environment, so that a small one can be tested.
    let output = repo.run(
        &["run", "ci", "--report-md", &path],
        &[("CODEBASE_TEST_REPORT_MD_LIMIT", "150")],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = fs::read_to_string(&file)?;
    assert!(text.len() <= 150, "{} bytes:\n{text}", text.len());
    let last = text.trim_end().lines().last().unwrap_or_default();
    assert!(last.contains("more checks not shown"), "{text}");
    Ok(())
}

#[test]
fn a_file_that_cannot_be_written_is_one_warning_and_changes_nothing_else() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md-bad", &fx("out:build"), &fx("out:test"))?;
    // A directory cannot be opened for appending.
    let directory = repo.dir.join("a-directory");
    fs::create_dir_all(&directory)?;
    let bad = repo.run(
        &[
            "run",
            "ci",
            "--jobs",
            "1",
            "--report-md",
            &directory.to_string_lossy(),
        ],
        &[],
    )?;
    let good = repo.run(&["run", "ci", "--jobs", "1"], &[])?;
    assert_eq!(code(&bad), code(&good));
    assert_eq!(masked(&out(&bad))?, masked(&out(&good))?);
    let warnings: Vec<String> = err(&bad)
        .lines()
        .filter(|line| line.contains("CBK-0552"))
        .map(str::to_owned)
        .collect();
    assert_eq!(warnings.len(), 1, "{}", err(&bad));
    assert!(
        warnings[0].starts_with("codebase: warning[CBK-0552]"),
        "{}",
        warnings[0]
    );
    // The failing run keeps its own exit code with an unwritable file too.
    let failing = RunRepo::new(
        "checks-md-bad2",
        &contract(&fx("exit:2"), &fx("out:test")),
        &["a"],
    )?;
    let dir = failing.dir.join("d");
    fs::create_dir_all(&dir)?;
    let output = failing.run(&["run", "ci", "--report-md", &dir.to_string_lossy()], &[])?;
    assert_eq!(code(&output), 1);
    Ok(())
}

/// A gate over a step that is still running is not said before that step ends, and then it
/// names the real conclusion of the step, in the transition lines and in the final block alike.
#[test]
fn a_step_is_said_to_end_after_the_steps_it_needs_and_a_gate_names_their_real_word() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.t0]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.t3]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.t2]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.w]\nsteps = [\n  {{ id = \"s0\", targets = [\"t0\", \"t3\"] }},\n  {{ id = \"s2\", targets = [\"t2\"], needs = [\"s0\"] }},\n  {{ id = \"s3\", targets = [], needs = [\"s2\"] }},\n]\n",
        fx("exit:3"),
        fx("sleep:800"),
        fx("out:two")
    );
    let repo = RunRepo::new("checks-gate-running", &contract, &["a"])?;
    let output = repo.run(&["run", "w", "--jobs", "4"], &[])?;
    let (stdout, stderr) = (masked(&out(&output))?, masked(&err(&output))?);
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert!(!stderr.contains("cancelled"), "{stderr}");
    let ends: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("codebase: w / ") && !line.ends_with("in progress"))
        .collect();
    assert_eq!(
        ends,
        [
            "codebase: w / s0: failing after <d>: packages/a#t0 exit 3",
            "codebase: w / s2: skipped: blocked by s0",
            "codebase: w / s3: failing: s0 failure",
        ],
        "{stderr}"
    );
    assert!(
        after_summary(&stdout)?.contains("✗ w / s3  failing: s0 failure\n"),
        "{stdout}"
    );
    Ok(())
}

#[test]
fn a_file_without_a_final_newline_does_not_get_the_heading_glued_to_its_last_line() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md-newline", &fx("out:build"), &fx("out:test"))?;
    let file = repo.dir.join("glued.md");
    fs::write(&file, "# earlier")?;
    let path = file.to_string_lossy().into_owned();
    let output = repo.run(&["run", "ci", "--jobs", "1", "--report-md", &path], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = fs::read_to_string(&file)?;
    assert!(text.starts_with("# earlier\n### ci\n"), "{text}");
    // A file that ends with a newline gets none more.
    let other = repo.dir.join("clean.md");
    fs::write(&other, "# earlier\n")?;
    repo.run(
        &[
            "run",
            "ci",
            "--jobs",
            "1",
            "--report-md",
            &other.to_string_lossy(),
        ],
        &[],
    )?;
    assert!(fs::read_to_string(&other)?.starts_with("# earlier\n### ci\n"));
    Ok(())
}

/// MIS-0060 J4 (NB-0102 N10): a file whose last-byte read meets its end is written without a
/// warning.
#[cfg(unix)]
#[test]
fn report_md_to_dev_null_prints_no_warning() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md-null", &fx("out:build"), &fx("out:test"))?;
    let output = repo.run(
        &["run", "ci", "--jobs", "1", "--report-md", "/dev/null"],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(!err(&output).contains("warning"), "{}", err(&output));
    Ok(())
}

/// Whether this process is root: the owner of a file it creates is uid 0.
#[cfg(unix)]
fn is_root(dir: &std::path::Path) -> Result<bool, Box<dyn Error>> {
    use std::os::unix::fs::MetadataExt;
    let probe = dir.join("whoami");
    fs::write(&probe, "")?;
    let uid = fs::metadata(&probe)?.uid();
    fs::remove_file(&probe)?;
    Ok(uid == 0)
}

/// `path` and everything under it given to `uid` and `gid`, links not followed.
#[cfg(unix)]
fn give_to(path: &std::path::Path, uid: u32, gid: u32) -> Test {
    std::os::unix::fs::lchown(path, Some(uid), Some(gid))?;
    if fs::symlink_metadata(path)?.is_dir() {
        for entry in fs::read_dir(path)? {
            give_to(&entry?.path(), uid, gid)?;
        }
    }
    Ok(())
}

/// MIS-0060 J4 (NB-0102 N11): a file that may be written and not read gets the table; the
/// last-byte read is a separate open whose failure is ignored. MIS-0062 K4 (NB-0114 N5): root
/// reads a file of mode 0200 all the same, so when the tests run as root the run is made by an
/// unprivileged user (`nobody`, 65534) that owns the repository and the file: there the mode
/// 0200 is really write-only, and the code that opens the file for reading too fails.
#[cfg(unix)]
#[test]
fn report_md_to_a_write_only_file_gets_the_table() -> Test {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    const NOBODY: u32 = 65_534;
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md-wo", &fx("out:build"), &fx("out:test"))?;
    let file = repo.dir.join("write-only.md");
    fs::write(&file, "")?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o200))?;
    let root = is_root(&repo.dir)?;
    let args = [
        "run",
        "ci",
        "--jobs",
        "1",
        "--report-md",
        &file.to_string_lossy(),
    ];
    let mut command = repo.command(&args, &[]);
    if root {
        give_to(&repo.root, NOBODY, NOBODY)?;
        command.uid(NOBODY).gid(NOBODY);
    }
    let output = command.output()?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    assert_eq!(code(&output), 0, "root: {root}: {}", err(&output));
    assert!(!err(&output).contains("warning"), "{}", err(&output));
    assert_eq!(
        masked(&fs::read_to_string(&file)?)?,
        golden("step-summary.md")?
    );
    Ok(())
}

/// MIS-0060 J4 (NB-0102 N6): a limit below the size of the heading still writes the heading
/// and the row that says how many checks are not shown, never an empty file.
#[test]
fn a_limit_below_the_heading_writes_the_heading_and_the_not_shown_row() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("checks-md-tiny", &fx("out:build"), &fx("out:test"))?;
    let file = repo.dir.join("tiny.md");
    let path = file.to_string_lossy().into_owned();
    let output = repo.run(
        &["run", "ci", "--report-md", &path],
        &[("CODEBASE_TEST_REPORT_MD_LIMIT", "10")],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = fs::read_to_string(&file)?;
    assert!(text.starts_with("### ci\n"), "{text:?}");
    assert!(text.contains("| --- |"), "{text:?}");
    assert!(text.contains("3 more checks not shown"), "{text:?}");
    Ok(())
}

/// MIS-0062 K2 (NB-0101 N3): a step skipped because a step failed, through one or several
/// skipped steps, names the failure behind it: in the final block, the transition line and the
/// Markdown. The run JSON is not changed: its `skipped` already carries `by` for the step that
/// blocked it.
#[test]
fn a_step_behind_skipped_steps_names_the_failed_step() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.fmt]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.lint]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.chain]\nsteps = [\n  {{ id = \"fmt\", targets = [\"fmt\"] }},\n  {{ id = \"lint\", targets = [\"lint\"], needs = [\"fmt\"] }},\n  {{ id = \"test\", targets = [\"test\"], needs = [\"lint\"] }},\n]\n",
        fx("exit:3"),
        fx("out:lint"),
        fx("out:test"),
    );
    let repo = RunRepo::new("checks-chain", &contract, &["a"])?;
    let file = repo.dir.join("chain.md");
    let path = file.to_string_lossy().into_owned();
    let output = repo.run(
        &[
            "run",
            "chain",
            "--no-cache",
            "--jobs",
            "1",
            "--report-md",
            &path,
        ],
        &[],
    )?;
    let (stdout, stderr) = (masked(&out(&output))?, masked(&err(&output))?);
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    let block = after_summary(&stdout)?;
    assert!(
        block.contains("- chain / lint  skipped: blocked by fmt\n"),
        "{block}"
    );
    assert!(
        block.contains("- chain / test  skipped: blocked by lint (fmt failure)\n"),
        "{block}"
    );
    assert!(
        stderr.contains("codebase: chain / test: skipped: blocked by lint (fmt failure)\n"),
        "{stderr}"
    );
    let markdown = fs::read_to_string(&file)?;
    assert!(
        markdown.contains("| - | test | skipped |  | blocked by lint (fmt failure) |"),
        "{markdown}"
    );
    Ok(())
}

/// MIS-0062 K3 (NB-0102 N4): the live block never has more lines than the rows of the terminal
/// minus one (`LINES`, 24 when unknown): the lines of what is not done come first, a last line
/// says how many more, and the final block still lists every instance.
#[test]
fn a_live_block_never_has_more_lines_than_the_rows_minus_one() -> Test {
    if !cfg!(unix) || !has_git() {
        eprintln!("skipped: live mode is Unix only, or git is not available");
        return Ok(());
    }
    let repo = repo(
        "checks-rows",
        &fx("sleep:400,out:build"),
        &fx("sleep:200,out:test"),
    )?;
    let output = repo.run(
        &["run", "ci", "--jobs", "4", "--no-cache"],
        &[
            ("CODEBASE_TEST_TERMINAL", "1"),
            ("TERM", "xterm"),
            ("COLUMNS", "100"),
            ("LINES", "3"),
            ("NO_COLOR", "1"),
        ],
    )?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", err(&output));
    let summary = Regex::new(r"ok {2,}packages/")?
        .find(&stdout)
        .ok_or("no summary line")?
        .start();
    let live_part = stdout.get(..summary).ok_or("bad cut")?;
    // Three instances, two rows: two lines, the last of them `... n more`.
    let runs = Regex::new(r"(?:\x1b\[1A\x1b\[2K)+")?;
    for run in runs.find_iter(live_part) {
        let erased = run.as_str().matches(ERASE).count();
        assert!(erased <= 2, "{erased} lines erased at once");
    }
    let drawn: Vec<&str> = live_part
        .lines()
        .map(|line| line.trim_start_matches(ERASE))
        .filter(|line| line.starts_with("... ") && line.ends_with(" more"))
        .collect();
    assert!(!drawn.is_empty(), "no `... n more` line:\n{live_part:?}");
    for line in live_part.lines() {
        let line = line.replace(ERASE, "");
        if is_check_line(&line) {
            continue;
        }
    }
    assert_eq!(masked(after_summary(&stdout)?)?, FINAL_BLOCK);
    Ok(())
}
