//! MIS-0052, milestone J4: `codebase run --checks github` end to end, against a local server on
//! `127.0.0.1` (a debug build reads `CODEBASE_TEST_LOOPBACK`), with a fake token. One completed
//! check run per step instance, never a line of a task's output, the fallback that keeps the
//! exit code, and the token in no output.
//!
//! Every `GITHUB_*` variable of the test runner is removed from the command.

#[path = "support/run_fixture.rs"]
mod run_fixture;
#[path = "../../codebase-github/tests/common/server.rs"]
mod server;

use std::error::Error;
use std::fs;
use std::process::Output;

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::{Value, json};
use server::{Reply, Server};

#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

const CANARY: &str = "codebase-canary-token-not-a-secret-7f3a";
const OUTPUT_CANARY: &str = "TASK-OUTPUT-CANARY-9c1e";
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const HEAD: &str = "89abcdef0123456789abcdef0123456789abcdef";
const API: &str = "https://github.example/api/v3";
const PATH: &str = "/github.example/api/v3/repos/octo/demo/check-runs";

fn contract(build: &str, test: &str) -> String {
    format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{build}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{test}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"build\", targets = [\"build\"] }},\n  {{ id = \"test\", targets = [\"test\"], needs = [\"build\"] }},\n  {{ id = \"ready\", targets = [], needs = [\"test\"] }},\n]\n\n[workflows.plain]\nsteps = [\"build\", \"test\"]\n"
    )
}

fn repo(label: &str, build: &str, test: &str) -> Result<RunRepo, Box<dyn Error>> {
    RunRepo::new(label, &contract(build, test), &["a", "b"])
}

fn masked(text: &str) -> Result<String, Box<dyn Error>> {
    Ok(Regex::new(r"[0-9]+\.[0-9]s")?
        .replace_all(text, "<d>")
        .into_owned())
}

/// The environment of a push to `octo/demo`, with the server's port.
fn env(server: &Server) -> Vec<(&'static str, String)> {
    vec![
        ("GITHUB_TOKEN", CANARY.to_owned()),
        ("GITHUB_REPOSITORY", "octo/demo".to_owned()),
        ("GITHUB_SHA", SHA.to_owned()),
        ("GITHUB_EVENT_NAME", "push".to_owned()),
        ("GITHUB_API_URL", API.to_owned()),
        ("CODEBASE_TEST_LOOPBACK", server.port().to_string()),
    ]
}

const GITHUB_VARIABLES: [&str; 8] = [
    "GITHUB_TOKEN",
    "GITHUB_REPOSITORY",
    "GITHUB_SHA",
    "GITHUB_EVENT_NAME",
    "GITHUB_EVENT_PATH",
    "GITHUB_API_URL",
    "GITHUB_ACTIONS",
    "GITHUB_STEP_SUMMARY",
];

fn run(repo: &RunRepo, args: &[&str], env: &[(&str, String)]) -> Result<Output, Box<dyn Error>> {
    let mut command = repo.command(args, &[]);
    for name in GITHUB_VARIABLES {
        command.env_remove(name);
    }
    command.env_remove("CODEBASE_TEST_LOOPBACK");
    for (key, value) in env {
        command.env(key, value);
    }
    Ok(command.output()?)
}

fn accepting() -> Result<Server, Box<dyn Error>> {
    Server::start(|index, _| {
        Reply::new(
            201,
            &format!(r#"{{"id": {}, "status": "completed"}}"#, 100 + index),
        )
    })
}

fn bodies(server: &Server) -> Result<Vec<Value>, Box<dyn Error>> {
    server
        .requests()
        .iter()
        .map(|r| Ok(serde_json::from_str(&r.body)?))
        .collect()
}

/// The durations of a body masked, to compare it with its golden.
fn normal(body: &Value) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&masked(&body.to_string())?)?)
}

fn assert_no_canary(outputs: &[&Output], files: &[&std::path::Path]) -> Test {
    for output in outputs {
        for stream in [&output.stdout, &output.stderr] {
            assert!(
                !String::from_utf8_lossy(stream).contains(CANARY),
                "the token leaked: {}",
                String::from_utf8_lossy(stream)
            );
        }
    }
    for file in files {
        if let Ok(text) = fs::read_to_string(file) {
            assert!(!text.contains(CANARY), "the token leaked into {file:?}");
        }
    }
    Ok(())
}

