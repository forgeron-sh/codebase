//! Milestones J3 and J4 of MIS-0054: `codebase explain hash <target>... [--platform <id>]
//! [--format text|json]`, the task key, schema 1 (DEC-0060).
//!
//! J3: on fixture repositories `tests/fixtures/cache/repo-*`, turned into git repositories in a
//! temporary directory by the test, the key changes with every component DEC-0060 4 lists and
//! with nothing DEC-0060 5 leaves out; the keyless reasons of DEC-0060 6 each appear; CBK-0602
//! is given for a glob that matches no file.
//!
//! J4: the JSON of `--platform linux-x64-gnu` on every `repo-*` fixture equals
//! `tests/expect/cache/<fixture>.json` byte for byte, on Linux, macOS and Windows alike (keys
//! included), and validates against the generated `schema/codebase-key-1.json`.
//!
//! What a key reads that differs between systems is made equal by the test, not hidden: the
//! executable bit of Windows comes from the index (`git update-index --chmod`), so the test
//! sets it there as well as on the disk; the fixtures are checked out with LF (`.gitattributes`)
//! and every repository is made with `core.autocrlf=false`.

#[path = "support/exec_tool.rs"]
mod exec_tool;
mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;
use support::{Scratch, code, err, git, out, repo_root};

type Test = Result<(), Box<dyn Error>>;

const PLATFORM: &str = "linux-x64-gnu";

/// The files of each fixture whose executable bit is set (a fixture directory cannot carry it
/// on every system).
fn executables(fixture: &str) -> &'static [&'static str] {
    match fixture {
        "repo-basic" => &["app/scripts/gen.sh"],
        _ => &[],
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

fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Sets or clears the executable bit of `path`, on the disk where the system has one and in the
/// index everywhere.
fn set_executable(dir: &Path, path: &str, on: bool) -> Test {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.join(path);
        let mut permissions = fs::metadata(&file)?.permissions();
        permissions.set_mode(if on { 0o755 } else { 0o644 });
        fs::set_permissions(&file, permissions)?;
    }
    git(
        dir,
        &[
            "update-index",
            if on { "--chmod=+x" } else { "--chmod=-x" },
            path,
        ],
    )?;
    Ok(())
}

/// A git repository made from a fixture, committed.
struct Repo {
    scratch: Scratch,
    fixture: String,
}

impl Repo {
    fn new(fixture: &str) -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new(fixture)?;
        copy_tree(
            &repo_root().join("tests/fixtures/cache").join(fixture),
            &scratch.0,
        )?;
        git(&scratch.0, &["init", "-q"])?;
        git(&scratch.0, &["add", "-A"])?;
        for path in executables(fixture) {
            set_executable(&scratch.0, path, true)?;
        }
        git(&scratch.0, &["commit", "-q", "-m", "fixture"])?;
        Ok(Self {
            scratch,
            fixture: fixture.to_owned(),
        })
    }

    fn dir(&self) -> &Path {
        &self.scratch.0
    }

    fn write(&self, path: &str, text: &str) -> Test {
        let full = self.dir().join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, text)?;
        Ok(())
    }

    fn read(&self, path: &str) -> Result<String, Box<dyn Error>> {
        Ok(fs::read_to_string(self.dir().join(path))?)
    }

    /// Replaces `from` by `to` in the file, which must hold `from`.
    fn replace(&self, path: &str, from: &str, to: &str) -> Test {
        let text = self.read(path)?;
        assert!(text.contains(from), "{path} does not hold {from:?}");
        self.write(path, &text.replace(from, to))
    }

    /// `codebase explain hash` with the environment of the test plus `env`, minus `remove`.
    fn explain(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        remove: &[&str],
    ) -> Result<Output, Box<dyn Error>> {
        run_in(self.dir(), args, env, remove)
    }

    /// The JSON report of `targets` for linux-x64-gnu.
    fn report(&self, targets: &[&str], env: &[(&str, &str)]) -> Result<Value, Box<dyn Error>> {
        let mut args = vec!["explain", "hash"];
        args.extend_from_slice(targets);
        args.extend_from_slice(&["--platform", PLATFORM, "--format", "json"]);
        let output = self.explain(&args, env, &[])?;
        assert_eq!(code(&output), 0, "stderr: {}", err(&output));
        Ok(serde_json::from_str(&out(&output))?)
    }
}

fn run_in(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    remove: &[&str],
) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    command
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("BUILD_MODE")
        .env_remove("UNSET_ONE")
        .env_remove("API_TOKEN")
        .env_remove("NODE_ENV")
        .env_remove("NEVER_SET")
        .env_remove("TOKEN")
        .env_remove("LANG")
        .env_remove("CODEBASE_HOME")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in remove {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    Ok(command.output()?)
}

/// The task of a report by id.
fn task<'a>(report: &'a Value, id: &str) -> Result<&'a Value, Box<dyn Error>> {
    report["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == id))
        .ok_or_else(|| format!("no task {id} in {report}").into())
}

fn key_of(report: &Value, id: &str) -> Result<String, Box<dyn Error>> {
    task(report, id)?["key"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "{id} has no key: {}",
                task(report, id).unwrap_or(&Value::Null)
            )
            .into()
        })
}

/// The digest of the component `name` of a task.
fn component(report: &Value, id: &str, name: &str) -> Result<String, Box<dyn Error>> {
    task(report, id)?["components"]
        .as_array()
        .and_then(|list| list.iter().find(|c| c["name"] == name))
        .and_then(|c| c["digest"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("no component {name} of {id}").into())
}

/// Every key of `before` and `after` for the tasks `ids`: which of them changed.
fn changed(before: &Value, after: &Value, ids: &[&str]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut out = Vec::new();
    for id in ids {
        if key_of(before, id)? != key_of(after, id)? {
            out.push((*id).to_owned());
        }
    }
    Ok(out)
}

const BASIC_TASKS: [&str; 8] = [
    "app#build",
    "app#test",
    "lib#build",
    "lib#test",
    "core#build",
    "core#test",
    "other#build",
    "other#test",
];

fn basic_report(repo: &Repo, env: &[(&str, &str)]) -> Result<Value, Box<dyn Error>> {
    repo.report(&["build", "test"], env)
}

// ------------------------------------------------------------------ J3: what changes the key

macro_rules! need_git {
    () => {
        if !has_git() {
            eprintln!("skipped: git is not on the PATH");
            return Ok(());
        }
    };
}

#[test]
fn every_task_of_a_plan_has_a_key_of_64_hex_digits_and_the_same_run_gives_the_same_keys() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let first = basic_report(&repo, &[])?;
    let second = basic_report(&repo, &[])?;
    assert_eq!(first, second);
    for id in BASIC_TASKS {
        let key = key_of(&first, id)?;
        assert_eq!(key.len(), 64, "{id}");
        assert!(
            key.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
    }
    // Eight tasks, eight different keys.
    let mut keys: Vec<String> = BASIC_TASKS
        .iter()
        .map(|id| key_of(&first, id))
        .collect::<Result<_, _>>()?;
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 8);
    Ok(())
}

#[test]
fn one_byte_of_a_selected_input_changes_the_key_of_the_task_and_of_what_needs_it() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.write("app/src/main.ts", "export const main = 2;\n")?;
    let after = basic_report(&repo, &[])?;
    // `app#build` reads it; `app#test` needs `app#build`; `lib` and `core` do not depend on
    // `app`, and `other` is unrelated.
    assert_eq!(
        changed(&before, &after, &BASIC_TASKS)?,
        ["app#build", "app#test"]
    );
    Ok(())
}

