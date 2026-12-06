//! Milestone J2 acceptance check: level-2 rules, CEL expressions over the workspace model
//! (design/03 section 4.1, DEC-0049). The ten hard rules of the spike TC-01 pass on a conform
//! repository and fire on exactly the projects expected on a violating one; an expression that
//! loops too long, has a type error, or names a field the API does not have is a finding at
//! the rule's severity, never a crash.
//!
//! The model and the files are built by hand, in memory, as in `primitives.rs`.

use std::error::Error;

use codebase_model::contract::{Date, Severity, parse};
use codebase_model::{
    Edge, EdgeSource, Finding, ManifestRef, MemorySource, Project, SCHEMA, Scope, Workspace,
};
use codebase_rules::{EXPR_API, Failure, Input, evaluate};

type Test = Result<(), Box<dyn Error>>;

fn project(id: &str, kind: &str, tags: &[&str], languages: &[&str]) -> Project {
    Project {
        id: id.to_owned(),
        aliases: Vec::new(),
        kind: Some(kind.to_owned()),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        languages: languages.iter().map(|l| (*l).to_owned()).collect(),
        manifests: vec![ManifestRef {
            ecosystem: "npm".to_owned(),
            path: format!("{id}/package.json"),
        }],
        members: Vec::new(),
    }
}

fn edge(from: &str, to: &str) -> Edge {
    Edge {
        from: from.to_owned(),
        to: to.to_owned(),
        scope: Scope::Runtime,
        version_req: None,
        ecosystem: Some("npm".to_owned()),
        source: EdgeSource::Manifest {
            path: format!("{from}/package.json"),
            line: 5,
        },
    }
}

fn projects() -> Vec<Project> {
    vec![
        project(
            "apps/admin",
            "app",
            &["may-depend-on-apps"],
            &["typescript"],
        ),
        project("apps/api", "app", &[], &["typescript"]),
        project("apps/storefront", "app", &[], &["typescript"]),
        project("crates/pricing", "crate", &[], &["rust"]),
        project("packages/catalog", "package", &["neutral"], &["typescript"]),
        project("packages/ui", "package", &["neutral"], &["typescript"]),
    ]
}

const ARCHITECTURE: &str = "# Architecture\n\n- apps/admin\n- apps/api\n- apps/storefront\n- crates/pricing\n- packages/catalog\n- packages/ui\n";

/// The files of a repository that conforms to the ten rules.
fn conform_files() -> Vec<(&'static str, String)> {
    let package = |name: &str| {
        format!(
            "{{ \"name\": \"{name}\", \"license\": \"Apache-2.0\", \"exports\": \"./dist/index.js\", \"files\": [\"dist\"], \"dependencies\": {{ \"left-pad\": \"1.3.0\" }} }}"
        )
    };
    vec![
        ("docs/ARCHITECTURE.md", ARCHITECTURE.to_owned()),
        ("apps/admin/package.json", package("@shop/admin")),
        ("apps/api/package.json", package("@shop/api")),
        ("apps/storefront/package.json", package("@shop/storefront")),
        ("packages/catalog/package.json", package("@shop/catalog")),
        ("packages/catalog/tests/catalog.test.ts", String::new()),
        ("packages/ui/package.json", package("@shop/ui")),
        ("packages/ui/tests/ui.test.ts", String::new()),
        (
            "crates/pricing/Cargo.toml",
            "[package]\nname = \"pricing\"\n\n[lints]\nworkspace = true\n".to_owned(),
        ),
    ]
}

fn conform_edges() -> Vec<Edge> {
    vec![
        edge("apps/api", "crates/pricing"),
        edge("apps/api", "packages/catalog"),
        edge("apps/storefront", "packages/catalog"),
        edge("apps/storefront", "packages/ui"),
    ]
}

