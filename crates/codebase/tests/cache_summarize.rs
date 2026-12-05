//! Milestone J1 of MIS-0056 (DEC-0060 4, DEC-0062 4, DEC-0063 4): `codebase run --cache
//! --summarize` says why each task missed.
//!
//! For a change of each kind of component of the key, the line of the task names that
//! component, and the path for a file, with the two digests abbreviated to four digits; the
//! lines equal `tests/expect/cache/summarize.txt` (digests masked). A first run says `no earlier
//! record`; a task that was not stored says why; a `hashed` value never appears in any output or
//! file of the store; `--summarize` without `--cache` is a usage error; the JSON holds the same
//! detail with or without `--summarize`; a `last/` entry or a preimage that cannot be read is
//! `no earlier record`, never an error.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`).

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

const CANARY_ONE: &str = "canary-secret-value-one";
const CANARY_TWO: &str = "canary-secret-value-two";

/// Two projects: `a` depends on `b`; `prep` makes `gen/p.txt` from `src/**` and `extra/**`,
/// `build` needs it and reads `src/**`.
struct Rig {
    repo: RunRepo,
    json: PathBuf,
}

impl Rig {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", &["a", "b"])?;
        let contract = format!(
            "schema = 1\n\n[env]\nhashed = [\"HASHV\"]\npass = [\"PASSV\"]\nfiles = [\"ci.env\"]\n\n\
             [tasks.prep]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\", \"extra/**\"]\noutputs = [\"gen/**\"]\n\n\
             [tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"out/**\"]\nneeds = [\"prep\"]\nnetwork = \"none\"\n\n\
             [tasks.flop]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\n\n\
             [tasks.fixed]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\ncache = false\n\n\
             [project.\"packages/a\"]\ndepends_on = [\"packages/b\"]\n",
            fx("put:gen/p.txt:p"),
            fx("put:out/a.txt:made"),
            fx("exit:1"),
            fx("out:fixed"),
        )
        .replace(run_fixture::FX, &repo.fixture.to_string_lossy());
        repo.write("codebase.toml", &contract)?;
        repo.write("ci.env", "FROM_CI=one\n")?;
        repo.write("package-lock.json", "{\n  \"lockfileVersion\": 3\n}\n")?;
        repo.write("codebase.lock", "version = 1\n")?;
        for project in ["a", "b"] {
            repo.write(&format!("packages/{project}/src/in.txt"), "1\n")?;
            repo.write(&format!("packages/{project}/src/other.txt"), "2\n")?;
            repo.write(&format!("packages/{project}/extra/e.txt"), "e\n")?;
        }
        repo.write(
            "packages/a/package.json",
            "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\",\n  \"dependencies\": { \"b\": \"workspace:*\" }\n}\n",
        )?;
        repo.write("packages/a/src/run.sh", "#!/bin/sh\n")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink("in.txt", repo.dir.join("packages/a/src/link"))?;
        let json = repo.root.join("run.json");
        Ok(Self { repo, json })
    }

    /// `codebase run <target> --jobs 1 --json <file> --cache <args>`.
    fn go(
        &self,
        target: &str,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<std::process::Output, Box<dyn Error>> {
        let json = self.json.to_string_lossy().into_owned();
        let mut all = vec!["run", target, "--jobs", "1", "--json", &json, "--cache"];
        all.extend_from_slice(args);
        self.repo.run(&all, env)
    }

    fn cache_of(&self, id: &str) -> Result<Value, Box<dyn Error>> {
        let document: Value = serde_json::from_str(&fs::read_to_string(&self.json)?)?;
        document
            .get("tasks")
            .and_then(Value::as_array)
            .and_then(|tasks| {
                tasks
                    .iter()
                    .find(|t| t.get("id").and_then(Value::as_str) == Some(id))
            })
            .and_then(|task| task.get("cache").cloned())
            .ok_or_else(|| format!("no cache of {id}").into())
    }
}

/// The line of `summarize` for `id`: everything after `cache  <id>  `.
fn line_of(text: &str, id: &str) -> Option<String> {
    let prefix = format!("cache  {id}  ");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(str::to_owned)
}

fn masked(text: &str) -> Result<String, Box<dyn Error>> {
    Ok(Regex::new(r"[0-9a-f]{4}…")?
        .replace_all(text, "<d>…")
        .into_owned())
}

fn golden() -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/expect/cache/summarize.txt"),
    )?
    .replace("\r\n", "\n");
    Ok(text
        .lines()
        .filter_map(|line| line.split_once(" | "))
        .map(|(name, line)| (name.to_owned(), line.to_owned()))
        .collect())
}

/// Every file under `dir`, read.
fn store_bytes(dir: &Path) -> Vec<u8> {
    let mut all = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                all.extend(store_bytes(&path));
            } else if let Ok(bytes) = fs::read(&path) {
                all.extend(bytes);
            }
        }
    }
    all
}

type Change = fn(&Rig) -> Test;

/// The cases: a name, the task whose line is checked, and what changes between the two runs
/// (`hashed-value` changes the value of `HASHV` of the second run). A component that `prep` reads
/// too is checked on `prep`: `build` would say that `prep` changed its key, which comes first.
fn cases() -> Vec<(&'static str, &'static str, Change)> {
    vec![
        ("input-bytes", "packages/a#build", |r| {
            r.repo.write("packages/a/src/in.txt", "changed\n")
        }),
        ("input-added", "packages/a#build", |r| {
            r.repo.write("packages/a/src/new.txt", "new\n")
        }),
        ("input-removed", "packages/a#build", |r| {
            Ok(fs::remove_file(
                r.repo.dir.join("packages/a/src/other.txt"),
            )?)
        }),
        ("input-executable-bit", "packages/a#build", |r| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let file = r.repo.dir.join("packages/a/src/run.sh");
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
            }
            Ok(())
        }),
        ("symlink-target", "packages/a#build", |r| {
            #[cfg(unix)]
            {
                let link = r.repo.dir.join("packages/a/src/link");
                fs::remove_file(&link)?;
                std::os::unix::fs::symlink("other.txt", link)?;
            }
            Ok(())
        }),
        ("hashed-value", "packages/a#build", |_| Ok(())),
        ("pass-name", "packages/a#build", |r| {
            let text = fs::read_to_string(r.repo.dir.join("codebase.toml"))?;
            r.repo.write(
                "codebase.toml",
                &text.replace("pass = [\"PASSV\"]", "pass = [\"PASSV\", \"PASSW\"]"),
            )
        }),
        ("env-file", "packages/a#build", |r| {
            r.repo.write("ci.env", "FROM_CI=two\n")
        }),
        ("manifest", "packages/a#prep", |r| {
            r.repo.write(
                "packages/a/package.json",
                "{\n  \"name\": \"a\",\n  \"version\": \"1.0.1\",\n  \"dependencies\": { \"b\": \"workspace:*\" }\n}\n",
            )
        }),
        ("dependency-project", "packages/a#prep", |r| {
            r.repo.write("packages/b/src/in.txt", "changed in b\n")
        }),
        ("lockfile", "packages/a#prep", |r| {
            r.repo.write(
                "package-lock.json",
                "{\n  \"lockfileVersion\": 3,\n  \"x\": 1\n}\n",
            )
        }),
        ("codebase-lock", "packages/a#prep", |r| {
            r.repo.write("codebase.lock", "version = 1\n\n# edited\n")
        }),
        ("needed-task", "packages/a#build", |r| {
            r.repo.write("packages/a/extra/e.txt", "changed extra\n")
        }),
        ("output-glob", "packages/a#build", |r| {
            let text = fs::read_to_string(r.repo.dir.join("codebase.toml"))?;
            r.repo.write(
                "codebase.toml",
                &text.replace(
                    "outputs = [\"out/**\"]",
                    "outputs = [\"out/**\", \"types/**\"]",
                ),
            )
        }),
        ("network", "packages/a#build", |r| {
            let text = fs::read_to_string(r.repo.dir.join("codebase.toml"))?;
            r.repo.write(
                "codebase.toml",
                &text.replace("network = \"none\"", "network = \"any\""),
            )
        }),
    ]
}

#[test]
fn a_change_of_each_kind_of_component_is_named_in_the_line_and_equals_its_golden() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let expected = golden()?;
    for (name, id, change) in cases() {
        if cfg!(not(unix)) && matches!(name, "input-executable-bit" | "symlink-target") {
            continue;
        }
        let rig = Rig::new(&format!("sum-{name}"))?;
        let first = rig.go("packages/a#build", &[], &[("HASHV", CANARY_ONE)])?;
        assert_eq!(code(&first), 0, "{name}: {}{}", out(&first), err(&first));
        assert_eq!(
            line_of(&out(&first), id).as_deref(),
            None,
            "{name}: no --summarize, no line"
        );
        change(&rig)?;
        let hashed = if name == "hashed-value" {
            CANARY_TWO
        } else {
            CANARY_ONE
        };
        let second = rig.go("packages/a#build", &["--summarize"], &[("HASHV", hashed)])?;
        assert_eq!(code(&second), 0, "{name}: {}{}", out(&second), err(&second));
        let line = line_of(&out(&second), id)
            .ok_or_else(|| format!("{name}: no line for {id} in\n{}", out(&second)))?;
        let want = expected
            .iter()
            .find(|(case, _)| case == name)
            .map(|(_, line)| line.as_str())
            .ok_or_else(|| format!("{name}: no golden"))?;
        assert_eq!(masked(&line)?, want, "{name}");
        // The JSON holds the same detail: `cache.miss` is the line without `miss: ` and
        // without what follows `; `.
        let miss = rig.cache_of(id)?["miss"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{name}: no cache.miss"))?;
        let detail = line.strip_prefix("miss: ").unwrap_or(&line);
        let detail = detail.split("; not stored").next().unwrap_or(detail);
        assert_eq!(miss, detail, "{name}");
        // A value of `hashed` is never printed, nor stored.
        for text in [out(&first), err(&first), out(&second), err(&second)] {
            assert!(!text.contains("canary-secret"), "{name}: {text}");
        }
        assert!(
            !String::from_utf8_lossy(&store_bytes(&rig.repo.home.join("cache")))
                .contains("canary-secret"),
            "{name}: a value of `hashed` is in the store"
        );
        assert!(
            !fs::read_to_string(&rig.json)?.contains("canary-secret"),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn a_first_run_says_no_earlier_record_and_a_hit_says_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("first")?;
    let first = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    for id in ["packages/a#prep", "packages/a#build"] {
        assert_eq!(
            line_of(&out(&first), id).as_deref(),
            Some("miss: no earlier record"),
            "{id}"
        );
        assert_eq!(rig.cache_of(id)?["miss"], "no earlier record");
    }
    let second = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert!(
        !out(&second).lines().any(|l| l.starts_with("cache  ")),
        "{}",
        out(&second)
    );
    assert!(rig.cache_of("packages/a#build")?.get("miss").is_none());
    Ok(())
}

#[test]
fn the_line_comes_after_the_summary_in_the_order_of_the_plan() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("order")?;
    let first = rig.go("packages/a#build", &["--summarize"], &[])?;
    let text = out(&first);
    let summary = text.find("2 tasks: 2 ok").ok_or("no summary")?;
    let prep = text.find("cache  packages/a#prep").ok_or("no prep line")?;
    let build = text
        .find("cache  packages/a#build")
        .ok_or("no build line")?;
    assert!(summary < prep && prep < build, "{text}");
    Ok(())
}

#[test]
fn a_task_that_was_not_stored_says_why_and_a_task_never_cached_says_so() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("notstored")?;
    let failed = rig.go("packages/a#flop", &["--summarize"], &[])?;
    assert_eq!(code(&failed), 1, "{}{}", out(&failed), err(&failed));
    assert_eq!(
        line_of(&out(&failed), "packages/a#flop").as_deref(),
        Some("miss: no earlier record; not stored: the task failed")
    );
    let json = rig.cache_of("packages/a#flop")?;
    assert_eq!(json["miss"], "no earlier record");
    assert_eq!(json["reason"], "the task failed");
    let fixed = rig.go("packages/a#fixed", &["--summarize"], &[])?;
    assert_eq!(code(&fixed), 0, "{}{}", out(&fixed), err(&fixed));
    assert_eq!(
        line_of(&out(&fixed), "packages/a#fixed").as_deref(),
        Some("not cached: the task says `cache = false`")
    );
    assert!(rig.cache_of("packages/a#fixed")?.get("miss").is_none());
    Ok(())
}

#[test]
fn summarize_without_the_cache_is_a_usage_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("usage")?;
    // MIS-0061: the cache is on by default; the machine turns it off here.
    fs::write(
        rig.repo.home.join("config.toml"),
        "[cache]\nenabled = false\n",
    )?;
    let plain = rig
        .repo
        .run(&["run", "packages/a#build", "--summarize"], &[])?;
    assert_eq!(code(&plain), 2, "{}{}", out(&plain), err(&plain));
    assert!(err(&plain).contains("--summarize"), "{}", err(&plain));
    let negated = rig.repo.run(
        &["run", "packages/a#build", "--no-cache", "--summarize"],
        &[],
    )?;
    assert_eq!(code(&negated), 2, "{}{}", out(&negated), err(&negated));
    assert!(!rig.repo.home.join("cache").exists());
    assert!(!rig.repo.dir.join("packages/a/out").exists(), "a task ran");
    Ok(())
}

#[test]
fn the_json_holds_the_miss_with_or_without_summarize() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("json")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    rig.repo.write("packages/a/src/in.txt", "changed\n")?;
    let second = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert!(!out(&second).lines().any(|l| l.starts_with("cache  ")));
    let miss = rig.cache_of("packages/a#build")?["miss"]
        .as_str()
        .map(str::to_owned)
        .ok_or("no miss")?;
    assert!(
        miss.starts_with("input packages/a/src/in.txt changed ("),
        "{miss}"
    );
    Ok(())
}

#[test]
fn a_last_entry_or_a_preimage_that_cannot_be_read_is_no_earlier_record() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Garbage in every `last/` entry, and a `last/` entry that names a key with no record.
    let rig = Rig::new("forged")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    let last = rig.repo.home.join("cache/last");
    for entry in fs::read_dir(&last)? {
        fs::write(entry?.path(), "not a key\n")?;
    }
    rig.repo.write("packages/a/src/in.txt", "changed\n")?;
    let garbage = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&garbage), 0, "{}{}", out(&garbage), err(&garbage));
    assert_eq!(
        line_of(&out(&garbage), "packages/a#build").as_deref(),
        Some("miss: no earlier record")
    );
    for entry in fs::read_dir(&last)? {
        fs::write(entry?.path(), format!("{}\n", "ab".repeat(32)))?;
    }
    rig.repo.write("packages/a/src/in.txt", "changed again\n")?;
    let unknown = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&unknown), 0, "{}{}", out(&unknown), err(&unknown));
    assert_eq!(
        line_of(&out(&unknown), "packages/a#build").as_deref(),
        Some("miss: no earlier record")
    );

    // A record whose preimage blob is gone (and which a hit would remove) is the same.
    let rig = Rig::new("nopre")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    let cas = rig.repo.home.join("cache/cas");
    let mut blobs = Vec::new();
    collect(&cas, &mut blobs);
    for blob in &blobs {
        // A bit of everything the store holds is corrupted: no record can be trusted.
        let mut permissions = fs::metadata(blob)?.permissions();
        #[expect(clippy::permissions_set_readonly_false, reason = "a test file")]
        permissions.set_readonly(false);
        fs::set_permissions(blob, permissions)?;
        fs::write(blob, b"x")?;
    }
    rig.repo.write("packages/a/src/in.txt", "changed\n")?;
    let broken = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&broken), 0, "{}{}", out(&broken), err(&broken));
    assert_eq!(
        line_of(&out(&broken), "packages/a#build").as_deref(),
        Some("miss: no earlier record")
    );
    Ok(())
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}