#[test]
fn the_executable_bit_of_a_selected_input_changes_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    set_executable(repo.dir(), "app/scripts/gen.sh", false)?;
    let after = basic_report(&repo, &[])?;
    // `app#test` selects `scripts/*.sh`; `app#build` does not.
    assert_eq!(changed(&before, &after, &BASIC_TASKS)?, ["app#test"]);
    // The inputs show the mode.
    let file = |report: &Value| -> Result<bool, Box<dyn Error>> {
        task(report, "app#test")?["inputs"]
            .as_array()
            .and_then(|inputs| inputs.iter().find(|i| i["path"] == "app/scripts/gen.sh"))
            .and_then(|i| i["executable"].as_bool())
            .ok_or_else(|| "no app/scripts/gen.sh".into())
    };
    assert!(file(&before)?);
    assert!(!file(&after)?);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_selected_symlink_changes_the_key_with_its_target_and_is_never_followed() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    std::os::unix::fs::symlink("main.ts", repo.dir().join("app/src/link.ts"))?;
    git(repo.dir(), &["add", "-A"])?;
    let before = basic_report(&repo, &[])?;
    assert_eq!(
        task(&before, "app#build")?["symlinks"],
        serde_json::json!([{"path": "app/src/link.ts", "target": "main.ts"}])
    );
    // The link is not an input file: its content is not read.
    let inputs = task(&before, "app#build")?["inputs"].to_string();
    assert!(!inputs.contains("link.ts"), "{inputs}");
    // The same bytes behind another target: the key changes, though the target file did not.
    fs::remove_file(repo.dir().join("app/src/link.ts"))?;
    std::os::unix::fs::symlink("util.ts", repo.dir().join("app/src/link.ts"))?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &after, &BASIC_TASKS)?,
        ["app#build", "app#test"]
    );
    // A change of what the link points at, not of the link, is seen through the file it names.
    repo.write("app/src/util.ts", "export const util = 3;\n")?;
    let later = basic_report(&repo, &[])?;
    assert_ne!(key_of(&after, "app#build")?, key_of(&later, "app#build")?);
    Ok(())
}

#[test]
fn a_hashed_value_changes_the_key_and_an_unset_name_is_not_an_empty_one() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let unset = basic_report(&repo, &[])?;
    let empty = basic_report(&repo, &[("BUILD_MODE", "")])?;
    let dev = basic_report(&repo, &[("BUILD_MODE", "dev")])?;
    let prod = basic_report(&repo, &[("BUILD_MODE", "prod")])?;
    let same = basic_report(&repo, &[("BUILD_MODE", "prod")])?;
    for id in BASIC_TASKS {
        let keys = [
            key_of(&unset, id)?,
            key_of(&empty, id)?,
            key_of(&dev, id)?,
            key_of(&prod, id)?,
        ];
        for (i, a) in keys.iter().enumerate() {
            for b in keys.iter().skip(i + 1) {
                assert_ne!(a, b, "{id}");
            }
        }
        assert_eq!(key_of(&prod, id)?, key_of(&same, id)?);
    }
    // The report says which are set, with the digest of the value and never the value.
    let hashed = &task(&dev, "app#build")?["env"]["hashed"];
    let mode = hashed
        .as_array()
        .and_then(|v| v.iter().find(|h| h["name"] == "BUILD_MODE"))
        .ok_or("BUILD_MODE is not listed")?;
    assert_eq!(mode["set"], true);
    assert_eq!(mode["digest"].as_str().map(str::len), Some(64));
    let never = hashed
        .as_array()
        .and_then(|v| v.iter().find(|h| h["name"] == "UNSET_ONE"))
        .ok_or("UNSET_ONE is not listed")?;
    assert_eq!(never["set"], false);
    assert!(never.get("digest").is_none());
    Ok(())
}

#[test]
fn a_pass_name_changes_the_key_but_a_pass_value_does_not() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[("API_TOKEN", "one")])?;
    let value = basic_report(&repo, &[("API_TOKEN", "two")])?;
    let unset = basic_report(&repo, &[])?;
    assert_eq!(before, value);
    assert_eq!(before, unset);
    // The name is in the key: declaring another, or none, changes it.
    repo.replace("codebase.toml", "pass = [\"API_TOKEN\"]", "pass = []")?;
    let none = basic_report(&repo, &[("API_TOKEN", "one")])?;
    assert_eq!(
        changed(&before, &none, &BASIC_TASKS)?.len(),
        BASIC_TASKS.len()
    );
    repo.replace("codebase.toml", "pass = []", "pass = [\"OTHER_TOKEN\"]")?;
    let other = basic_report(&repo, &[])?;
    assert_ne!(key_of(&none, "app#build")?, key_of(&other, "app#build")?);
    assert_ne!(key_of(&before, "app#build")?, key_of(&other, "app#build")?);
    // The names are printed with the words "value not hashed", and no value.
    let text = repo.explain(
        &["explain", "hash", "app#build", "--platform", PLATFORM],
        &[
            ("API_TOKEN", "SECRET-TOKEN-VALUE"),
            ("BUILD_MODE", "SECRET-MODE-VALUE"),
        ],
        &[],
    )?;
    assert_eq!(code(&text), 0, "{}", err(&text));
    assert!(out(&text).contains("OTHER_TOKEN"), "{}", out(&text));
    assert!(out(&text).contains("value not hashed"), "{}", out(&text));
    for printed in [out(&text), err(&text)] {
        assert!(!printed.contains("SECRET-TOKEN-VALUE"), "{printed}");
        assert!(!printed.contains("SECRET-MODE-VALUE"), "{printed}");
    }
    Ok(())
}

#[test]
fn the_allowlist_of_the_strict_environment_is_not_in_the_key_and_is_shown_in_text_only() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[("TERM", "xterm"), ("TMPDIR", "/one")])?;
    let after = basic_report(&repo, &[("TERM", "dumb"), ("TMPDIR", "/two"), ("CI", "1")])?;
    assert_eq!(before, after);
    let text = repo.explain(
        &["explain", "hash", "app#build", "--platform", PLATFORM],
        &[("TERM", "SECRET-TERM-VALUE")],
        &[],
    )?;
    assert!(out(&text).contains("TERM (not hashed)"), "{}", out(&text));
    assert!(!out(&text).contains("SECRET-TERM-VALUE"));
    assert!(
        !task(&before, "app#build")?["env"]
            .to_string()
            .contains("TERM")
    );
    Ok(())
}

#[test]
fn an_environment_file_changes_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.write("ci.env", "MODE=production\n")?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &after, &BASIC_TASKS)?.len(),
        BASIC_TASKS.len()
    );
    // An environment file that is not there is no key, with a reason.
    fs::remove_file(repo.dir().join("ci.env"))?;
    let gone = basic_report(&repo, &[])?;
    assert_eq!(
        task(&gone, "app#build")?["no_key"]["kind"],
        "environment-file"
    );
    assert_eq!(task(&gone, "app#build")?["no_key"]["code"], "CBK-0604");
    Ok(())
}

#[test]
fn the_order_of_the_environment_files_changes_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-env")?;
    let before = repo.report(&["words"], &[])?;
    repo.replace(
        "codebase.toml",
        "files = [\"first.env\", \"second.env\"]",
        "files = [\"second.env\", \"first.env\"]",
    )?;
    let after = repo.report(&["words"], &[])?;
    // `SHARED` is `second` after the first, `first` after the other: not one environment.
    assert_ne!(key_of(&before, "a#words")?, key_of(&after, "a#words")?);
    Ok(())
}

#[test]
fn a_dependency_project_changes_the_key_of_the_projects_that_depend_on_it_directly_or_not() -> Test
{
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    // A file no task selects, in `core`, which `lib` depends on and `app` depends on through
    // `lib`.
    repo.write("core/docs/notes.md", "# core notes, edited\n")?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &after, &BASIC_TASKS)?,
        ["app#build", "app#test", "lib#build", "lib#test",]
    );
    // The same for a new file in the project.
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.write("lib/docs/another.md", "new\n")?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &after, &BASIC_TASKS)?,
        ["app#build", "app#test"]
    );
    Ok(())
}

#[test]
fn an_unselected_file_of_the_projects_own_does_not_change_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.write("app/docs/readme.md", "# app, edited\n")?;
    repo.write("other/docs/new.md", "new\n")?;
    repo.write("unrelated.txt", "nobody reads this\n")?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(before, after);
    // A file no `.gitignore` hides is listed by git even untracked; an ignored one is not.
    repo.write(".gitignore", "ignored/\n")?;
    repo.write("ignored/main.ts", "export {};\n")?;
    let ignored = basic_report(&repo, &[])?;
    // `.gitignore` itself is a file no task selects.
    assert_eq!(before, ignored);
    Ok(())
}

