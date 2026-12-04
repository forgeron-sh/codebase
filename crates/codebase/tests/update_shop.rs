//! Milestone J1 to J3 acceptance checks (MIS-0017): the whole update loop on the shop of MIS-0008.
//!
//! The shop is generated from a git policy at v1.0.0 (`layers/` and `shapes/` of this repository),
//! the policy gets a v2.0.0 (the change set of `tests/fixtures/update/shop-v2/`), and
//! `codebase update` brings the shop to v2.0.0 in three scenarios: untouched (J1, `clean`), with
//! local changes that upstream also made (J2, `conflicting`, then aborted) and with those
//! conflicts finished by a scripted agent that reads only the guide (J3, `agent`).
//!
//! The expected outputs are in `tests/expect/update/shop-*.txt`, written by hand from the change
//! set: the listing says what happens to each path of the shop. The guide of J3 is
//! `tests/golden/update/shop/GUIDE.md`.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use support::shop_update::{fresh_shop, said, shop_at_v1, update_to_v2};
use support::update::{TODAY, edit_and_commit, expect, snapshot};
use support::{
    Scratch, Test, code, codebase, err, git, init_repository, out, parse_toml, repo_root, tree,
};

type Files = std::collections::BTreeMap<String, Vec<u8>>;

const HINTS: &str = "Resolve the conflicts, then run `codebase update --continue`. Undo everything: `codebase update --abort`.\nHand off to an agent: `codebase update --handoff`.\n";

/// The files that a clean update creates: the new file of `base` and the changelog that the
/// kind templates of `ts` now render in every project.
const CREATED: [&str; 6] = [
    ".github/dependabot.yml",
    "apps/admin/CHANGELOG.md",
    "apps/api/CHANGELOG.md",
    "apps/storefront/CHANGELOG.md",
    "packages/catalog/CHANGELOG.md",
    "packages/ui/CHANGELOG.md",
];

fn text_of(files: &Files, path: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(String::from_utf8(
        files.get(path).cloned().ok_or(format!("no {path}"))?,
    )?)
}

fn check(dir: &Path) -> Test {
    let output = codebase(dir, &["check", "--today", TODAY])?;
    assert_eq!(code(&output), 0, "check: {}", said(&output));
    Ok(())
}

// J1 -------------------------------------------------------------------------------------------

