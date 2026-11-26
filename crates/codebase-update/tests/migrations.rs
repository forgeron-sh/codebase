//! Milestone J1 acceptance check (MIS-0013): the six operations and the selection of
//! migrations are right.
//!
//! Every directory `tests/fixtures/migrations/<op>/<case>/` holds `before/`, `migration.toml`
//! and `after/`, written by hand: the migration applied to `before/` must give `after/` byte
//! for byte, and applied again to `after/` it must change nothing. The refusals and the
//! selection are checked on layers built in memory.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_model::{FileSource, MemorySource};
use codebase_template::{Layer, Migration, Phase, TemplateError, Version, read_directory};
use codebase_update::{Executed, LayerChange, Selected, Tree, run_migrations, select_migrations};

type Test = Result<(), Box<dyn Error>>;
type Files = BTreeMap<String, Vec<u8>>;

const OPS: [&str; 6] = [
    "move",
    "delete",
    "toml_set",
    "json_set",
    "replace_regex",
    "rename_project",
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/migrations")
}

/// The files of a directory by `/` path; a directory that is not there holds nothing (git
/// does not keep an empty `after/`).
fn files_of(dir: &Path) -> Result<Files, Box<dyn Error>> {
    if !dir.exists() {
        return Ok(Files::new());
    }
    let source = read_directory(dir)?;
    let mut files = Files::new();
    for path in source.files()? {
        files.insert(path.clone(), source.read(&path)?);
    }
    Ok(files)
}

fn cases() -> Result<Vec<(String, PathBuf)>, Box<dyn Error>> {
    let mut out = Vec::new();
    for op in OPS {
        let mut found = 0;
        let mut entries: Vec<_> = fs::read_dir(fixtures().join(op))?.collect::<Result<_, _>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            if entry.path().is_dir() {
                out.push((
                    format!("{op}/{}", entry.file_name().to_string_lossy()),
                    entry.path(),
                ));
                found += 1;
            }
        }
        assert!(found > 0, "the operation `{op}` has no fixture");
    }
    Ok(out)
}