#[test]
fn a_manifest_a_lockfile_and_the_lock_change_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;

    // The manifest of `other` is read by its own tasks only.
    repo.replace("other/package.json", "\"1.0.0\"", "\"1.0.1\"")?;
    let manifest = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &manifest, &BASIC_TASKS)?,
        ["other#build", "other#test"]
    );
    // The manifest of `core` is a file of a dependency project of `lib` and `app` as well.
    repo.replace("core/package.json", "\"1.0.0\"", "\"1.0.2\"")?;
    let core = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&manifest, &core, &BASIC_TASKS)?,
        [
            "app#build",
            "app#test",
            "lib#build",
            "lib#test",
            "core#build",
            "core#test"
        ]
    );

    // The lockfile of the ecosystem: every npm project.
    let repo = Repo::new("repo-basic")?;
    repo.write(
        "package-lock.json",
        "{\n  \"lockfileVersion\": 3,\n  \"x\": 1\n}\n",
    )?;
    let lockfile = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &lockfile, &BASIC_TASKS)?.len(),
        BASIC_TASKS.len()
    );

    // `codebase.lock`: every task. It is read as a lock by the other commands: a valid one.
    let repo = Repo::new("repo-basic")?;
    repo.write("codebase.lock", "version = 1\n")?;
    let lock = basic_report(&repo, &[])?;
    assert_eq!(
        changed(&before, &lock, &BASIC_TASKS)?.len(),
        BASIC_TASKS.len()
    );
    repo.write("codebase.lock", "version = 1\n\n# edited\n")?;
    let edited = basic_report(&repo, &[])?;
    assert_ne!(key_of(&lock, "app#build")?, key_of(&edited, "app#build")?);
    // A manifest of a tool: `tools/<name>.toml`.
    repo.write("tools/acme.toml", "# a tool\n")?;
    let tools = basic_report(&repo, &[])?;
    assert_ne!(key_of(&edited, "app#build")?, key_of(&tools, "app#build")?);
    Ok(())
}

#[test]
fn the_key_of_a_needed_task_is_a_component_of_the_key_that_needs_it() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    // `/shared/config.json` is an input of `build` only: `test` selects none of it.
    repo.write("shared/config.json", "{ \"shared\": false }\n")?;
    let after = basic_report(&repo, &[])?;
    for project in ["app", "lib", "core", "other"] {
        let test = format!("{project}#test");
        assert_ne!(key_of(&before, &test)?, key_of(&after, &test)?, "{test}");
        assert_eq!(
            component(&before, &test, "inputs")?,
            component(&after, &test, "inputs")?,
            "{test}"
        );
        assert_ne!(
            component(&before, &test, "dep_keys")?,
            component(&after, &test, "dep_keys")?,
            "{test}"
        );
    }
    Ok(())
}

#[test]
fn declared_outputs_and_network_change_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.replace(
        "codebase.toml",
        "outputs = [\"dist/**\"]",
        "outputs = [\"dist/**\", \"types/**\"]",
    )?;
    let outputs = basic_report(&repo, &[])?;
    assert_ne!(
        key_of(&before, "app#build")?,
        key_of(&outputs, "app#build")?
    );
    // `test` declares no outputs: its own component is the same (its key moves with the key of
    // the `build` it needs).
    assert_eq!(
        component(&before, "other#test", "outputs_decl")?,
        component(&outputs, "other#test", "outputs_decl")?
    );
    repo.replace(
        "codebase.toml",
        "outputs = [\"dist/**\", \"types/**\"]",
        "outputs = [\"dist/**\", \"types/**\"]\nnetwork = \"none\"",
    )?;
    let network = basic_report(&repo, &[])?;
    assert_ne!(
        key_of(&outputs, "app#build")?,
        key_of(&network, "app#build")?
    );
    assert_eq!(
        component(&network, "app#build", "outputs_decl")?,
        component(&outputs, "app#build", "outputs_decl")?
    );
    assert_ne!(
        component(&network, "app#build", "options")?,
        component(&outputs, "app#build", "options")?
    );
    Ok(())
}

#[test]
fn the_command_and_the_working_directory_change_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.replace(
        "codebase.toml",
        "run = \"build --release\"",
        "run = \"build --debug\"",
    )?;
    let after = basic_report(&repo, &[])?;
    assert_ne!(key_of(&before, "app#build")?, key_of(&after, "app#build")?);
    assert_ne!(
        component(&before, "app#build", "command")?,
        component(&after, "app#build", "command")?
    );
    assert_eq!(
        component(&before, "app#build", "cwd")?,
        component(&after, "app#build", "cwd")?
    );
    // The working directory is a component of its own: two projects have two.
    assert_ne!(
        component(&before, "app#build", "cwd")?,
        component(&before, "lib#build", "cwd")?
    );
    Ok(())
}

#[test]
fn timeout_retries_resources_and_reports_are_not_in_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    repo.replace(
        "codebase.toml",
        "outputs = [\"dist/**\"]",
        "outputs = [\"dist/**\"]\ntimeout = \"30s\"\nretries = 2\nresources = { cpus = 2, class = \"heavy\" }\nreports = [\"junit:reports/*.xml\"]",
    )?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(before, after);
    Ok(())
}