#[test]
fn clean_update_of_the_untouched_shop() -> Test {
    let scratch = Scratch::new("shop-clean")?;
    let (dir, repo) = shop_at_v1(&scratch)?;
    let fresh_dir = fresh_shop(&scratch, &repo, "v2.0.0")?;
    init_repository(&fresh_dir)?;
    // The change set keeps the shop conform: `codebase new` at v2.0.0 passes `codebase check`.
    check(&fresh_dir)?;
    let fresh = tree(&fresh_dir)?;
    let before = snapshot(&dir)?.0;

    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 11, "check-update: {}", said(&output));
    assert_eq!(
        out(&output),
        "base 1.2.0 → 1.3.0 available (minor).\nts 1.0.0 → 2.0.0 available (breaking).\n"
    );

    let output = update_to_v2(&dir, &[])?;
    assert_eq!(code(&output), 0, "update: {}", said(&output));
    assert_eq!(out(&output), expect("shop-clean.txt")?);

    let after = snapshot(&dir)?.0;
    let lock = parse_toml(&text_of(&after, "codebase.lock")?)?;
    let files = lock
        .get("files")
        .and_then(toml::Value::as_table)
        .ok_or("files")?;
    // What this mission patches or migrates, and what the update bookkeeps: the one place where
    // a seeded file is not byte-identical to v1.0.0.
    let exceptions: BTreeSet<&str> = [
        "package.json",
        "tsconfig.base.json",
        "codebase.toml",
        "codebase.lock",
        ".codebase/answers.toml",
    ]
    .into_iter()
    .collect();
    for (path, old) in &before {
        if exceptions.contains(path.as_str()) {
            continue;
        }
        let ownership = files
            .get(path)
            .and_then(|entry| entry.get("ownership"))
            .and_then(toml::Value::as_str)
            .unwrap_or("seeded");
        match ownership {
            "managed" | "regions" => assert_eq!(
                after.get(path),
                fresh.get(path),
                "{ownership} {path} is a fresh render at v2.0.0"
            ),
            _ => assert_eq!(after.get(path), Some(old), "seeded {path} is v1.0.0's"),
        }
    }
    // The managed file really changed, the seeded ones did not.
    assert_ne!(
        after.get(".github/workflows/check.yml"),
        before.get(".github/workflows/check.yml")
    );
    let workflow = text_of(&after, ".github/workflows/check.yml")?;
    assert!(workflow.contains("timeout-minutes: 15"), "{workflow}");

    // The new files, and only them.
    let created: Vec<&str> = after
        .keys()
        .filter(|path| !before.contains_key(*path))
        .map(String::as_str)
        .collect();
    assert_eq!(created, CREATED);
    for path in CREATED {
        assert_eq!(after.get(path), fresh.get(path), "{path}");
    }

    // The two deliberate exceptions, each asserted on its own: the patch of `package.json`
    // and the migrations of `tsconfig.base.json` give what a fresh generation gives.
    assert_eq!(after.get("package.json"), fresh.get("package.json"));
    assert!(
        text_of(&after, "package.json")?.contains("\"check\": \"codebase check --strict\""),
        "the patch of base 1.3.0"
    );
    assert_eq!(
        after.get("tsconfig.base.json"),
        fresh.get("tsconfig.base.json")
    );
    let tsconfig = text_of(&after, "tsconfig.base.json")?;
    assert!(
        tsconfig.contains("\"verbatimModuleSyntax\": true"),
        "before migration: {tsconfig}"
    );
    assert!(
        tsconfig.contains("\"noImplicitOverride\": true"),
        "after migration: {tsconfig}"
    );
    // `codebase.toml` is the shop's own, but for the version that `extends` names.
    let old_contract = text_of(&before, "codebase.toml")?;
    let new_contract = text_of(&after, "codebase.toml")?;
    assert_eq!(old_contract.matches("@v1.0.0").count(), 3, "{old_contract}");
    assert_eq!(new_contract, old_contract.replace("@v1.0.0", "@v2.0.0"));

    // The lock pins v2.0.0 and the answers hold the new default: what `new` writes at v2.0.0.
    assert_eq!(after.get("codebase.lock"), fresh.get("codebase.lock"));
    assert_eq!(
        after.get(".codebase/answers.toml"),
        fresh.get(".codebase/answers.toml")
    );
    assert!(text_of(&after, ".codebase/answers.toml")?.contains("ci_timeout = 15"));
    let commit = git(&repo, &["rev-parse", "v2.0.0^{commit}"])?;
    let lock_text = text_of(&after, "codebase.lock")?;
    assert_eq!(
        lock_text.matches(&format!("commit = \"{commit}\"")).count(),
        3
    );
    assert_eq!(lock_text.matches("tag = \"v2.0.0\"").count(), 3);
    assert!(lock_text.contains("version = \"2.0.0\""), "ts 2.0.0");
    assert!(lock_text.contains("version = \"1.3.0\""), "base 1.3.0");

    check(&dir)?;
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "check-update: {}", said(&output));
    assert_eq!(out(&output), "Up to date.\n");
    Ok(())
}

// J2 -------------------------------------------------------------------------------------------

/// The shop at v1.0.0 with two committed local edits of what v2.0.0 changes: the runner of the
/// managed workflow and the key `scripts.check` of `package.json`.
fn conflicting_shop(scratch: &Scratch) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let (dir, repo) = shop_at_v1(scratch)?;
    edit_and_commit(
        &dir,
        ".github/workflows/check.yml",
        "runs-on: ubuntu-latest",
        "runs-on: [self-hosted, linux]",
    )?;
    edit_and_commit(
        &dir,
        "package.json",
        "\"workspaces\": [\"apps/*\", \"packages/*\"]\n}",
        "\"workspaces\": [\"apps/*\", \"packages/*\"],\n  \"scripts\": {\n    \"check\": \"codebase check\"\n  }\n}",
    )?;
    Ok((dir, repo))
}

/// The update that stops on the two conflicts, with the output the test pins.
fn stop_on_conflicts(dir: &Path) -> Test {
    let output = update_to_v2(dir, &[])?;
    assert_eq!(code(&output), 1, "update: {}", said(&output));
    assert_eq!(
        out(&output),
        format!("{}{HINTS}", expect("shop-conflict.txt")?)
    );
    Ok(())
}

#[test]
fn conflicting_update_stops_and_can_be_undone() -> Test {
    let scratch = Scratch::new("shop-conflicting")?;
    let (dir, _repo) = conflicting_shop(&scratch)?;
    let before = snapshot(&dir)?;
    assert_eq!(before.1, "", "the local edits are committed");

    stop_on_conflicts(&dir)?;
    let stopped = snapshot(&dir)?.0;
    // Exactly the two conflicts, and the lock still says v1.0.0.
    let listing = expect("shop-conflict.txt")?;
    let conflicts: Vec<&str> = listing
        .lines()
        .filter(|line| line.starts_with("conflict "))
        .collect();
    assert_eq!(conflicts.len(), 2, "{listing}");
    assert!(listing.ends_with("2 conflicts.\n"));
    assert_eq!(stopped.get("codebase.lock"), before.0.get("codebase.lock"));
    assert_eq!(stopped.get("codebase.toml"), before.0.get("codebase.toml"));
    let workflow = text_of(&stopped, ".github/workflows/check.yml")?;
    assert!(workflow.contains("<<<<<<< yours\n    runs-on: [self-hosted, linux]\n=======\n    runs-on: ubuntu-24.04\n    timeout-minutes: 15\n>>>>>>> upstream base@1.3.0\n"), "{workflow}");
    // A conflict of a key leaves the file with the local value, no marker.
    assert_eq!(stopped.get("package.json"), before.0.get("package.json"));

    let output = codebase(&dir, &["update", "--abort"])?;
    assert_eq!(code(&output), 0, "abort: {}", said(&output));
    assert_eq!(snapshot(&dir)?, before, "the tree is byte-identical");
    assert_eq!(snapshot(&dir)?.1, "", "git status --porcelain is empty");
    Ok(())
}