fn text(files: &Files, path: &str) -> String {
    files
        .get(path)
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

/// Runs the migration on `files`; the files that result, and what was executed.
fn apply(migration: &Migration, files: &Files) -> Result<(Files, Vec<Executed>), TemplateError> {
    let mut tree = Tree::new(files);
    let selected = [Selected {
        layer: "fixture",
        migration,
    }];
    let executed = run_migrations(&mut tree, &selected, migration.phase)?;
    let mut result = files.clone();
    for (path, edit) in tree
        .changes()
        .map_err(|why| TemplateError::new("CBK-0000", why, "the tree is in memory", "none"))?
    {
        match edit {
            Some(bytes) => {
                result.insert(path, bytes);
            }
            None => {
                result.remove(&path);
            }
        }
    }
    Ok((result, executed))
}

fn migration_of(dir: &Path) -> Result<Migration, Box<dyn Error>> {
    let text = fs::read_to_string(dir.join("migration.toml"))?;
    Ok(Migration::parse(
        "migration.toml",
        &text,
        Version {
            major: 1,
            minor: 0,
            patch: 0,
        },
    )?)
}

#[test]
fn every_fixture_gives_its_after_tree_byte_for_byte() -> Test {
    for (name, dir) in cases()? {
        let migration = migration_of(&dir)?;
        let before = files_of(&dir.join("before"))?;
        let after = files_of(&dir.join("after"))?;
        let (result, _) = apply(&migration, &before)?;
        let paths = |files: &Files| files.keys().cloned().collect::<Vec<_>>();
        assert_eq!(paths(&result), paths(&after), "{name}: the files");
        for (path, bytes) in &after {
            assert_eq!(
                String::from_utf8_lossy(bytes),
                text(&result, path),
                "{name}: {path}"
            );
        }
    }
    Ok(())
}

#[test]
fn applying_a_migration_to_its_own_result_changes_nothing() -> Test {
    for (name, dir) in cases()? {
        let migration = migration_of(&dir)?;
        let after = files_of(&dir.join("after"))?;
        let (again, executed) = apply(&migration, &after)?;
        assert_eq!(again, after, "{name}: the second run changed the tree");
        assert!(
            executed.is_empty(),
            "{name}: the second run reports {executed:?}"
        );
    }
    Ok(())
}

#[test]
fn a_step_that_changes_nothing_is_not_reported_and_one_that_does_is() -> Test {
    let dir = fixtures().join("move/file");
    let migration = migration_of(&dir)?;
    let (_, executed) = apply(&migration, &files_of(&dir.join("before"))?)?;
    assert_eq!(
        executed,
        vec![Executed {
            path: ".github/SUPPORT.md".to_owned(),
            what: ".github/SUPPORT.md moved to SUPPORT.md".to_owned(),
            origin: "fixture/1.0.0/file".to_owned(),
        }]
    );
    let dir = fixtures().join("toml_set/already-set");
    let migration = migration_of(&dir)?;
    let (_, executed) = apply(&migration, &files_of(&dir.join("before"))?)?;
    assert!(executed.is_empty(), "{executed:?}");
    Ok(())
}

// ----- the refusals, when the layer is resolved -----

const LAYER: &str = "name = \"base\"\nversion = \"2.0.0\"\nschema = 1\n";

fn layer_with(migrations: &[(&str, &str)]) -> Result<Layer, TemplateError> {
    let mut source = MemorySource::new().with("layer.toml", LAYER);
    for (path, text) in migrations {
        source.insert(*path, *text);
    }
    Layer::load(&source)
}

fn one_step(step: &str) -> String {
    format!("id = \"m\"\nphase = \"before\"\n\n[[step]]\n{step}")
}

fn refused(text: &str) -> TemplateError {
    match layer_with(&[("migrations/v2.0.0/m.toml", text)]) {
        Err(error) => error,
        Ok(_) => TemplateError::new("none", "the layer was accepted", "", ""),
    }
}

#[test]
fn a_path_outside_the_repository_is_refused_when_the_layer_is_resolved() {
    for path in [
        "/etc/passwd",
        "../outside",
        "docs/../../outside",
        ".git/config",
        ".GIT/config",
        "a/.git/hooks/pre-commit",
        ".git./config",
        ".codebase/update/state.json",
        ".codebase/update",
        "docs\\\\x",
        "C:/windows",
        "docs//x",
        "docs/",
    ] {
        let error = refused(&one_step(&format!("op = \"delete\"\npath = \"{path}\"\n")));
        assert_eq!(error.diagnostic.code, "CBK-0400", "{path}: {error}");
        assert!(
            error.to_string().contains("migrations/v2.0.0/m.toml"),
            "{path}: {error}"
        );
        assert!(error.diagnostic.location.is_some(), "{path}: {error}");
    }
    // Every field that names a path is checked, whatever the operation.
    for step in [
        "op = \"move\"\nfrom = \"a\"\nto = \"../b\"\n",
        "op = \"move\"\nfrom = \"/a\"\nto = \"b\"\n",
        "op = \"toml_set\"\nfile = \"../x.toml\"\npath = \"a\"\nvalue = 1\n",
        "op = \"json_set\"\nfile = \".git/x.json\"\npath = \"a\"\nvalue = 1\n",
        "op = \"replace_regex\"\nfile = \"/x\"\npattern = \"a\"\nreplacement = \"b\"\n",
        "op = \"rename_project\"\nfrom = \"a\"\nto = \".git/b\"\n",
    ] {
        let error = refused(&one_step(step));
        assert_eq!(error.diagnostic.code, "CBK-0400", "{step}: {error}");
    }
}

#[test]
fn a_command_step_is_refused_with_its_own_code_whatever_it_says() {
    for step in [
        "op = \"command\"\nrun = \"echo hi\"\n",
        "op = \"command\"\ncommand = [\"sh\", \"-c\", \"true\"]\ntrust = \"exec\"\n",
        "op = \"command\"\n",
    ] {
        let error = refused(&one_step(step));
        assert_eq!(error.diagnostic.code, "CBK-0419", "{step}: {error}");
        assert!(
            error.to_string().contains("migrations/v2.0.0/m.toml"),
            "{error}"
        );
        assert_eq!(
            error.diagnostic.location.map(|l| l.line),
            Some(5),
            "{error}"
        );
    }
}

#[test]
fn an_unknown_key_is_an_error_with_its_line() {
    // At the top of the file.
    let error = refused(
        "id = \"m\"\nphase = \"before\"\ncolour = \"red\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n",
    );
    assert_eq!(error.diagnostic.code, "CBK-0400", "{error}");
    assert_eq!(
        error.diagnostic.location.map(|l| l.line),
        Some(3),
        "{error}"
    );
    assert!(error.to_string().contains("colour"), "{error}");
    // In a step.
    let error = refused(
        "id = \"m\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n\n[[step]]\nop = \"delete\"\npath = \"b\"\nforce = true\n",
    );
    assert_eq!(error.diagnostic.code, "CBK-0400", "{error}");
    assert_eq!(
        error.diagnostic.location.map(|l| l.line),
        Some(11),
        "{error}"
    );
    assert!(error.to_string().contains("force"), "{error}");
    // A key of another operation.
    let error = refused(&one_step(
        "op = \"move\"\nfrom = \"a\"\nto = \"b\"\nfile = \"c\"\n",
    ));
    assert_eq!(error.diagnostic.code, "CBK-0400", "{error}");
    assert_eq!(
        error.diagnostic.location.map(|l| l.line),
        Some(8),
        "{error}"
    );
}

#[test]
fn the_rest_of_the_format_is_checked_too() {
    for (what, text) in [
        ("an unknown operation", one_step("op = \"explode\"\n")),
        (
            "a missing key",
            one_step("op = \"move\"\nfrom = \"a\"\n"),
        ),
        (
            "a missing phase",
            "id = \"m\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n".to_owned(),
        ),
        (
            "an unknown phase",
            "id = \"m\"\nphase = \"during\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n"
                .to_owned(),
        ),
        (
            "no step",
            "id = \"m\"\nphase = \"before\"\n".to_owned(),
        ),
        (
            "a requirement without comparator",
            "id = \"m\"\nfrom = \"1.0.0\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n"
                .to_owned(),
        ),
        (
            "an id that is not the name of the file",
            "id = \"other\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n"
                .to_owned(),
        ),
        (
            "a pattern that is not a regular expression",
            one_step("op = \"replace_regex\"\nfile = \"a\"\npattern = \"(\"\nreplacement = \"\"\n"),
        ),
        (
            "a date in a JSON value",
            one_step("op = \"json_set\"\nfile = \"a.json\"\npath = \"a\"\nvalue = 1979-05-27\n"),
        ),
        (
            "a move into itself",
            one_step("op = \"move\"\nfrom = \"a\"\nto = \"a/b\"\n"),
        ),
    ] {
        let error = refused(&text);
        assert_eq!(error.diagnostic.code, "CBK-0400", "{what}: {error}");
    }
    // The shapes that are fine.
    let accepted = layer_with(&[
        ("migrations/README.md", "Documentation.\n"),
        (
            "migrations/v2.0.0/m.toml",
            "id = \"m\"\nfrom = \">=1.0.0, <2.0.0\"\nphase = \"after\"\n\n[[step]]\nop = \"toml_set\"\nfile = \"codebase.toml\"\npath = \"a.b\"\nvalue = { c = [1, 2] }\n",
        ),
    ]);
    assert!(accepted.is_ok(), "{accepted:?}");
    // A file that is not a migration is refused as well.
    let error = layer_with(&[("migrations/v2.0.0/notes.md", "x")]).err();
    assert!(error.is_some_and(|e| e.diagnostic.code == "CBK-0400"));
    let error = layer_with(&[(
        "migrations/latest/m.toml",
        &one_step("op = \"delete\"\npath = \"a\"\n"),
    )])
    .err();
    assert!(error.is_some_and(|e| e.diagnostic.code == "CBK-0400"));
}

// ----- steps that cannot apply -----

fn tree_of(files: &[(&str, &str)]) -> Files {
    files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()))
        .collect()
}

