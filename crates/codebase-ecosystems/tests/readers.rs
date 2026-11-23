//! Details of the npm and Cargo readers that the fixtures of the model check do not reach.

use std::error::Error;

use codebase_ecosystems::build_workspace;
use codebase_model::MemorySource;
use codebase_model::contract::parse;
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

const MEMBERS: &str = "schema = 1\n\n[ecosystems.cargo]\nprojects = \"members\"\n";

fn model(contract: &str, source: &MemorySource) -> Result<Value, Box<dyn Error>> {
    let parsed = parse(contract).map_err(|d| format!("{d:?}"))?;
    let workspace =
        build_workspace(&parsed, Some(contract), source).map_err(|d| format!("{d:?}"))?;
    Ok(serde_json::from_str(&workspace.to_json())?)
}

/// `from -> to scope@line` of every edge.
fn edges(value: &Value) -> Vec<String> {
    value["edges"]
        .as_array()
        .map(|edges| {
            edges
                .iter()
                .map(|e| {
                    format!(
                        "{} -> {} {}@{}",
                        e["from"].as_str().unwrap_or("?"),
                        e["to"].as_str().unwrap_or("?"),
                        e["scope"].as_str().unwrap_or("?"),
                        e.get("source")
                            .and_then(|s| s.get("line"))
                            .unwrap_or(&Value::Null)
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn cargo_dependency_tables_in_every_spelling() -> Test {
    let app = "[package]\nname = \"app\"\n\n\
        [dependencies.core]\nworkspace = true\n\n\
        [dev_dependencies]\nutil = { path = \"../util\" }\n\n\
        [build_dependencies]\nutil2 = { path = \"../util\", version = \"1\" }\n\n\
        [target.'cfg(unix)'.build-dependencies]\nunix = { path = \"../unix\" }\n\n\
        [dependencies.git-dep]\ngit = \"https://example.invalid/x.git\"\n\n\
        [dependencies]\nregistry = \"1\"\n";
    let source = MemorySource::new()
        .with(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\ncore = { path = \"crates/core\" }\n",
        )
        .with("crates/app/Cargo.toml", app)
        .with("crates/core/Cargo.toml", "[package]\nname = \"core\"\n")
        .with("crates/util/Cargo.toml", "[package]\nname = \"util\"\n")
        .with("crates/unix/Cargo.toml", "[package]\nname = \"unix\"\n");
    let value = model(MEMBERS, &source)?;
    assert_eq!(
        edges(&value),
        [
            "crates/app -> crates/core runtime@4",
            "crates/app -> crates/unix build@14",
            "crates/app -> crates/util build@11",
            "crates/app -> crates/util dev@8",
        ]
    );
    Ok(())
}

#[test]
fn a_toml_syntax_error_names_the_manifest_and_the_line() -> Test {
    let source = MemorySource::new().with("crates/a/Cargo.toml", "[package]\nname = \n");
    let parsed = parse(MEMBERS).map_err(|d| format!("{d:?}"))?;
    let errors = build_workspace(&parsed, None, &source)
        .err()
        .ok_or("expected an error")?;
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "CBK-0200");
    assert!(
        errors[0].what.contains("crates/a/Cargo.toml"),
        "{}",
        errors[0].what
    );
    assert_eq!(errors[0].location.map(|l| l.line), Some(2));
    Ok(())
}

#[test]
fn a_cargo_workspace_is_one_project_by_default_and_a_member_is_found_by_its_name() -> Test {
    let source = MemorySource::new()
        .with("package.json", "{\"name\":\"site\",\"dependencies\":{}}")
        .with("rust/Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n")
        .with(
            "rust/a/Cargo.toml",
            "[package]\nname = \"a\"\n\n[dependencies]\nb = { path = \"../b\" }\n",
        )
        .with("rust/b/Cargo.toml", "[package]\nname = \"b\"\n");
    let contract = "schema = 1\n\n[project.\".\"]\ndepends_on = [\"rust:b\", \"cargo:a\"]\n";
    let value = model(contract, &source)?;
    let ids: Vec<&str> = value["projects"]
        .as_array()
        .ok_or("no projects")?
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    // The npm root is a package of its own (it has no workspaces), the Cargo workspace is one
    // project, and the edge between its members is internal. Both declared targets are that
    // project: the same edge is kept once.
    assert_eq!(ids, [".", "rust"]);
    assert_eq!(edges(&value), [". -> rust runtime@4"]);
    Ok(())
}

#[test]
fn npm_local_specs_and_aliases() -> Test {
    let a = "{\"name\":\"a\",\"dependencies\":{\
        \"linked\":\"link:../b\",\
        \"alias\":\"npm:b@^1.0.0\",\
        \"tarball\":\"file:../b.tgz\",\
        \"url\":\"https://example.invalid/b.tgz\",\
        \"b\":\"github:someone/b\",\
        \"c\":\"workspace:^\"}}";
    let source = MemorySource::new()
        .with("a/package.json", a)
        .with("b/package.json", "{\"name\":\"b\",\"version\":\"1.2.3\"}")
        .with("c/package.json", "{\"name\":\"c\"}");
    let value = model("schema = 1\n", &source)?;
    let targets: Vec<String> = edges(&value);
    assert_eq!(
        targets,
        ["a -> b runtime@1", "a -> b runtime@1", "a -> c runtime@1"]
    );
    Ok(())
}

#[test]
fn typescript_is_found_by_tsconfig_or_by_the_dependency() -> Test {
    let source = MemorySource::new()
        .with("a/package.json", "{\"name\":\"a\"}")
        .with("a/tsconfig.json", "{}")
        .with(
            "b/package.json",
            "{\"name\":\"b\",\"devDependencies\":{\"typescript\":\"5\"}}",
        )
        .with("c/package.json", "{\"name\":\"c\"}");
    let value = model("schema = 1\n", &source)?;
    let languages: Vec<&str> = value["projects"]
        .as_array()
        .ok_or("no projects")?
        .iter()
        .filter_map(|p| p["languages"][0].as_str())
        .collect();
    assert_eq!(languages, ["typescript", "typescript", "javascript"]);
    Ok(())
}

#[test]
fn a_kind_can_claim_a_workspace_root_and_overrides_match_aliases() -> Test {
    let source = MemorySource::new()
        .with(
            "package.json",
            "{\"name\":\"root\",\"workspaces\":[\"p/*\"]}",
        )
        .with("p/a/package.json", "{\"name\":\"@s/a\"}");
    let contract = "schema = 1\n\n[kinds.root]\npaths = [\".\"]\ntags = [\"shell\"]\n\n\
        [project.\"npm:@s/a\"]\ntags = [\"by-alias\"]\n";
    let value = model(contract, &source)?;
    let projects = value["projects"].as_array().ok_or("no projects")?;
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0]["id"], ".");
    assert_eq!(projects[0]["kind"], "root");
    assert_eq!(projects[1]["tags"][0], "by-alias");
    Ok(())
}