/// The same repository with one violation of each of the ten rules, see `VIOLATIONS`.
fn violating_files() -> Vec<(&'static str, String)> {
    let mut files = conform_files();
    files.retain(|(path, _)| {
        !matches!(
            *path,
            "docs/ARCHITECTURE.md"
                | "packages/catalog/package.json"
                | "packages/ui/package.json"
                | "packages/ui/tests/ui.test.ts"
                | "crates/pricing/Cargo.toml"
        )
    });
    files.push((
        "docs/ARCHITECTURE.md",
        ARCHITECTURE.replace("- packages/ui\n", ""),
    ));
    files.push((
        "packages/catalog/package.json",
        "{ \"name\": \"@shop/catalog\", \"files\": [\"dist\"] }".to_owned(),
    ));
    files.push((
        "packages/ui/package.json",
        "{ \"name\": \"@shop/ui\", \"license\": \"AGPL-3.0-only\", \"exports\": \"./dist/index.js\", \"files\": [\"dist\"], \"dependencies\": { \"node:fs\": \"*\" } }".to_owned(),
    ));
    files.push(("packages/ui/.env", "TOKEN=x\n".to_owned()));
    files.push((
        "crates/pricing/Cargo.toml",
        "[package]\nname = \"pricing\"\n".to_owned(),
    ));
    files
}

fn violating_edges() -> Vec<Edge> {
    let mut edges = conform_edges();
    edges.push(edge("apps/storefront", "apps/admin"));
    edges.push(edge("packages/ui", "crates/pricing"));
    edges
}

/// `(id, selector, expression, projects that must be reported on the violating repository)`:
/// the ten rules of the spike (work/missions/MIS-0005-cel/mission.md, Log).
const RULES: [(&str, &str, &str, &[&str]); 10] = [
    (
        "workspace-lints-inherited",
        "lang:rust",
        "ws.read_toml(project.id + '/Cargo.toml').lints.workspace == true",
        &["crates/pricing"],
    ),
    (
        "runtime-is-neutral-by-tag",
        "tag:neutral",
        "!has(ws.read_json(project.id + '/package.json').dependencies) || ws.read_json(project.id + '/package.json').dependencies.all(k, !k.startsWith('node:'))",
        &["packages/ui"],
    ),
    (
        "published-packages-have-exports",
        "kind:package",
        "has(ws.read_json(project.id + '/package.json').exports) && 'dist' in ws.read_json(project.id + '/package.json').files",
        &["packages/catalog"],
    ),
    (
        "agpl-only-in-apps",
        "!lang:rust",
        "project.kind == 'app' || !has(ws.read_json(project.id + '/package.json').license) || ws.read_json(project.id + '/package.json').license != 'AGPL-3.0-only'",
        &["packages/ui"],
    ),
    (
        "apps-are-leaves",
        "kind:app",
        "!ws.edges.exists(e, e.to == project.id)",
        &["apps/admin"],
    ),
    (
        "storefront-sees-catalog-and-ui",
        "path:apps/storefront",
        "ws.edges.filter(e, e.from == project.id).all(e, e.to in ['packages/catalog', 'packages/ui'])",
        &["apps/storefront"],
    ),
    (
        "pricing-only-through-api",
        "path:crates/pricing",
        "ws.edges.filter(e, e.to == project.id).all(e, e.from == 'apps/api')",
        &["crates/pricing"],
    ),
    (
        "documented-in-architecture",
        "",
        "ws.read('docs/ARCHITECTURE.md').contains(project.id)",
        &["packages/ui"],
    ),
    (
        "package-has-tests-and-no-env",
        "kind:package",
        "ws.files.exists(f, f.startsWith(project.id + '/tests/')) && !ws.exists(project.id + '/.env')",
        &["packages/ui"],
    ),
    (
        "app-depends-on-app-only-if-tagged",
        "kind:app",
        "'may-depend-on-apps' in project.tags || ws.edges.filter(e, e.from == project.id).all(e, !(e.to in ws.projects.filter(p, p.kind == 'app').map(p, p.id)))",
        &["apps/storefront"],
    ),
];

/// A contract with the given `[[rule]]` blocks, as TOML text.
fn rule_block(id: &str, selector: &str, expr: &str, severity: Option<&str>) -> String {
    let mut text = format!("\n[[rule]]\nid = \"{id}\"\n");
    if !selector.is_empty() {
        text.push_str(&format!("for = \"{selector}\"\n"));
    }
    if let Some(severity) = severity {
        text.push_str(&format!("severity = \"{severity}\"\n"));
    }
    text.push_str(&format!("expr = '''{expr}'''\n"));
    text
}

