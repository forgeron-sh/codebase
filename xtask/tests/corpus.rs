//! Milestone J2 acceptance check (MIS-0057): the corpus harness finds what it must.
//!
//! The three fixtures of `tests/fixtures/corpus/` are made into git repositories here (one
//! commit per directory of `commits/`), given a `corpus.toml` with their commit ids, and
//! replayed with `cargo xtask corpus`: the planted undeclared read is a false hit (exit 1), the
//! too-narrow inputs a missed affected (exit 1), the honest fixture a clean report (exit 0) with
//! its declared non-reproducible file excluded and named; every report validates against the
//! committed schema. The tasks are `sh` scripts.
//!
//! MIS-0058 J2: a fixture whose only output is declared non-reproducible is `blind` at every
//! commit and the week does not count; a fixture whose output is reproducible at the first commit
//! and not at the last is `non_reproducible_late` and the week does not count; both exit 0, and
//! a report without the fields MIS-0058 added still validates (the change is compatible).
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).to_path_buf()
}

struct Scratch {
    dir: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).ok();
    }
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "corpus test")
        .env("GIT_AUTHOR_EMAIL", "corpus@example.invalid")
        .env("GIT_COMMITTER_NAME", "corpus test")
        .env("GIT_COMMITTER_EMAIL", "corpus@example.invalid")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// The fixture `name` as a git repository and a corpus of one repository that pins it.
/// Returns the scratch directory and the commit ids, oldest first.
fn corpus_of(name: &str) -> Result<(Scratch, Vec<String>)> {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("xtask-corpus-{name}-{}-{n}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    let scratch = Scratch { dir };
    let fixture = root().join("tests/fixtures/corpus").join(name);
    let repo = scratch.dir.join("upstream");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "--quiet", "--initial-branch=main"])?;
    let mut commits: Vec<PathBuf> = fs::read_dir(fixture.join("commits"))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<std::io::Result<_>>()?;
    commits.sort();
    let mut ids = Vec::new();
    for commit in commits {
        for entry in fs::read_dir(&repo)? {
            let entry = entry?;
            if entry.file_name() != ".git" {
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(entry.path())?;
                } else {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        copy_tree(&commit, &repo)?;
        git(&repo, &["add", "-A"])?;
        git(
            &repo,
            &["commit", "--quiet", "--allow-empty", "-m", "fixture"],
        )?;
        ids.push(git(&repo, &["rev-parse", "HEAD"])?);
    }
    let entry = scratch.dir.join("corpus").join(name);
    copy_tree(&fixture.join("overlay"), &entry.join("overlay"))?;
    let mut manifest = fs::read_to_string(fixture.join("corpus.toml"))?;
    let (start, rest) = ids.split_first().ok_or("the fixture has no commit")?;
    manifest.push_str(&format!(
        "url = {:?}\nstart = {start:?}\nreplay = {}\ncommits = {rest:?}\n",
        repo.to_string_lossy(),
        rest.len()
    ));
    fs::write(entry.join("corpus.toml"), manifest)?;
    Ok((scratch, ids))
}

/// Runs `cargo xtask corpus` on the scratch corpus; returns the exit code, the report and the
/// text it printed.
fn replay(scratch: &Scratch) -> Result<(i32, Value, String)> {
    let report = scratch.dir.join("report.json");
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("corpus")
        .arg("--corpus")
        .arg(scratch.dir.join("corpus"))
        .arg("--work")
        .arg(scratch.dir.join("work"))
        .arg("--report")
        .arg(&report)
        .output()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_str(
        &fs::read_to_string(&report).map_err(|e| format!("no report ({e}):\n{text}"))?,
    )?;
    validate(&value)?;
    Ok((output.status.code().unwrap_or(-1), value, text))
}

fn committed_schema() -> Result<Value> {
    Ok(serde_json::from_str(&fs::read_to_string(
        root().join("tests/corpus/codebase-corpus-1.json"),
    )?)?)
}

fn validate(report: &Value) -> Result<()> {
    let schema = committed_schema()?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(report)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect();
    assert!(
        errors.is_empty(),
        "the report does not validate: {errors:#?}"
    );
    assert_eq!(report["schema"], "codebase-corpus/1");
    Ok(())
}

fn findings<'a>(report: &'a Value, kind: &str) -> Vec<&'a Value> {
    report["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["kind"] == kind)
        .collect()
}

