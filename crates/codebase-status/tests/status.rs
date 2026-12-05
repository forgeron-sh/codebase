//! Milestone S1 acceptance checks (MIS-0064): the model, JSON, schema and text of
//! `codebase-status`, over fixture reports. The goldens are in `tests/expect/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use codebase_status::{
    Behind, Ci, CodebaseInfo, Conformance, FindingCount, FindingInput, Forge, LayerEntry,
    ProjectInput, Projects, Repo, STATUS_SCHEMA, Severity, Status, StatusReport, ToolchainEntry,
    WaiverEntry, WaiverInput, ci_run_url, json_schema, parse_remote, projects, rfc3339_utc, tally,
    waivers,
};
use serde_json::Value;

type Test = Result<(), Box<dyn std::error::Error>>;

fn expect(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/expect")
        .join(name);
    Ok(fs::read_to_string(path)?.replace("\r\n", "\n"))
}

const COMMIT: &str = "9fceb02d0ae598e95dc970b74767f19372d61af8";
const TREE: &str = "5d9ad1b3c0c5e1d1b3a0a3e5a5f0d4f5e2c0b1a7";

fn counts(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs
        .iter()
        .map(|(key, count)| ((*key).to_owned(), *count))
        .collect()
}

fn repo(commit: &str) -> Repo {
    Repo {
        forge: Forge::Github,
        owner: Some("acme".to_owned()),
        name: Some("widgets".to_owned()),
        id: Some("1234567".to_owned()),
        default_branch: Some("main".to_owned()),
        commit: commit.to_owned(),
        at: "2026-01-01T00:00:00Z".to_owned(),
    }
}

fn layer(latest: Option<(&str, Behind)>) -> LayerEntry {
    LayerEntry {
        source: "gh:acme/policy@v1.0.0".to_owned(),
        version: "1.0.0".to_owned(),
        commit: Some(COMMIT.to_owned()),
        tree: TREE.to_owned(),
        latest: latest.map(|(version, _)| version.to_owned()),
        behind: latest.map(|(_, behind)| behind),
    }
}

/// A conform repository: a warning, no waiver, no `--latest`.
fn conform() -> StatusReport {
    StatusReport {
        schema: STATUS_SCHEMA,
        repo: repo(COMMIT),
        codebase: CodebaseInfo {
            version: "0.0.0".to_owned(),
            schema: 1,
        },
        layers: vec![layer(None)],
        conformance: Conformance {
            status: Status::Conform,
            errors: 0,
            warnings: 1,
            rules_evaluated: 42,
            error: None,
        },
        findings: vec![FindingCount {
            rule: "commit-message".to_owned(),
            severity: Severity::Warning,
            project: None,
            count: 1,
        }],
        waivers: Vec::new(),
        toolchains: vec![ToolchainEntry {
            name: "rust".to_owned(),
            version: "1.93.0".to_owned(),
            tofu: false,
        }],
        projects: Projects {
            count: 2,
            by_kind: counts(&[("app", 1), ("package", 1)]),
            by_language: counts(&[("rust", 2)]),
        },
        ci: Ci {
            run_url: Some("https://github.com/acme/widgets/actions/runs/42".to_owned()),
        },
    }
}

/// A non-conform repository with a waiver, on no known forge, with a tool trusted on first use.
fn nonconform() -> StatusReport {
    StatusReport {
        schema: STATUS_SCHEMA,
        repo: Repo {
            forge: Forge::Unknown,
            owner: None,
            name: None,
            id: None,
            default_branch: None,
            commit: COMMIT.to_owned(),
            at: "2026-02-03T04:05:06Z".to_owned(),
        },
        codebase: CodebaseInfo {
            version: "0.0.0".to_owned(),
            schema: 1,
        },
        layers: Vec::new(),
        conformance: Conformance {
            status: Status::Nonconform,
            errors: 3,
            warnings: 0,
            rules_evaluated: 12,
            error: None,
        },
        findings: vec![
            FindingCount {
                rule: "licence".to_owned(),
                severity: Severity::Error,
                project: Some("packages/a".to_owned()),
                count: 2,
            },
            FindingCount {
                rule: "licence".to_owned(),
                severity: Severity::Error,
                project: Some("packages/b".to_owned()),
                count: 1,
            },
        ],
        waivers: vec![WaiverEntry {
            rule: "deps-direction".to_owned(),
            project: Some("packages/a".to_owned()),
            expires: "2026-03-01".to_owned(),
            owner: "@alice".to_owned(),
            expired: false,
        }],
        toolchains: vec![
            ToolchainEntry {
                name: "node".to_owned(),
                version: "22.1.0".to_owned(),
                tofu: false,
            },
            ToolchainEntry {
                name: "shellcheck".to_owned(),
                version: "0.10.0".to_owned(),
                tofu: true,
            },
        ],
        projects: Projects {
            count: 3,
            by_kind: counts(&[("none", 1), ("package", 2)]),
            by_language: counts(&[("typescript", 3)]),
        },
        ci: Ci::default(),
    }
}

