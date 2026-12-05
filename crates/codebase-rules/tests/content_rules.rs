//! Milestone J2 acceptance check (MIS-0091): `max_size` and `forbids_content` evaluate.
//!
//! The model is built by hand and the files are in memory, as in `primitives.rs`.

use std::error::Error;

use codebase_model::contract::{Date, Severity, parse};
use codebase_model::{Finding, MemorySource, Project, SCHEMA, Workspace};
use codebase_rules::{Failure, Input, evaluate};

type Test = Result<(), Box<dyn Error>>;

fn project(id: &str) -> Project {
    Project {
        id: id.to_owned(),
        aliases: Vec::new(),
        kind: None,
        tags: Vec::new(),
        languages: Vec::new(),
        manifests: Vec::new(),
        members: Vec::new(),
    }
}

fn run(
    contract: &str,
    projects: &[&str],
    files: &[(&str, &[u8])],
) -> Result<Result<Vec<Finding>, Failure>, Box<dyn Error>> {
    let contract = parse(contract).map_err(|d| format!("the contract is invalid: {d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: projects.iter().map(|id| project(id)).collect(),
        edges: Vec::new(),
        notices: Vec::new(),
    };
    let mut source = MemorySource::new();
    for (path, content) in files {
        source.insert(*path, content.to_vec());
    }
    let input = Input {
        contract: &contract,
        contract_text: None,
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 12, 5).ok_or("the test date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    Ok(evaluate(&input).map(|evaluation| evaluation.findings))
}

fn findings(
    contract: &str,
    projects: &[&str],
    files: &[(&str, &[u8])],
) -> Result<Vec<Finding>, Box<dyn Error>> {
    run(contract, projects, files)?.map_err(|failure| format!("{failure:?}").into())
}

/// `(path, line)` of each finding.
fn places(findings: &[Finding]) -> Vec<(&str, Option<u32>)> {
    findings
        .iter()
        .map(|f| (f.path.as_deref().unwrap_or(""), f.line))
        .collect()
}

const SIZE: &str = "schema = 1
[[rule]]
id = \"size\"
max_size = { bytes = 10 }
";

#[test]
fn a_file_at_the_limit_passes_and_one_over_it_is_a_finding() -> Test {
    let found = findings(
        SIZE,
        &["."],
        &[
            ("at.txt", b"0123456789"),
            ("over.txt", b"0123456789a"),
            ("small.txt", b""),
        ],
    )?;
    assert_eq!(places(&found), [("over.txt", None)]);
    let first = found.first().ok_or("a finding")?;
    assert_eq!(first.code, "CBK-0324");
    assert_eq!(first.project.as_deref(), Some("."));
    assert_eq!(first.severity, Severity::Error);
    assert!(first.message.contains("11"), "{}", first.message);
    assert!(first.message.contains("10"), "{}", first.message);
    Ok(())
}

#[test]
fn the_size_counts_bytes_not_characters() -> Test {
    // Three characters, six bytes.
    let found = findings(
        "schema = 1\n[[rule]]\nid = \"size\"\nmax_size = { bytes = 5 }\n",
        &["."],
        &[("accents.txt", "\u{e9}\u{e9}\u{e9}".as_bytes())],
    )?;
    assert_eq!(places(&found), [("accents.txt", None)]);
    Ok(())
}

#[test]
fn max_size_paths_narrow_the_files_and_a_bang_excludes() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"size\"
max_size = { bytes = 3, paths = [\"docs/**\", \"!**/*.snap\"] }
";
    let big: &[u8] = b"abcdef";
    let found = findings(
        contract,
        &["."],
        &[
            ("docs/a.md", big),
            ("docs/deep/b.md", big),
            ("docs/c.snap", big),
            ("src/d.rs", big),
        ],
    )?;
    assert_eq!(
        places(&found),
        [("docs/a.md", None), ("docs/deep/b.md", None)]
    );
    Ok(())
}

#[test]
fn only_exclusions_mean_every_file_but_those() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"size\"
max_size = { bytes = 3, paths = [\"**/*.lock\", \"**/Cargo.lock\"] }
";
    // Without a bang, the globs select: only lock files are measured.
    let found = findings(
        contract,
        &["."],
        &[("a.lock", b"abcdef"), ("b.txt", b"abcdef")],
    )?;
    assert_eq!(places(&found), [("a.lock", None)]);
    let contract = "schema = 1
[[rule]]
id = \"size\"
max_size = { bytes = 3, paths = [\"!**/*.lock\"] }
";
    let found = findings(
        contract,
        &["."],
        &[("a.lock", b"abcdef"), ("sub/b.txt", b"abcdef")],
    )?;
    assert_eq!(places(&found), [("sub/b.txt", None)]);
    Ok(())
}

#[test]
fn paths_are_relative_to_the_project_and_a_slash_means_the_root() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"size\"
for = \"path:apps/web\"
max_size = { bytes = 3, paths = [\"src/**\"] }
";
    let big: &[u8] = b"abcdef";
    let found = findings(
        contract,
        &[".", "apps/web"],
        &[
            ("apps/web/src/a.ts", big),
            ("apps/web/other/b.ts", big),
            ("src/c.ts", big),
        ],
    )?;
    assert_eq!(places(&found), [("apps/web/src/a.ts", None)]);
    assert_eq!(
        found.first().and_then(|f| f.project.as_deref()),
        Some("apps/web")
    );
    let contract = "schema = 1
[[rule]]
id = \"size\"
for = \"path:apps/web\"
max_size = { bytes = 3, paths = [\"/apps/web/src/**\"] }
";
    let found = findings(
        contract,
        &[".", "apps/web"],
        &[
            ("apps/web/src/a.ts", big),
            ("apps/web/other/b.ts", big),
            ("src/c.ts", big),
        ],
    )?;
    // The glob is anchored at the root; the files are still the project's own.
    assert_eq!(places(&found), [("apps/web/src/a.ts", None)]);
    Ok(())
}

#[test]
fn a_file_of_a_nested_project_is_reported_once_for_the_nearest_project() -> Test {
    let found = findings(
        SIZE,
        &[".", "apps/web"],
        &[
            ("apps/web/big.txt", b"0123456789a"),
            ("big.txt", b"0123456789a"),
        ],
    )?;
    assert_eq!(
        found
            .iter()
            .map(|f| (f.project.as_deref(), f.path.as_deref()))
            .collect::<Vec<_>>(),
        [
            (Some("."), Some("big.txt")),
            (Some("apps/web"), Some("apps/web/big.txt"))
        ]
    );
    Ok(())
}

const KEY: &str = "schema = 1
[[rule]]
id = \"content\"
forbids_content = { regex = 'SECRET' }
";

#[test]
fn a_match_is_found_on_the_first_a_middle_and_the_last_line() -> Test {
    let found = findings(
        KEY,
        &["."],
        &[
            ("first.txt", b"SECRET\nb\nc\n"),
            ("middle.txt", b"a\nb\nxx SECRET xx\nd\ne\n"),
            ("last.txt", b"a\nb\nSECRET"),
            ("none.txt", b"a\nb\nc\n"),
            ("empty.txt", b""),
        ],
    )?;
    assert_eq!(
        places(&found),
        [
            ("first.txt", Some(1)),
            ("last.txt", Some(3)),
            ("middle.txt", Some(3))
        ]
    );
    let first = found.first().ok_or("a finding")?;
    assert_eq!(first.code, "CBK-0325");
    assert_eq!(first.project.as_deref(), Some("."));
    Ok(())
}

#[test]
fn only_the_first_match_of_a_file_is_reported() -> Test {
    let found = findings(KEY, &["."], &[("a.txt", b"x\nSECRET\nSECRET\nSECRET\n")])?;
    assert_eq!(places(&found), [("a.txt", Some(2))]);
    Ok(())
}

#[test]
fn the_finding_carries_the_line_and_the_rule_and_never_the_matched_text() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"key\"
message = \"A private key must not be committed.\"
fix = \"Remove `{{ path }}` and rotate the key.\"
forbids_content = { regex = 'BEGIN PRIVATE KEY[A-Za-z0-9]*' }
";
    let found = findings(
        contract,
        &["."],
        &[("id.pem", b"-----\nBEGIN PRIVATE KEYhunter2hunter2\n")],
    )?;
    assert_eq!(places(&found), [("id.pem", Some(2))]);
    let first = found.first().ok_or("a finding")?;
    let everything = format!("{first:?}");
    assert!(!everything.contains("hunter2"), "{everything}");
    assert!(!everything.contains("BEGIN PRIVATE KEY"), "{everything}");
    assert_eq!(first.rule, "key");
    assert!(first.why.contains("private key"), "{}", first.why);
    assert_eq!(first.fix, "Remove `id.pem` and rotate the key.");
    Ok(())
}

#[test]
fn the_pattern_is_not_anchored_and_multiline_is_off_by_default() -> Test {
    let anchored = "schema = 1
[[rule]]
id = \"c\"
forbids_content = { regex = '^MARK' }
";
    let found = findings(anchored, &["."], &[("a.txt", b"x\nMARK\n")])?;
    assert!(found.is_empty(), "`^` is the start of the file: {found:?}");
    let found = findings(anchored, &["."], &[("a.txt", b"MARK\nx\n")])?;
    assert_eq!(places(&found), [("a.txt", Some(1))]);
    let multiline = "schema = 1
[[rule]]
id = \"c\"
forbids_content = { regex = '(?m)^MARK$' }
";
    let found = findings(multiline, &["."], &[("a.txt", b"x\nMARK\ny\n")])?;
    assert_eq!(places(&found), [("a.txt", Some(2))]);
    Ok(())
}

#[test]
fn a_match_across_lines_reports_the_line_it_starts_on() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"c\"
forbids_content = { regex = '(?m)^<<<<<<< [^\\n]*\\n(?:[^\\n]*\\n)*?=======\\n' }
";
    let found = findings(
        contract,
        &["."],
        &[("a.txt", b"ok\nok\n<<<<<<< HEAD\nmine\n=======\ntheirs\n")],
    )?;
    assert_eq!(places(&found), [("a.txt", Some(3))]);
    Ok(())
}

#[test]
fn lines_ending_in_crlf_count_as_lines() -> Test {
    let found = findings(KEY, &["."], &[("a.txt", b"a\r\nb\r\nSECRET\r\n")])?;
    assert_eq!(places(&found), [("a.txt", Some(3))]);
    Ok(())
}

#[test]
fn a_binary_file_is_skipped() -> Test {
    // A NUL byte in the first 8 KiB.
    let found = findings(KEY, &["."], &[("bin.dat", b"SECRET\0\x01\x02")])?;
    assert!(found.is_empty(), "{found:?}");
    // A NUL byte after the first 8 KiB does not make the file binary.
    let mut late = vec![b'a'; 8192];
    late.extend_from_slice(b"\nSECRET\0");
    let found = findings(KEY, &["."], &[("late.dat", &late)])?;
    assert_eq!(places(&found), [("late.dat", Some(2))]);
    Ok(())
}

#[test]
fn a_file_that_is_not_utf8_is_matched_as_bytes() -> Test {
    let found = findings(
        KEY,
        &["."],
        &[("latin1.txt", b"caf\xe9\nSECRET \xff\xfe\n")],
    )?;
    assert_eq!(places(&found), [("latin1.txt", Some(2))]);
    let found = findings(KEY, &["."], &[("latin1.txt", b"caf\xe9\nclean\n")])?;
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}

#[test]
fn forbids_content_paths_narrow_the_files() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"c\"
forbids_content = { regex = 'SECRET', paths = [\"**/*.pem\", \"!vendor/**\"] }
";
    let found = findings(
        contract,
        &["."],
        &[
            ("a.pem", b"SECRET"),
            ("deep/b.pem", b"SECRET"),
            ("vendor/c.pem", b"SECRET"),
            ("d.txt", b"SECRET"),
        ],
    )?;
    assert_eq!(
        places(&found),
        [("a.pem", Some(1)), ("deep/b.pem", Some(1))]
    );
    Ok(())
}

#[test]
fn a_pattern_that_does_not_compile_is_a_contract_error_before_any_file_is_read() -> Test {
    for (key, text) in [
        ("forbids_content", "forbids_content = { regex = '(' }"),
        ("forbids_content", "forbids_content = { regex = '[z-a]' }"),
    ] {
        let contract = format!("schema = 1\n[[rule]]\nid = \"bad\"\n{text}\n");
        match run(&contract, &["."], &[("a.txt", b"x")])? {
            Err(Failure::Contract(diagnostics)) => {
                assert!(
                    diagnostics.iter().any(|d| d.code == "CBK-0301"),
                    "{key}: {diagnostics:?}"
                );
            }
            other => return Err(format!("{key}: expected a contract error, got {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn the_severity_and_the_date_of_a_rule_apply() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"size\"
severity = \"warning\"
becomes_error = \"2027-03-01\"
max_size = { bytes = 1 }
";
    let found = findings(contract, &["."], &[("a.txt", b"abc")])?;
    let first = found.first().ok_or("a finding")?;
    assert_eq!(first.severity, Severity::Warning);
    assert!(first.why.contains("2027-03-01"), "{}", first.why);
    Ok(())
}

#[test]
fn a_glob_without_a_slash_stands_for_the_name_at_any_depth() -> Test {
    let contract = "schema = 1
[[rule]]
id = \"c\"
forbids_content = { regex = 'SECRET', paths = [\"*.pem\"] }
";
    let found = findings(
        contract,
        &["."],
        &[
            ("a.pem", b"SECRET"),
            ("deep/er/b.pem", b"SECRET"),
            ("c.txt", b"SECRET"),
        ],
    )?;
    assert_eq!(
        places(&found),
        [("a.pem", Some(1)), ("deep/er/b.pem", Some(1))]
    );
    Ok(())
}