// J3 -------------------------------------------------------------------------------------------

/// What the scripted agent does besides resolving the files the guide lists.
#[derive(Clone, Copy, PartialEq)]
enum Agent {
    Faithful,
    EditsAnotherFile,
    LeavesAMarker,
}

/// The lines of the first fenced block after the line `heading`.
fn block_after(text: &str, heading: &str) -> Vec<String> {
    let mut block = Vec::new();
    let mut inside = false;
    for line in text.lines().skip_while(|line| *line != heading) {
        if line.starts_with("```") {
            if inside {
                break;
            }
            inside = true;
        } else if inside {
            block.push(line.to_owned());
        }
    }
    block
}

/// The agent. It reads `.codebase/update/GUIDE.md` (and would read `.codebase/update/conflicts/`)
/// and nothing else: not `state.json`, not the source of Codebase. It takes the paths of the
/// "Files to edit" block, writes for each the resolution stored in
/// `tests/fixtures/update/shop-resolution/<path>` (it keeps the local change of the shop and
/// takes upstream's), and runs `codebase update --continue`.
fn scripted_agent(
    dir: &Path,
    behaviour: Agent,
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let guide = fs::read_to_string(dir.join(".codebase/update/GUIDE.md"))?.replace("\r\n", "\n");
    let resolutions = repo_root().join("tests/fixtures/update/shop-resolution");
    let allowed = block_after(&guide, "## Files to edit");
    assert!(!allowed.is_empty(), "the guide lists files to edit");
    for path in &allowed {
        let resolved = fs::read_to_string(resolutions.join(path))
            .map_err(|error| format!("no resolution stored for `{path}`: {error}"))?
            .replace("\r\n", "\n");
        fs::write(dir.join(path), resolved)?;
    }
    match behaviour {
        Agent::Faithful => {}
        Agent::EditsAnotherFile => {
            assert!(!allowed.iter().any(|path| path == "README.md"));
            let readme = fs::read_to_string(dir.join("README.md"))?;
            fs::write(
                dir.join("README.md"),
                format!("{readme}\nAn edit the guide did not allow.\n"),
            )?;
        }
        Agent::LeavesAMarker => {
            let path = dir.join(".github/workflows/check.yml");
            let text = fs::read_to_string(&path)?;
            let marked = text.replace(
                "    runs-on: [self-hosted, linux]\n",
                "<<<<<<< yours\n    runs-on: [self-hosted, linux]\n=======\n    runs-on: ubuntu-24.04\n>>>>>>> upstream base@1.3.0\n",
            );
            assert_ne!(marked, text);
            fs::write(path, marked)?;
        }
    }
    codebase(dir, &["update", "--continue", "--today", TODAY])
}

/// The conflicting update, stopped, and handed off.
fn handed_off(
    scratch: &Scratch,
) -> Result<(PathBuf, PathBuf, support::update::Snapshot), Box<dyn std::error::Error>> {
    let (dir, repo) = conflicting_shop(scratch)?;
    let before = snapshot(&dir)?;
    stop_on_conflicts(&dir)?;
    let output = codebase(&dir, &["update", "--handoff"])?;
    assert_eq!(code(&output), 0, "handoff: {}", said(&output));
    Ok((dir, repo, before))
}