/// The same, with an expired waiver.
fn expired() -> StatusReport {
    let mut report = nonconform();
    report.waivers = vec![WaiverEntry {
        rule: "deps-direction".to_owned(),
        project: None,
        expires: "2025-12-31".to_owned(),
        owner: "@alice".to_owned(),
        expired: true,
    }];
    report
}

/// A repository whose contract cannot be loaded.
fn broken() -> StatusReport {
    StatusReport {
        schema: STATUS_SCHEMA,
        repo: repo(COMMIT),
        codebase: CodebaseInfo {
            version: "0.0.0".to_owned(),
            schema: 1,
        },
        layers: Vec::new(),
        conformance: Conformance {
            status: Status::Error,
            errors: 0,
            warnings: 0,
            rules_evaluated: 0,
            error: Some("unknown key `kindz` in codebase.toml".to_owned()),
        },
        findings: Vec::new(),
        waivers: Vec::new(),
        toolchains: Vec::new(),
        projects: Projects::default(),
        ci: Ci::default(),
    }
}

/// `--latest` data: one layer a minor behind, one a major behind, one unreachable.
fn latest() -> StatusReport {
    let mut report = conform();
    report.layers = vec![
        layer(Some((
            "1.1.0",
            Behind {
                minor: true,
                major: false,
            },
        ))),
        LayerEntry {
            source: "path:../kit".to_owned(),
            version: "0.3.0".to_owned(),
            commit: None,
            tree: "sha256:00".to_owned(),
            latest: Some("1.0.0".to_owned()),
            behind: Some(Behind {
                minor: false,
                major: true,
            }),
        },
        LayerEntry {
            source: "git:https://example.invalid/kit@v1.0.0".to_owned(),
            version: "1.0.0".to_owned(),
            commit: Some(COMMIT.to_owned()),
            tree: TREE.to_owned(),
            latest: None,
            behind: None,
        },
    ];
    report
}

fn fixtures() -> Vec<(&'static str, StatusReport)> {
    vec![
        ("conform", conform()),
        ("nonconform", nonconform()),
        ("expired", expired()),
        ("error", broken()),
        ("latest", latest()),
    ]
}

#[test]
fn the_json_of_each_fixture_is_its_golden() -> Test {
    for (name, report) in fixtures() {
        let json = report.to_json();
        assert_eq!(json, expect(&format!("{name}.json"))?, "{name}");
        assert!(json.ends_with("}\n"), "{name}");
        assert_eq!(report.to_json(), json, "{name} is not deterministic");
    }
    Ok(())
}

#[test]
fn the_text_of_each_fixture_is_its_golden() -> Test {
    for (name, report) in fixtures() {
        assert_eq!(report.to_text(), expect(&format!("{name}.txt"))?, "{name}");
    }
    Ok(())
}

#[test]
fn the_schema_validates_every_golden() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    let validator = jsonschema::validator_for(&schema)?;
    for (name, report) in fixtures() {
        let value: Value = serde_json::from_str(&report.to_json())?;
        assert!(validator.is_valid(&value), "{name}");
    }
    // The schema is strict: an unknown key is refused.
    let mut value: Value = serde_json::from_str(&conform().to_json())?;
    value["extra"] = Value::Bool(true);
    assert!(!validator.is_valid(&value));
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/codebase-status-1.json");
    let committed = fs::read_to_string(path)?.replace("\r\n", "\n");
    assert!(
        committed.contains("codebase-status/1"),
        "the schema is not committed"
    );
    assert_eq!(
        committed,
        json_schema(),
        "schema/codebase-status-1.json is out of date: regenerate it with \
         `cargo run -p codebase-status --example generate-status-schema > schema/codebase-status-1.json`"
    );
    Ok(())
}

/// Nothing free-form reaches the report: a finding message, a waiver reason and a path.
#[test]
fn a_canary_in_a_message_a_reason_and_a_path_is_not_in_the_json() -> Test {
    let findings = [
        FindingInput {
            rule: "licence".to_owned(),
            severity: Severity::Error,
            project: Some("packages/a".to_owned()),
            path: Some("CANARY-PATH/secret.rs".to_owned()),
            message: "CANARY-MESSAGE".to_owned(),
        },
        FindingInput {
            rule: "licence".to_owned(),
            severity: Severity::Error,
            project: Some("packages/a".to_owned()),
            path: Some("CANARY-PATH/other.rs".to_owned()),
            message: "CANARY-MESSAGE-2".to_owned(),
        },
    ];
    let waived = [WaiverInput {
        rule: "licence".to_owned(),
        project: None,
        reason: Some("CANARY-REASON".to_owned()),
        expires: "2026-06-01".to_owned(),
        owner: "@alice".to_owned(),
    }];
    let mut report = conform();
    report.findings = tally(&findings);
    report.waivers = waivers(&waived, "2026-01-01");
    let json = report.to_json();
    assert!(!json.contains("CANARY"), "{json}");
    assert!(json.contains("@alice"));
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings.first().map(|f| f.count), Some(2));
    Ok(())
}