#[test]
fn neither_the_absolute_path_nor_the_time_is_in_the_key() -> Test {
    need_git!();
    let first = Repo::new("repo-basic")?;
    let reports = |repo: &Repo| basic_report(repo, &[]);
    let one = reports(&first)?;
    // The same repository in another directory: a clone, `.git` included.
    let second = Scratch::new("clone")?;
    copy_tree(first.dir(), &second.0)?;
    let output = run_in(
        &second.0,
        &[
            "explain",
            "hash",
            "build",
            "test",
            "--platform",
            PLATFORM,
            "--format",
            "json",
        ],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let other: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(one, other);
    assert_ne!(first.dir(), second.0);
    // The time: every file touched, a day later; the bytes are the same.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(86_400);
    for path in [
        "app/src/main.ts",
        "shared/config.json",
        "ci.env",
        "package-lock.json",
    ] {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(first.dir().join(path))?;
        file.set_modified(later)?;
    }
    assert_eq!(one, reports(&first)?);
    Ok(())
}

#[test]
fn a_matrix_value_a_platform_and_the_instance_are_in_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-matrix")?;
    let report = repo.report(&["check"], &[])?;
    let ids: Vec<&str> = report["tasks"]
        .as_array()
        .ok_or("no tasks")?
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    let instances: Vec<&&str> = ids.iter().filter(|id| id.contains("[")).collect();
    assert_eq!(instances.len(), 4, "{ids:?}");
    // `a#gen` and `b#gen` are needed by the instances and are planned once, with no axis.
    assert!(ids.contains(&"a#gen") && ids.contains(&"b#gen"), "{ids:?}");
    let mut keys: Vec<String> = Vec::new();
    for id in &instances {
        keys.push(key_of(&report, id)?);
    }
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 4, "four instances, four keys");
    // `CODEBASE_MATRIX_TARGET` is hashed for an instance, by value, and listed.
    let one = task(&report, instances.first().copied().copied().ok_or("none")?)?;
    let names: Vec<&str> = one["env"]["hashed"]
        .as_array()
        .ok_or("no hashed")?
        .iter()
        .filter_map(|h| h["name"].as_str())
        .collect();
    assert!(names.contains(&"CODEBASE_MATRIX_TARGET"), "{names:?}");
    // A value of the matrix changed in the contract changes the keys of its instances.
    repo.replace(
        "codebase.toml",
        "target = [\"x86\", \"arm\"]",
        "target = [\"x86\", \"riscv\"]",
    )?;
    let after = repo.report(&["check"], &[])?;
    let after_keys: Vec<String> = after["tasks"]
        .as_array()
        .ok_or("no tasks")?
        .iter()
        .filter(|t| t["id"].as_str().is_some_and(|id| id.contains('[')))
        .filter_map(|t| t["key"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(after_keys.len(), 4);
    assert!(after_keys.iter().any(|k| !keys.contains(k)));
    // The platform is part of the key: another platform, other keys, same tasks.
    let output = repo.explain(
        &[
            "explain",
            "hash",
            "gen",
            "--platform",
            "darwin-arm64",
            "--format",
            "json",
        ],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let darwin: Value = serde_json::from_str(&out(&output))?;
    let linux = repo.report(&["gen"], &[])?;
    assert_ne!(key_of(&darwin, "a#gen")?, key_of(&linux, "a#gen")?);
    assert_eq!(darwin["platform"], "darwin-arm64");
    Ok(())
}

#[test]
fn the_shell_and_the_words_of_a_command_are_in_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-env")?;
    let report = repo.report(&["words", "script"], &[])?;
    let words = key_of(&report, "a#words")?;
    let script = key_of(&report, "a#script")?;
    assert_ne!(words, script);
    // The `NAME=value` word of a `run` is part of the command, and so is the second process.
    repo.replace("codebase.toml", "RUST_LOG=debug", "RUST_LOG=trace")?;
    let after = repo.report(&["words"], &[])?;
    assert_ne!(words, key_of(&after, "a#words")?);
    // A script is keyed with the shell of the platform asked for: `cmd` for Windows.
    let windows = repo.explain(
        &[
            "explain",
            "hash",
            "script",
            "--platform",
            "windows-x64",
            "--format",
            "json",
        ],
        &[],
        &[],
    )?;
    assert_eq!(code(&windows), 0, "{}", err(&windows));
    let windows: Value = serde_json::from_str(&out(&windows))?;
    assert_ne!(script, key_of(&windows, "a#script")?);
    Ok(())
}

#[test]
fn a_hashed_name_that_is_also_passed_is_hashed() -> Test {
    need_git!();
    let repo = Repo::new("repo-env")?;
    let report = repo.report(&["words"], &[("NODE_ENV", "production")])?;
    let passed: Vec<&str> = task(&report, "a#words")?["env"]["passed"]
        .as_array()
        .ok_or("no passed")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(passed, ["TOKEN"]);
    let hashed: Vec<&str> = task(&report, "a#words")?["env"]["hashed"]
        .as_array()
        .ok_or("no hashed")?
        .iter()
        .filter_map(|h| h["name"].as_str())
        .collect();
    assert_eq!(hashed, ["NEVER_SET", "NODE_ENV"]);
    // The task's own `hashed` and `pass` add to the contract's.
    let script = repo.report(&["script"], &[])?;
    let hashed: Vec<&str> = task(&script, "a#script")?["env"]["hashed"]
        .as_array()
        .ok_or("no hashed")?
        .iter()
        .filter_map(|h| h["name"].as_str())
        .collect();
    assert_eq!(hashed, ["LANG", "NEVER_SET", "NODE_ENV"]);
    let passed: Vec<&str> = task(&script, "a#script")?["env"]["passed"]
        .as_array()
        .ok_or("no passed")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(passed, ["EXTRA_PASS", "TOKEN"]);
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn the_identity_of_a_tool_changes_the_key() -> Test {
    use exec_tool::{Entry, ExecRepo, lock_text};
    need_git!();
    const SHA_ONE: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const SHA_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    const CONTRACT: &str = "schema = 1\n\n[kinds.package]\npaths = [\"a\"]\n\n[toolchain.tools]\nacme = \"1.0.0\"\n\n[tasks.build]\nfor = \"*\"\nrun = \"build\"\ninputs = [\"src/**\"]\n";
    let key_with = |label: &str, sha: &str| -> Result<(String, String, String), Box<dyn Error>> {
        let repo = ExecRepo::new(label, CONTRACT, &["acme"])?;
        repo.write(
            "package.json",
            "{\"name\":\"t\",\"private\":true,\"workspaces\":[\"a\"]}\n",
        )?;
        repo.write(
            "a/package.json",
            "{\"name\":\"@t/a\",\"version\":\"1.0.0\"}\n",
        )?;
        repo.write("a/src/a.ts", "export {};\n")?;
        repo.install("acme", "1.0.0", PLATFORM, sha)?;
        repo.write(
            "codebase.lock",
            &lock_text(&[Entry {
                name: "acme",
                version: "1.0.0",
                platform: PLATFORM,
                sha256: sha,
            }])?,
        )?;
        git(&repo.dir, &["init", "-q"])?;
        git(&repo.dir, &["add", "-A"])?;
        git(&repo.dir, &["commit", "-q", "-m", "fixture"])?;
        let output = repo.run(
            &[
                "explain",
                "hash",
                "build",
                "--platform",
                PLATFORM,
                "--format",
                "json",
            ],
            &[],
            &[],
        )?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        let report: Value = serde_json::from_str(&out(&output))?;
        Ok((
            key_of(&report, "a#build")?,
            report["toolchain"].as_str().unwrap_or_default().to_owned(),
            component(&report, "a#build", "toolchain")?,
        ))
    };
    let (key_one, identity_one, part_one) = key_with("key-one", SHA_ONE)?;
    let (key_two, identity_two, part_two) = key_with("key-two", SHA_TWO)?;
    let (again, _, part_again) = key_with("key-again", SHA_ONE)?;
    // Two lock entries for the same tool and version, two archives: two identities, two keys
    // (design/06 C3). `codebase.lock` differs as well, which is global: the identity is what
    // this test is about, so it is checked on its own.
    assert_ne!(identity_one, identity_two);
    // The `toolchain` component itself moves with the identity: dropping it from the key would
    // fail here, not only in the goldens.
    assert_ne!(part_one, part_two);
    assert_eq!(part_one, part_again);
    assert_ne!(key_one, key_two);
    assert_eq!(
        key_one, again,
        "the same tool, the same key, in another directory"
    );
    Ok(())
}

// ------------------------------------------------------------ J3: no key, and why

fn no_key<'a>(report: &'a Value, id: &str) -> Result<&'a Value, Box<dyn Error>> {
    let task = task(report, id)?;
    assert!(task.get("key").is_none(), "{id} has a key: {task}");
    Ok(&task["no_key"])
}

