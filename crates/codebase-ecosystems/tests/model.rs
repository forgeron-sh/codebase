//! Milestone J1 acceptance check: npm and Cargo workspaces become correct models.
//!
//! Each fixture repository under `tests/fixtures/model/` holds a `codebase.toml`, the
//! manifests of a small repository and the expected model as JSON (`expected.json`). The
//! model is built from bytes through the `FileSource` trait: no disk, no git.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_ecosystems::build_workspace;
use codebase_model::contract::{Contract, Diagnostic, Kind, codes, parse};
use codebase_model::{FileSource, MemorySource, SourceError, Workspace};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn fixture_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/model")
        .join(name)
}

/// Every file of a fixture, with `/` separators on every operating system.
fn load(name: &str) -> Result<MemorySource, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, out: &mut MemorySource) -> Result<(), Box<dyn Error>> {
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
    let root = fixture_dir(name);
    let mut source = MemorySource::new();
    walk(&root, &root, &mut source)?;
    Ok(source)
}

fn contract(name: &str, file: &str) -> Result<(Contract, String), Box<dyn Error>> {
    let text = fs::read_to_string(fixture_dir(name).join(file))?;
    let contract = parse(&text).map_err(|d| format!("{name}/{file}: {d:?}"))?;
    Ok((contract, text))
}

fn build(name: &str, file: &str) -> Result<Workspace, Box<dyn Error>> {
    let (contract, text) = contract(name, file)?;
    let source = load(name)?;
    build_workspace(&contract, Some(&text), &source).map_err(|d| format!("{name}: {d:?}").into())
}

fn json(workspace: &Workspace) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&workspace.to_json())?)
}

fn expected(name: &str, file: &str) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        fixture_dir(name).join(file),
    )?)?)
}

fn golden(name: &str, contract_file: &str, expected_file: &str) -> Test {
    let workspace = build(name, contract_file)?;
    assert_eq!(
        json(&workspace)?,
        expected(name, expected_file)?,
        "{name}: the model differs from {expected_file}\nactual:\n{}",
        workspace.to_json()
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Fixture repositories
// ---------------------------------------------------------------------------------------

#[test]
fn an_npm_workspace_becomes_projects_and_edges() -> Test {
    golden("npm-workspace", "codebase.toml", "expected.json")
}

#[test]
fn a_cargo_workspace_with_one_project_per_member() -> Test {
    golden("cargo-workspace", "codebase.toml", "expected.json")
}

#[test]
fn a_mixed_repository_with_a_declared_cross_ecosystem_edge() -> Test {
    golden("mixed", "codebase.toml", "expected.json")
}

#[test]
fn an_unclassified_directory_is_an_info() -> Test {
    golden("unclassified", "codebase.toml", "expected.json")
}

#[test]
fn an_unclassified_directory_is_a_warning_when_classify_is_all() -> Test {
    golden("unclassified", "strict.toml", "expected-strict.json")
}

#[test]
fn a_folder_without_a_manifest_is_not_a_project() -> Test {
    let workspace = build("unclassified", "codebase.toml")?;
    let value = json(&workspace)?;
    let ids: Vec<&str> = value["projects"]
        .as_array()
        .ok_or("no projects")?
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert!(!ids.contains(&"docs"), "{ids:?}");
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Overlapping kinds: CBK-0103
// ---------------------------------------------------------------------------------------

#[test]
fn overlapping_kinds_are_a_contract_error() -> Test {
    let text = fs::read_to_string(fixture_dir("overlapping-kinds").join("codebase.toml"))?;
    let diagnostics = parse(&text).err().ok_or("the contract should not parse")?;
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == codes::OVERLAPPING_KINDS),
        "{diagnostics:?}"
    );
    Ok(())
}

fn kind(paths: &[&str]) -> Kind {
    Kind {
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        ..Kind::default()
    }
}

#[test]
fn a_path_matching_two_kinds_is_reported_by_the_model_too() -> Test {
    // A contract built in memory skips the static check of `parse`; the model must still
    // refuse a project that two kinds claim.
    let contract = Contract {
        schema: 1,
        kinds: BTreeMap::from([
            ("app".to_owned(), kind(&["apps/*"])),
            ("web".to_owned(), kind(&["apps/web"])),
        ]),
        ..Contract::default()
    };
    let source = load("overlapping-kinds")?;
    let diagnostics = build_workspace(&contract, None, &source)
        .err()
        .ok_or("the model should not build")?;
    let found: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.code == codes::OVERLAPPING_KINDS)
        .collect();
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    let what = &found[0].what;
    assert!(what.contains("apps/web"), "{what}");
    assert!(what.contains("`app`") && what.contains("`web`"), "{what}");
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Errors of the model: manifests and declared edges
// ---------------------------------------------------------------------------------------

fn parse_contract(text: &str) -> Result<Contract, Box<dyn Error>> {
    parse(text).map_err(|d| format!("{d:?}").into())
}

#[test]
fn an_unreadable_manifest_is_an_error_naming_the_file_and_the_line() -> Test {
    let source = MemorySource::new().with(
        "apps/web/package.json",
        "{\n  \"name\": \"web\",\n  \"version\": 1.0.0\n}\n",
    );
    let diagnostics = build_workspace(&parse_contract("schema = 1\n")?, None, &source)
        .err()
        .ok_or("the model should not build")?;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let first = &diagnostics[0];
    assert_eq!(first.code, "CBK-0200");
    assert!(
        first.what.contains("apps/web/package.json"),
        "{}",
        first.what
    );
    assert_eq!(first.location.map(|l| l.line), Some(3), "{first:?}");
    Ok(())
}

#[test]
fn a_depends_on_naming_no_project_is_an_error_with_its_line() -> Test {
    let text = "schema = 1\n\n[project.\"packages/a\"]\ndepends_on = [\"crates:missing\"]\n";
    let source = MemorySource::new()
        .with("packages/a/package.json", "{\"name\":\"a\"}")
        .with("crates/Cargo.toml", "[workspace]\nmembers = [\"x\"]\n")
        .with(
            "crates/x/Cargo.toml",
            "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
        );
    let diagnostics = build_workspace(&parse_contract(text)?, Some(text), &source)
        .err()
        .ok_or("the model should not build")?;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, "CBK-0201");
    assert!(diagnostics[0].what.contains("crates:missing"));
    assert_eq!(diagnostics[0].location.map(|l| l.line), Some(4));
    Ok(())
}

