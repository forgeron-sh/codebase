//! Milestone J1 acceptance check of MIS-0039, the pure function: `plan_affected` over two
//! states of the fixture `tests/fixtures/plan/affected-repo` held in memory (the base, and the
//! head made from it by the edits of each case), with the changed paths computed from the two
//! states. Its output equals the goldens `tests/expect/plan/affected-<case>.{json,txt}` that
//! `codebase plan --affected` must print for the same change (`crates/codebase/tests/
//! affected_cli.rs`): the binary adds only the reading of the change with `git`.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_ecosystems::build_workspace;
use codebase_model::contract::{Contract, merge, parse};
use codebase_model::{MemorySource, Workspace};
use codebase_plan::{Base, Change, Plan, ReasonKind, Repository, Source, plan_affected};

type Test = Result<(), Box<dyn Error>>;
type Files = BTreeMap<String, Vec<u8>>;

const LAYER: &str = "path:layer";
const RULE: &str = "layer/rules/checks/rule.toml";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file of the fixture, with `/` separators on every operating system.
fn fixture() -> Result<Files, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, out: &mut Files) -> Test {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(root, &path, out)?;
            } else {
                let relative = path.strip_prefix(root)?;
                let parts: Vec<&str> = relative
                    .components()
                    .filter_map(|c| c.as_os_str().to_str())
                    .collect();
                out.insert(parts.join("/"), fs::read(&path)?);
            }
        }
        Ok(())
    }
    let dir = root().join("tests/fixtures/plan/affected-repo");
    let mut files = Files::new();
    walk(&dir, &dir, &mut files)?;
    Ok(files)
}

/// One side of the comparison: the merged contract (the layer's fragment under the
/// repository's own), its texts and the model.
struct Side {
    text: String,
    fragment: String,
    contract: Contract,
    workspace: Workspace,
}

impl Side {
    fn new(files: &Files) -> Result<Self, Box<dyn Error>> {
        let read = |path: &str| -> Result<String, Box<dyn Error>> {
            Ok(String::from_utf8(
                files.get(path).ok_or(format!("no {path}"))?.clone(),
            )?)
        };
        let text = read("codebase.toml")?;
        let fragment = read(RULE)?;
        let own = parse(&text).map_err(|d| format!("{d:?}"))?;
        let layer = parse(&fragment).map_err(|d| format!("{d:?}"))?;
        let mut merged = Contract {
            schema: own.schema,
            ..Contract::default()
        };
        merged = merge(&merged, &layer).map_err(|d| format!("{d:?}"))?;
        let mut top = own;
        top.extends.clear();
        let contract = merge(&merged, &top).map_err(|d| format!("{d:?}"))?;
        let mut source = MemorySource::new();
        for (path, bytes) in files {
            source.insert(path.clone(), bytes.clone());
        }
        let workspace =
            build_workspace(&contract, Some(&text), &source).map_err(|d| format!("{d:?}"))?;
        Ok(Self {
            text,
            fragment,
            contract,
            workspace,
        })
    }

    fn sources(&self) -> Vec<Source<'_>> {
        vec![
            Source {
                layer: Some(LAYER),
                file: "rules/checks/rule.toml",
                text: &self.fragment,
            },
            Source {
                layer: None,
                file: "codebase.toml",
                text: &self.text,
            },
        ]
    }
}

/// The paths whose bytes differ between the two states, sorted.
fn changed(base: &Files, head: &Files) -> Vec<String> {
    let mut out: Vec<String> = base
        .keys()
        .chain(head.keys())
        .filter(|path| base.get(*path) != head.get(*path))
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The plan of `targets` with `--affected` from the fixture to the fixture with `edit`.
fn affected(
    edit: impl FnOnce(&mut Files) -> Test,
    targets: &[&str],
    everything: Option<&str>,
) -> Result<Plan, Box<dyn Error>> {
    let base_files = fixture()?;
    let mut head_files = base_files.clone();
    edit(&mut head_files)?;
    let changed = changed(&base_files, &head_files);
    let base_side = Side::new(&base_files)?;
    let head_side = Side::new(&head_files)?;
    let base_sources = base_side.sources();
    let head_sources = head_side.sources();
    let head = Repository {
        contract: &head_side.contract,
        sources: &head_sources,
        workspace: &head_side.workspace,
        engines: &[],
    };
    let base = match everything {
        Some(why) => Base::Everything(why),
        None => Base::Repository(Repository {
            contract: &base_side.contract,
            sources: &base_sources,
            workspace: &base_side.workspace,
            engines: &[],
        }),
    };
    let change = Change {
        base: "main",
        merge_base: "<merge-base>",
        head: "<head>",
        changed: &changed,
    };
    plan_affected(&head, &base, &change, targets).map_err(|errors| {
        errors
            .iter()
            .map(codebase_plan::Error::render)
            .collect::<String>()
            .into()
    })
}

fn expected(file: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        root().join("tests/expect/plan").join(file),
    )?)
}