fn run(
    contract: &str,
    projects: Vec<Project>,
    edges: Vec<Edge>,
    files: &[(&str, String)],
) -> Result<Vec<Finding>, Box<dyn Error>> {
    let text = format!("schema = 1\n{contract}");
    let parsed = parse(&text).map_err(|d| format!("the contract is invalid: {d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects,
        edges,
        notices: Vec::new(),
    };
    let mut source = MemorySource::new();
    for (path, content) in files {
        source.insert(*path, content.as_str());
    }
    let input = Input {
        contract: &parsed,
        contract_text: Some(&text),
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 11, 23).ok_or("the test date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    Ok(evaluate(&input)?.findings)
}

fn of_rule<'a>(findings: &'a [Finding], rule: &str) -> Vec<&'a Finding> {
    findings.iter().filter(|f| f.rule == rule).collect()
}

fn one(expr: &str, severity: Option<&str>) -> Result<Vec<Finding>, Box<dyn Error>> {
    run(
        &rule_block("probe", "", expr, severity),
        projects(),
        conform_edges(),
        &conform_files(),
    )
}

#[test]
fn the_api_is_versioned() {
    assert_eq!(EXPR_API, 1);
}

#[test]
fn the_ten_rules_pass_on_a_conform_repository() -> Test {
    let contract: String = RULES
        .iter()
        .map(|(id, selector, expr, _)| rule_block(id, selector, expr, None))
        .collect();
    let found = run(&contract, projects(), conform_edges(), &conform_files())?;
    assert!(found.is_empty(), "{found:#?}");
    Ok(())
}

#[test]
fn each_of_the_ten_rules_fires_on_the_projects_that_violate_it() -> Test {
    let contract: String = RULES
        .iter()
        .map(|(id, selector, expr, _)| rule_block(id, selector, expr, None))
        .collect();
    let found = run(&contract, projects(), violating_edges(), &violating_files())?;
    for (id, _, _, expected) in RULES {
        let mut got: Vec<&str> = of_rule(&found, id)
            .iter()
            .filter_map(|f| f.project.as_deref())
            .collect();
        got.sort_unstable();
        assert_eq!(got, expected, "rule {id}: {found:#?}");
    }
    let total: usize = RULES.iter().map(|(_, _, _, expected)| expected.len()).sum();
    assert_eq!(found.len(), total, "no other finding: {found:#?}");
    assert!(found.iter().all(|f| f.severity == Severity::Error));
    Ok(())
}

#[test]
fn a_false_expression_is_a_finding_with_the_message_of_the_rule() -> Test {
    let contract = "\n[[rule]]\nid = \"never\"\nfor = \"kind:crate\"\nmessage = \"A crate is not allowed here.\"\nexpr = \"project.kind != 'crate'\"\n";
    let found = run(contract, projects(), vec![], &conform_files())?;
    assert_eq!(found.len(), 1, "{found:#?}");
    let finding = found.first().ok_or("a finding")?;
    assert_eq!(finding.rule, "never");
    assert_eq!(finding.project.as_deref(), Some("crates/pricing"));
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.why, "A crate is not allowed here.");
    assert_eq!(finding.path.as_deref(), Some("codebase.toml"));
    assert_eq!(finding.line, Some(7));
    Ok(())
}

#[test]
fn a_true_expression_is_silent_and_the_selector_applies() -> Test {
    assert!(one("true", None)?.is_empty());
    let found = run(
        &rule_block("only-apps", "kind:app", "false", None),
        projects(),
        vec![],
        &conform_files(),
    )?;
    assert_eq!(found.len(), 3, "{found:#?}");
    Ok(())
}

