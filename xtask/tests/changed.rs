//! `.github/workflows/changed.sh`: a nightly run is skipped only when nothing worth testing
//! changed since the last successful scheduled run, and any doubt runs it.
//!
//! The script is run with a fake `gh` (a script that prints `$FAKE_LAST`) in a scratch git
//! repository of three commits: A (code and notes), B (notes only), C (code).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../.github/workflows/changed.sh"
);
static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Scratch {
    root: PathBuf,
    shas: [String; 3],
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.email=a@b.invalid", "-c", "user.name=n"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

impl Scratch {
    fn new() -> Result<Self> {
        let root = std::env::temp_dir().join(format!(
            "codebase-changed-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let repo = root.join("repo");
        fs::create_dir_all(repo.join("work"))?;
        fs::create_dir_all(root.join("bin"))?;
        git(&repo, &["init", "-q"])?;
        fs::write(repo.join("code.txt"), "1")?;
        fs::write(repo.join("work/note.md"), "1")?;
        git(&repo, &["add", "-A"])?;
        git(&repo, &["commit", "-qm", "a"])?;
        let a = git(&repo, &["rev-parse", "HEAD"])?;
        fs::write(repo.join("work/note.md"), "2")?;
        git(&repo, &["commit", "-qam", "b"])?;
        let b = git(&repo, &["rev-parse", "HEAD"])?;
        fs::write(repo.join("code.txt"), "3")?;
        git(&repo, &["commit", "-qam", "c"])?;
        let c = git(&repo, &["rev-parse", "HEAD"])?;
        let gh = root.join("bin/gh");
        fs::write(&gh, "#!/bin/sh\necho \"$FAKE_LAST\"\n")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&gh, fs::Permissions::from_mode(0o755))?;
        }
        Ok(Self {
            root,
            shas: [a, b, c],
        })
    }

    /// The `run=` value and the text the script printed.
    fn decide(&self, event: &str, head: &str, last: &str) -> Result<(String, String)> {
        let repo = self.root.join("repo");
        let output = self.root.join("out.txt");
        fs::write(&output, "")?;
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new("bash")
            .current_dir(&repo)
            .arg(SCRIPT)
            .env("PATH", path)
            .env("GITHUB_OUTPUT", &output)
            .env("CHANGED_EVENT", event)
            .env("CHANGED_REPO", "owner/codebase")
            .env("CHANGED_WORKFLOW", "nightly.yml")
            .env("CHANGED_HEAD", head)
            .env("FAKE_LAST", last)
            .output()?;
        if !out.status.success() {
            return Err(format!(
                "changed.sh failed: {}",
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        Ok((
            fs::read_to_string(&output)?.trim().to_owned(),
            String::from_utf8(out.stdout)?,
        ))
    }
}

#[test]
fn a_scheduled_run_with_no_earlier_run_runs() -> Result<()> {
    let s = Scratch::new()?;
    assert_eq!(s.decide("schedule", &s.shas[2], "")?.0, "run=true");
    Ok(())
}

#[test]
fn the_same_commit_as_the_last_good_night_is_skipped() -> Result<()> {
    let s = Scratch::new()?;
    assert_eq!(s.decide("schedule", &s.shas[2], &s.shas[2])?.0, "run=false");
    Ok(())
}

#[test]
fn only_notes_changed_since_the_last_good_night_is_skipped() -> Result<()> {
    let s = Scratch::new()?;
    assert_eq!(s.decide("schedule", &s.shas[1], &s.shas[0])?.0, "run=false");
    Ok(())
}

#[test]
fn code_changed_since_the_last_good_night_runs() -> Result<()> {
    let s = Scratch::new()?;
    assert_eq!(s.decide("schedule", &s.shas[2], &s.shas[0])?.0, "run=true");
    Ok(())
}

#[test]
fn a_manual_dispatch_and_a_pull_request_always_run() -> Result<()> {
    let s = Scratch::new()?;
    for event in ["workflow_dispatch", "pull_request"] {
        assert_eq!(
            s.decide(event, &s.shas[2], &s.shas[2])?.0,
            "run=true",
            "{event}"
        );
    }
    Ok(())
}

#[test]
fn a_last_commit_that_is_not_in_the_history_runs() -> Result<()> {
    let s = Scratch::new()?;
    let (value, said) = s.decide(
        "schedule",
        &s.shas[2],
        "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
    )?;
    assert_eq!(value, "run=true");
    assert!(said.contains("not in the history"), "{said}");
    Ok(())
}
