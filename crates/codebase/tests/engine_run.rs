//! MIS-0098 K3: `codebase run format` runs the engine of the capability as a task of the
//! graph, parses what it printed with the parser of the adapter, prints the diagnostics after
//! the summary and writes them in the run JSON (`codebase-run/1`, `diagnostics`). The exit code
//! is the task's, never the report's; a parse error is CBK-0661; a hit prints what the run
//! printed; a SARIF result with no file is read at `codebase.toml`.
//!
//! Two kinds of fixtures: the official layers `base` and `rust` on a crate with a file that
//! `rustfmt` would change (this test needs `rustup` with the pinned toolchain: it fails without
//! it, it is not skipped), and a layer written here whose engines are `sh -c` one-liners.

mod support;

use std::error::Error;
use std::path::Path;

use serde_json::Value;
use support::engines::{codebase_in_home, layer_files, repository_with, write};
use support::{Scratch, code, copy_dir, err, git, out, repo_root};

type Test = Result<(), Box<dyn Error>>;

/// The engines of the fixture layer `fx-run`: each runs a script of `fx/` in the project's
/// directory (`../../fx/<name>.sh`).
fn run_layer() -> Vec<(String, String)> {
    let engine = |name: &str, script: &str, parse: &str| {
        (
            format!("engines/{name}.toml"),
            format!(
                "schema = 1\nengine = \"{name}\"\nprovides = [\"format\"]\ntool = \"rust\"\nselects = [\"**/*.txt\"]\n\n\
                 [format.check]\nrun = \"sh ../../fx/{script}.sh\"\nfiles = \"project\"\n{parse}\n"
            ),
        )
    };
    let mut all = layer_files("fx-run", &[]);
    all.extend([
        engine("fmt-diff", "diff", "parse = \"unified-diff\""),
        engine("fmt-clean", "clean", "parse = \"unified-diff\""),
        engine("fmt-garbage", "garbage-fail", "parse = \"unified-diff\""),
        engine("fmt-garbage-pass", "garbage-pass", "parse = \"unified-diff\""),
        engine(
            "fmt-warn",
            "warn",
            "parse = \"regex\"\nparse_options = { pattern = \"^(?P<path>[^:]+):(?P<line>[0-9]+): (?P<message>.*)$\" }",
        ),
        engine("fmt-sarif", "sarif", "parse = \"sarif\""),
    ]);
    all
}

const SCRIPTS: [(&str, &str); 6] = [
    (
        "fx/diff.sh",
        "printf 'Diff in %s/notes.txt:1:\\n-hello\\n+Hello\\n' \"$PWD\"\nexit 1\n",
    ),
    ("fx/clean.sh", "exit 0\n"),
    ("fx/garbage-fail.sh", "echo this is not a diff\nexit 1\n"),
    ("fx/garbage-pass.sh", "echo this is not a diff\n"),
    ("fx/warn.sh", "echo 'notes.txt:1: trailing blanks'\n"),
    (
        "fx/sarif.sh",
        "echo '{\"version\":\"2.1.0\",\"runs\":[{\"results\":[{\"ruleId\":\"R1\",\"message\":{\"text\":\"repository level\"}}]}]}'\nexit 1\n",
    ),
];

fn contract(engine: &str) -> String {
    format!(
        "[kinds.req]\npaths = [\"packages/a\"]\nrequires_capabilities = [\"format\"]\n\n\
         [kinds.req.capabilities.format]\nengine = \"{engine}\"\n"
    )
}

struct Rig {
    repo: Scratch,
    home: Scratch,
}

impl Rig {
    fn new(engine: &str) -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            repo: repository_with(
                &["a"],
                &[("fx-run", run_layer())],
                &contract(engine),
                &SCRIPTS,
            )?,
            home: Scratch::new("engine-home")?,
        })
    }

    fn run(&self, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
        let mut all = vec!["run"];
        all.extend_from_slice(args);
        codebase_in_home(&self.repo.0, &self.home.0, &all)
    }
}

fn both(output: &std::process::Output) -> String {
    format!("{}{}", out(output), err(output))
}

fn run_json(path: &Path) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

