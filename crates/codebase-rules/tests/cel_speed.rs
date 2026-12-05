//! The speed gate of DEC-0049, measured through the public API (MIS-0005 J1): 100,000
//! evaluations of trivial rules under 150 ms on one thread, and the ten hard rules of the
//! spike, each on the projects its selector picks, under 150 ms.
//!
//! The gate is a release-build figure. In a debug build the same work is ten times slower, so
//! these tests only run when asked for: `cargo test --release -p codebase-rules --test
//! cel_speed -- --ignored --nocapture`. They print the times they measure.

use std::error::Error;
use std::fmt::Write as _;
use std::time::Instant;

use codebase_model::contract::{Date, parse};
use codebase_model::{
    Edge, EdgeSource, ManifestRef, MemorySource, Project, SCHEMA, Scope, Workspace,
};
use codebase_rules::{Input, evaluate};

type Test = Result<(), Box<dyn Error>>;

/// 100 projects: 34 apps, 33 packages, 33 crates; 300 edges; 1,200 files.
fn workspace() -> (Workspace, MemorySource) {
    let mut projects = Vec::new();
    let mut source = MemorySource::new();
    for n in 0..100 {
        let (dir, kind, language) = match n % 3 {
            0 => ("apps", "app", "typescript"),
            1 => ("packages", "package", "typescript"),
            _ => ("crates", "crate", "rust"),
        };
        let id = format!("{dir}/p{n}");
        projects.push(Project {
            id: id.clone(),
            aliases: Vec::new(),
            kind: Some(kind.to_owned()),
            tags: if n % 5 == 0 {
                vec!["neutral".to_owned()]
            } else {
                Vec::new()
            },
            languages: vec![language.to_owned()],
            manifests: vec![ManifestRef {
                ecosystem: "npm".to_owned(),
                path: format!("{id}/package.json"),
            }],
            members: Vec::new(),
        });
        source.insert(
            format!("{id}/package.json"),
            "{ \"name\": \"x\", \"license\": \"Apache-2.0\", \"exports\": \".\", \"files\": [\"dist\"], \"dependencies\": { \"a\": \"1\", \"b\": \"2\" } }",
        );
        source.insert(
            format!("{id}/Cargo.toml"),
            "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n",
        );
        for file in 0..10 {
            source.insert(format!("{id}/tests/t{file}.ts"), "");
        }
    }
    source.insert(
        "docs/ARCHITECTURE.md",
        projects
            .iter()
            .map(|p| format!("- {}\n", p.id))
            .collect::<String>(),
    );
    let edges = (0..300)
        .map(|n| Edge {
            from: format!("apps/p{}", (n * 3) % 100 / 3 * 3),
            to: format!("packages/p{}", (n * 7) % 100 / 3 * 3 + 1),
            scope: Scope::Runtime,
            version_req: None,
            ecosystem: Some("npm".to_owned()),
            source: EdgeSource::Manifest {
                path: "package.json".to_owned(),
                line: 1,
            },
        })
        .collect();
    (
        Workspace {
            schema: SCHEMA.to_owned(),
            projects,
            edges,
            notices: Vec::new(),
        },
        source,
    )
}

fn time(contract: &str, rules: usize, what: &str) -> Result<u128, Box<dyn Error>> {
    let text = format!("schema = 1\n{contract}");
    let parsed = parse(&text).map_err(|d| format!("{d:?}"))?;
    let (workspace, source) = workspace();
    let input = Input {
        contract: &parsed,
        contract_text: Some(&text),
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 11, 23).ok_or("date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    let started = Instant::now();
    let evaluation = evaluate(&input)?;
    let elapsed = started.elapsed();
    println!(
        "{what}: {rules} rules, {} findings, {} ms",
        evaluation.findings.len(),
        elapsed.as_millis()
    );
    Ok(elapsed.as_millis())
}

#[test]
#[ignore = "a release-build timing, see the header"]
fn a_hundred_thousand_trivial_evaluations_run_in_under_150_ms() -> Test {
    let mut contract = String::new();
    for n in 0..1000 {
        let expr = match n % 3 {
            0 => "project.id != ''",
            1 => "project.kind == 'app' || project.kind != 'app'",
            _ => "size(project.tags) >= 0 && project.path.startsWith('') ",
        };
        write!(
            contract,
            "\n[[rule]]\nid = \"trivial-{n}\"\nexpr = \"{expr}\"\n"
        )?;
    }
    let ms = time(&contract, 1000, "100,000 trivial evaluations")?;
    assert!(ms < 150, "{ms} ms");
    Ok(())
}

#[test]
#[ignore = "a release-build timing, see the header"]
fn the_ten_hard_rules_run_in_under_150_ms() -> Test {
    let rules: [(&str, &str); 10] = [
        (
            "lang:rust",
            "ws.read_toml(project.id + '/Cargo.toml').lints.workspace == true",
        ),
        (
            "tag:neutral",
            "!has(ws.read_json(project.id + '/package.json').dependencies) || ws.read_json(project.id + '/package.json').dependencies.all(k, !k.startsWith('node:'))",
        ),
        (
            "kind:package",
            "has(ws.read_json(project.id + '/package.json').exports) && 'dist' in ws.read_json(project.id + '/package.json').files",
        ),
        (
            "!lang:rust",
            "project.kind == 'app' || !has(ws.read_json(project.id + '/package.json').license) || ws.read_json(project.id + '/package.json').license != 'AGPL-3.0-only'",
        ),
        ("kind:app", "!ws.edges.exists(e, e.to == project.id)"),
        (
            "path:apps/p0",
            "ws.edges.filter(e, e.from == project.id).all(e, e.to in ['packages/p1', 'packages/p4'])",
        ),
        (
            "kind:crate",
            "ws.edges.filter(e, e.to == project.id).all(e, e.from == 'apps/p0')",
        ),
        ("", "ws.read('docs/ARCHITECTURE.md').contains(project.id)"),
        (
            "kind:package",
            "ws.files.exists(f, f.startsWith(project.id + '/tests/')) && !ws.exists(project.id + '/.env')",
        ),
        (
            "kind:app",
            "'may-depend-on-apps' in project.tags || ws.edges.filter(e, e.from == project.id).all(e, !(e.to in ws.projects.filter(p, p.kind == 'app').map(p, p.id)))",
        ),
    ];
    let mut contract = String::new();
    for (n, (selector, expr)) in rules.iter().enumerate() {
        write!(contract, "\n[[rule]]\nid = \"hard-{n}\"\n")?;
        if !selector.is_empty() {
            writeln!(contract, "for = \"{selector}\"")?;
        }
        write!(contract, "severity = \"warning\"\nexpr = '''{expr}'''\n")?;
    }
    for (n, (selector, expr)) in rules.iter().enumerate() {
        let mut one = format!("\n[[rule]]\nid = \"hard-{n}\"\n");
        if !selector.is_empty() {
            writeln!(one, "for = \"{selector}\"")?;
        }
        write!(one, "severity = \"warning\"\nexpr = '''{expr}'''\n")?;
        time(&one, 1, &format!("hard rule {}", n + 1))?;
    }
    let ms = time(&contract, 10, "the ten hard rules")?;
    assert!(ms < 150, "{ms} ms");
    Ok(())
}