#[test]
fn one_check_run_per_instance_with_the_exact_bodies_and_no_task_output() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo(
        "gh-bodies",
        &fx(&format!("out:{OUTPUT_CANARY}")),
        &fx(&format!("err:{OUTPUT_CANARY}")),
    )?;
    let server = accepting()?;
    let output = run(
        &repo,
        &["run", "ci", "--jobs", "1", "--checks", "github"],
        &env(&server),
    )?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert!(server.connections() >= 1);
    for request in &requests {
        assert_eq!(
            format!("{} {}", request.method, request.path),
            format!("POST {PATH}")
        );
        assert_eq!(
            request.header("authorization"),
            Some(format!("Bearer {CANARY}").as_str())
        );
        assert!(
            !request.raw.contains(OUTPUT_CANARY),
            "a task's output was posted"
        );
    }
    let expected = json!([
        {"name": "ci / build", "head_sha": SHA, "status": "completed", "conclusion": "success",
         "output": {"title": "successful in <d>",
                    "summary": "- packages/a#build: ok, 1 attempt, <d>\n- packages/b#build: ok, 1 attempt, <d>"}},
        {"name": "ci / test", "head_sha": SHA, "status": "completed", "conclusion": "success",
         "output": {"title": "successful in <d>",
                    "summary": "- packages/a#test: ok, 1 attempt, <d>\n- packages/b#test: ok, 1 attempt, <d>"}},
        {"name": "ci / ready", "head_sha": SHA, "status": "completed", "conclusion": "success",
         "output": {"title": "successful", "summary": "no task"}},
    ]);
    let sent: Vec<Value> = bodies(&server)?
        .iter()
        .map(normal)
        .collect::<Result<_, _>>()?;
    assert_eq!(Value::Array(sent), expected);
    assert!(
        err(&output).contains("3 check runs posted"),
        "{}",
        err(&output)
    );
    assert_no_canary(&[&output], &[])?;
    // The same run without `--checks` has the same output and exit code.
    let bare = run(&repo, &["run", "ci", "--jobs", "1"], &[])?;
    assert_eq!(code(&bare), 0);
    assert_eq!(masked(&out(&bare))?, masked(&out(&output))?);
    Ok(())
}

#[test]
fn a_pull_request_is_posted_on_its_head_commit() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-pr", &fx("out:build"), &fx("out:test"))?;
    let server = accepting()?;
    let event = repo.dir.join("event.json");
    fs::write(
        &event,
        json!({"pull_request": {"head": {"sha": HEAD}}}).to_string(),
    )?;
    let mut vars = env(&server);
    vars.retain(|(name, _)| *name != "GITHUB_EVENT_NAME");
    vars.push(("GITHUB_EVENT_NAME", "pull_request".to_owned()));
    vars.push(("GITHUB_EVENT_PATH", event.to_string_lossy().into_owned()));
    let output = run(&repo, &["run", "ci", "--checks", "github"], &vars)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    for body in bodies(&server)? {
        assert_eq!(body["head_sha"], HEAD);
    }
    // A pull request without its head commit sends nothing.
    let none = accepting()?;
    let mut vars = env(&none);
    vars.retain(|(name, _)| *name != "GITHUB_EVENT_NAME");
    vars.push(("GITHUB_EVENT_NAME", "pull_request".to_owned()));
    let output = run(&repo, &["run", "ci", "--checks", "github"], &vars)?;
    assert_eq!(code(&output), 0);
    assert!(none.requests().is_empty());
    assert!(err(&output).contains("CBK-0548"), "{}", err(&output));
    Ok(())
}

/// A workflow of `count` steps that all select `build`.
fn many(count: usize) -> String {
    let steps: Vec<String> = (1..=count)
        .map(|n| format!("  {{ id = \"s{n:02}\", targets = [\"build\"] }},\n"))
        .collect();
    format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.wide]\nsteps = [\n{}]\n",
        fx("out:build"),
        steps.concat()
    )
}