/// The plan equals the goldens of `case`, in both formats.
fn golden(plan: &Plan, case: &str) -> Test {
    assert_eq!(
        plan.to_text(),
        expected(&format!("affected-{case}.txt"))?,
        "{case}"
    );
    assert_eq!(
        plan.to_json(),
        expected(&format!("affected-{case}.json"))?,
        "{case}"
    );
    Ok(())
}

fn set(files: &mut Files, path: &str, text: &str) {
    files.insert(path.to_owned(), text.as_bytes().to_vec());
}

fn replace(files: &mut Files, path: &str, from: &str, to: &str) -> Test {
    let text = String::from_utf8(files.get(path).ok_or(format!("no {path}"))?.clone())?;
    if !text.contains(from) {
        return Err(format!("{path} has no {from:?}").into());
    }
    set(files, path, &text.replace(from, to));
    Ok(())
}

const ALL: [&str; 6] = ["build", "test", "lint", "bundle", "docs", "check"];

#[test]
fn a_project_input() -> Test {
    let plan = affected(
        |f| replace(f, "packages/lib/src/index.ts", "1", "2"),
        &ALL,
        None,
    )?;
    golden(&plan, "input")
}

#[test]
fn a_root_input_and_needs() -> Test {
    let plan = affected(
        |f| {
            set(f, "shared/config.json", "{ \"level\": 2 }\n");
            Ok(())
        },
        &["test", "docs"],
        None,
    )?;
    // The `test` of each project is there because it needs its `build`, and only for that.
    for task in plan.tasks.iter().filter(|t| t.name == "test") {
        let kinds: Vec<ReasonKind> = task.affected_by.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [ReasonKind::Needs], "{}", task.id);
    }
    golden(&plan, "root-input")
}

#[test]
fn a_change_that_matches_no_input() -> Test {
    let plan = affected(
        |f| {
            set(f, "apps/site/notes.md", "More notes.\n");
            Ok(())
        },
        &["build", "test", "docs", "bundle"],
        None,
    )?;
    golden(&plan, "no-match")
}

#[test]
fn a_manifest() -> Test {
    let plan = affected(
        |f| {
            replace(
                f,
                "packages/core/package.json",
                "\"version\": \"1.0.0\"",
                "\"version\": \"1.1.0\"",
            )
        },
        &["build", "docs"],
        None,
    )?;
    golden(&plan, "manifest")
}

#[test]
fn a_lockfile() -> Test {
    let plan = affected(
        |f| {
            replace(
                f,
                "package-lock.json",
                "\"packages\": {}",
                "\"packages\": { \"\": {} }",
            )
        },
        &["build"],
        None,
    )?;
    golden(&plan, "lockfile")
}

#[test]
fn a_dependency_project_through_depends_on() -> Test {
    let plan = affected(
        |f| {
            set(
                f,
                "crates/engine/src/lib.rs",
                "pub fn engine() -> u8 { 1 }\n",
            );
            Ok(())
        },
        &["docs"],
        None,
    )?;
    golden(&plan, "depends-on")
}

#[test]
fn a_definition() -> Test {
    let plan = affected(
        |f| {
            replace(
                f,
                "codebase.toml",
                "run = \"docs\"",
                "run = \"docs --strict\"",
            )?;
            let mut text = String::from_utf8(f.get("codebase.toml").cloned().unwrap_or_default())?;
            text.push_str(
                "\n[tasks.fmt]\nfor = \"kind:package\"\nrun = \"fmt\"\ninputs = [\"src/**\"]\n\n[project.\"apps/site\".tasks.test]\nrun = \"test-site\"\n",
            );
            set(f, "codebase.toml", &text);
            Ok(())
        },
        &["docs", "fmt", "test"],
        None,
    )?;
    golden(&plan, "definition")
}