#[test]
fn an_attempt_to_loop_for_long_is_a_finding_not_a_crash() -> Test {
    // Three nested comprehensions over 120 files: 120^3 iterations, far above the budget.
    let mut files = conform_files();
    let many: Vec<(String, String)> = (0..120)
        .map(|n| (format!("docs/page-{n:03}.md"), String::new()))
        .collect();
    files.extend(many.iter().map(|(p, c)| (p.as_str(), c.clone())));
    let expr = "ws.files.all(a, ws.files.all(b, ws.files.all(c, a != '')))";
    let found = run(
        &rule_block("loop", "kind:crate", expr, Some("warning")),
        projects(),
        vec![],
        &files,
    )?;
    assert_eq!(found.len(), 1, "{found:#?}");
    let finding = found.first().ok_or("a finding")?;
    assert_eq!(finding.severity, Severity::Warning, "the rule's severity");
    assert_eq!(finding.project.as_deref(), Some("crates/pricing"));
    assert!(
        finding.message.contains("budget"),
        "the message says the budget was exceeded: {}",
        finding.message
    );
    Ok(())
}

#[test]
fn a_type_error_is_a_finding_at_the_severity_of_the_rule() -> Test {
    let found = one("project.id + 1 == 'x'", Some("warning"))?;
    assert_eq!(found.len(), 6, "one per project: {found:#?}");
    assert!(found.iter().all(|f| f.severity == Severity::Warning));
    assert!(found.iter().all(|f| f.rule == "probe"));
    Ok(())
}

#[test]
fn an_expression_that_is_not_a_bool_is_a_finding() -> Test {
    let found = one("project.id", None)?;
    assert_eq!(found.len(), 6, "{found:#?}");
    let first = found.first().ok_or("a finding")?;
    assert!(
        first.message.contains("bool"),
        "the message names the type wanted: {}",
        first.message
    );
    Ok(())
}

#[test]
fn a_field_the_api_does_not_have_is_named_with_its_position() -> Test {
    let found = one("project.colour == 'red'", None)?;
    assert_eq!(found.len(), 6, "{found:#?}");
    let first = found.first().ok_or("a finding")?;
    assert!(
        first.message.contains("colour"),
        "the error names the field: {}",
        first.message
    );
    // `colour` starts at column 9 of line 1 of the expression.
    assert!(
        first.message.contains("1:9"),
        "the error has the position in the expression: {}",
        first.message
    );
    // The finding itself points at the `expr` of the rule in the contract.
    assert_eq!(first.path.as_deref(), Some("codebase.toml"));
    assert_eq!(first.line, Some(5));
    Ok(())
}

#[test]
fn a_syntax_error_is_a_mistake_in_the_contract_with_its_position() -> Test {
    let text = format!(
        "schema = 1\n{}",
        rule_block("broken", "", "project.id ==", None)
    );
    let parsed = parse(&text).map_err(|d| format!("{d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: projects(),
        edges: Vec::new(),
        notices: Vec::new(),
    };
    let source = MemorySource::new();
    let input = Input {
        contract: &parsed,
        contract_text: Some(&text),
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 11, 23).ok_or("the test date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    match evaluate(&input) {
        Err(Failure::Contract(diagnostics)) => {
            let first = diagnostics.first().ok_or("a diagnostic")?;
            assert!(first.what.contains("broken"), "{}", first.what);
            assert!(first.what.contains("1:"), "a position: {}", first.what);
            Ok(())
        }
        other => Err(format!("a contract failure was expected, got {other:?}").into()),
    }
}

#[test]
fn an_expression_cannot_reach_the_machine() -> Test {
    for expr in [
        "env('HOME') == ''",
        "ws.read('/etc/passwd') != ''",
        "ws.read('../outside.txt') != ''",
        "ws.read('docs/missing.md') != ''",
    ] {
        let found = one(expr, None)?;
        assert_eq!(found.len(), 6, "{expr}: {found:#?}");
    }
    Ok(())
}

#[test]
fn the_same_repository_gives_the_same_bytes() -> Test {
    let contract: String = RULES
        .iter()
        .map(|(id, selector, expr, _)| rule_block(id, selector, expr, None))
        .collect();
    let first = run(&contract, projects(), violating_edges(), &violating_files())?;
    let second = run(&contract, projects(), violating_edges(), &violating_files())?;
    assert_eq!(first, second);
    Ok(())
}