#[test]
fn findings_are_counted_by_rule_severity_and_project_in_order() {
    let finding = |rule: &str, severity, project: Option<&str>| FindingInput {
        rule: rule.to_owned(),
        severity,
        project: project.map(str::to_owned),
        path: None,
        message: String::new(),
    };
    let counted = tally(&[
        finding("b", Severity::Warning, None),
        finding("a", Severity::Error, Some("y")),
        finding("a", Severity::Error, Some("x")),
        finding("a", Severity::Warning, Some("x")),
        finding("a", Severity::Error, Some("x")),
        finding("b", Severity::Warning, None),
    ]);
    let rows: Vec<_> = counted
        .iter()
        .map(|f| (f.rule.as_str(), f.severity, f.project.as_deref(), f.count))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("a", Severity::Error, Some("x"), 2),
            ("a", Severity::Error, Some("y"), 1),
            ("a", Severity::Warning, Some("x"), 1),
            ("b", Severity::Warning, None, 2),
        ]
    );
}

#[test]
fn a_waiver_expires_the_day_after_its_date() {
    let waiver = |expires: &str| WaiverInput {
        rule: "r".to_owned(),
        project: None,
        reason: None,
        expires: expires.to_owned(),
        owner: "@o".to_owned(),
    };
    let listed = waivers(
        &[
            waiver("2026-05-31"),
            waiver("2026-06-01"),
            waiver("2026-06-02"),
        ],
        "2026-06-01",
    );
    let flags: Vec<_> = listed.iter().map(|w| w.expired).collect();
    assert_eq!(flags, vec![true, false, false]);
}

#[test]
fn projects_are_counted_by_kind_and_language_with_none_for_the_missing() {
    let counted = projects(&[
        ProjectInput {
            kind: Some("app".to_owned()),
            languages: vec!["rust".to_owned(), "typescript".to_owned()],
        },
        ProjectInput {
            kind: None,
            languages: Vec::new(),
        },
        ProjectInput {
            kind: Some("app".to_owned()),
            languages: vec!["rust".to_owned()],
        },
    ]);
    assert_eq!(counted.count, 3);
    assert_eq!(counted.by_kind, counts(&[("app", 2), ("none", 1)]));
    assert_eq!(
        counted.by_language,
        counts(&[("none", 1), ("rust", 2), ("typescript", 1)])
    );
}

#[test]
fn the_commit_date_is_rfc_3339_in_utc() {
    assert_eq!(rfc3339_utc(0).as_deref(), Some("1970-01-01T00:00:00Z"));
    assert_eq!(
        rfc3339_utc(1_767_225_600).as_deref(),
        Some("2026-01-01T00:00:00Z")
    );
    assert_eq!(
        rfc3339_utc(1_709_210_096).as_deref(),
        Some("2024-02-29T12:34:56Z")
    );
}

#[test]
fn a_remote_url_is_read_in_its_https_and_ssh_forms() {
    let read = |url: &str| parse_remote(url).map(|r| (r.host, r.owner, r.name));
    let expected = Some((
        "github.com".to_owned(),
        "acme".to_owned(),
        "widgets".to_owned(),
    ));
    for url in [
        "https://github.com/acme/widgets",
        "https://github.com/acme/widgets.git",
        "https://github.com/acme/widgets/",
        "https://user:token@github.com/acme/widgets.git",
        "ssh://git@github.com/acme/widgets.git",
        "git@github.com:acme/widgets.git",
        "git@github.com:acme/widgets",
    ] {
        assert_eq!(read(url), expected, "{url}");
    }
    for url in [
        "",
        "/srv/git/widgets.git",
        "../widgets",
        "https://github.com/widgets",
    ] {
        assert_eq!(read(url), None, "{url}");
    }
}

#[test]
fn the_run_url_is_server_repository_and_run() {
    assert_eq!(
        ci_run_url("https://github.com", "acme/widgets", "42"),
        "https://github.com/acme/widgets/actions/runs/42"
    );
    assert_eq!(
        ci_run_url("https://github.com/", "acme/widgets", "42"),
        "https://github.com/acme/widgets/actions/runs/42"
    );
}