#[test]
fn the_keyless_reasons_of_dec_0060_6_each_appear() -> Test {
    need_git!();
    let repo = Repo::new("repo-keyless")?;
    let report = repo.report(
        &[
            "fine",
            "empty",
            "caret",
            "file-set",
            "braces",
            "brackets",
            "dotdot",
            "bad-exclusion",
            "dependent",
            "bad-command",
        ],
        &[],
    )?;
    assert_eq!(key_of(&report, "a#fine")?.len(), 64);
    let cases = [
        ("a#empty", "CBK-0600", "no-inputs"),
        ("a#caret", "CBK-0600", "unsupported-input"),
        ("a#file-set", "CBK-0600", "unsupported-input"),
        ("a#braces", "CBK-0600", "unsupported-input"),
        ("a#brackets", "CBK-0600", "unsupported-input"),
        ("a#dotdot", "CBK-0600", "unsupported-input"),
        ("a#bad-exclusion", "CBK-0600", "unsupported-input"),
        ("a#dependent", "CBK-0603", "needs"),
        ("a#bad-command", "CBK-0604", "command"),
    ];
    for (id, expected_code, kind) in cases {
        let reason = no_key(&report, id)?;
        assert_eq!(reason["code"], expected_code, "{id}: {reason}");
        assert_eq!(reason["kind"], kind, "{id}: {reason}");
        assert!(
            reason["reason"].as_str().is_some_and(|r| !r.is_empty()),
            "{id}: {reason}"
        );
    }
    // The reason names the entry and the task it is about.
    let caret = no_key(&report, "a#caret")?["reason"]
        .as_str()
        .unwrap_or_default();
    assert!(caret.contains("^:outputs"), "{caret}");
    let dependent = no_key(&report, "a#dependent")?["reason"]
        .as_str()
        .unwrap_or_default();
    assert!(dependent.contains("a#empty"), "{dependent}");
    // A task with no key has no components and no inputs, but says what it leaves out.
    let empty = task(&report, "a#empty")?;
    assert!(empty.get("components").is_none());
    assert!(empty["left_out"].as_array().is_some_and(|l| !l.is_empty()));
    // In text, the reason and its code on one line.
    let text = repo.explain(
        &["explain", "hash", "empty", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&text), 0, "{}", err(&text));
    assert!(out(&text).contains("no key (CBK-0600): "), "{}", out(&text));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_symlink_that_leaves_the_repository_has_no_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-keyless")?;
    std::os::unix::fs::symlink("../../../outside.txt", repo.dir().join("a/src/out.ts"))?;
    git(repo.dir(), &["add", "-A"])?;
    let report = repo.report(&["fine"], &[])?;
    let reason = no_key(&report, "a#fine")?;
    assert_eq!(reason["code"], "CBK-0601");
    assert_eq!(reason["kind"], "link-leaves");
    assert!(
        reason["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("a/src/out.ts")
    );
    // A link that stays inside is keyed; an absolute one leaves.
    fs::remove_file(repo.dir().join("a/src/out.ts"))?;
    std::os::unix::fs::symlink("b.ts", repo.dir().join("a/src/out.ts"))?;
    assert_eq!(key_of(&repo.report(&["fine"], &[])?, "a#fine")?.len(), 64);
    fs::remove_file(repo.dir().join("a/src/out.ts"))?;
    std::os::unix::fs::symlink("/etc/passwd", repo.dir().join("a/src/out.ts"))?;
    let absolute = repo.report(&["fine"], &[])?;
    assert_eq!(no_key(&absolute, "a#fine")?["kind"], "link-leaves");
    Ok(())
}

// ------------------------------------------------------------ bytes that are not text, submodules

/// The value of an environment variable given as bytes.
#[cfg(unix)]
fn report_with_bytes(
    repo: &Repo,
    task: &str,
    name: &str,
    value: &[u8],
) -> Result<Value, Box<dyn Error>> {
    use std::os::unix::ffi::OsStrExt;
    let output = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args([
            "explain",
            "hash",
            task,
            "--platform",
            PLATFORM,
            "--format",
            "json",
        ])
        .current_dir(repo.dir())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("UNSET_ONE")
        .env(name, std::ffi::OsStr::from_bytes(value))
        .stdin(Stdio::null())
        .output()?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(serde_json::from_str(&out(&output))?)
}

#[cfg(unix)]
#[test]
fn a_selected_file_whose_name_is_not_utf_8_has_no_key() -> Test {
    use std::os::unix::ffi::OsStrExt;
    need_git!();
    let repo = Repo::new("repo-basic")?;
    fs::write(
        repo.dir()
            .join(std::ffi::OsStr::from_bytes(b"app/src/bad\xff.ts")),
        "export {};\n",
    )?;
    git(repo.dir(), &["add", "-A"])?;
    let report = repo.report(&["app#build"], &[])?;
    let reason = no_key(&report, "app#build")?;
    assert_eq!(reason["code"], "CBK-0601");
    assert_eq!(reason["kind"], "unreadable");
    assert!(
        reason["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("UTF-8"),
        "{reason}"
    );
    // A task that does not select it keeps its key.
    assert_eq!(
        key_of(&repo.report(&["other#build"], &[])?, "other#build")?.len(),
        64
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn two_hashed_values_that_differ_in_bytes_that_are_not_utf_8_have_two_keys() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let one = report_with_bytes(&repo, "app#build", "BUILD_MODE", b"a\xff")?;
    let two = report_with_bytes(&repo, "app#build", "BUILD_MODE", b"a\xfe")?;
    let again = report_with_bytes(&repo, "app#build", "BUILD_MODE", b"a\xff")?;
    assert_ne!(key_of(&one, "app#build")?, key_of(&two, "app#build")?);
    assert_eq!(key_of(&one, "app#build")?, key_of(&again, "app#build")?);
    // A value that is UTF-8 keeps the key it had: the SHA-256 of its bytes.
    let text = report_with_bytes(&repo, "app#build", "BUILD_MODE", b"release")?;
    let plain = repo.report(&["app#build"], &[("BUILD_MODE", "release")])?;
    assert_eq!(text, plain);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_selected_link_whose_target_is_not_utf_8_has_no_key() -> Test {
    use std::os::unix::ffi::OsStrExt;
    need_git!();
    let repo = Repo::new("repo-basic")?;
    std::os::unix::fs::symlink(
        std::ffi::OsStr::from_bytes(b"tgt\xff"),
        repo.dir().join("app/src/link.ts"),
    )?;
    git(repo.dir(), &["add", "-A"])?;
    let report = repo.report(&["app#build"], &[])?;
    let reason = no_key(&report, "app#build")?;
    assert_eq!(reason["code"], "CBK-0601");
    assert!(
        reason["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("UTF-8"),
        "{reason}"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_file_of_a_dependency_project_whose_name_is_not_utf_8_has_no_key() -> Test {
    use std::os::unix::ffi::OsStrExt;
    need_git!();
    let repo = Repo::new("repo-basic")?;
    fs::write(
        repo.dir()
            .join(std::ffi::OsStr::from_bytes(b"core/docs/bad\xff.md")),
        "x\n",
    )?;
    git(repo.dir(), &["add", "-A"])?;
    let report = repo.report(&["build"], &[])?;
    // `lib` and `app` depend on `core`; `core` and `other` do not read its docs.
    assert_eq!(no_key(&report, "app#build")?["code"], "CBK-0603");
    {
        let id = "lib#build";
        let reason = no_key(&report, id)?;
        assert_eq!(reason["code"], "CBK-0601", "{id}");
        assert!(
            reason["reason"]
                .as_str()
                .unwrap_or_default()
                .contains("UTF-8"),
            "{reason}"
        );
    }
    assert_eq!(key_of(&report, "other#build")?.len(), 64);
    Ok(())
}

/// The keys of `build` and `test` with and without an untracked file named `name` (bytes), which
/// no task selects: they must be the same report.
#[cfg(unix)]
fn an_unselected_name_changes_nothing(name: &[u8]) -> Test {
    use std::os::unix::ffi::OsStrExt;
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = basic_report(&repo, &[])?;
    for task in BASIC_TASKS {
        assert_eq!(key_of(&before, task)?.len(), 64);
    }
    fs::write(repo.dir().join(std::ffi::OsStr::from_bytes(name)), "x\n")?;
    let after = basic_report(&repo, &[])?;
    assert_eq!(before, after, "{}", String::from_utf8_lossy(name));
    git(repo.dir(), &["add", "-A"])?;
    assert_eq!(before, basic_report(&repo, &[])?);
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_unselected_name_that_is_not_utf_8_next_to_a_manifest_changes_nothing() -> Test {
    an_unselected_name_changes_nothing(b"app/package.json\xff")
}

#[cfg(unix)]
#[test]
fn an_unselected_name_that_is_not_utf_8_next_to_a_selected_file_changes_nothing() -> Test {
    // Sorted right after `app/src/util.ts`, which `app#build` selects; no entry selects it.
    an_unselected_name_changes_nothing(b"app/srd\xff")
}

#[cfg(unix)]
#[test]
fn an_unselected_name_that_is_not_utf_8_next_to_a_literal_input_changes_nothing() -> Test {
    // Sorted right after `shared/config.json`, a literal input of every `build`.
    an_unselected_name_changes_nothing(b"shared/config.json\xff")
}

const BUILD_INPUTS: &str = "inputs = [\"src/**\", \"/shared/config.json\", \"!src/**/*.test.ts\"]";
const TEST_INPUTS: &str = "inputs = [\"src/**\", \"scripts/*.sh\", \"missing/**/*.rs\"]";

/// `build` and `test` of every project read `inputs`: `app#build` is then the task to look at.
fn set_inputs(repo: &Repo, inputs: &[&str]) -> Test {
    let line = inputs_of_app_test(inputs);
    repo.replace("codebase.toml", BUILD_INPUTS, &line)?;
    repo.replace("codebase.toml", TEST_INPUTS, &line)
}

fn inputs_of_app_test(inputs: &[&str]) -> String {
    let quoted: Vec<String> = inputs.iter().map(|i| format!("\"{i}\"")).collect();
    format!("inputs = [{}]", quoted.join(", "))
}

#[test]
fn a_wildcard_above_a_submodule_gives_no_key_in_both_commits() -> Test {
    need_git!();
    for glob in [
        "src/**/*.ts",
        "**/*.ts",
        "src/**/f.txt",
        "**/f.txt",
        "src/s?/f.txt",
        "src/*/*.txt",
    ] {
        let repo = Repo::new("repo-basic")?;
        let source = submodule_source("sm-source-e")?;
        add_submodule(&repo, &source, "app/src/sm")?;
        set_inputs(&repo, &[glob])?;
        for round in 0..2 {
            let report = repo.report(&["app#build"], &[])?;
            let reason = no_key(&report, "app#build")?;
            assert_eq!(reason["code"], "CBK-0601", "{glob}: {reason}");
            let text = reason["reason"].as_str().unwrap_or_default();
            assert!(
                text.contains("submodule") && text.contains("app/src/sm"),
                "{glob}: {reason}"
            );
            if round == 0 {
                move_submodule(&repo, "app/src/sm", "two\n")?;
            }
        }
    }
    Ok(())
}

/// `app#build` with a submodule at `app/src/sm` and `inputs`: `Some(true)` when it has no key in
/// both commits, `Some(false)` when it has the same key in both, `None` otherwise.
fn submodule_outcome(inputs: &[&str]) -> Result<Option<bool>, Box<dyn Error>> {
    let repo = Repo::new("repo-basic")?;
    let source = submodule_source("sm-source-g")?;
    add_submodule(&repo, &source, "app/src/sm")?;
    set_inputs(&repo, inputs)?;
    let mut outcomes = Vec::new();
    for round in 0..2 {
        let report = repo.report(&["app#build"], &[])?;
        let entry = task(&report, "app#build")?;
        outcomes.push(if entry.get("key").is_none() {
            let reason = &entry["no_key"];
            assert_eq!(reason["code"], "CBK-0601", "{inputs:?}: {reason}");
            None
        } else {
            Some(key_of(&report, "app#build")?)
        });
        if round == 0 {
            move_submodule(&repo, "app/src/sm", "two\n")?;
        }
    }
    Ok(match outcomes.as_slice() {
        [None, None] => Some(true),
        [Some(a), Some(b)] if a == b => Some(false),
        _ => None,
    })
}

#[test]
fn an_exclusion_that_may_leave_something_under_the_submodule_does_not_skip_it() -> Test {
    need_git!();
    for exclusion in [
        "!src/sm/x*",
        "!src/sm/?",
        "!**/x",
        "!src/**/x",
        "!src/*/x",
        "!src/sm/*.js",
        "!**/f.ts",
    ] {
        assert_eq!(
            submodule_outcome(&["src/**/*.ts", exclusion])?,
            Some(true),
            "{exclusion}"
        );
    }
    assert_eq!(submodule_outcome(&["**/*.ts", "!**/x"])?, Some(true));
    Ok(())
}

#[test]
fn an_exclusion_of_everything_under_the_submodule_skips_it() -> Test {
    need_git!();
    for exclusion in [
        "!src/sm",
        "!src/sm/",
        "!./src/sm",
        "!/app/src/sm",
        "!/app/src/sm/**",
        "!src/sm/**",
        "!src/sm/**/*",
        "!src/s*",
        "!src/s?",
        "!**/sm",
        "!src/**",
    ] {
        assert_eq!(
            submodule_outcome(&["src/**/*.ts", exclusion])?,
            Some(false),
            "{exclusion}"
        );
    }
    Ok(())
}

#[test]
fn an_input_that_cannot_reach_the_submodule_keeps_its_key() -> Test {
    need_git!();
    let cases: [(&str, &[&str]); 4] = [
        // A submodule selected by nothing.
        ("app/docs/sm", &["src/**"]),
        ("app/docs/sm", &["src/**/*.ts"]),
        // A literal file next to the submodule.
        ("app/src/sm", &["src/util.ts"]),
        // The submodule is excluded.
        ("app/src/sm", &["src/**/*.ts", "!src/sm"]),
    ];
    for (place, inputs) in cases {
        let repo = Repo::new("repo-basic")?;
        let source = submodule_source("sm-source-f")?;
        add_submodule(&repo, &source, place)?;
        set_inputs(&repo, inputs)?;
        let first = key_of(&repo.report(&["app#build"], &[])?, "app#build")?;
        move_submodule(&repo, place, "two\n")?;
        let second = key_of(&repo.report(&["app#build"], &[])?, "app#build")?;
        assert_eq!(first, second, "{place} {inputs:?}");
        assert_eq!(first.len(), 64);
    }
    Ok(())
}

#[test]
fn an_input_that_reaches_only_inside_a_submodule_gives_no_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let source = submodule_source("sm-source-d")?;
    add_submodule(&repo, &source, "app/src/sm")?;
    // `src/sm/**` and `src/sm/lib.txt` pass through the gitlink path: the files are in the
    // submodule, which schema 1 does not read.
    repo.replace(
        "codebase.toml",
        "inputs = [\"src/**\", \"scripts/*.sh\", \"missing/**/*.rs\"]",
        "inputs = [\"src/sm/**\", \"src/sm/lib.txt\"]",
    )?;
    let report = repo.report(&["app#test"], &[])?;
    let reason = no_key(&report, "app#test")?;
    assert_eq!(reason["code"], "CBK-0601", "{reason}");
    assert!(
        reason["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("submodule"),
        "{reason}"
    );
    assert!(
        reason["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("app/src/sm"),
        "{reason}"
    );
    Ok(())
}

/// A repository with one commit, to be a submodule.
fn submodule_source(label: &str) -> Result<Scratch, Box<dyn Error>> {
    let source = Scratch::new(label)?;
    fs::write(source.0.join("lib.txt"), "one\n")?;
    git(&source.0, &["init", "-q"])?;
    git(&source.0, &["add", "-A"])?;
    git(&source.0, &["commit", "-q", "-m", "one"])?;
    Ok(source)
}

/// Adds the submodule at `path` and commits; then moves its checkout to a new commit.
fn add_submodule(repo: &Repo, source: &Scratch, path: &str) -> Test {
    git(
        repo.dir(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.0.to_str().ok_or("path")?,
            path,
        ],
    )?;
    git(repo.dir(), &["commit", "-q", "-m", "submodule"])?;
    Ok(())
}

fn move_submodule(repo: &Repo, path: &str, text: &str) -> Test {
    let inside = repo.dir().join(path);
    fs::write(inside.join("lib.txt"), text)?;
    git(&inside, &["commit", "-q", "-am", text])?;
    Ok(())
}

#[test]
fn a_submodule_under_a_selected_glob_gives_no_key_and_moving_it_changes_nothing_else() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let source = submodule_source("sm-source-a")?;
    add_submodule(&repo, &source, "app/src/sm")?;
    for round in 0..2 {
        let report = repo.report(&["app#build", "other#build"], &[])?;
        let reason = no_key(&report, "app#build")?;
        assert_eq!(reason["code"], "CBK-0601", "{reason}");
        assert!(
            reason["reason"]
                .as_str()
                .unwrap_or_default()
                .contains("submodule"),
            "{reason}"
        );
        assert!(
            reason["reason"]
                .as_str()
                .unwrap_or_default()
                .contains("app/src/sm"),
            "{reason}"
        );
        assert_eq!(key_of(&report, "other#build")?.len(), 64);
        if round == 0 {
            move_submodule(&repo, "app/src/sm", "two\n")?;
        }
    }
    Ok(())
}

#[test]
fn a_submodule_outside_every_selected_path_leaves_the_key_unchanged() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let source = submodule_source("sm-source-b")?;
    // `app/docs` is selected by no input of `app`, and no project depends on `app`.
    add_submodule(&repo, &source, "app/docs/sm")?;
    let before = repo.report(&["app#build", "app#test"], &[])?;
    assert_eq!(key_of(&before, "app#build")?.len(), 64);
    move_submodule(&repo, "app/docs/sm", "two\n")?;
    let after = repo.report(&["app#build", "app#test"], &[])?;
    assert_eq!(before, after);
    Ok(())
}

#[test]
fn a_submodule_in_a_dependency_project_gives_no_key_to_the_projects_that_depend_on_it() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let source = submodule_source("sm-source-c")?;
    add_submodule(&repo, &source, "core/vendor/sm")?;
    let report = repo.report(&["build"], &[])?;
    assert_eq!(no_key(&report, "app#build")?["code"], "CBK-0603");
    {
        let id = "lib#build";
        let reason = no_key(&report, id)?;
        assert_eq!(reason["code"], "CBK-0601", "{id}: {reason}");
        assert!(
            reason["reason"]
                .as_str()
                .unwrap_or_default()
                .contains("submodule"),
            "{reason}"
        );
    }
    assert_eq!(key_of(&report, "core#build")?.len(), 64);
    assert_eq!(key_of(&report, "other#build")?.len(), 64);
    Ok(())
}

#[test]
fn a_selected_file_that_cannot_be_read_has_no_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-keyless")?;
    // A tracked file that is a directory on the disk cannot be read on any system.
    fs::remove_file(repo.dir().join("a/src/b.ts"))?;
    fs::create_dir_all(repo.dir().join("a/src/b.ts"))?;
    fs::write(repo.dir().join("a/src/b.ts/inner.ts"), "x\n")?;
    let report = repo.report(&["fine"], &[])?;
    let reason = no_key(&report, "a#fine")?;
    assert_eq!(reason["code"], "CBK-0601");
    assert_eq!(reason["kind"], "unreadable");
    assert!(
        reason["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("a/src/b.ts")
    );
    Ok(())
}

#[test]
fn a_tracked_file_that_is_gone_from_the_disk_is_not_an_input_and_does_not_stop_the_key() -> Test {
    need_git!();
    let repo = Repo::new("repo-keyless")?;
    let before = repo.report(&["fine"], &[])?;
    fs::remove_file(repo.dir().join("a/src/b.ts"))?;
    let after = repo.report(&["fine"], &[])?;
    assert_ne!(key_of(&before, "a#fine")?, key_of(&after, "a#fine")?);
    assert_eq!(
        task(&after, "a#fine")?["inputs"].as_array().map(Vec::len),
        Some(1)
    );
    Ok(())
}

#[test]
fn a_glob_that_matches_no_file_is_warned_with_cbk_0602() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let report = basic_report(&repo, &[])?;
    let warnings = |id: &str| -> Result<Vec<String>, Box<dyn Error>> {
        Ok(task(&report, id)?["warnings"]
            .as_array()
            .map(|w| {
                w.iter()
                    .map(|w| {
                        assert_eq!(w["code"], "CBK-0602");
                        w["message"].as_str().unwrap_or_default().to_owned()
                    })
                    .collect()
            })
            .unwrap_or_default())
    };
    // `scripts/*.sh` matches in `app` only; `missing/**/*.rs` matches nowhere.
    assert_eq!(
        warnings("app#test")?,
        ["input \"missing/**/*.rs\" of app#test matched no file"]
    );
    assert_eq!(
        warnings("lib#test")?,
        [
            "input \"scripts/*.sh\" of lib#test matched no file",
            "input \"missing/**/*.rs\" of lib#test matched no file",
        ]
    );
    assert!(warnings("app#build")?.is_empty());
    // The task still has its key, and the exit code is 0 (the warning is on the report).
    assert_eq!(key_of(&report, "lib#test")?.len(), 64);
    let text = repo.explain(
        &["explain", "hash", "lib#test", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&text), 0, "{}", err(&text));
    assert!(
        out(&text)
            .contains("warning CBK-0602: input \"missing/**/*.rs\" of lib#test matched no file"),
        "{}",
        out(&text)
    );
    Ok(())
}

// ------------------------------------------------------------ the command

#[test]
fn the_text_names_every_component_with_its_digest_and_what_is_left_out() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let output = repo.explain(
        &["explain", "hash", "app#test", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    let report = repo.report(&["app#test"], &[])?;
    assert!(
        text.contains(&format!("key {}", key_of(&report, "app#test")?)),
        "{text}"
    );
    for name in [
        "platform",
        "task",
        "command",
        "cwd",
        "toolchain",
        "env_hashed",
        "env_pass_names",
        "env_files",
        "inputs",
        "input_symlinks",
        "dep_keys",
        "dep_projects",
        "manifests",
        "lockfiles",
        "global",
        "outputs_decl",
        "options",
    ] {
        let digest = component(&report, "app#test", name)?;
        assert!(
            text.lines()
                .any(|l| l.trim_start().starts_with(name)
                    && l.ends_with(&format!("sha256:{digest}"))),
            "{name} is not on a line of its own with its digest:\n{text}"
        );
    }
    assert!(text.contains("inputs"), "{text}");
    assert!(text.contains("app/src/main.ts"), "{text}");
    assert!(text.contains("not in the key"), "{text}");
    for left in [
        "timeout",
        "retries",
        "resources",
        "reports",
        "absolute path",
    ] {
        assert!(
            text.contains(left),
            "{left} is not said to be left out:\n{text}"
        );
    }
    assert!(err(&output).is_empty(), "{}", err(&output));
    Ok(())
}

#[test]
fn the_command_writes_nothing() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let before = support::tree(repo.dir())?;
    let output = repo.explain(
        &["explain", "hash", "build", "test", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(support::tree(repo.dir())?, before);
    let status = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(repo.dir())
        .output()?;
    assert!(
        status.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&status.stdout)
    );
    Ok(())
}

#[test]
fn a_task_that_does_not_exist_is_a_plan_error_and_a_missing_target_a_usage_error() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let nothing = repo.explain(&["explain", "hash", "nothing"], &[], &[])?;
    let plan = run_in(repo.dir(), &["plan", "nothing"], &[], &[])?;
    assert_eq!(code(&nothing), code(&plan));
    assert_eq!(code(&nothing), 1, "{}", err(&nothing));
    assert!(err(&nothing).contains("CBK-"), "{}", err(&nothing));
    let usage = repo.explain(&["explain", "hash"], &[], &[])?;
    assert_eq!(code(&usage), 2, "{}", err(&usage));
    let platform = repo.explain(
        &["explain", "hash", "build", "--platform", "plan9"],
        &[],
        &[],
    )?;
    assert_eq!(code(&platform), 2, "{}", err(&platform));
    Ok(())
}

#[test]
fn an_invalid_contract_exits_2_and_a_directory_that_is_no_repository_exits_as_plan_does() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    repo.write("codebase.toml", "schema = 1\n[tasks.build\n")?;
    let output = repo.explain(&["explain", "hash", "build"], &[], &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    let bare = Scratch::new("bare")?;
    fs::write(
        bare.0.join("codebase.toml"),
        "schema = 1\n\n[tasks.build]\nrun = \"build\"\ninputs = [\"src/**\"]\n",
    )?;
    let explain = run_in(&bare.0, &["explain", "hash", "build"], &[], &[])?;
    let plan = run_in(&bare.0, &["plan", "build"], &[], &[])?;
    assert_eq!(
        code(&explain),
        code(&plan),
        "{} / {}",
        err(&explain),
        err(&plan)
    );
    Ok(())
}

#[test]
fn affected_keeps_the_keys_of_the_tasks_the_change_reaches() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    let full = basic_report(&repo, &[])?;
    repo.write("other/src/index.ts", "export const other = 2;\n")?;
    let output = repo.explain(
        &[
            "explain",
            "hash",
            "build",
            "test",
            "--platform",
            PLATFORM,
            "--format",
            "json",
            "--affected",
            "--base",
            "HEAD",
        ],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let report: Value = serde_json::from_str(&out(&output))?;
    let ids: Vec<&str> = report["tasks"]
        .as_array()
        .ok_or("no tasks")?
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    assert_eq!(ids, ["other#build", "other#test"]);
    // The keys are those of the files as they are now.
    assert_ne!(
        key_of(&full, "other#build")?,
        key_of(&report, "other#build")?
    );
    Ok(())
}

#[test]
fn a_task_whose_needs_generate_its_inputs_is_keyed_on_the_files_present() -> Test {
    need_git!();
    let repo = Repo::new("repo-basic")?;
    // `dist/` is an output of `build` and nobody's input here; a generated file that is
    // there is a file of the working tree like any other, one that is not is not read.
    let before = basic_report(&repo, &[])?;
    repo.write("app/src/generated.ts", "export const g = 1;\n")?;
    let after = basic_report(&repo, &[])?;
    assert_ne!(key_of(&before, "app#build")?, key_of(&after, "app#build")?);
    let output = repo.explain(
        &["explain", "hash", "app#build", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert!(out(&output).contains("files present"), "{}", out(&output));
    Ok(())
}

// ------------------------------------------------------------ J4: the same keys on three systems

const FIXTURES: [(&str, &[&str]); 4] = [
    ("repo-basic", &["build", "test"]),
    (
        "repo-keyless",
        &[
            "fine",
            "empty",
            "caret",
            "file-set",
            "braces",
            "brackets",
            "dotdot",
            "bad-exclusion",
            "dependent",
            "bad-command",
        ],
    ),
    ("repo-env", &["words", "script"]),
    ("repo-matrix", &["check"]),
];

/// The variables the expected files were made with: the same on every system, none of them set
/// by CI.
const J4_ENV: [(&str, &str); 2] = [("BUILD_MODE", "release"), ("NODE_ENV", "production")];

fn expect_path(fixture: &str) -> PathBuf {
    repo_root()
        .join("tests/expect/cache")
        .join(format!("{fixture}.json"))
}

#[test]
fn the_json_of_every_fixture_equals_its_expected_file_byte_for_byte() -> Test {
    need_git!();
    for (fixture, targets) in FIXTURES {
        let repo = Repo::new(fixture)?;
        let mut args = vec!["explain", "hash"];
        args.extend_from_slice(targets);
        args.extend_from_slice(&["--platform", PLATFORM, "--format", "json"]);
        let output = repo.explain(&args, &J4_ENV, &[])?;
        assert_eq!(code(&output), 0, "{fixture}: {}", err(&output));
        let expected = fs::read_to_string(expect_path(fixture))
            .map_err(|e| format!("{}: {e}", expect_path(fixture).display()))?;
        assert_eq!(
            out(&output),
            expected,
            "{fixture}: the keys differ from tests/expect/cache/{fixture}.json; if the \
             encoding changed it needs `key_schema = 2` and a new decision, if a component \
             changed it is a reviewed diff of that file"
        );
        assert!(repo.fixture == fixture);
    }
    Ok(())
}

fn schema() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema/codebase-key-1.json"),
    )?)?)
}

#[test]
fn the_json_validates_against_the_generated_schema_and_the_committed_one_is_current() -> Test {
    need_git!();
    let validator = jsonschema::validator_for(&schema()?)?;
    for (fixture, targets) in FIXTURES {
        let repo = Repo::new(fixture)?;
        let mut args = vec!["explain", "hash"];
        args.extend_from_slice(targets);
        args.extend_from_slice(&["--platform", PLATFORM, "--format", "json"]);
        let output = repo.explain(&args, &J4_ENV, &[])?;
        let report: Value = serde_json::from_str(&out(&output))?;
        assert!(validator.is_valid(&report), "{fixture}: {report}");
        assert_eq!(report["schema"], "codebase-key/1");
        assert_eq!(report["key_schema"], 1);
    }
    let committed = fs::read_to_string(repo_root().join("schema/codebase-key-1.json"))?;
    assert_eq!(
        committed,
        codebase_cache::key::report::json_schema(),
        "schema/codebase-key-1.json is out of date: regenerate it with \
         `cargo run -p codebase-cache --example generate-key-schema > schema/codebase-key-1.json`"
    );
    // A report that breaks the schema is refused by it.
    assert!(!validator.is_valid(&serde_json::json!({"schema": "codebase-key/2"})));
    Ok(())
}

#[test]
fn the_codes_follow_cbk_0599_and_are_described_once_in_docs_cache() -> Test {
    use codebase_cache::key::report::codes;
    let number = |code: &str| -> usize {
        code.strip_prefix("CBK-")
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_default()
    };
    for (index, code) in codes::ALL.iter().enumerate() {
        assert_eq!(number(code), 600 + index, "{code}");
    }
    assert_eq!(codes::GLOB_MATCHED_NOTHING, "CBK-0602");
    let docs = fs::read_to_string(repo_root().join("docs/cache.md"))?;
    // The codes of the keys only: the codes of the store (CBK-0605 on) are `codebase-cache`'s
    // `store::codes`, checked by its own test.
    let lines: Vec<&str> = docs
        .lines()
        .filter(|l| {
            l.strip_prefix("- CBK-")
                .and_then(|rest| rest.get(..4))
                .and_then(|digits| digits.parse::<usize>().ok())
                .is_some_and(|n| n < 605)
        })
        .collect();
    assert_eq!(lines.len(), codes::ALL.len(), "{lines:#?}");
    for code in codes::ALL {
        let count = lines
            .iter()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            count, 1,
            "{code} is described {count} times in docs/cache.md"
        );
    }
    Ok(())
}

#[test]
fn the_documents_say_what_the_key_holds_and_leaves_out() -> Test {
    let cache = fs::read_to_string(repo_root().join("docs/cache.md"))?;
    for needed in [
        "key_schema",
        "codebase explain hash",
        "dep_projects",
        "value not hashed",
        "hashed = [\"LANG\"]",
        "codebase-key/1",
        "experimental",
    ] {
        assert!(
            cache.contains(needed),
            "docs/cache.md does not say {needed}"
        );
    }
    let cli = fs::read_to_string(repo_root().join("docs/cli.md"))?;
    assert!(
        cli.contains("explain hash"),
        "docs/cli.md does not name `explain hash`"
    );
    // The document says what it does not do yet, and `codebase run` is unchanged.
    assert!(
        cache.contains("codebase run"),
        "docs/cache.md does not say what `run` does"
    );
    Ok(())
}

/// Every file of the fixtures is plain LF text: a CRLF would make a key differ on Windows.
#[test]
fn the_fixtures_are_lf_text() -> Test {
    fn walk(dir: &Path, bad: &mut Vec<PathBuf>) -> Test {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(&path, bad)?;
            } else if fs::read(&path)?.contains(&b'\r') {
                bad.push(path);
            }
        }
        Ok(())
    }
    let mut bad = Vec::new();
    walk(&repo_root().join("tests/fixtures/cache"), &mut bad)?;
    walk(&repo_root().join("tests/expect/cache"), &mut bad).ok();
    assert!(bad.is_empty(), "CR in {bad:?}");
    Ok(())
}

/// Writes `tests/expect/cache/repo-*.json`: `cargo test -p codebase --test explain_hash
/// write_the_expected_files -- --ignored`. The diff is reviewed; the comparison above never
/// writes.
#[test]
#[ignore = "writes tests/expect/cache; run by hand"]
fn write_the_expected_files() -> Test {
    need_git!();
    for (fixture, targets) in FIXTURES {
        let repo = Repo::new(fixture)?;
        let mut args = vec!["explain", "hash"];
        args.extend_from_slice(targets);
        args.extend_from_slice(&["--platform", PLATFORM, "--format", "json"]);
        let output = repo.explain(&args, &J4_ENV, &[])?;
        assert_eq!(code(&output), 0, "{fixture}: {}", err(&output));
        fs::create_dir_all(expect_path(fixture).parent().ok_or("no parent")?)?;
        fs::write(expect_path(fixture), out(&output))?;
    }
    Ok(())
}
