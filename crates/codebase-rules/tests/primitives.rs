//! Milestone J1 acceptance check: every level-1 primitive of design/03 section 3.2 passes on a
//! conform repository and fires, with exactly the expected findings, on a violating one.
//!
//! The rules are pure functions of the model and of file contents read through `FileSource`,
//! so the cases below build the model by hand and the files in memory. The fixture
//! repositories of `tests/fixtures/rules/` run the same primitives end to end through
//! `codebase rules test` (crates/codebase/tests/rules_selftest.rs).

use std::error::Error;

use codebase_model::contract::{Date, Severity, parse};
use codebase_model::{
    Edge, EdgeSource, Finding, ManifestRef, MemorySource, Project, SCHEMA, Scope, Workspace,
};
use codebase_rules::{Input, Selector, evaluate, exit_code};

type Test = Result<(), Box<dyn Error>>;

fn project(id: &str, kind: Option<&str>) -> Project {
    Project {
        id: id.to_owned(),
        aliases: Vec::new(),
        kind: kind.map(str::to_owned),
        tags: Vec::new(),
        languages: Vec::new(),
        manifests: Vec::new(),
        members: Vec::new(),
    }
}

fn with_manifest(mut project: Project, ecosystem: &str, path: &str) -> Project {
    project.manifests.push(ManifestRef {
        ecosystem: ecosystem.to_owned(),
        path: path.to_owned(),
    });
    project
}

fn with_alias(mut project: Project, alias: &str) -> Project {
    project.aliases.push(alias.to_owned());
    project
}

fn edge(from: &str, to: &str, path: &str, line: u32) -> Edge {
    Edge {
        from: from.to_owned(),
        to: to.to_owned(),
        scope: Scope::Runtime,
        version_req: None,
        ecosystem: Some("npm".to_owned()),
        source: EdgeSource::Manifest {
            path: path.to_owned(),
            line,
        },
    }
}

fn today() -> Result<Date, Box<dyn Error>> {
    Date::new(2026, 11, 23).ok_or_else(|| "the test date".into())
}

