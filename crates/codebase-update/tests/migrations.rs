//! Milestone J1 acceptance check (MIS-0013): the migration operations and the selection.
//!
//! Every directory `tests/fixtures/migrations/<op>/<case>/` holds `before/`, `migration.toml`
//! and `after/`, written by hand. The migration is applied to `before/` and must give `after/`
//! byte for byte; applying it again to `after/` must change nothing. The refusals and the
//! selection below are written from `work/missions/MIS-0013-migrations.md`.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_model::MemorySource;
use codebase_template::{AnswersFile, Layer, Phase, parse_migration};
use codebase_update::{Workspace, run_migrations, select};

type Test = Result<(), Box<dyn Error>>;
type Files = BTreeMap<String, Vec<u8>>;

const ANSWERS: &str = ".codebase/answers.toml";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/migrations")
}

fn read_tree(dir: &Path) -> Result<Files, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, out: &mut Files) -> Result<(), Box<dyn Error>> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(root, &path, out)?;
            } else {
                let relative = path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut out = Files::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

fn record_of(files: &Files) -> Result<AnswersFile, Box<dyn Error>> {
    match files.get(ANSWERS) {
        Some(bytes) => Ok(AnswersFile::parse(&String::from_utf8(bytes.clone())?)?),
        None => Ok(AnswersFile::default()),
    }
}

/// The error text of a failed run, or the files it gave.
fn apply(
    files: &Files,
    record: &mut AnswersFile,
    case: &str,
    text: &str,
) -> Result<(Files, usize), Box<dyn Error>> {
    let migration = parse_migration(&format!("migrations/v1.0.0/{case}.toml"), text)?;
    let read = |path: &str| -> Result<Option<Vec<u8>>, String> { Ok(files.get(path).cloned()) };
    let list = |dir: &str| -> Result<Vec<String>, String> {
        let prefix = format!("{dir}/");
        Ok(files
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .cloned()
            .collect())
    };
    let mut workspace = Workspace::new(&read, &list);
    let selected = [codebase_update::Selected {
        layer: "demo",
        migration: &migration,
    }];
    let executed = run_migrations(&mut workspace, &selected, &mut record.projects)?;
    let mut out = files.clone();
    for (path, content) in workspace.changes() {
        match content {
            Some(bytes) => {
                out.insert(path.clone(), bytes.clone());
            }
            None => {
                out.remove(path);
            }
        }
    }
    Ok((out, executed.len()))
}

#[test]
fn every_fixture_gives_its_after_tree_and_is_idempotent() -> Test {
    let mut cases = 0;
    for op in fs::read_dir(fixtures())? {
        let op = op?.path();
        if !op.is_dir() {
            continue;
        }
        for case in fs::read_dir(&op)? {
            let case = case?.path();
            let name = case
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("case name")?
                .to_owned();
            let label = format!(
                "{}/{name}",
                op.file_name().and_then(|n| n.to_str()).unwrap_or("")
            );
            let migration = fs::read_to_string(case.join("migration.toml"))?;
            let before = read_tree(&case.join("before"))?;
            let after = read_tree(&case.join("after"))?;

            let mut record = record_of(&before)?;
            let (mut got, executed) = apply(&before, &mut record, &name, &migration)?;
            if before != after {
                assert!(executed > 0, "{label}: nothing was executed");
            }
            // The answers file is compared as data: the command rewrites it, it is not a step's
            // text. Every other file must be equal byte for byte.
            let expected_record = record_of(&after)?;
            assert_eq!(record, expected_record, "{label}: the records");
            got.remove(ANSWERS);
            let mut want = after.clone();
            want.remove(ANSWERS);
            assert_eq!(
                got.keys().collect::<Vec<_>>(),
                want.keys().collect::<Vec<_>>(),
                "{label}: the files"
            );
            for (path, bytes) in &want {
                assert_eq!(
                    String::from_utf8_lossy(got.get(path).ok_or("file")?),
                    String::from_utf8_lossy(bytes),
                    "{label}: {path}"
                );
                assert_eq!(got.get(path), Some(bytes), "{label}: {path} byte for byte");
            }

            // Again, on the result: nothing changes and nothing is reported.
            let mut again = expected_record.clone();
            let (twice, executed) = apply(&after, &mut again, &name, &migration)?;
            assert_eq!(executed, 0, "{label}: the second run executed a step");
            assert_eq!(twice, after, "{label}: the second run changed a file");
            assert_eq!(
                again, expected_record,
                "{label}: the second run changed the record"
            );
            cases += 1;
        }
    }
    assert!(cases >= 19, "only {cases} fixtures");
    Ok(())
}

fn refusal(text: &str) -> Result<(String, Option<u32>, String), Box<dyn Error>> {
    match parse_migration("migrations/v1.0.0/m.toml", text) {
        Ok(_) => Err("the migration was accepted".into()),
        Err(error) => Ok((
            error.diagnostic.code.to_owned(),
            error.diagnostic.location.map(|at| at.line),
            error.to_string(),
        )),
    }
}

fn migration_with(step: &str) -> String {
    format!("id = \"m\"\nphase = \"before\"\n\n[[step]]\n{step}\n")
}

#[test]
fn a_path_that_leaves_the_repository_is_refused() -> Test {
    for step in [
        "op = \"move\"\nfrom = \"a\"\nto = \"/etc/passwd\"",
        "op = \"move\"\nfrom = \"/etc/passwd\"\nto = \"a\"",
        "op = \"move\"\nfrom = \"a\"\nto = \"C:/Users/x\"",
        "op = \"delete\"\npath = \"\\\\\\\\server\\\\share\"",
        "op = \"delete\"\npath = \"../outside\"",
        "op = \"move\"\nfrom = \"a\"\nto = \"docs/../../b\"",
        "op = \"delete\"\npath = \"a/..\"",
        "op = \"toml_set\"\nfile = \"../codebase.toml\"\npath = \"a\"\nvalue = 1",
        "op = \"replace_regex\"\nfile = \"/x\"\npattern = \"a\"\nreplacement = \"b\"",
        "op = \"rename_project\"\nfrom = \"apps/a\"\nto = \"../b\"",
    ] {
        let (code, _, text) = refusal(&migration_with(step))?;
        assert_eq!(code, "CBK-0400", "{step}");
        assert!(text.contains("migrations/v1.0.0/m.toml"), "{step}: {text}");
    }
    Ok(())
}

#[test]
fn a_path_under_git_or_the_update_state_is_refused() -> Test {
    for step in [
        "op = \"delete\"\npath = \".git/config\"",
        "op = \"delete\"\npath = \".git\"",
        "op = \"move\"\nfrom = \"a\"\nto = \".git/hooks/pre-commit\"",
        "op = \"toml_set\"\nfile = \".git/config\"\npath = \"a\"\nvalue = 1",
        "op = \"delete\"\npath = \".codebase/update/state.toml\"",
        "op = \"move\"\nfrom = \"a\"\nto = \".codebase/update\"",
    ] {
        let (code, _, text) = refusal(&migration_with(step))?;
        assert_eq!(code, "CBK-0400", "{step}");
        assert!(text.contains("migrations/v1.0.0/m.toml"), "{step}: {text}");
    }
    // `.codebase/answers.toml` and a name that only starts like `.git` are ordinary paths.
    for step in [
        "op = \"delete\"\npath = \".github/old.yml\"",
        "op = \"delete\"\npath = \".gitignore\"",
        "op = \"delete\"\npath = \".codebase/other\"",
    ] {
        parse_migration("migrations/v1.0.0/m.toml", &migration_with(step))?;
    }
    Ok(())
}

#[test]
fn a_command_step_has_its_own_code() -> Test {
    let (code, _, text) = refusal(&migration_with("op = \"command\"\nrun = \"echo hello\""))?;
    assert_eq!(code, "CBK-0419");
    assert!(text.contains("migrations/v1.0.0/m.toml"), "{text}");
    // Whatever the step also says.
    let (code, _, _) = refusal(&migration_with(
        "op = \"command\"\nrun = \"echo hello\"\ntrust = \"exec\"",
    ))?;
    assert_eq!(code, "CBK-0419");
    Ok(())
}

#[test]
fn an_unknown_key_is_refused_with_its_line() -> Test {
    let top =
        "id = \"m\"\nphase = \"before\"\nnote = \"x\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n";
    let (code, line, text) = refusal(top)?;
    assert_eq!(code, "CBK-0400");
    assert_eq!(line, Some(3), "{text}");
    assert!(text.contains("migrations/v1.0.0/m.toml"), "{text}");

    let step =
        "id = \"m\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\nforce = true\n";
    let (code, line, text) = refusal(step)?;
    assert_eq!(code, "CBK-0400");
    assert_eq!(line, Some(7), "{text}");

    let second = "id = \"m\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n\n[[step]]\nop = \"move\"\nfrom = \"a\"\nto = \"b\"\nmode = \"copy\"\n";
    let (code, line, text) = refusal(second)?;
    assert_eq!(code, "CBK-0400");
    assert_eq!(line, Some(12), "{text}");

    // A key of another operation is unknown too.
    let (code, line, _) = refusal(&migration_with(
        "op = \"delete\"\npath = \"a\"\nfile = \"b\"",
    ))?;
    assert_eq!(code, "CBK-0400");
    assert_eq!(line, Some(7));
    Ok(())
}

#[test]
fn a_malformed_migration_is_refused() -> Test {
    for text in [
        // an operation that does not exist
        migration_with("op = \"copy\"\nfrom = \"a\"\nto = \"b\""),
        // a missing field
        migration_with("op = \"move\"\nfrom = \"a\""),
        // the id is not the name of the file
        "id = \"other\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n".to_owned(),
        // phase
        "id = \"m\"\nphase = \"during\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n".to_owned(),
        "id = \"m\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n".to_owned(),
        // from
        "id = \"m\"\nfrom = \"~1.0\"\nphase = \"before\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n"
            .to_owned(),
        // no step
        "id = \"m\"\nphase = \"before\"\n".to_owned(),
        // a pattern that is not a regular expression
        migration_with("op = \"replace_regex\"\nfile = \"a\"\npattern = \"(\"\nreplacement = \"b\""),
        // not TOML
        "id = ".to_owned(),
    ] {
        let (code, _, _) = refusal(&text)?;
        assert_eq!(code, "CBK-0400", "{text}");
    }
    // A directory that is not a version.
    for file in [
        "migrations/v1.1/m.toml",
        "migrations/latest/m.toml",
        "migrations/m.toml",
    ] {
        let text = migration_with("op = \"delete\"\npath = \"a\"");
        assert!(parse_migration(file, &text).is_err(), "{file}");
    }
    // The requirement forms of the contract.
    for from in [
        "<3.3.0",
        "<=1.0.0",
        ">1.0.0",
        ">=1.0.0",
        "=1.0.0",
        ">=1.0.0, <2.0.0",
    ] {
        let text = format!(
            "id = \"m\"\nfrom = \"{from}\"\nphase = \"after\"\n\n[[step]]\nop = \"delete\"\npath = \"a\"\n"
        );
        parse_migration("migrations/v1.0.0/m.toml", &text)?;
    }
    Ok(())
}

fn layer_with(version: &str, migrations: &[(&str, &str)]) -> Result<Layer, Box<dyn Error>> {
    let mut source = MemorySource::new().with(
        "layer.toml",
        format!("name = \"base\"\nversion = \"{version}\"\nschema = 1\n"),
    );
    for (path, text) in migrations {
        source.insert(*path, *text);
    }
    Ok(Layer::load(&source)?)
}

#[test]
fn a_layer_refuses_a_bad_migration_when_it_is_read() -> Test {
    let bad = migration_with("op = \"delete\"\npath = \"/etc\"");
    let Err(error) = layer_with("1.1.0", &[("migrations/v1.1.0/m.toml", &bad)]) else {
        return Err("the layer was accepted".into());
    };
    assert!(error.to_string().contains("CBK-0400"), "{error}");
    assert!(
        error.to_string().contains("migrations/v1.1.0/m.toml"),
        "{error}"
    );

    let command = migration_with("op = \"command\"\nrun = \"echo\"");
    let Err(error) = layer_with("1.1.0", &[("migrations/v1.1.0/m.toml", &command)]) else {
        return Err("the layer was accepted".into());
    };
    assert!(error.to_string().contains("CBK-0419"), "{error}");

    // The README of a layer's `migrations/` is not a migration.
    let layer = layer_with("1.0.0", &[("migrations/README.md", "Docs.\n")])?;
    assert!(layer.migrations().is_empty());
    Ok(())
}

#[test]
fn a_step_that_cannot_apply_is_an_error_naming_the_migration() -> Test {
    let files: Files = BTreeMap::from([
        ("a.txt".to_owned(), b"one\n".to_vec()),
        ("b.txt".to_owned(), b"two\n".to_vec()),
        ("data.toml".to_owned(), b"not = [toml\n".to_vec()),
        ("apps/web/x".to_owned(), b"x\n".to_vec()),
        ("apps/site/y".to_owned(), b"y\n".to_vec()),
    ]);
    let record = AnswersFile::parse(
        "version = 1\n\n[answers]\n\n[project.\"apps/web\"]\nkind = \"app\"\nlayer = \"ts\"\n",
    )?;
    for (name, step) in [
        (
            "a move onto an existing different file",
            "op = \"move\"\nfrom = \"a.txt\"\nto = \"b.txt\"",
        ),
        (
            "a toml_set into a file that is not TOML",
            "op = \"toml_set\"\nfile = \"data.toml\"\npath = \"a.b\"\nvalue = 1",
        ),
        (
            "a json_set into a file that is not JSON",
            "op = \"json_set\"\nfile = \"a.txt\"\npath = \"a.b\"\nvalue = 1",
        ),
        (
            "a rename_project onto an existing directory",
            "op = \"rename_project\"\nfrom = \"apps/web\"\nto = \"apps/site\"",
        ),
    ] {
        let migration = parse_migration(
            "migrations/v1.0.0/clash.toml",
            &migration_with(step).replace("\"m\"", "\"clash\""),
        )?;
        let read = |path: &str| -> Result<Option<Vec<u8>>, String> { Ok(files.get(path).cloned()) };
        let list = |dir: &str| -> Result<Vec<String>, String> {
            let prefix = format!("{dir}/");
            Ok(files
                .keys()
                .filter(|p| p.starts_with(&prefix))
                .cloned()
                .collect())
        };
        let mut workspace = Workspace::new(&read, &list);
        let mut projects = record.projects.clone();
        let selected = [codebase_update::Selected {
            layer: "base",
            migration: &migration,
        }];
        let Err(error) = run_migrations(&mut workspace, &selected, &mut projects) else {
            return Err(format!("{name}: the step applied").into());
        };
        let text = error.to_string();
        assert_eq!(error.diagnostic.code, "CBK-0420", "{name}: {text}");
        assert!(
            text.contains("migrations/v1.0.0/clash.toml"),
            "{name}: {text}"
        );
        assert!(text.contains("base"), "{name}: {text}");
    }
    Ok(())
}

fn ids(selected: &[codebase_update::Selected<'_>]) -> Vec<String> {
    selected
        .iter()
        .map(|s| format!("{}/{}/{}", s.layer, s.migration.version, s.migration.id))
        .collect()
}

fn step() -> &'static str {
    "[[step]]\nop = \"delete\"\npath = \"gone\"\n"
}

fn file(id: &str, from: Option<&str>, phase: &str) -> String {
    let from = from
        .map(|f| format!("from = \"{f}\"\n"))
        .unwrap_or_default();
    format!("id = \"{id}\"\n{from}phase = \"{phase}\"\n\n{}", step())
}

#[test]
fn the_migrations_between_two_versions_run_in_order() -> Test {
    let base = layer_with(
        "2.0.0",
        &[
            (
                "migrations/v1.0.0/too-old.toml",
                &file("too-old", None, "before"),
            ),
            ("migrations/v1.1.0/b.toml", &file("b", None, "before")),
            ("migrations/v1.1.0/a.toml", &file("a", None, "before")),
            (
                "migrations/v1.1.0/needs-newer.toml",
                &file("needs-newer", Some(">=1.1.0"), "before"),
            ),
            ("migrations/v1.10.0/ten.toml", &file("ten", None, "before")),
            (
                "migrations/v2.0.0/z.toml",
                &file("z", Some("<2.0.0"), "before"),
            ),
            (
                "migrations/v2.0.0/after-one.toml",
                &file("after-one", Some(">=1.0.0,<2.0.0"), "after"),
            ),
            (
                "migrations/v2.1.0/future.toml",
                &file("future", None, "before"),
            ),
        ],
    )?;
    let kit = {
        let source = MemorySource::new()
            .with(
                "layer.toml",
                "name = \"kit\"\nversion = \"2.0.0\"\nschema = 1\n",
            )
            .with("migrations/v2.0.0/k.toml", file("k", None, "before"))
            .with(
                "migrations/v1.5.0/early.toml",
                file("early", None, "before"),
            );
        Layer::load(&source)?
    };
    let same = {
        let source = MemorySource::new()
            .with(
                "layer.toml",
                "name = \"same\"\nversion = \"1.0.0\"\nschema = 1\n",
            )
            .with("migrations/v1.0.0/s.toml", file("s", None, "before"));
        Layer::load(&source)?
    };
    let layers = [base, kit, same];
    let old = [("base", "1.0.0"), ("kit", "1.0.0"), ("same", "1.0.0")];

    let before = select(&old, &layers, Phase::Before)?;
    assert_eq!(
        ids(&before),
        [
            "base/1.1.0/a",
            "base/1.1.0/b",
            "base/1.10.0/ten",
            "base/2.0.0/z",
            "kit/1.5.0/early",
            "kit/2.0.0/k",
        ]
    );
    let after = select(&old, &layers, Phase::After)?;
    assert_eq!(ids(&after), ["base/2.0.0/after-one"]);

    // From 1.1.0 the migrations of v1.1.0 are not newer than the old version (`needs-newer`
    // included, whatever its `from` says); `z` still applies, `<2.0.0` holds for 1.1.0.
    let from_11 = select(&[("base", "1.1.0")], &layers[..1], Phase::Before)?;
    assert_eq!(ids(&from_11), ["base/1.10.0/ten", "base/2.0.0/z"]);
    // A layer that is not in the lock has nothing to migrate from.
    let new_layer = select(&[], &layers, Phase::Before)?;
    assert!(new_layer.is_empty());
    // A downgrade runs nothing.
    let down = select(&[("base", "3.0.0")], &layers[..1], Phase::Before)?;
    assert!(down.is_empty());
    Ok(())
}