#[test]
fn agent_finishes_the_update_from_the_guide_alone() -> Test {
    let scratch = Scratch::new("shop-agent")?;
    let (dir, repo, _before) = handed_off(&scratch)?;

    // The guide is the golden one, the same bytes on the three systems.
    let guide = fs::read_to_string(dir.join(".codebase/update/GUIDE.md"))?.replace("\r\n", "\n");
    let policy = repo.to_string_lossy().replace('\\', "/");
    let guide = guide.replace(policy.as_str(), "<policy>");
    let golden = fs::read_to_string(repo_root().join("tests/golden/update/shop/GUIDE.md"))?
        .replace("\r\n", "\n");
    assert_eq!(guide, golden);
    assert_eq!(
        block_after(&guide, "## Files to edit"),
        [
            ".github/workflows/check.yml",
            "package.json",
            "tsconfig.base.json"
        ]
    );
    for side in ["base", "yours", "upstream"] {
        assert!(
            dir.join(".codebase/update/conflicts/.github/workflows/check.yml")
                .join(side)
                .is_file(),
            "{side}"
        );
        assert!(
            dir.join(".codebase/update/conflicts/package.json")
                .join(side)
                .is_file(),
            "{side}"
        );
    }

    let output = scripted_agent(&dir, Agent::Faithful)?;
    assert_eq!(code(&output), 0, "continue: {}", said(&output));
    assert!(
        out(&output)
            .ends_with("✓ updated to base 1.3.0, ts 2.0.0, rust 1.3.0 · codebase check: conform\n"),
        "{}",
        out(&output)
    );
    assert!(!dir.join(".codebase/update").exists());

    check(&dir)?;
    let after = tree(&dir)?;
    let commit = git(&repo, &["rev-parse", "v2.0.0^{commit}"])?;
    let lock = text_of(&after, "codebase.lock")?;
    assert_eq!(
        lock.matches(&format!("commit = \"{commit}\"")).count(),
        3,
        "{lock}"
    );
    // Both local changes are still in the files, next to what upstream changed.
    let workflow = text_of(&after, ".github/workflows/check.yml")?;
    assert!(
        workflow.contains("runs-on: [self-hosted, linux]"),
        "{workflow}"
    );
    assert!(workflow.contains("timeout-minutes: 15"), "{workflow}");
    let manifest = text_of(&after, "package.json")?;
    assert!(
        manifest.contains("\"check:fast\": \"codebase check\""),
        "{manifest}"
    );
    assert!(
        manifest.contains("\"check\": \"codebase check --strict\""),
        "{manifest}"
    );
    for path in CREATED {
        assert!(after.contains_key(path), "{path}");
    }
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "check-update: {}", said(&output));
    assert_eq!(out(&output), "Up to date.\n");
    Ok(())
}

#[test]
fn agent_that_edits_a_file_it_was_not_given_is_refused() -> Test {
    let scratch = Scratch::new("shop-agent-outside")?;
    let (dir, _repo, before) = handed_off(&scratch)?;

    let output = scripted_agent(&dir, Agent::EditsAnotherFile)?;
    assert_eq!(code(&output), 1, "continue: {}", said(&output));
    assert!(err(&output).contains("README.md"), "{}", err(&output));
    assert!(
        dir.join(".codebase/update/state.json").exists(),
        "still pending"
    );

    let output = codebase(&dir, &["update", "--abort"])?;
    assert_eq!(code(&output), 0, "abort: {}", said(&output));
    // DEVIATION from J3 ("`--abort` restores the tree"), recorded in the Log of MIS-0017:
    // `--abort` puts back every path the update wrote and says it leaves the others as they
    // are (MIS-0015, `pending.rs`), so the edit of `README.md` that the update did not ask for
    // stays. Everything else is back, which is what is asserted here.
    assert!(
        out(&output).contains("Not part of the update, left as they are: M README.md"),
        "{}",
        out(&output)
    );
    git(&dir, &["checkout", "--", "README.md"])?;
    assert_eq!(snapshot(&dir)?, before, "the rest of the tree is back");
    Ok(())
}

#[test]
fn agent_that_leaves_a_marker_is_refused() -> Test {
    let scratch = Scratch::new("shop-agent-marker")?;
    let (dir, _repo, before) = handed_off(&scratch)?;

    let output = scripted_agent(&dir, Agent::LeavesAMarker)?;
    assert_eq!(code(&output), 1, "continue: {}", said(&output));
    assert!(
        err(&output).contains(".github/workflows/check.yml:10"),
        "{}",
        err(&output)
    );
    assert!(
        dir.join(".codebase/update/state.json").exists(),
        "still pending"
    );

    let output = codebase(&dir, &["update", "--abort"])?;
    assert_eq!(code(&output), 0, "abort: {}", said(&output));
    assert_eq!(snapshot(&dir)?, before, "the tree is back");
    Ok(())
}

// Documentation --------------------------------------------------------------------------------

#[test]
fn the_documentation_quotes_the_expected_outputs() -> Test {
    let docs = fs::read_to_string(repo_root().join("docs/update.md"))?.replace("\r\n", "\n");
    // The listing of the clean update, without the findings of `codebase check` that follow it.
    let clean = expect("shop-clean.txt")?;
    let listing: String = clean
        .lines()
        .take_while(|line| !line.starts_with("info[CBK-0340]"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(docs.contains(&listing), "scenario 1 is the expected output");
    let conflict = format!("{}{HINTS}", expect("shop-conflict.txt")?);
    assert!(
        docs.contains(&conflict),
        "scenario 2 is the expected output"
    );
    Ok(())
}