/// Rule 6 is decided by the binary (it compares `extends` and the `[[layer]]` entries of the
/// lock); the pure function then marks every task with the reason it is given.
#[test]
fn everything() -> Test {
    let plan = affected(
        |f| {
            replace(f, RULE, "run = \"check\"", "run = \"check --all\"")?;
            set(f, "codebase.lock", "changed\n");
            Ok(())
        },
        &["docs", "check"],
        Some("the `[[layer]]` entries of `codebase.lock` differ between the merge base and HEAD"),
    )?;
    golden(&plan, "layer")
}

#[test]
fn the_tools_the_lock_and_the_environment_files_are_global() -> Test {
    let plan = affected(
        |f| {
            set(f, "tools/node.toml", "name = \"node\"\n");
            Ok(())
        },
        &["docs"],
        None,
    )?;
    golden(&plan, "tools")?;
    let plan = affected(
        |f| {
            set(f, "codebase.lock", "version = 1\n");
            Ok(())
        },
        &["docs"],
        None,
    )?;
    golden(&plan, "lock-tools")?;
    let plan = affected(
        |f| {
            set(f, "ci.env", "MODE=release\n");
            Ok(())
        },
        &["docs"],
        None,
    )?;
    golden(&plan, "env-file")
}

#[test]
fn several_changes() -> Test {
    let plan = affected(
        |f| {
            replace(f, "packages/core/src/index.ts", "1", "3")?;
            set(f, "apps/web/docs/guide.md", "# Guide, edited\n");
            set(f, "apps/site/docs/new.md", "# New\n");
            Ok(())
        },
        &["docs", "check"],
        None,
    )?;
    golden(&plan, "worktree")
}

#[test]
fn a_rename_is_both_paths() -> Test {
    let plan = affected(
        |f| {
            let bytes = f.remove("apps/site/notes.md").ok_or("no notes")?;
            f.insert("apps/web/docs/notes.md".to_owned(), bytes);
            Ok(())
        },
        &["docs"],
        None,
    )?;
    golden(&plan, "rename")
}

#[test]
fn a_workflow_and_no_change() -> Test {
    let plan = affected(
        |f| {
            set(f, "packages/core/test/core.test.ts", "test(\"core 2\");\n");
            Ok(())
        },
        &["ci"],
        None,
    )?;
    golden(&plan, "workflow")?;
    let plan = affected(|_| Ok(()), &["ci"], None)?;
    assert!(plan.tasks.is_empty() && plan.builtins.is_empty());
    golden(&plan, "none")
}

/// The changed paths are given in any order and more than once: the plan lists them sorted,
/// each once.
#[test]
fn the_changed_paths_are_sorted_and_unique() -> Test {
    let files = fixture()?;
    let side = Side::new(&files)?;
    let sources = side.sources();
    let repository = Repository {
        contract: &side.contract,
        sources: &sources,
        workspace: &side.workspace,
        engines: &[],
    };
    let changed = [
        "b/x".to_owned(),
        "a/y".to_owned(),
        "b/x".to_owned(),
        "B".to_owned(),
    ];
    let change = Change {
        base: "main",
        merge_base: "m",
        head: "h",
        changed: &changed,
    };
    let plan = plan_affected(
        &repository,
        &Base::Repository(repository),
        &change,
        &["lint"],
    )
    .map_err(|e| format!("{e:?}"))?;
    let affected = plan.affected.ok_or("no affected")?;
    assert_eq!(affected.changed, ["B", "a/y", "b/x"]);
    // `lint` has no inputs: affected by the first path in byte order, three paths behind it.
    for task in &plan.tasks {
        let reason = task.affected_by.first().ok_or("no reason")?;
        assert_eq!(reason.kind, ReasonKind::NoInputs);
        assert_eq!(reason.path.as_deref(), Some("B"));
        assert_eq!(reason.count, Some(3));
    }
    Ok(())
}
