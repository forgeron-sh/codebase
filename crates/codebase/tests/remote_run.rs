//! MIS-0070: `codebase run` with a remote cache, against a real bazel-remote.
//!
//! Ignored unless `CODEBASE_BAZEL_REMOTE` names the `host:port` of its gRPC port (the `check` job
//! of `ci.yml` starts one and runs this file with `--include-ignored`).
//!
//! One repository, several store homes: the home of "CI" (a run on `main` that may write), the
//! homes of "developers" (each starts empty), a run on another branch (reads only) and a run with
//! `--no-remote`. The counter of the task says how many times it really ran.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// A run's environment: not in GitHub Actions, whatever the job that runs this test is.
const NOT_CI: (&str, &str) = ("GITHUB_ACTIONS", "false");

fn git(rig: &RunRepo, args: &[&str]) -> Test {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(&rig.dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("git {args:?}: {}", String::from_utf8_lossy(&output.stderr)).into())
    }
}

fn go(
    rig: &RunRepo,
    home: &std::path::Path,
    args: &[&str],
) -> Result<std::process::Output, Box<dyn Error>> {
    let mut all = vec!["run", "packages/a#build", "--jobs", "1"];
    all.extend_from_slice(args);
    let home = home.to_string_lossy().into_owned();
    rig.run(&all, &[NOT_CI, ("CODEBASE_HOME", &home)])
}

fn home(rig: &RunRepo, name: &str, address: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = rig.root.join(name);
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("config.toml"),
        format!("[remote]\nendpoint = \"grpc://{address}\"\n"),
    )?;
    Ok(dir)
}

#[test]
#[ignore = "needs a bazel-remote: CODEBASE_BAZEL_REMOTE=host:port"]
fn a_run_on_main_uploads_and_another_machine_restores_it() -> Test {
    let Ok(address) = std::env::var("CODEBASE_BAZEL_REMOTE") else {
        return Err("CODEBASE_BAZEL_REMOTE is not set".into());
    };
    if !has_git() {
        return Err("git is not available".into());
    }
    let repo = RunRepo::new("remote", "schema = 1\n", &["a"])?;
    let counter = repo.root.join("counter");
    // A text no other run has, so that the key is new to the server.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let actions = format!(
        "append:build:{},put:out/a.txt:made-{nanos},out:hello",
        counter.display()
    );
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"out/**\"]\n",
        fx(&actions)
    );
    repo.write(
        "codebase.toml",
        &contract.replace(run_fixture::FX, &repo.fixture.to_string_lossy()),
    )?;
    repo.write("packages/a/src/in.txt", &format!("{nanos}\n"))?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "contract"])?;
    let runs = || fs::read_to_string(&counter).map_or(0, |text| text.lines().count());
    let made = repo.project_file("a", "out/a.txt");

    // CI, on main: runs the task and uploads.
    let ci = home(&repo, "home-ci", &address)?;
    let first = go(&repo, &ci, &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(runs(), 1);
    assert!(
        err(&first).contains("reading and writing"),
        "{}",
        err(&first)
    );
    assert!(
        err(&first).contains("remote cache: 0 restored, 1 uploaded"),
        "{}",
        err(&first)
    );

    // A developer with an empty store: the task does not run, its output is restored.
    fs::remove_dir_all(made.parent().ok_or("no parent")?)?;
    let dev = home(&repo, "home-dev", &address)?;
    let second = go(&repo, &dev, &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(runs(), 1, "the task ran again\n{}", err(&second));
    assert!(out(&second).contains("cached"), "{}", out(&second));
    assert!(
        err(&second).contains("remote cache: 1 restored, 0 uploaded"),
        "{}",
        err(&second)
    );
    assert_eq!(
        fs::read_to_string(&made)?.replace("\r\n", "\n"),
        format!("made-{nanos}\n")
    );
    // It is a local hit now, with no question to the server.
    let third = go(&repo, &dev, &[])?;
    assert_eq!(runs(), 1);
    assert!(!err(&third).contains("restored"), "{}", err(&third));

    // `--no-remote`: the task runs, and the remote is not mentioned.
    let off = home(&repo, "home-off", &address)?;
    let fourth = go(&repo, &off, &["--no-remote"])?;
    assert_eq!(code(&fourth), 0, "{}{}", out(&fourth), err(&fourth));
    assert_eq!(runs(), 2);
    assert!(!err(&fourth).contains("remote cache"), "{}", err(&fourth));

    // Another branch with another input: reads only, uploads nothing.
    git(&repo, &["checkout", "-q", "-b", "topic"])?;
    repo.write("packages/a/src/in.txt", &format!("{nanos} topic\n"))?;
    git(&repo, &["add", "packages/a/src"])?;
    git(&repo, &["commit", "-q", "-m", "topic"])?;
    let topic = home(&repo, "home-topic", &address)?;
    let fifth = go(&repo, &topic, &[])?;
    assert_eq!(code(&fifth), 0, "{}{}", out(&fifth), err(&fifth));
    assert_eq!(runs(), 3);
    assert!(err(&fifth).contains("reading only"), "{}", err(&fifth));
    assert!(!err(&fifth).contains("uploaded"), "{}", err(&fifth));
    // Nothing was uploaded, so another machine on the same input still has to run it.
    let other = home(&repo, "home-other", &address)?;
    let sixth = go(&repo, &other, &[])?;
    assert_eq!(runs(), 4, "{}", err(&sixth));

    // A server that is not there: the run succeeds with one warning and the task runs.
    let down = repo.root.join("home-down");
    fs::create_dir_all(&down)?;
    fs::write(
        down.join("config.toml"),
        "[remote]\nendpoint = \"grpc://127.0.0.1:1\"\n",
    )?;
    let seventh = go(&repo, &down, &[])?;
    assert_eq!(code(&seventh), 0, "{}{}", out(&seventh), err(&seventh));
    assert_eq!(runs(), 5);
    assert_eq!(
        err(&seventh).matches("codebase: warning:").count(),
        1,
        "{}",
        err(&seventh)
    );
    Ok(())
}
