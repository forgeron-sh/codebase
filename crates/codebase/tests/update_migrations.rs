//! Milestone J2 acceptance check (MIS-0013): `codebase update` runs the migrations in their
//! phases.
//!
//! The policy is the one of the update checks, tagged v1.0.0, v1.1.0 and v2.0.0, with a v2.0.0
//! from `tests/fixtures/update/migrations/`: kit moves `tools.toml` to `config/tools.toml` and
//! says so in a `before` migration, base sets `agents.instructions` of `codebase.toml` in an
//! `after` migration. The expected output is `tests/expect/update/migrations.txt`, written by
//! hand from the fixtures.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::update::{TODAY, expect, new_at, snapshot, stage_all};
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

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

/// The policy repository: v1.0.0 and v1.1.0 of the update checks, a v2.0.0 with migrations,
/// and, with `overlay`, the files of another fixture directory added to that v2.0.0.
fn policy(scratch: &Scratch, overlay: Option<&str>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    let fixtures = repo_root().join("tests/fixtures/update");
    for version in ["v1.0.0", "v1.1.0", "v2.0.0"] {
        let layers = repo.join("layers");
        if layers.exists() {
            fs::remove_dir_all(&layers)?;
        }
        if version == "v2.0.0" {
            copy_dir(&fixtures.join("migrations").join(version), &repo)?;
            if let Some(overlay) = overlay {
                copy_dir(&fixtures.join(overlay).join(version), &repo)?;
            }
        } else {
            copy_dir(&fixtures.join("cli").join(version), &repo)?;
        }
        stage_all(&repo)?;
        git(
            &repo,
            &["commit", "-q", "-m", &format!("release {version}")],
        )?;
        git(&repo, &["tag", version])?;
    }
    Ok(repo)
}

fn repository(
    scratch: &Scratch,
    overlay: Option<&str>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let repo = policy(scratch, overlay)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let dir = new_at(&work, "demo", &repo, "v1.0.0")?;
    init_repository(&dir)?;
    Ok(dir)
}

const TO_V2: [&str; 8] = [
    "update",
    "--to",
    "base@v2.0.0",
    "--to",
    "kit@v2.0.0",
    "--defaults",
    "--today",
    TODAY,
];

fn migrated(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("migrated "))
        .collect()
}

#[test]
fn an_update_runs_the_before_and_the_after_migrations() -> Test {
    let scratch = Scratch::new("update-migrations")?;
    let dir = repository(&scratch, None)?;
    let before = snapshot(&dir)?;
    assert!(before.0.contains_key("tools.toml"));

    let output = codebase(&dir, &TO_V2)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), expect("migrations.txt")?);

    let after = snapshot(&dir)?.0;
    // The `before` migration moved the file, then the merge gave it its merged content: the
    // keys the user's file had and the key the new version adds.
    assert!(!after.contains_key("tools.toml"), "the file moved");
    assert_eq!(
        after
            .get("config/tools.toml")
            .map(|b| String::from_utf8_lossy(b).into_owned()),
        Some("[tools.fmt]\nindent = 2\nwidth = 80\n".to_owned()),
    );
    // The `after` migration set the key, and `extends` names v2.0.0 as the update wrote it.
    let contract = String::from_utf8(after.get("codebase.toml").cloned().ok_or("contract")?)?;
    let table = support::parse_toml(&contract)?;
    assert_eq!(
        table
            .get("agents")
            .and_then(|agents| agents.get("instructions"))
            .and_then(toml::Value::as_str),
        Some("AGENTS.md"),
        "{contract}"
    );
    assert!(contract.contains("@v2.0.0"), "{contract}");
    assert!(!contract.contains("@v1.0.0"), "{contract}");

    // Done: the repository describes v2.0.0 and is conform.
    let lock = String::from_utf8(after.get("codebase.lock").cloned().ok_or("lock")?)?;
    assert!(lock.contains("2.0.0"), "{lock}");
    let output = codebase(&dir, &["check"])?;
    assert_eq!(code(&output), 0, "check: {}{}", out(&output), err(&output));

    // A second update has nothing to do, and runs no migration again.
    git(&dir, &["add", "-A"])?;
    git(&dir, &["commit", "-q", "-m", "chore: update"])?;
    let output = codebase(&dir, &TO_V2)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(out(&output).starts_with("Up to date:"), "{}", out(&output));
    Ok(())
}

#[test]
fn the_dry_run_prints_the_migrated_lines_and_writes_nothing() -> Test {
    let scratch = Scratch::new("update-migrations-dry")?;
    let dir = repository(&scratch, None)?;
    let before = snapshot(&dir)?;

    let mut args = TO_V2.to_vec();
    args.push("--dry-run");
    let output = codebase(&dir, &args)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let text = out(&output);
    let expected = expect("migrations.txt")?;
    assert_eq!(migrated(&text), migrated(&expected), "{text}");
    assert_eq!(migrated(&text).len(), 2);
    // The diffs show the moved and merged file, and the key the `after` migration sets is not
    // hidden: `codebase.toml` is not diffed by the dry run (design of MIS-0012), the file the
    // migration moved is.
    assert!(text.contains("config/tools.toml"), "{text}");
    assert_eq!(
        snapshot(&dir)?,
        before,
        "nothing written, nothing left behind"
    );
    Ok(())
}

#[test]
fn a_migration_that_cannot_apply_stops_the_update_and_changes_nothing() -> Test {
    let scratch = Scratch::new("update-migrations-fail")?;
    let dir = repository(&scratch, Some("migrations-fail"))?;
    let before = snapshot(&dir)?;

    for extra in [&[][..], &["--dry-run"][..]] {
        let mut args = TO_V2.to_vec();
        args.extend_from_slice(extra);
        let output = codebase(&dir, &args)?;
        assert_eq!(code(&output), 1, "stdout: {}", out(&output));
        let text = err(&output);
        assert!(text.contains("migrations/v2.0.0/clash.toml"), "{text}");
        assert!(text.contains("CBK-0420"), "{text}");
        assert!(
            text.contains("kit.txt") && text.contains("AGENTS.md"),
            "{text}"
        );
        assert_eq!(
            snapshot(&dir)?,
            before,
            "the hash of every file and the status are unchanged"
        );
    }
    Ok(())
}