fn migration_from(step: &str) -> Result<Migration, Box<dyn Error>> {
    Ok(Migration::parse(
        "migrations/v2.0.0/m.toml",
        &one_step(step),
        Version {
            major: 2,
            minor: 0,
            patch: 0,
        },
    )?)
}

fn cannot_apply(step: &str, files: &[(&str, &str)]) -> Test {
    let files = tree_of(files);
    let migration = migration_from(step)?;
    let mut tree = Tree::new(&files);
    let selected = [Selected {
        layer: "base",
        migration: &migration,
    }];
    let error = run_migrations(&mut tree, &selected, Phase::Before)
        .err()
        .ok_or_else(|| format!("`{step}` applied"))?;
    assert_eq!(error.diagnostic.code, "CBK-0420", "{error}");
    let shown = error.to_string();
    assert!(shown.contains("migrations/v2.0.0/m.toml"), "{shown}");
    assert!(shown.contains("base"), "{shown}");
    assert!(
        tree.changes().is_ok_and(|changes| changes.is_empty()),
        "{step}: a step that cannot apply wrote something"
    );
    Ok(())
}

#[test]
fn a_move_onto_an_existing_different_file_cannot_apply() -> Test {
    cannot_apply(
        "op = \"move\"\nfrom = \"a.md\"\nto = \"b.md\"\n",
        &[("a.md", "one\n"), ("b.md", "two\n")],
    )?;
    // One file of a directory in the way is enough: nothing of the directory moves.
    cannot_apply(
        "op = \"move\"\nfrom = \"docs\"\nto = \"book\"\n",
        &[
            ("docs/a.md", "a\n"),
            ("docs/b.md", "b\n"),
            ("book/b.md", "other\n"),
        ],
    )?;
    // A directory where the file would go, and a file where a directory would go.
    cannot_apply(
        "op = \"move\"\nfrom = \"a.md\"\nto = \"docs\"\n",
        &[("a.md", "a\n"), ("docs/x.md", "x\n")],
    )?;
    cannot_apply(
        "op = \"move\"\nfrom = \"a.md\"\nto = \"docs/a.md\"\n",
        &[("a.md", "a\n"), ("docs", "a file\n")],
    )
}

