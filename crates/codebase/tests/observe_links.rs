//! Milestone J2 acceptance check (MIS-0042), (c): links out of the repository. A symbolic link
//! on Unix, a junction on Windows (no privilege needed), to a directory outside the repository
//! that holds 10 000 decoy files: a task that writes through it has nothing reported for it,
//! and no decoy is counted in `stats.entries`; a task that replaces a directory of the
//! repository by such a link is reported as `type changed` for the directory and `removed`
//! (`under_link`) for its files, with nothing beneath the link looked at.

#[path = "support/run_fixture.rs"]
mod run_fixture;

#[path = "support/observe_fixture.rs"]
mod observe_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use observe_fixture::{commit_all, link_dir, ox, report, summary_and_observe};
use run_fixture::{RunRepo, Test, code, err, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    observe_fixture::act_as_tool();
}

const DECOYS: usize = 10_000;

/// A directory beside the repository with the decoy files.
fn outside(repo: &RunRepo) -> Result<PathBuf, Box<dyn Error>> {
    let dir = repo.root.join("outside");
    fs::create_dir_all(&dir)?;
    for n in 0..DECOYS {
        fs::write(dir.join(format!("decoy-{n:05}.txt")), "decoy\n")?;
    }
    Ok(dir)
}

fn toml_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[test]
fn a_write_through_a_link_out_of_the_repository_is_not_reported() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.leak]\nfor = \"*\"\nrun = '''{}'''\n",
        ox("mk:ext/written-through.txt,append:ext/decoy-00000.txt", "")
    );
    let repo = RunRepo::new("through", &contract, &["a"])?;
    let dir = outside(&repo)?;
    link_dir(&dir, &repo.dir.join("packages/a/ext"))?;
    let path = repo.root.join("through.json");
    let path_text = path.to_string_lossy().into_owned();
    let output = repo.run(
        &["run", "--observe", "--observe-report", &path_text, "leak"],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(dir.join("written-through.txt").exists());
    assert_eq!(
        summary_and_observe(&stdout)?,
        "ok          packages/a#leak  1 attempt  <duration>\n\
         1 task: 1 ok, 0 flaky, 0 failed, 0 timed out, 0 skipped, 0 interrupted\n\
         observe: 1 task observed, 0 wrote outside their outputs (0 files)\n"
    );
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    let entries = raw["stats"]["entries"].as_u64().ok_or("no stats.entries")?;
    assert!(
        entries < 20,
        "{entries} entries: the decoys beneath the link were listed"
    );
    let value = report(&path)?;
    assert_eq!(value["tasks"][0]["writes"], serde_json::json!([]));
    Ok(())
}

#[test]
fn a_directory_replaced_by_a_link_is_type_changed_with_its_files_removed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new("swap", "schema = 1\n", &["a"])?;
    let dir = outside(&repo)?;
    let contract = format!(
        "schema = 1\n\n[tasks.swap]\nfor = \"*\"\nrun = '''{}'''\n",
        ox(&format!("swap:src:{}", toml_path(&dir)), "")
    );
    repo.write(
        "codebase.toml",
        &contract.replace(run_fixture::FX, &repo.fixture.to_string_lossy()),
    )?;
    repo.write("packages/a/src/lib.rs", "// lib\n")?;
    repo.write("packages/a/src/main.rs", "// main\n")?;
    repo.write(".gitignore", "*.old/\n")?;
    // Tracked: git still lists them once `src` is a link, and observe finds them under it.
    commit_all(&repo.dir)?;
    let path = repo.root.join("swap.json");
    let path_text = path.to_string_lossy().into_owned();
    let output = repo.run(
        &["run", "--observe", "--observe-report", &path_text, "swap"],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert_eq!(
        summary_and_observe(&stdout)?,
        "ok          packages/a#swap  1 attempt  <duration>\n\
         1 task: 1 ok, 0 flaky, 0 failed, 0 timed out, 0 skipped, 0 interrupted\n\
         observe: packages/a#swap wrote 3 files outside its outputs\n  \
         type changed packages/a/src\n  \
         removed   packages/a/src/lib.rs\n  \
         removed   packages/a/src/main.rs\n\
         observe: 1 task observed, 1 wrote outside its outputs (3 files)\n"
    );
    let value = report(&path)?;
    assert_eq!(
        value["tasks"][0]["writes"],
        serde_json::json!([
            {"path": "packages/a/src", "change": "type_changed", "kind": "link"},
            {"path": "packages/a/src/lib.rs", "change": "removed", "kind": "under_link"},
            {"path": "packages/a/src/main.rs", "change": "removed", "kind": "under_link"},
        ])
    );
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    let entries = raw["stats"]["entries"].as_u64().ok_or("no stats.entries")?;
    assert!(entries < 20, "{entries} entries: the decoys were listed");
    Ok(())
}
