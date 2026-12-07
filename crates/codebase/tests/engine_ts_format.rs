//! MIS-0101: TypeScript has two engines of `format`, `oxfmt` and `prettier`, rendered from the
//! same settings, and switching from one to the other changes one line of the contract.
//!
//! Offline. What the tools print is read from the output captured from the real tools
//! (`crates/codebase-diagnostic/tests/fixtures/`), through the parser and the options each engine
//! file names. The real tools run in `oxfmt_real.rs` and `prettier_real.rs`, with
//! `CODEBASE_NETWORK_TESTS=1`.

mod support;

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_contract::{EngineFile, Mode, parse_engine};
use codebase_diagnostic::named::{self, Context};
use codebase_diagnostic::{Diagnostic, stamp};
use serde_json::Value;
use support::engines::write;
use support::{Scratch, code, codebase, copy_dir, err, git, out, repo_root, sha256};

type Test = Result<(), Box<dyn Error>>;

const ENGINES: [(&str, &str, &str); 2] = [
    ("oxfmt", "0.82.0", "oxfmtrc.json"),
    ("prettier", "3.10.2", "prettierrc.json"),
];

fn engine_file(name: &str) -> Result<EngineFile, Box<dyn Error>> {
    let path = repo_root().join(format!("layers/ts/engines/{name}.toml"));
    let text = fs::read_to_string(&path)?;
    parse_engine(&text).map_err(|d| format!("{}: {d:?}", path.display()).into())
}

fn diagnostic_fixture(path: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        repo_root()
            .join("crates/codebase-diagnostic/tests/fixtures")
            .join(path),
    )?)
}

/// What the engine `name` makes of `output`, by the parser and the options of its engine file,
/// stamped as the runner stamps it.
fn diagnostics(
    name: &str,
    version: &str,
    output: &[u8],
) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    let engine = engine_file(name)?;
    let table = engine
        .tables
        .get("format")
        .and_then(|modes| modes.get(&Mode::Check))
        .ok_or("no [format.check]")?;
    let parser = table.parse.as_deref().ok_or("no parser")?;
    let parsed = named::parse(parser, &table.parse_options, &Context::default(), output)?;
    Ok(stamp(parsed, "format", name, version))
}