#[test]
fn the_other_steps_that_cannot_apply_stop_too() -> Test {
    cannot_apply(
        "op = \"toml_set\"\nfile = \"a.toml\"\npath = \"x\"\nvalue = 1\n",
        &[("a.toml", "this is = not [ toml\n")],
    )?;
    cannot_apply(
        "op = \"toml_set\"\nfile = \"a.toml\"\npath = \"x.y\"\nvalue = 1\n",
        &[("a.toml", "x = 3\n")],
    )?;
    cannot_apply(
        "op = \"json_set\"\nfile = \"a.json\"\npath = \"x\"\nvalue = 1\n",
        &[("a.json", "{ not json\n")],
    )?;
    cannot_apply(
        "op = \"toml_set\"\nfile = \"missing.toml\"\npath = \"x\"\nvalue = 1\n",
        &[("a.toml", "x = 1\n")],
    )?;
    cannot_apply(
        "op = \"replace_regex\"\nfile = \"a.bin\"\npattern = \"a\"\nreplacement = \"b\"\n",
        &[],
    )?;
    cannot_apply(
        "op = \"rename_project\"\nfrom = \"tools/a\"\nto = \"tools/b\"\n",
        &[("tools/a/x.txt", "x\n")],
    )?;
    // The destination directory exists.
    let before = fs::read_to_string(
        fixtures().join("rename_project/directory-and-record/before/.codebase/answers.toml"),
    )?;
    cannot_apply(
        "op = \"rename_project\"\nfrom = \"tools/lint\"\nto = \"tools/linter\"\n",
        &[
            (".codebase/answers.toml", &before),
            ("tools/lint/README.md", "a\n"),
            ("tools/linter/README.md", "b\n"),
        ],
    )
}

// ----- selection and order -----

fn layer_at(
    name: &str,
    version: &str,
    migrations: &[(&str, &str)],
) -> Result<Layer, TemplateError> {
    let mut source = MemorySource::new().with(
        "layer.toml",
        format!("name = \"{name}\"\nversion = \"{version}\"\nschema = 1\n"),
    );
    for (path, text) in migrations {
        source.insert(*path, *text);
    }
    Layer::load(&source)
}

/// A migration that appends `tag` to `log.txt` (the pattern `\z` matches at the end).
fn appender(id: &str, from: Option<&str>, phase: &str, tag: &str) -> String {
    let from = from.map_or_else(String::new, |from| format!("from = \"{from}\"\n"));
    format!(
        "id = \"{id}\"\n{from}phase = \"{phase}\"\n\n[[step]]\nop = \"replace_regex\"\nfile = \"log.txt\"\npattern = '\\z'\nreplacement = \"{tag};\"\n"
    )
}

fn base_migrations() -> Vec<(String, String)> {
    vec![
        (
            "migrations/v1.0.0/zero.toml".to_owned(),
            appender("zero", None, "before", "1.0.0/zero"),
        ),
        (
            "migrations/v1.1.0/b.toml".to_owned(),
            appender("b", None, "before", "1.1.0/b"),
        ),
        (
            "migrations/v1.1.0/a.toml".to_owned(),
            appender("a", None, "before", "1.1.0/a"),
        ),
        (
            "migrations/v1.1.0/skipped.toml".to_owned(),
            appender("skipped", Some("<1.0.0"), "before", "1.1.0/skipped"),
        ),
        (
            "migrations/v1.1.0/kept.toml".to_owned(),
            appender("kept", Some(">=1.0.0, <1.1.0"), "before", "1.1.0/kept"),
        ),
        (
            "migrations/v1.10.0/ten.toml".to_owned(),
            appender("ten", None, "before", "1.10.0/ten"),
        ),
        (
            "migrations/v2.0.0/c.toml".to_owned(),
            appender("c", None, "before", "2.0.0/c"),
        ),
        (
            "migrations/v2.0.0/after.toml".to_owned(),
            appender("after", None, "after", "2.0.0/after"),
        ),
        (
            "migrations/v2.1.0/later.toml".to_owned(),
            appender("later", None, "before", "2.1.0/later"),
        ),
    ]
}