#[test]
fn an_undeclared_read_is_a_false_hit() -> Result<()> {
    let (scratch, ids) = corpus_of("undeclared")?;
    let (code, report, text) = replay(&scratch)?;
    assert_eq!(code, 1, "{text}");
    let hits = findings(&report, "false_hit");
    assert_eq!(hits.len(), 1, "{text}");
    let hit = hits[0];
    assert_eq!(report["soak"]["counts"], false, "{text}");
    assert!(text.contains("week not counted"), "{text}");
    assert_eq!(hit["repository"], "undeclared");
    assert_eq!(hit["commit"], ids[1].as_str());
    assert_eq!(hit["task"], ".#build");
    assert_eq!(hit["path"], "dist/out.txt");
    let key = hit["key"].as_str().unwrap();
    assert!(
        key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "{key}"
    );
    assert!(text.contains("FALSE HIT: undeclared"), "{text}");
    assert!(text.contains("dist/out.txt"), "{text}");
    assert_eq!(report["totals"]["false_hits"], 1);
    Ok(())
}

#[test]
fn too_narrow_inputs_are_a_missed_affected() -> Result<()> {
    let (scratch, ids) = corpus_of("narrow")?;
    let (code, report, text) = replay(&scratch)?;
    assert_eq!(code, 1, "{text}");
    assert!(findings(&report, "false_hit").is_empty(), "{text}");
    let missed = findings(&report, "missed_affected");
    assert_eq!(missed.len(), 1, "{text}");
    assert_eq!(missed[0]["repository"], "narrow");
    assert_eq!(missed[0]["commit"], ids[1].as_str());
    assert_eq!(missed[0]["task"], ".#bundle");
    assert_eq!(missed[0]["path"], "dist/bundle.txt");
    assert!(text.contains("MISSED AFFECTED: narrow"), "{text}");
    Ok(())
}

#[test]
fn the_honest_fixture_gives_a_clean_report() -> Result<()> {
    let (scratch, ids) = corpus_of("honest")?;
    let (code, report, text) = replay(&scratch)?;
    assert_eq!(code, 0, "{text}");
    assert!(report["findings"].as_array().unwrap().is_empty(), "{text}");
    let repository = &report["repositories"][0];
    assert!(repository.get("error").is_none(), "{text}");
    let commits = repository["commits"].as_array().unwrap();
    assert_eq!(commits.len(), ids.len());
    // The last commit changed only the README: both tasks are hits.
    assert_eq!(commits[2]["hits"], 2, "{text}");
    assert!(repository["hit_rate"].as_f64().unwrap() > 0.0);
    // The first commit compared nothing with a previous one; the second changed build's output
    // and --affected reported it.
    assert!(commits[0].get("affected").is_none());
    assert_eq!(commits[1]["changed"], 1, "{text}");
    // The declared non-reproducible file is excluded, and named.
    let named = repository["non_reproducible"].as_array().unwrap();
    assert!(
        named.iter().any(|n| n["task"] == ".#build"
            && n["path"] == "dist/stamp.txt"
            && n["source"] == "declared"),
        "{named:?}"
    );
    assert!(
        text.contains("not reproducible (declared): .#build dist/stamp.txt"),
        "{text}"
    );
    // MIS-0058: every commit says what it left out, none is blind, and the week counts.
    for commit in commits {
        assert_eq!(commit["result"], "clean", "{text}");
        assert!(
            commit["excluded"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["task"] == ".#build"
                    && e["path"] == "dist/stamp.txt"
                    && e["source"] == "declared"),
            "{commit}"
        );
        assert!(commit["blind"].as_array().unwrap().is_empty(), "{commit}");
    }
    assert_eq!(report["soak"]["counts"], true, "{text}");
    assert!(text.contains("soak: week counted"), "{text}");
    assert!(!text.contains("week not counted"), "{text}");
    Ok(())
}

#[test]
fn a_task_whose_only_output_is_declared_non_reproducible_is_blind_and_the_week_does_not_count()
-> Result<()> {
    let (scratch, ids) = corpus_of("blind")?;
    let (code, report, text) = replay(&scratch)?;
    assert_eq!(code, 0, "{text}");
    assert!(report["findings"].as_array().unwrap().is_empty(), "{text}");
    let repository = &report["repositories"][0];
    assert!(repository.get("error").is_none(), "{text}");
    let commits = repository["commits"].as_array().unwrap();
    assert_eq!(commits.len(), ids.len());
    // The last commit changes only the README: the build is a hit, and nothing of it is
    // compared.
    assert_eq!(commits[2]["hits"], 1, "{text}");
    for commit in commits {
        assert_eq!(commit["result"], "blind", "{commit}");
        assert_eq!(commit["blind"], serde_json::json!([".#build"]), "{commit}");
        assert_eq!(
            commit["excluded"],
            serde_json::json!([{"task": ".#build", "path": "dist/out.txt", "source": "declared"}]),
            "{commit}"
        );
    }
    assert_eq!(report["totals"]["blind"], 3, "{text}");
    assert_eq!(report["soak"]["counts"], false, "{text}");
    let reasons = report["soak"]["reasons"].as_array().unwrap();
    assert!(
        reasons
            .iter()
            .any(|r| r.as_str().unwrap().contains("blind")
                && r.as_str().unwrap().contains(".#build")),
        "{reasons:?}"
    );
    assert!(text.contains("week not counted"), "{text}");
    assert!(text.contains("blind"), "{text}");
    Ok(())
}