fn task<'v>(document: &'v Value, id: &str) -> Result<&'v Value, Box<dyn Error>> {
    document["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == id))
        .ok_or_else(|| format!("no task {id} in {document}").into())
}

fn validates(document: &Value) -> Test {
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(
        repo_root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let problems: Vec<String> = validator
        .iter_errors(document)
        .map(|e| e.to_string())
        .collect();
    assert!(problems.is_empty(), "{problems:?}");
    Ok(())
}

#[test]
fn a_failing_engine_prints_its_diagnostic_after_the_summary() -> Test {
    let rig = Rig::new("fmt-diff")?;
    let json = rig.repo.0.join("run.json");
    let output = rig.run(&["format", "--json", &json.to_string_lossy()])?;
    assert_eq!(code(&output), 1, "{}", both(&output));
    let text = both(&output);
    assert!(text.contains("packages/a/notes.txt:1"), "{text}");
    assert!(text.contains("engine: fmt-diff"), "{text}");
    let summary = text.find("packages/a#format").unwrap_or(usize::MAX);
    let diagnostic = text.find("--> packages/a/notes.txt").unwrap_or(0);
    assert!(
        summary < diagnostic,
        "the diagnostics come after the summary: {text}"
    );

    let document = run_json(&json)?;
    validates(&document)?;
    let diagnostics = task(&document, "packages/a#format")?["diagnostics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(diagnostics.len(), 1, "{document}");
    assert_eq!(diagnostics[0]["path"], "packages/a/notes.txt");
    assert_eq!(diagnostics[0]["range"]["line"], 1);
    assert_eq!(diagnostics[0]["capability"], "format");
    assert_eq!(diagnostics[0]["engine"], "fmt-diff");
    Ok(())
}

#[test]
fn a_clean_engine_exits_0_with_no_diagnostics() -> Test {
    let rig = Rig::new("fmt-clean")?;
    let json = rig.repo.0.join("run.json");
    let output = rig.run(&["format", "--json", &json.to_string_lossy()])?;
    assert_eq!(code(&output), 0, "{}", both(&output));
    assert!(!both(&output).contains("-->"), "{}", both(&output));
    let document = run_json(&json)?;
    validates(&document)?;
    assert!(
        task(&document, "packages/a#format")?
            .get("diagnostics")
            .is_none()
    );
    Ok(())
}

#[test]
fn an_output_that_is_not_parsed_is_cbk_0661_and_keeps_the_exit_code() -> Test {
    for (engine, expected) in [("fmt-garbage", 1), ("fmt-garbage-pass", 0)] {
        let rig = Rig::new(engine)?;
        let output = rig.run(&["format"])?;
        let text = both(&output);
        assert_eq!(code(&output), expected, "{engine}: {text}");
        assert!(text.contains("CBK-0661"), "{engine}: {text}");
        for word in [engine, "unified-diff", "1.93.0"] {
            assert!(text.contains(word), "{word} in {text}");
        }
    }
    Ok(())
}

#[test]
fn a_sarif_result_with_no_file_is_read_at_codebase_toml() -> Test {
    let rig = Rig::new("fmt-sarif")?;
    let json = rig.repo.0.join("run.json");
    let output = rig.run(&["format", "--json", &json.to_string_lossy()])?;
    assert_eq!(code(&output), 1, "{}", both(&output));
    let document = run_json(&json)?;
    let diagnostics = task(&document, "packages/a#format")?["diagnostics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(diagnostics.len(), 1, "{document}");
    assert_eq!(diagnostics[0]["path"], "codebase.toml");
    assert_eq!(diagnostics[0]["range"]["line"], 1);
    assert_eq!(diagnostics[0]["range"]["column"], 1);
    assert!(
        diagnostics[0]["detail"]
            .as_str()
            .is_some_and(|d| d.contains("no file")),
        "{document}"
    );
    Ok(())
}

#[test]
fn a_second_run_is_a_hit_and_prints_the_same_diagnostics() -> Test {
    let rig = Rig::new("fmt-warn")?;
    let first_json = rig.repo.0.join("first.json");
    let second_json = rig.repo.0.join("second.json");
    let first = rig.run(&["format", "--cache", "--json", &first_json.to_string_lossy()])?;
    assert_eq!(code(&first), 0, "{}", both(&first));
    assert!(both(&first).contains("notes.txt"), "{}", both(&first));
    let second = rig.run(&[
        "format",
        "--cache",
        "--json",
        &second_json.to_string_lossy(),
    ])?;
    assert_eq!(code(&second), 0, "{}", both(&second));
    let (one, two) = (run_json(&first_json)?, run_json(&second_json)?);
    assert_eq!(task(&one, "packages/a#format")?["cache"]["status"], "miss");
    assert_eq!(task(&two, "packages/a#format")?["cache"]["status"], "hit");
    let before = &task(&one, "packages/a#format")?["diagnostics"];
    let after = &task(&two, "packages/a#format")?["diagnostics"];
    assert_eq!(before.as_array().map(Vec::len), Some(1), "{one}");
    assert_eq!(before, after);
    validates(&two)?;
    Ok(())
}

// ------------------------------------------------------------ the official rustfmt engine

/// The official layers on a workspace whose crate `x` holds a file `rustfmt` would change.
fn rust_repository(formatted: bool) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("rustfmt-engine")?;
    let dir = &scratch.0;
    copy_dir(&repo_root().join("layers"), &dir.join("layers"))?;
    write(
        dir,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/x\"]\nresolver = \"2\"\n",
    )?;
    write(
        dir,
        "crates/x/Cargo.toml",
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )?;
    write(
        dir,
        "crates/x/src/lib.rs",
        if formatted {
            "pub fn f() -> u8 {\n    1\n}\n"
        } else {
            "pub fn f(  )->u8{1}\n"
        },
    )?;
    write(
        dir,
        "rust-toolchain.toml",
        &std::fs::read_to_string(repo_root().join("rust-toolchain.toml"))?,
    )?;
    write(
        dir,
        "codebase.toml",
        "schema = 1\nextends = [\"path:layers/base\", \"path:layers/rust\"]\n\n\
         [toolchain]\nrust = { from = \"rust-toolchain.toml\" }\n\n\
         [ecosystems.cargo]\nprojects = \"members\"\n\n\
         [kinds.library]\npaths = [\"crates/*\"]\nlanguage = \"rust\"\nrequires_capabilities = [\"format\"]\n",
    )?;
    git(dir, &["init", "-q"])?;
    let locked = support::codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

#[test]
fn rustfmt_reports_one_diagnostic_per_hunk_at_the_right_line() -> Test {
    let repo = rust_repository(false)?;
    let home = Scratch::new("engine-home")?;
    let json = repo.0.join("run.json");
    let output = codebase_in_home(
        &repo.0,
        &home.0,
        &["run", "format", "--json", &json.to_string_lossy()],
    )?;
    let text = both(&output);
    assert_eq!(code(&output), 1, "{text}");
    assert!(text.contains("crates/x/src/lib.rs"), "{text}");
    assert!(text.contains("rustfmt"), "{text}");
    let document = run_json(&json)?;
    validates(&document)?;
    let diagnostics = task(&document, "crates/x#format")?["diagnostics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(diagnostics.len(), 1, "{document}");
    assert_eq!(diagnostics[0]["path"], "crates/x/src/lib.rs");
    assert_eq!(diagnostics[0]["range"]["line"], 1);
    assert_eq!(diagnostics[0]["engine"], "rustfmt");
    assert_eq!(diagnostics[0]["engine_version"], "1.93.0");
    // It checks and writes nothing.
    assert_eq!(
        std::fs::read_to_string(repo.0.join("crates/x/src/lib.rs"))?,
        "pub fn f(  )->u8{1}\n"
    );
    Ok(())
}

#[test]
fn rustfmt_on_a_formatted_crate_passes() -> Test {
    let repo = rust_repository(true)?;
    let home = Scratch::new("engine-home")?;
    let output = codebase_in_home(&repo.0, &home.0, &["run", "format"])?;
    assert_eq!(code(&output), 0, "{}", both(&output));
    assert!(!both(&output).contains("-->"), "{}", both(&output));
    Ok(())
}