/// Evaluates `contract` over a model and files made by hand; the findings of one rule when
/// `rule` is given, all of them otherwise.
fn findings(
    contract: &str,
    projects: Vec<Project>,
    edges: Vec<Edge>,
    files: &[(&str, &str)],
    rule: Option<&str>,
) -> Result<Vec<Finding>, Box<dyn Error>> {
    let contract = parse(contract).map_err(|d| format!("the contract is invalid: {d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects,
        edges,
        notices: Vec::new(),
    };
    let mut source = MemorySource::new();
    for (path, content) in files {
        source.insert(*path, *content);
    }
    let input = Input {
        contract: &contract,
        contract_text: None,
        workspace: &workspace,
        source: &source,
        now: today()?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    let evaluation = evaluate(&input)?;
    Ok(evaluation
        .findings
        .into_iter()
        .filter(|f| rule.is_none_or(|rule| f.rule == rule))
        .collect())
}

/// `(project, path, line)` of each finding, for comparisons.
fn places(findings: &[Finding]) -> Vec<(Option<&str>, Option<&str>, Option<u32>)> {
    findings
        .iter()
        .map(|f| (f.project.as_deref(), f.path.as_deref(), f.line))
        .collect()
}

const APPS: &str = "schema = 1\n[kinds.app]\npaths = [\"apps/*\"]\n";

#[test]
fn requires_of_a_kind() -> Test {
    let contract =
        format!("{APPS}requires = [\"README.md\", \"wrangler.jsonc?\", \"tests/*.ts\"]\n");
    let apps = || vec![project("apps/web", Some("app"))];
    let found = findings(
        &contract,
        apps(),
        vec![],
        &[("apps/web/README.md", "# web")],
        Some("required-files"),
    )?;
    assert_eq!(
        places(&found),
        [(Some("apps/web"), Some("apps/web/tests/*.ts"), None)]
    );
    let first = found.first().ok_or("a finding")?;
    assert_eq!(first.severity, Severity::Error);
    assert_eq!(first.code, "CBK-0310");
    assert!(first.fix.contains("apps/web/tests/*.ts"), "{}", first.fix);
    let conform = findings(
        &contract,
        apps(),
        vec![],
        &[("apps/web/README.md", "# web"), ("apps/web/tests/a.ts", "")],
        None,
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    Ok(())
}

#[test]
fn requires_and_forbids_of_a_rule() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"needs\"
requires = [\"/LICENSE\", \"README.md\"]
[[rule]]
id = \"no-env\"
forbids = [\".env\", \"**/*.pem\"]
";
    let projects = || vec![project("apps/web", None)];
    let found = findings(
        contract,
        projects(),
        vec![],
        &[
            ("apps/web/.env", ""),
            ("apps/web/keys/a.pem", ""),
            ("apps/web/README.md", ""),
            ("apps/other/.env", ""),
        ],
        None,
    )?;
    assert_eq!(
        found
            .iter()
            .map(|f| (f.rule.as_str(), f.path.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("needs", Some("LICENSE")),
            ("no-env", Some("apps/web/.env")),
            ("no-env", Some("apps/web/keys/a.pem")),
        ]
    );
    let conform = findings(
        contract,
        projects(),
        vec![],
        &[("LICENSE", ""), ("apps/web/README.md", "")],
        None,
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    Ok(())
}

#[test]
fn require_mention_counts_whole_paths_only() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"documented\"
require_mention = { file = \"docs/ARCHITECTURE.md\", of = \"project.path\" }
";
    let projects = || vec![project("packages/a", None), project("packages/b", None)];
    let found = findings(
        contract,
        projects(),
        vec![],
        &[(
            "docs/ARCHITECTURE.md",
            "- `packages/a`.\n- packages/ab\n- ./packages/b/\n",
        )],
        None,
    )?;
    assert!(found.is_empty(), "{found:?}");
    let found = findings(
        contract,
        projects(),
        vec![],
        &[("docs/ARCHITECTURE.md", "- packages/ab\n- xpackages/b\n")],
        None,
    )?;
    assert_eq!(
        places(&found),
        [
            (Some("packages/a"), Some("docs/ARCHITECTURE.md"), None),
            (Some("packages/b"), Some("docs/ARCHITECTURE.md"), None)
        ]
    );
    let missing = findings(contract, projects(), vec![], &[], None)?;
    assert_eq!(missing.len(), 2, "{missing:?}");
    Ok(())
}

#[test]
fn file_contains_and_file_matches() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"has-install\"
file_contains = { file = \"README.md\", text = \"## Install\" }
[[rule]]
id = \"alias\"
file_matches = { file = \"CLAUDE.md\", pattern = \"@AGENTS\\\\.md\\n\" }
";
    let projects = || vec![project(".", None)];
    let conform = findings(
        contract,
        projects(),
        vec![],
        &[
            ("README.md", "# x\n## Install\n"),
            ("CLAUDE.md", "@AGENTS.md\n"),
        ],
        None,
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    let found = findings(
        contract,
        projects(),
        vec![],
        &[("README.md", "# x\n"), ("CLAUDE.md", "@AGENTS.md\nmore\n")],
        None,
    )?;
    assert_eq!(
        found
            .iter()
            .map(|f| (f.rule.as_str(), f.path.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("alias", Some("CLAUDE.md")),
            ("has-install", Some("README.md"))
        ]
    );
    Ok(())
}

#[test]
fn json_path_and_toml_path() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"license\"
json_path = { file = \"package.json\", path = \"license\", equals = \"Apache-2.0\" }
[[rule]]
id = \"scripts\"
json_path = { file = \"package.json\", path = \"scripts.build\", matches = \"tsc( .*)?\" }
[[rule]]
id = \"no-main\"
json_path = { file = \"package.json\", path = \"main\", exists = false }
[[rule]]
id = \"lints\"
toml_path = { file = \"Cargo.toml\", path = \"lints.workspace\", equals = true }
";
    let projects = || vec![project("p", None)];
    let conform = findings(
        contract,
        projects(),
        vec![],
        &[
            (
                "p/package.json",
                r#"{"license": "Apache-2.0", "scripts": {"build": "tsc -b"}}"#,
            ),
            ("p/Cargo.toml", "[lints]\nworkspace = true\n"),
        ],
        None,
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    let found = findings(
        contract,
        projects(),
        vec![],
        &[
            (
                "p/package.json",
                "{\n  \"license\": \"MIT\",\n  \"main\": \"x.js\",\n  \"scripts\": {\"build\": \"vite build\"}\n}\n",
            ),
            (
                "p/Cargo.toml",
                "[package]\nname = \"p\"\n[lints]\nworkspace = false\n",
            ),
        ],
        None,
    )?;
    assert_eq!(
        found
            .iter()
            .map(|f| (f.rule.as_str(), f.path.as_deref(), f.line))
            .collect::<Vec<_>>(),
        [
            ("lints", Some("p/Cargo.toml"), Some(4)),
            ("license", Some("p/package.json"), Some(2)),
            ("no-main", Some("p/package.json"), Some(3)),
            ("scripts", Some("p/package.json"), Some(4)),
        ]
    );
    let broken = findings(
        contract,
        projects(),
        vec![],
        &[("p/package.json", "{not json"), ("p/Cargo.toml", "x = [")],
        Some("license"),
    )?;
    assert_eq!(
        broken.len(),
        1,
        "an unparsable file is a finding: {broken:?}"
    );
    Ok(())
}

#[test]
fn deps_rules_deny_allow_and_allow_only() -> Test {
    let contract = "schema = 1
[[deps.rule]]
id = \"apps-are-leaves\"
deny = { from = \"kind:*\", to = \"kind:app\" }
message = \"An app is deployed, never imported.\"
[[deps.rule]]
id = \"public-api-only\"
allow_only = { from = \"kind:template\", to = [\"npm:@x/sdk\", \"tag:public\"] }
[[deps.rule]]
id = \"no-libs-in-shell\"
deny = { from = \"kind:package\", to = \"kind:lib\" }
allow = { from = \"npm:@x/shell\", to = \"kind:lib\" }
";
    let mut public = project("packages/pub", Some("lib"));
    public.tags.push("public".to_owned());
    let projects = vec![
        project("apps/web", Some("app")),
        project("apps/admin", Some("app")),
        with_alias(project("packages/sdk", Some("package")), "npm:@x/sdk"),
        with_alias(project("packages/shell", Some("package")), "npm:@x/shell"),
        project("packages/ui", Some("package")),
        project("packages/core", Some("lib")),
        public,
        project("templates/crm", Some("template")),
    ];
    let edges = vec![
        edge("apps/web", "packages/sdk", "apps/web/package.json", 5),
        edge("packages/ui", "apps/admin", "packages/ui/package.json", 6),
        edge("apps/web", "apps/admin", "apps/web/package.json", 7),
        edge(
            "templates/crm",
            "packages/sdk",
            "templates/crm/package.json",
            4,
        ),
        edge(
            "templates/crm",
            "packages/pub",
            "templates/crm/package.json",
            5,
        ),
        edge(
            "templates/crm",
            "packages/ui",
            "templates/crm/package.json",
            6,
        ),
        edge(
            "packages/shell",
            "packages/core",
            "packages/shell/package.json",
            4,
        ),
        edge(
            "packages/ui",
            "packages/core",
            "packages/ui/package.json",
            8,
        ),
    ];
    let found = findings(contract, projects, edges, &[], None)?;
    assert_eq!(
        found
            .iter()
            .map(|f| (
                f.rule.as_str(),
                f.project.as_deref(),
                f.path.as_deref(),
                f.line
            ))
            .collect::<Vec<_>>(),
        [
            (
                "apps-are-leaves",
                Some("apps/web"),
                Some("apps/web/package.json"),
                Some(7)
            ),
            (
                "apps-are-leaves",
                Some("packages/ui"),
                Some("packages/ui/package.json"),
                Some(6)
            ),
            (
                "no-libs-in-shell",
                Some("packages/ui"),
                Some("packages/ui/package.json"),
                Some(8)
            ),
            (
                "public-api-only",
                Some("templates/crm"),
                Some("templates/crm/package.json"),
                Some(6)
            ),
        ]
    );
    let leaf = found.first().ok_or("a finding")?;
    assert!(leaf.message.contains("apps/web") && leaf.message.contains("apps/admin"));
    assert!(leaf.why.contains("An app is deployed"), "{}", leaf.why);
    Ok(())
}

#[test]
fn selectors() -> Test {
    let mut web = with_alias(project("apps/web", Some("app")), "npm:@x/web");
    web.tags.push("deployable".to_owned());
    web.languages.push("typescript".to_owned());
    let lib = project("crates", Some("crate-set"));
    let bare = project("tools/x", None);
    let check = |text: &str, project: &Project| -> Result<bool, Box<dyn Error>> {
        Ok(Selector::parse(text)?.matches(project))
    };
    assert!(check("kind:app", &web)?);
    assert!(check("kind:*", &web)? && !check("kind:*", &bare)?);
    assert!(check("kind:app | kind:package", &web)?);
    assert!(check("kind:app & tag:deployable", &web)?);
    assert!(!check("kind:app & !tag:deployable", &web)?);
    assert!(check("lang:typescript", &web)? && !check("lang:rust", &web)?);
    assert!(check("path:apps/*", &web)? && check("path:crates", &lib)?);
    assert!(check("npm:@x/web", &web)? && !check("npm:@x/other", &web)?);
    assert!(check("(kind:app | kind:crate-set) & !path:crates", &web)?);
    assert!(check("!kind:app", &bare)?);
    assert!(check("*", &bare)?);
    assert!(Selector::parse("kind:app &").is_err());
    assert!(Selector::parse("(kind:app").is_err());
    assert!(Selector::parse("").is_err());
    Ok(())
}

#[test]
fn versions_exact() -> Test {
    let npm = |mode: &str| {
        format!(
            "schema = 1\n[kinds.app]\npaths = [\"apps/*\"]\n[ecosystems.npm]\nexact_versions = \"{mode}\"\n[ecosystems.cargo]\nexact_versions = \"all\"\n"
        )
    };
    let projects = || {
        vec![
            with_manifest(
                project("apps/web", Some("app")),
                "npm",
                "apps/web/package.json",
            ),
            with_manifest(
                project("packages/ui", Some("package")),
                "npm",
                "packages/ui/package.json",
            ),
            with_manifest(project("crates/a", None), "cargo", "crates/a/Cargo.toml"),
        ]
    };
    let files = [
        (
            "apps/web/package.json",
            "{\n  \"dependencies\": {\n    \"a\": \"1.2.3\",\n    \"b\": \"^1.0.0\",\n    \"c\": \"workspace:*\",\n    \"d\": \"~2\"\n  },\n  \"peerDependencies\": { \"react\": \"^19\" }\n}\n",
        ),
        (
            "packages/ui/package.json",
            "{\n  \"devDependencies\": {\n    \"e\": \"*\"\n  }\n}\n",
        ),
        (
            "crates/a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nserde = \"=1.0.229\"\nclap = \"4\"\nlocal = { path = \"../x\" }\ntoml = { version = \"1.2\", features = [\"parse\"] }\n[dev-dependencies]\nok = { version = \"=0.1.0\" }\n",
        ),
    ];
    let found = findings(
        &npm("all"),
        projects(),
        vec![],
        &files,
        Some("versions-exact"),
    )?;
    assert_eq!(
        places(&found),
        [
            (Some("apps/web"), Some("apps/web/package.json"), Some(4)),
            (Some("apps/web"), Some("apps/web/package.json"), Some(6)),
            (Some("crates/a"), Some("crates/a/Cargo.toml"), Some(5)),
            (Some("crates/a"), Some("crates/a/Cargo.toml"), Some(7)),
            (
                Some("packages/ui"),
                Some("packages/ui/package.json"),
                Some(3)
            ),
        ]
    );
    let apps_only = findings(
        &npm("apps-only"),
        projects(),
        vec![],
        &files,
        Some("versions-exact"),
    )?;
    let npm_paths: Vec<_> = apps_only
        .iter()
        .filter_map(|f| f.path.as_deref())
        .filter(|p| p.ends_with("package.json"))
        .collect();
    assert_eq!(
        npm_paths,
        ["apps/web/package.json", "apps/web/package.json"]
    );
    let none = findings(
        &npm("none"),
        projects(),
        vec![],
        &files,
        Some("versions-exact"),
    )?;
    assert!(
        none.iter()
            .all(|f| f.path.as_deref().is_some_and(|p| p.ends_with("Cargo.toml")))
    );
    Ok(())
}

#[test]
fn licences_outbound() -> Test {
    let contract = "schema = 1
[licences]
default = \"Apache-2.0\"
file = \"LICENSE\"
[[licences.override]]
paths = [\"apps/gateway\"]
licence = \"AGPL-3.0-only\"
requires = [\"LICENSE\"]
";
    let projects = || {
        vec![
            with_manifest(project(".", None), "npm", "package.json"),
            with_manifest(
                project("apps/gateway", None),
                "npm",
                "apps/gateway/package.json",
            ),
            with_manifest(project("crates", None), "cargo", "crates/Cargo.toml"),
        ]
    };
    let conform = findings(
        contract,
        projects(),
        vec![],
        &[
            ("LICENSE", "Apache"),
            ("package.json", "{\"license\": \"Apache-2.0\"}"),
            (
                "apps/gateway/package.json",
                "{\"license\": \"AGPL-3.0-only\"}",
            ),
            ("apps/gateway/LICENSE", "AGPL"),
            (
                "crates/Cargo.toml",
                "[package]\nname = \"c\"\nlicense = \"Apache-2.0\"\n",
            ),
        ],
        Some("licence"),
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    let found = findings(
        contract,
        projects(),
        vec![],
        &[
            ("package.json", "{\n  \"license\": \"MIT\"\n}"),
            ("apps/gateway/package.json", "{\"license\": \"Apache-2.0\"}"),
            ("crates/Cargo.toml", "[package]\nname = \"c\"\n"),
        ],
        Some("licence"),
    )?;
    assert_eq!(
        places(&found),
        [
            (None, Some("LICENSE"), None),
            (Some("."), Some("package.json"), Some(2)),
            (Some("apps/gateway"), Some("apps/gateway/LICENSE"), None),
            (
                Some("apps/gateway"),
                Some("apps/gateway/package.json"),
                Some(1)
            ),
            (Some("crates"), Some("crates/Cargo.toml"), None),
        ]
    );
    Ok(())
}

#[test]
fn toolchain_pins() -> Test {
    let contract = "schema = 1
[toolchain]
rust = { from = \"rust-toolchain.toml\" }
node = \"24.21.0\"
bun = \"1.4.3\"
";
    let conform = findings(
        contract,
        vec![],
        vec![],
        &[
            ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.93.0\"\n"),
            (".nvmrc", "v24.21.0\n"),
            ("package.json", "{\"packageManager\": \"bun@1.4.3\"}"),
        ],
        Some("toolchain-pinned"),
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    let found = findings(
        contract,
        vec![],
        vec![],
        &[
            ("rust-toolchain.toml", "[toolchain]\nchannel = \"stable\"\n"),
            (".nvmrc", "v22.1.0\n"),
            ("package.json", "{\"packageManager\": \"bun@1.4.2\"}"),
        ],
        Some("toolchain-pinned"),
    )?;
    assert_eq!(
        places(&found),
        [
            (None, Some(".nvmrc"), Some(1)),
            (None, Some("package.json"), Some(1)),
            (None, Some("rust-toolchain.toml"), Some(2)),
        ]
    );
    let missing = findings(contract, vec![], vec![], &[], Some("toolchain-pinned"))?;
    assert_eq!(
        missing.len(),
        1,
        "a `from` file that does not exist: {missing:?}"
    );
    Ok(())
}

#[test]
fn commit_messages() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"commit-msg\"
commit_msg = { scopes = \"projects\", types = [\"feat\", \"fix\", \"docs\"] }
";
    let run = |message: &str| -> Result<Vec<Finding>, Box<dyn Error>> {
        let contract = parse(contract).map_err(|d| format!("{d:?}"))?;
        let workspace = Workspace {
            schema: SCHEMA.to_owned(),
            projects: vec![project("apps/web", None)],
            edges: vec![],
            notices: vec![],
        };
        let source = MemorySource::new();
        let input = Input {
            contract: &contract,
            contract_text: None,
            workspace: &workspace,
            source: &source,
            now: today()?,
            staged: None,
            commit_message: Some(message),
            capabilities: &[],
        };
        Ok(evaluate(&input)?.findings)
    };
    for good in [
        "feat(web): add a button\n",
        "fix: handle the empty case\n\nA body.\n\nRefs: 12\n",
        "docs(apps/web)!: rewrite the guide\n",
        "feat: x\n# Please enter the commit message\n# lines starting with # are ignored\n",
        "Merge branch 'main' into feature\n",
        "Revert \"feat: x\"\n",
        "fixup! feat: x\n",
    ] {
        let found = run(good)?;
        assert!(found.is_empty(), "{good:?} -> {found:?}");
    }
    for (bad, line) in [
        ("added a button\n", 1),
        ("feat add a button\n", 1),
        ("chore: tidy\n", 1),
        ("feat(other): x\n", 1),
        ("feat(web):\n", 1),
        ("feat(web):x\n", 1),
        ("feat: x\nbody without a blank line\n", 2),
        ("\n", 1),
    ] {
        let found = run(bad)?;
        assert_eq!(found.len(), 1, "{bad:?} -> {found:?}");
        assert_eq!(found.first().and_then(|f| f.line), Some(line), "{bad:?}");
        assert_eq!(found.first().map(|f| f.rule.as_str()), Some("commit-msg"));
        assert_eq!(found.first().map(|f| f.code.as_str()), Some("CBK-0322"));
    }
    Ok(())
}

#[test]
fn codeowners() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"owned\"
codeowners = { covers = true }
";
    let projects = || {
        vec![
            project("apps/web", None),
            project("apps/admin", None),
            project("packages/ui", None),
            project("docs", None),
        ]
    };
    let file = "# owners\n* @org/core\n/apps/ @org/apps alice@example.com\n/apps/admin\n/packages/*/ @bob\ndocs/ not-an-owner\n";
    let found = findings(
        contract,
        projects(),
        vec![],
        &[(".github/CODEOWNERS", file)],
        None,
    )?;
    assert_eq!(
        places(&found),
        [
            (None, Some(".github/CODEOWNERS"), Some(6)),
            (Some("apps/admin"), Some(".github/CODEOWNERS"), Some(4)),
            (Some("docs"), Some(".github/CODEOWNERS"), Some(6)),
        ]
    );
    let conform = findings(
        contract,
        projects(),
        vec![],
        &[("CODEOWNERS", "* @org/core\n")],
        None,
    )?;
    assert!(conform.is_empty(), "{conform:?}");
    let none = findings(contract, projects(), vec![], &[], None)?;
    assert_eq!(
        none.len(),
        1,
        "a missing CODEOWNERS is one finding: {none:?}"
    );
    assert_eq!(none.first().map(|f| f.project.as_deref()), Some(None));
    Ok(())
}

#[test]
fn the_exit_code_follows_the_severities() -> Test {
    let found = findings(
        "schema = 1\n[[rule]]\nid = \"w\"\nseverity = \"warning\"\nrequires = [\"X\"]\n",
        vec![project("p", None)],
        vec![],
        &[],
        None,
    )?;
    assert_eq!(found.len(), 1);
    assert_eq!(found.first().map(|f| f.severity), Some(Severity::Warning));
    assert_eq!(exit_code(&found, false), 0);
    assert_eq!(exit_code(&found, true), 1);
    assert_eq!(exit_code(&[], true), 0);
    Ok(())
}