#[test]
fn a_declared_edge_resolves_ids_aliases_and_members() -> Test {
    let text = "schema = 1\n\n[ecosystems.cargo]\nprojects = \"members\"\n\n\
                [project.\"packages/a\"]\ndepends_on = [\"cargo:x\", \"crates/y\", \"crates/z\"]\n";
    let source = MemorySource::new()
        .with("packages/a/package.json", "{\"name\":\"a\"}")
        .with("crates/Cargo.toml", "[workspace]\nmembers = [\"*\"]\n")
        .with("crates/x/Cargo.toml", "[package]\nname = \"x\"\n")
        .with("crates/y/Cargo.toml", "[package]\nname = \"y\"\n")
        .with("crates/z/Cargo.toml", "[package]\nname = \"z\"\n");
    let workspace = build_workspace(&parse_contract(text)?, Some(text), &source)
        .map_err(|d| format!("{d:?}"))?;
    let value = json(&workspace)?;
    let targets: Vec<&str> = value["edges"]
        .as_array()
        .ok_or("no edges")?
        .iter()
        .filter_map(|e| e["to"].as_str())
        .collect();
    assert_eq!(targets, ["crates/x", "crates/y", "crates/z"]);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Manifest details
// ---------------------------------------------------------------------------------------

#[test]
fn npm_workspaces_may_be_an_object_and_lines_survive_crlf() -> Test {
    let root = "{\r\n  \"workspaces\": { \"packages\": [\"libs/*\"] }\r\n}\r\n";
    let a = "{\r\n  \"name\": \"a\",\r\n  \"dependencies\": {\r\n    \"b\": \"*\"\r\n  }\r\n}\r\n";
    let source = MemorySource::new()
        .with("package.json", root)
        .with("libs/a/package.json", a)
        .with(
            "libs/b/package.json",
            "{\"name\":\"b\",\"version\":\"3.1.4\"}",
        );
    let workspace = build_workspace(&parse_contract("schema = 1\n")?, None, &source)
        .map_err(|d| format!("{d:?}"))?;
    let value = json(&workspace)?;
    assert_eq!(value["edges"][0]["from"], "libs/a");
    assert_eq!(value["edges"][0]["to"], "libs/b");
    assert_eq!(value["edges"][0]["source"]["line"], 4);
    Ok(())
}

#[test]
fn a_registry_range_the_workspace_package_does_not_satisfy_is_not_an_edge() -> Test {
    let a = "{\"name\":\"a\",\"dependencies\":{\"b\":\"^2.0.0\",\"c\":\"~1.2\",\"d\":\"latest\"}}";
    let source = MemorySource::new()
        .with("a/package.json", a)
        .with("b/package.json", "{\"name\":\"b\",\"version\":\"1.9.9\"}")
        .with("c/package.json", "{\"name\":\"c\",\"version\":\"1.2.7\"}")
        .with("d/package.json", "{\"name\":\"d\",\"version\":\"1.0.0\"}");
    let workspace = build_workspace(&parse_contract("schema = 1\n")?, None, &source)
        .map_err(|d| format!("{d:?}"))?;
    let value = json(&workspace)?;
    let targets: Vec<&str> = value["edges"]
        .as_array()
        .ok_or("no edges")?
        .iter()
        .filter_map(|e| e["to"].as_str())
        .collect();
    assert_eq!(targets, ["c"]);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Determinism
// ---------------------------------------------------------------------------------------

/// A source that lists its files in reverse order: the model must not depend on it.
struct Reversed(MemorySource);

impl FileSource for Reversed {
    fn files(&self) -> Result<Vec<String>, SourceError> {
        let mut files = self.0.files()?;
        files.reverse();
        Ok(files)
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        self.0.read(path)
    }
}

#[test]
fn the_model_does_not_depend_on_the_order_of_the_files() -> Test {
    for name in ["npm-workspace", "cargo-workspace", "mixed"] {
        let (contract, text) = contract(name, "codebase.toml")?;
        let straight =
            build_workspace(&contract, Some(&text), &load(name)?).map_err(|d| format!("{d:?}"))?;
        let reversed = build_workspace(&contract, Some(&text), &Reversed(load(name)?))
            .map_err(|d| format!("{d:?}"))?;
        assert_eq!(straight.to_json(), reversed.to_json(), "{name}");
    }
    Ok(())
}

#[test]
fn the_output_names_its_schema_and_has_no_backslash_or_absolute_path() -> Test {
    for name in ["npm-workspace", "cargo-workspace", "mixed"] {
        let text = build(name, "codebase.toml")?.to_json();
        assert!(
            text.contains("\"schema\": \"codebase-workspace/1\""),
            "{name}"
        );
        assert!(!text.contains('\\'), "{name}");
        assert!(text.ends_with("}\n"), "{name}");
    }
    Ok(())
}