/// The repository of the swap: the layers `base` and `ts`, a package `packages/web` that holds
/// the fixture project `tests/fixtures/ts-format` (two files that neither tool would write), and
/// a contract whose `format` is `engine`, with `settings` and `extra` lines.
fn repository(engine_line: &str, settings: &str, extra: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("ts-format")?;
    let dir = &scratch.0;
    copy_dir(&repo_root().join("layers"), &dir.join("layers"))?;
    copy_dir(
        &repo_root().join("tests/fixtures/ts-format/src"),
        &dir.join("packages/web/src"),
    )?;
    write(
        dir,
        "package.json",
        "{ \"name\": \"swap\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    )?;
    write(
        dir,
        "packages/web/package.json",
        "{ \"name\": \"@swap/web\", \"version\": \"1.0.0\" }\n",
    )?;
    write(
        dir,
        "codebase.toml",
        &contract(engine_line, settings, extra),
    )?;
    git(dir, &["init", "-q"])?;
    let locked = codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

/// The contract of the swap. Both tools and `node` are in the toolchain, so that changing the
/// engine is the only line to change.
fn contract(engine_line: &str, settings: &str, extra: &str) -> String {
    format!(
        "schema = 1\n\
         extends = [\"path:layers/base\", \"path:layers/ts\"]\n\
         \n\
         [toolchain.tools]\n\
         node = \"24.22.3\"\n\
         oxfmt = \"0.82.0\"\n\
         prettier = \"3.10.2\"\n\
         \n\
         [kinds.package]\n\
         paths = [\"packages/*\"]\n\
         requires_capabilities = [\"format\"]\n\
         \n\
         [capabilities.format]\n\
         {engine_line}\n\
         {settings}\n\
         {extra}"
    )
}

const SETTINGS: &str = "settings = { line_width = 80, quotes = \"double\" }";

fn swap_repository(engine: &str) -> Result<Scratch, Box<dyn Error>> {
    repository(&format!("engine = \"{engine}\""), SETTINGS, "")
}

fn explain(dir: &Path) -> Result<Value, Box<dyn Error>> {
    let output = codebase(dir, &["explain", "engine", "format", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    Ok(serde_json::from_str(&out(&output))?)
}

#[test]
fn each_engine_file_is_valid_and_certified_at_one_version() -> Test {
    for (name, version, _) in ENGINES {
        let engine = engine_file(name)?;
        assert_eq!(engine.engine, name);
        assert_eq!(engine.provides, ["format"]);
        assert_eq!(
            engine.tool, name,
            "the tool of the engine is the one of its manifest"
        );
        let certified = engine.certified.ok_or("no certified range")?;
        assert_eq!(
            (certified.min.as_str(), certified.max.as_str()),
            (version, version)
        );
        // `format.check` writes nothing: no flag that fixes.
        let table = engine
            .tables
            .get("format")
            .and_then(|modes| modes.get(&Mode::Check))
            .ok_or("no [format.check]")?;
        assert!(table.run.contains("--list-different"), "{}", table.run);
        assert!(!table.run.contains("--write"), "{}", table.run);
        assert!(table.run.contains("{config}"), "{}", table.run);
        assert!(engine.config.is_some(), "a renderer is named");
        assert!(
            !engine
                .tables
                .get("format")
                .is_some_and(|m| m.contains_key(&Mode::Fix))
        );
    }
    Ok(())
}

#[test]
fn the_ts_layer_sets_oxfmt_as_the_engine_of_format() -> Test {
    let repo = repository("", SETTINGS, "")?;
    let output = codebase(&repo.0, &["capabilities"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert!(
        text.contains("packages/web") && text.contains("oxfmt"),
        "{text}"
    );
    assert!(text.contains("layer"), "decided by a layer: {text}");
    Ok(())
}

#[test]
fn the_captured_output_of_each_tool_gives_one_diagnostic_per_unformatted_file() -> Test {
    for (name, version, _) in ENGINES {
        let output = diagnostic_fixture(&format!("{name}/{name}-{version}-list-different.txt"))?;
        let found = diagnostics(name, version, &output)?;
        let golden: Vec<Diagnostic> = serde_json::from_slice(&diagnostic_fixture(&format!(
            "{name}/{name}-{version}-list-different.golden.json"
        ))?)?;
        assert_eq!(found, golden, "{name}");
        assert_eq!(found.len(), 2, "{name}");
        assert!(
            found
                .iter()
                .all(|d| d.engine == name && d.engine_version == version)
        );
    }
    // What oxfmt prints for a config it cannot read is no diagnostic: the exit code says it.
    let bad = diagnostic_fixture("oxfmt/oxfmt-0.82.0-bad-config.stderr.txt")?;
    assert!(diagnostics("oxfmt", "0.82.0", &bad)?.is_empty());
    Ok(())
}

#[test]
fn both_engines_report_the_same_paths_and_the_same_severity() -> Test {
    let mut seen: Vec<BTreeSet<(String, String)>> = Vec::new();
    let mut all: Vec<Vec<Diagnostic>> = Vec::new();
    for (name, version, _) in ENGINES {
        let output = diagnostic_fixture(&format!("{name}/{name}-{version}-list-different.txt"))?;
        let found = diagnostics(name, version, &output)?;
        seen.push(
            found
                .iter()
                .map(|d| (d.path.clone(), format!("{:?}", d.severity)))
                .collect(),
        );
        all.push(found);
    }
    assert_eq!(seen.first(), seen.get(1));
    let expected: BTreeSet<String> = ["src/lib/long_line.ts", "src/single_quotes.ts"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let paths: BTreeSet<String> = seen
        .first()
        .ok_or("nothing seen")?
        .iter()
        .map(|(path, _)| path.clone())
        .collect();
    assert_eq!(paths, expected);
    // Everything but the name and the version of the engine is the same, field by field.
    let (oxfmt, prettier) = (
        all.first().ok_or("no oxfmt")?,
        all.get(1).ok_or("no prettier")?,
    );
    for (a, b) in oxfmt.iter().zip(prettier) {
        let mut b = b.clone();
        b.engine.clone_from(&a.engine);
        b.engine_version.clone_from(&a.engine_version);
        assert_eq!(*a, b);
    }
    Ok(())
}

#[test]
fn the_rendered_config_of_each_engine_is_its_golden() -> Test {
    for (name, _, file) in ENGINES {
        let repo = swap_repository(name)?;
        let json = explain(&repo.0)?;
        let project = json
            .pointer("/projects/0")
            .ok_or("no project in the explanation")?;
        assert_eq!(project["engine"], name);
        let golden = fs::read(repo_root().join("tests/golden/ts-format").join(file))?;
        let digest = sha256(&golden);
        assert_eq!(project["config"]["digest"], digest.as_str(), "{name}");
        assert_eq!(
            project["config"]["path"],
            format!(".codebase/engines/{name}/{digest}/{file}"),
            "{name}"
        );
        // The settings became the keys the two tools share.
        let keys: Vec<&str> = project["settings"]
            .as_array()
            .ok_or("no settings")?
            .iter()
            .filter_map(|s| s["key"].as_str())
            .collect();
        assert_eq!(keys, ["printWidth", "singleQuote"], "{name}");
        // Nothing is written by an explanation.
        assert!(!repo.0.join(".codebase/engines").exists());
    }
    Ok(())
}

#[test]
fn the_two_goldens_say_the_same_thing() -> Test {
    let read = |file: &str| -> Result<Value, Box<dyn Error>> {
        Ok(serde_json::from_slice(&fs::read(
            repo_root().join("tests/golden/ts-format").join(file),
        )?)?)
    };
    assert_eq!(read("oxfmtrc.json")?, read("prettierrc.json")?);
    assert_eq!(
        read("oxfmtrc.json")?,
        serde_json::json!({ "printWidth": 80, "singleQuote": false })
    );
    Ok(())
}

#[test]
fn switching_the_engine_changes_one_line_of_the_contract_and_nothing_else() -> Test {
    let one = contract("engine = \"oxfmt\"", SETTINGS, "");
    let two = contract("engine = \"prettier\"", SETTINGS, "");
    let changed: Vec<(&str, &str)> = one
        .lines()
        .zip(two.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(one.lines().count(), two.lines().count());
    assert_eq!(changed, [("engine = \"oxfmt\"", "engine = \"prettier\"")]);
    // Both contracts plan the same task for the same project, with the engine each names.
    let mut seen = Vec::new();
    for engine in ["oxfmt", "prettier"] {
        let repo = swap_repository(engine)?;
        let plan = codebase(&repo.0, &["plan", "format"])?;
        assert_eq!(code(&plan), 0, "{}{}", out(&plan), err(&plan));
        let json = explain(&repo.0)?;
        let project = json.pointer("/projects/0").ok_or("no project")?.clone();
        seen.push((engine, project));
    }
    for (engine, project) in &seen {
        assert_eq!(project["project"], "packages/web");
        assert_eq!(project["engine"], *engine);
        assert_eq!(
            project["pin"],
            if *engine == "oxfmt" {
                "0.82.0"
            } else {
                "3.10.2"
            }
        );
        let command = project["command"].as_str().ok_or("no command")?;
        assert!(command.contains("--list-different"), "{command}");
        assert!(command.contains(".codebase/engines/"), "{command}");
    }
    // What the settings became is the same for both, key by key.
    let keys = |engine: usize| -> Vec<(Value, Value)> {
        seen.get(engine)
            .and_then(|(_, p)| p["settings"].as_array())
            .map(|list| {
                list.iter()
                    .map(|s| (s["key"].clone(), s["rendered"].clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(keys(0), keys(1));
    assert_eq!(keys(0).len(), 2);
    Ok(())
}

#[test]
fn auto_line_endings_are_refused_for_oxfmt_and_accepted_for_prettier() -> Test {
    let settings = "settings = { line_width = 80, quotes = \"double\", line_endings = \"auto\" }";
    let repo = repository("engine = \"oxfmt\"", settings, "")?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    let text = err(&output);
    assert!(text.contains("CBK-0666"), "{text}");
    for word in ["oxfmt-json", "line_endings", "auto"] {
        assert!(text.contains(word), "{word} in {text}");
    }
    assert!(
        !repo.0.join(".codebase/engines").exists(),
        "a plan writes nothing"
    );
    // The same settings, the one line changed: prettier reads `auto`.
    let repo = repository("engine = \"prettier\"", settings, "")?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn a_setting_outside_the_vocabulary_and_a_key_set_twice_are_refused_for_both() -> Test {
    for engine in ["oxfmt", "prettier"] {
        let repo = repository(
            &format!("engine = \"{engine}\""),
            "settings = { line_widht = 80 }",
            "",
        )?;
        let output = codebase(&repo.0, &["plan", "format"])?;
        assert_eq!(code(&output), 1, "{engine}: {}", err(&output));
        assert!(err(&output).contains("CBK-0665"), "{}", err(&output));
        assert!(
            err(&output).contains("line_width"),
            "the closest: {}",
            err(&output)
        );
        let repo = repository(
            &format!("engine = \"{engine}\""),
            "settings = { line_width = 80 }\nnative = { printWidth = 90 }",
            "",
        )?;
        let output = codebase(&repo.0, &["plan", "format"])?;
        assert_eq!(code(&output), 1, "{engine}: {}", err(&output));
        assert!(err(&output).contains("CBK-0667"), "{}", err(&output));
        assert!(err(&output).contains("printWidth"), "{}", err(&output));
    }
    Ok(())
}

#[test]
fn native_and_a_native_file_are_carried_in_json_and_a_toml_file_is_refused() -> Test {
    let extra = "";
    let settings = "settings = { line_width = 80 }\n\
                    native = { semi = false }\n\
                    native_file = \"tools/format.json\"";
    let repo = repository("engine = \"prettier\"", settings, extra)?;
    // The file is read when the task is made: it is not there yet.
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("CBK-0668"), "{}", err(&output));
    write(
        &repo.0,
        "tools/format.json",
        "{ \"trailingComma\": \"none\" }\n",
    )?;
    let json = explain(&repo.0)?;
    let native = json
        .pointer("/projects/0/native")
        .and_then(Value::as_array)
        .ok_or("no native")?;
    let found: Vec<(&str, &str)> = native
        .iter()
        .filter_map(|n| Some((n["key"].as_str()?, n["source"].as_str()?)))
        .collect();
    assert_eq!(
        found,
        [("semi", "native"), ("trailingComma", "native_file")]
    );
    // A file in the syntax of another tool's config is not read.
    write(&repo.0, "tools/format.json", "printWidth = 90\n")?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("CBK-0668"), "{}", err(&output));
    assert!(
        err(&output).contains("JSON"),
        "the syntax is named: {}",
        err(&output)
    );
    Ok(())
}

#[test]
fn explain_lists_the_config_files_each_tool_would_have_read() -> Test {
    for (engine, file) in [("oxfmt", ".oxfmtrc.json"), ("prettier", ".prettierrc")] {
        let repo = swap_repository(engine)?;
        write(&repo.0, &format!("packages/web/{file}"), "{}\n")?;
        let json = explain(&repo.0)?;
        let ignored: Vec<&str> = json
            .pointer("/projects/0/ignored")
            .and_then(Value::as_array)
            .ok_or("no ignored list")?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            ignored.iter().any(|f| f.ends_with(file)),
            "{engine}: {ignored:?}"
        );
    }
    Ok(())
}