#[test]
fn past_fifty_instances_one_check_run_carries_the_table() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = RunRepo::new("gh-wide", &many(51), &["a"])?;
    let server = accepting()?;
    let output = run(&repo, &["run", "wide", "--checks", "github"], &env(&server))?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let bodies = bodies(&server)?;
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["name"], "wide");
    assert_eq!(bodies[0]["conclusion"], "success");
    let summary = bodies[0]["output"]["summary"]
        .as_str()
        .ok_or("no summary")?;
    assert!(summary.starts_with("### wide\n"), "{summary}");
    assert_eq!(
        summary.lines().filter(|l| l.starts_with("| ✓ |")).count(),
        51
    );
    // 50 instances still get one each.
    let repo = RunRepo::new("gh-fifty", &many(50), &["a"])?;
    let server = accepting()?;
    let output = run(&repo, &["run", "wide", "--checks", "github"], &env(&server))?;
    assert_eq!(code(&output), 0);
    assert_eq!(server.requests().len(), 50);
    Ok(())
}

#[test]
fn a_refusal_gives_the_fallback_keeps_the_markdown_and_the_exit_code() -> Test {
    if !has_git() {
        return Ok(());
    }
    for (build, expected) in [(fx("out:build"), 0), (fx("exit:3"), 1)] {
        let repo = repo("gh-403", &build, &fx("out:test"))?;
        let server = Server::start(|_, _| {
            Reply::new(
                403,
                r#"{"message": "Resource not accessible by integration"}"#,
            )
        })?;
        let summary = repo.dir.join("summary.md");
        let path = summary.to_string_lossy().into_owned();
        let output = run(
            &repo,
            &[
                "run",
                "ci",
                "--jobs",
                "1",
                "--checks",
                "github",
                "--report-md",
                &path,
            ],
            &env(&server),
        )?;
        let bare = run(&repo, &["run", "ci", "--jobs", "1"], &[])?;
        assert_eq!(code(&output), expected, "{}{}", out(&output), err(&output));
        assert_eq!(code(&output), code(&bare));
        assert_eq!(masked(&out(&output))?, masked(&out(&bare))?);
        let warnings: Vec<String> = err(&output)
            .lines()
            .filter(|l| l.contains("CBK-0549"))
            .map(str::to_owned)
            .collect();
        assert_eq!(warnings.len(), 1, "{}", err(&output));
        assert!(
            warnings[0].starts_with("codebase: warning[CBK-0549]"),
            "{}",
            warnings[0]
        );
        assert!(warnings[0].contains("0 of"), "{}", warnings[0]);
        assert_eq!(
            server.requests().len(),
            1,
            "no more is tried after a refusal"
        );
        let text = fs::read_to_string(&summary)?;
        assert!(
            text.contains("### ci") && text.contains("| build |"),
            "{text}"
        );
        assert_no_canary(&[&output], &[&summary])?;
    }
    Ok(())
}