fn borrowed(list: &[(String, String)]) -> Vec<(&str, &str)> {
    list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

#[test]
fn selection_runs_the_migrations_between_the_versions_in_order() -> Test {
    let owned = base_migrations();
    let layer = layer_at("base", "2.0.0", &borrowed(&owned))?;
    let changes = [LayerChange {
        layer: &layer,
        old_version: "1.0.0",
    }];
    let selected = select_migrations(&changes)?;
    let origins: Vec<String> = selected.iter().map(Selected::origin).collect();
    assert_eq!(
        origins,
        [
            "base/1.1.0/a",
            "base/1.1.0/b",
            "base/1.1.0/kept",
            "base/1.10.0/ten",
            "base/2.0.0/after",
            "base/2.0.0/c",
        ],
        "not v1.0.0 (not newer than the old), not v2.1.0 (newer than the new), not `skipped` \
         (its `from` excludes 1.0.0), 1.10.0 after 1.1.0 (numbers, not text), version then id"
    );

    // The phases run apart, each in that order.
    let files = tree_of(&[("log.txt", "")]);
    let mut tree = Tree::new(&files);
    let before = run_migrations(&mut tree, &selected, Phase::Before)?;
    assert_eq!(before.len(), 5);
    assert_eq!(
        tree.read("log.txt")?
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        Some("1.1.0/a;1.1.0/b;1.1.0/kept;1.10.0/ten;2.0.0/c;".to_owned())
    );
    let after = run_migrations(&mut tree, &selected, Phase::After)?;
    assert_eq!(after.len(), 1);
    assert_eq!(
        tree.read("log.txt")?
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        Some("1.1.0/a;1.1.0/b;1.1.0/kept;1.10.0/ten;2.0.0/c;2.0.0/after;".to_owned())
    );
    Ok(())
}

#[test]
fn a_layer_that_does_not_change_version_or_goes_back_runs_nothing() -> Test {
    let owned = base_migrations();
    let layer = layer_at("base", "2.0.0", &borrowed(&owned))?;
    for old in ["2.0.0", "2.5.0"] {
        let selected = select_migrations(&[LayerChange {
            layer: &layer,
            old_version: old,
        }])?;
        assert!(selected.is_empty(), "from {old}");
    }
    // From the version below a migration: `from` is matched against the old version.
    let selected = select_migrations(&[LayerChange {
        layer: &layer,
        old_version: "1.1.0",
    }])?;
    let origins: Vec<String> = selected.iter().map(Selected::origin).collect();
    assert_eq!(
        origins,
        ["base/1.10.0/ten", "base/2.0.0/after", "base/2.0.0/c"]
    );
    Ok(())
}

#[test]
fn within_a_phase_the_layers_run_in_the_order_of_the_shape() -> Test {
    let second = [(
        "migrations/v1.1.0/a.toml".to_owned(),
        appender("a", None, "before", "kit 1.1.0/a"),
    )];
    let first = [(
        "migrations/v2.0.0/z.toml".to_owned(),
        appender("z", None, "before", "base 2.0.0/z"),
    )];
    let base = layer_at("base", "2.0.0", &borrowed(&first))?;
    let kit = layer_at("kit", "2.0.0", &borrowed(&second))?;
    let selected = select_migrations(&[
        LayerChange {
            layer: &base,
            old_version: "1.0.0",
        },
        LayerChange {
            layer: &kit,
            old_version: "1.0.0",
        },
    ])?;
    let origins: Vec<String> = selected.iter().map(Selected::origin).collect();
    assert_eq!(origins, ["base/2.0.0/z", "kit/1.1.0/a"]);
    Ok(())
}

#[test]
fn a_layer_with_migrations_needs_versions_it_can_compare() -> Test {
    let owned = [(
        "migrations/v2.0.0/c.toml".to_owned(),
        appender("c", None, "before", "c"),
    )];
    let layer = layer_at("base", "2.0.0-rc.1", &borrowed(&owned))?;
    let error = select_migrations(&[LayerChange {
        layer: &layer,
        old_version: "1.0.0",
    }])
    .err()
    .ok_or("selected")?;
    assert_eq!(error.diagnostic.code, "CBK-0420", "{error}");
    // A layer without migrations may carry any version.
    let plain = layer_at("kit", "next", &[])?;
    assert!(
        select_migrations(&[LayerChange {
            layer: &plain,
            old_version: "also-next",
        }])?
        .is_empty()
    );
    Ok(())
}