#[test]
fn an_output_that_differs_at_the_last_commit_only_is_non_reproducible_late() -> Result<()> {
    let (scratch, ids) = corpus_of("late")?;
    let (code, report, text) = replay(&scratch)?;
    assert_eq!(code, 0, "{text}");
    assert!(report["findings"].as_array().unwrap().is_empty(), "{text}");
    let repository = &report["repositories"][0];
    assert!(repository.get("error").is_none(), "{text}");
    let commits = repository["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0]["result"], "clean", "{text}");
    assert_eq!(commits[1]["result"], "non_reproducible_late", "{text}");
    // The first commit measured nothing: the two runs there agree.
    let named = repository["non_reproducible"].as_array().unwrap();
    assert!(
        !named.iter().any(|n| n["source"] == "measured"),
        "{named:?}"
    );
    assert!(
        named.iter().any(|n| n["task"] == ".#build"
            && n["path"] == "dist/out.txt"
            && n["source"] == "late"
            && n["commit"] == ids[1].as_str()),
        "{named:?}"
    );
    assert_eq!(report["totals"]["non_reproducible_late"], 1, "{text}");
    assert_eq!(report["soak"]["counts"], false, "{text}");
    assert!(text.contains("non-reproducible-late"), "{text}");
    assert!(text.contains("week not counted"), "{text}");
    Ok(())
}

/// The fields MIS-0058 added are optional: a report written before it still validates.
#[test]
fn a_report_without_the_new_fields_still_validates() -> Result<()> {
    let (scratch, _) = corpus_of("honest")?;
    let (_, mut report, _) = replay(&scratch)?;
    let object = report.as_object_mut().ok_or("not an object")?;
    object.remove("soak");
    if let Some(totals) = object.get_mut("totals").and_then(Value::as_object_mut) {
        assert!(totals.remove("blind").is_some());
        assert!(totals.remove("non_reproducible_late").is_some());
    }
    for repository in report["repositories"].as_array_mut().into_iter().flatten() {
        for commit in repository["commits"].as_array_mut().into_iter().flatten() {
            let commit = commit.as_object_mut().ok_or("not an object")?;
            for field in ["result", "blind", "excluded"] {
                assert!(commit.remove(field).is_some(), "{field}");
            }
        }
    }
    validate(&report)
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["corpus", "--schema"])
        .output()?;
    assert!(output.status.success());
    let generated: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(
        generated,
        committed_schema()?,
        "tests/corpus/codebase-corpus-1.json is out of date: regenerate it with \
         `cargo xtask corpus --schema > tests/corpus/codebase-corpus-1.json`"
    );
    Ok(())
}

/// MIS-0058 C3: `--check-report`, what the report job runs on the report it was handed: a
/// report the harness wrote reads, with its text and the line of the soak; a report with a
/// field the schema does not know, of another schema, or that is not JSON is refused (exit 2).
#[test]
fn check_report_reads_a_report_and_refuses_one_the_schema_does_not_allow() -> Result<()> {
    let (scratch, _) = corpus_of("blind")?;
    let (_, report, _) = replay(&scratch)?;
    let check = |value: &str| -> Result<(i32, String)> {
        let file = scratch.dir.join("handed.json");
        fs::write(&file, value)?;
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["corpus", "--check-report"])
            .arg(&file)
            .output()?;
        Ok((
            output.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        ))
    };
    let (code, text) = check(&report.to_string())?;
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("soak: week not counted: blind: blind"),
        "{text}"
    );
    // A report written before MIS-0058 has no `soak`: it is worked out from the report.
    let mut old = report.clone();
    old.as_object_mut().ok_or("not an object")?.remove("soak");
    let (code, text) = check(&old.to_string())?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("soak: week not counted"), "{text}");
    // MIS-0063 J2 (NB-0112 N6): a `soak` that is not the one the report's records give is
    // refused, whether it says the week counts or only words the reasons otherwise.
    let mut forged = report.clone();
    assert_eq!(forged["soak"]["counts"], Value::from(false), "{forged}");
    forged["soak"]["counts"] = Value::from(true);
    forged["soak"]["reasons"] = Value::from(Vec::<String>::new());
    let (code, text) = check(&forged.to_string())?;
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("soak"), "{text}");
    let mut reworded = report.clone();
    reworded["soak"]["reasons"] = Value::from(vec!["something else".to_owned()]);
    assert_eq!(check(&reworded.to_string())?.0, 2);
    let mut extra = report.clone();
    extra["totals"]["planted"] = Value::from(1);
    assert_eq!(check(&extra.to_string())?.0, 2);
    let mut other = report.clone();
    other["schema"] = Value::from("codebase-corpus/9");
    assert_eq!(check(&other.to_string())?.0, 2);
    assert_eq!(check("not json")?.0, 2);
    Ok(())
}