#[test]
fn a_server_error_is_retried_once() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-500", &fx("out:build"), &fx("out:test"))?;
    let server = Server::start(|index, _| match index {
        0 => Reply::new(500, "{}"),
        n => Reply::new(201, &format!(r#"{{"id": {n}}}"#)),
    })?;
    let output = run(&repo, &["run", "ci", "--checks", "github"], &env(&server))?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    // The first creation twice, then the other two.
    assert_eq!(server.requests().len(), 4);
    let names: Vec<String> = bodies(&server)?
        .iter()
        .filter_map(|b| b["name"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        names,
        ["ci / build", "ci / build", "ci / test", "ci / ready"]
    );
    assert!(!err(&output).contains("CBK-05"), "{}", err(&output));
    Ok(())
}

#[test]
fn a_failure_after_some_were_posted_says_how_many() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-partial", &fx("out:build"), &fx("out:test"))?;
    let server = Server::start(|index, _| {
        if index == 0 {
            Reply::new(201, r#"{"id": 1}"#)
        } else {
            Reply::new(403, r#"{"message": "forbidden"}"#)
        }
    })?;
    let output = run(&repo, &["run", "ci", "--checks", "github"], &env(&server))?;
    assert_eq!(code(&output), 0);
    let line = err(&output)
        .lines()
        .find(|l| l.contains("CBK-0551"))
        .map(str::to_owned)
        .ok_or("no partial warning")?;
    assert!(line.contains("1 of 3"), "{line}");
    assert_eq!(server.requests().len(), 2);
    Ok(())
}

#[test]
fn a_redirect_is_not_followed() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-redirect", &fx("out:build"), &fx("out:test"))?;
    let elsewhere = accepting()?;
    let port = elsewhere.port();
    let server = Server::start(move |_, _| {
        Reply::new(307, "").header("location", &format!("http://127.0.0.1:{port}/elsewhere"))
    })?;
    let output = run(&repo, &["run", "ci", "--checks", "github"], &env(&server))?;
    assert_eq!(code(&output), 0);
    assert!(elsewhere.requests().is_empty(), "the redirect was followed");
    assert!(err(&output).contains("CBK-0550"), "{}", err(&output));
    assert_no_canary(&[&output], &[])?;
    Ok(())
}

#[test]
fn the_token_is_in_no_output_also_through_a_hostile_api_url() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-hostile", &fx("out:build"), &fx("out:test"))?;
    let json = repo.dir.join("run.json");
    let md = repo.dir.join("summary.md");
    for url in [
        format!("https://user:{CANARY}@evil.example/api"),
        format!("https://evil.example/api?token={CANARY}"),
        format!("https://evil.example/api#{CANARY}"),
        format!("http://evil.example/{CANARY}"),
    ] {
        let server = accepting()?;
        let mut vars = env(&server);
        vars.retain(|(name, _)| *name != "GITHUB_API_URL");
        vars.push(("GITHUB_API_URL", url));
        let output = run(
            &repo,
            &[
                "run",
                "ci",
                "--checks",
                "github",
                "--json",
                &json.to_string_lossy(),
                "--report-md",
                &md.to_string_lossy(),
            ],
            &vars,
        )?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert!(
            server.requests().is_empty(),
            "nothing is sent to a refused URL"
        );
        assert!(err(&output).contains("CBK-0548"), "{}", err(&output));
        assert_no_canary(&[&output], &[&json, &md])?;
    }
    // A server that echoes the token in its answers does not make it shown either.
    let server = Server::start(|_, _| {
        Reply::new(500, &format!(r#"{{"message": "Bearer {CANARY} refused"}}"#))
            .header("x-echo", CANARY)
    })?;
    let output = run(
        &repo,
        &[
            "run",
            "ci",
            "--checks",
            "github",
            "--json",
            &json.to_string_lossy(),
        ],
        &env(&server),
    )?;
    assert_eq!(code(&output), 0);
    assert!(err(&output).contains("CBK-0550"), "{}", err(&output));
    assert_no_canary(&[&output], &[&json])?;
    Ok(())
}

#[test]
fn without_a_token_nothing_is_sent_and_the_run_is_the_same() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-notoken", &fx("out:build"), &fx("out:test"))?;
    let server = accepting()?;
    let mut vars = env(&server);
    vars.retain(|(name, _)| *name != "GITHUB_TOKEN");
    let output = run(&repo, &["run", "ci", "--checks", "github"], &vars)?;
    assert_eq!(code(&output), 0);
    assert!(server.requests().is_empty());
    let warnings = err(&output)
        .lines()
        .filter(|l| l.contains("CBK-0548"))
        .count();
    assert_eq!(warnings, 1, "{}", err(&output));
    Ok(())
}

#[test]
fn no_workflow_among_the_targets_posts_nothing_and_says_so() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-none", &fx("out:build"), &fx("out:test"))?;
    // A workflow of strings is a workflow: its steps are posted since MIS-0060
    // (`run_string_checks.rs`).
    for target in ["build", "build test"] {
        let server = accepting()?;
        let mut args = vec!["run"];
        args.extend(target.split(' '));
        args.extend(["--checks", "github"]);
        let output = run(&repo, &args, &env(&server))?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert!(server.requests().is_empty());
        let says = err(&output)
            .lines()
            .filter(|l| l.contains("--checks github posts nothing"))
            .count();
        assert_eq!(says, 1, "{}", err(&output));
    }
    // Another value is a usage error.
    let output = run(&repo, &["run", "ci", "--checks", "gitlab"], &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    Ok(())
}

#[test]
fn the_json_says_which_check_runs_were_posted() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-json", &fx("out:build"), &fx("out:test"))?;
    let file = repo.dir.join("run.json");
    let path = file.to_string_lossy().into_owned();
    let server = accepting()?;
    let output = run(
        &repo,
        &["run", "ci", "--checks", "github", "--json", &path],
        &env(&server),
    )?;
    assert_eq!(code(&output), 0);
    let value: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    let steps = value["steps"].as_array().ok_or("no steps")?;
    assert_eq!(steps.len(), 3);
    for step in steps {
        assert_eq!(step["posted"], true);
        assert_eq!(step["conclusion"], "success");
    }
    assert_eq!(steps[2]["title"], "successful");
    assert!(
        steps[0]["title"]
            .as_str()
            .is_some_and(|t| t.starts_with("successful in "))
    );
    // A refusal: not posted. Without `--checks`: no `posted`, but the title is there.
    let refusing = Server::start(|_, _| Reply::new(403, "{}"))?;
    run(
        &repo,
        &["run", "ci", "--checks", "github", "--json", &path],
        &env(&refusing),
    )?;
    let value: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    assert_eq!(value["steps"][0]["posted"], false);
    run(&repo, &["run", "ci", "--json", &path], &[])?;
    let value: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    assert!(value["steps"][0].get("posted").is_none());
    assert!(value["steps"][0].get("title").is_some());
    Ok(())
}

#[test]
fn a_failing_run_is_posted_with_its_failure_and_the_exit_code_is_the_runs() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repo("gh-failing", &fx("exit:3"), &fx("out:test"))?;
    let server = accepting()?;
    let output = run(&repo, &["run", "ci", "--checks", "github"], &env(&server))?;
    assert_eq!(code(&output), 1);
    let bodies: Vec<Value> = bodies(&server)?
        .iter()
        .map(normal)
        .collect::<Result<_, _>>()?;
    assert_eq!(bodies[0]["conclusion"], "failure");
    assert_eq!(
        bodies[0]["output"]["title"],
        "failing after <d>: packages/a#build exit 3"
    );
    assert_eq!(bodies[1]["conclusion"], "skipped");
    assert_eq!(bodies[1]["output"]["title"], "skipped: blocked by build");
    assert_eq!(bodies[2]["conclusion"], "failure");
    assert_eq!(bodies[2]["output"]["title"], "failing: build failure");
    Ok(())
}

/// MIS-0060 J3: a workflow of strings, `lint` failing (`run_string_checks.rs` has the rest).
fn strings_contract() -> String {
    format!(
        "schema = 1\n\n[tasks.fmt]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.lint]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.check]\nsteps = [\"fmt\", \"lint\", \"test\"]\n",
        fx(&format!("out:{OUTPUT_CANARY}")),
        fx(&format!("out:{OUTPUT_CANARY},exit:3")),
        fx("out:test"),
    )
}

#[test]
fn checks_github_posts_one_check_run_per_string_step() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = RunRepo::new("strings-gh", &strings_contract(), &["a"])?;
    let server = accepting()?;
    let output = run(
        &repo,
        &[
            "run",
            "check",
            "--jobs",
            "1",
            "--continue",
            "--checks",
            "github",
        ],
        &env(&server),
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let bodies: Vec<Value> = server
        .requests()
        .iter()
        .map(|r| serde_json::from_str(&r.body))
        .collect::<Result<_, _>>()?;
    let seen: Vec<(String, String)> = bodies
        .iter()
        .map(|body| {
            (
                body["name"].as_str().unwrap_or_default().to_owned(),
                body["conclusion"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("check / fmt".to_owned(), "success".to_owned()),
            ("check / lint".to_owned(), "failure".to_owned()),
            ("check / test".to_owned(), "success".to_owned()),
        ]
    );
    for request in server.requests() {
        assert_eq!(request.path, PATH);
        assert!(
            !request.raw.contains(OUTPUT_CANARY),
            "a task's output was posted"
        );
    }
    assert!(
        err(&output).contains("3 check runs posted"),
        "{}",
        err(&output)
    );
    assert!(!err(&output).contains("posts nothing"), "{}", err(&output));
    assert!(!err(&output).contains(CANARY));
    Ok(())
}

/// Waits for `child` at most `within`; kills it past that.
fn wait_within(
    mut child: std::process::Child,
    within: std::time::Duration,
) -> Result<(Output, std::time::Duration), Box<dyn Error>> {
    let started = std::time::Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok((child.wait_with_output()?, started.elapsed()));
        }
        if started.elapsed() > within {
            child.kill().ok();
            let output = child.wait_with_output()?;
            return Err(format!(
                "still posting after {within:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// MIS-0060 J4 (NB-0102 N2): a server that accepts and never answers holds the posting until
/// its total deadline (lowered here through `CODEBASE_TEST_CHECKS_DEADLINE_MS`), then the rest
/// is not posted, one warning with its code says how many were, and the exit code is the run's.
#[test]
fn a_server_that_never_answers_stops_at_the_total_deadline() -> Test {
    if !has_git() {
        return Ok(());
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    // Every connection is accepted and kept open, never answered.
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    let repo = repo("gh-silent", &fx("out:build"), &fx("out:test"))?;
    let mut command = repo.command(&["run", "ci", "--jobs", "1", "--checks", "github"], &[]);
    for name in GITHUB_VARIABLES {
        command.env_remove(name);
    }
    command
        .env("GITHUB_TOKEN", CANARY)
        .env("GITHUB_REPOSITORY", "octo/demo")
        .env("GITHUB_SHA", SHA)
        .env("GITHUB_EVENT_NAME", "push")
        .env("GITHUB_API_URL", API)
        .env("CODEBASE_TEST_LOOPBACK", port.to_string())
        .env("CODEBASE_TEST_CHECKS_DEADLINE_MS", "1500");
    let (output, elapsed) = wait_within(command.spawn()?, std::time::Duration::from_secs(40))?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
    let stderr = err(&output);
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("codebase: warning["))
        .collect();
    assert_eq!(warnings.len(), 1, "{stderr}");
    assert!(warnings[0].contains("warning[CBK-0551]"), "{stderr}");
    assert!(warnings[0].contains("deadline"), "{stderr}");
    assert!(warnings[0].contains("0 of 3 check runs posted"), "{stderr}");
    assert_no_canary(&[&output], &[])?;
    Ok(())
}

/// MIS-0060 J4 (NB-0102 N2): a Ctrl-C while the check runs are posted stops the posting
/// between two requests: the rest is not posted, one warning says how many were, and the exit
/// code is the run's.
#[cfg(unix)]
#[test]
fn an_interrupt_during_the_posting_stops_it() -> Test {
    if !has_git() {
        return Ok(());
    }
    let server = Server::start(|index, _| {
        std::thread::sleep(std::time::Duration::from_millis(400));
        Reply::new(
            201,
            &format!(r#"{{"id": {}, "status": "completed"}}"#, 100 + index),
        )
    })?;
    let repo = RunRepo::new("gh-interrupt", &many(10), &["a"])?;
    let mut command = repo.command(&["run", "wide", "--checks", "github"], &[]);
    for name in GITHUB_VARIABLES {
        command.env_remove(name);
    }
    command.env_remove("CODEBASE_TEST_LOOPBACK");
    for (key, value) in env(&server) {
        command.env(key, value);
    }
    let child = command.spawn()?;
    let pid = child.id();
    let started = std::time::Instant::now();
    while server.requests().is_empty() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "no request"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    let (output, _) = wait_within(child, std::time::Duration::from_secs(30))?;
    let stderr = err(&output);
    assert_eq!(code(&output), 0, "{stderr}");
    let posted = server.requests().len();
    assert!(posted < 10, "{posted} of 10 posted after the interrupt");
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("codebase: warning["))
        .collect();
    assert_eq!(warnings.len(), 1, "{stderr}");
    assert!(warnings[0].contains("warning[CBK-0551]"), "{stderr}");
    assert!(warnings[0].contains("interrupted"), "{stderr}");
    assert!(warnings[0].contains("of 10 check runs posted"), "{stderr}");
    Ok(())
}
