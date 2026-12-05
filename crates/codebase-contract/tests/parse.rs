//! Milestone J1 acceptance check: valid contracts parse, invalid ones fail with the right
//! code, message and position. Fixtures live in `tests/fixtures/contract/`.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_contract::{Contract, Date, Diagnostic, check, parse};

type Test = Result<(), Box<dyn Error>>;

fn read(kind: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/contract")
        .join(kind)
        .join(format!("{name}.toml"));
    Ok(fs::read_to_string(path)?)
}

fn today() -> Result<Date, Box<dyn Error>> {
    Date::parse("2026-11-23").ok_or_else(|| "bad test date".into())
}

fn valid(name: &str) -> Result<Contract, Box<dyn Error>> {
    let src = read("valid", name)?;
    parse(&src).map_err(|d| format!("{name}: {d:?}").into())
}

// ---------------------------------------------------------------------------------------
// Valid contracts
// ---------------------------------------------------------------------------------------

#[test]
fn minimal_contract_parses() -> Test {
    let contract = valid("minimal")?;
    assert_eq!(contract.schema, 1);
    assert!(contract.kinds.is_empty());
    assert!(contract.rule.is_empty());
    Ok(())
}

#[test]
fn forgeron_worked_example_parses() -> Test {
    let contract = valid("forgeron")?;
    assert_eq!(contract.schema, 1);
    assert_eq!(contract.name.as_deref(), Some("forgeron"));
    assert_eq!(contract.extends.len(), 3);
    let kinds: Vec<&str> = contract.kinds.keys().map(String::as_str).collect();
    assert_eq!(kinds, ["app", "crate-set", "package", "template"]);
    let ids: Vec<&str> = contract.rule.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "import-rules",
            "neutral-entry-points",
            "documented-in-architecture"
        ]
    );
    let deps_rules = contract.deps.as_ref().map_or(0, |d| d.rule.len());
    assert_eq!(deps_rules, 3);
    assert_eq!(contract.waiver.len(), 1);
    assert_eq!(contract.tasks.len(), 4);
    Ok(())
}

#[test]
fn fonderie_worked_example_parses() -> Test {
    let contract = valid("fonderie")?;
    assert_eq!(contract.name.as_deref(), Some("fonderie"));
    assert_eq!(contract.kinds.len(), 4);
    assert_eq!(contract.rule.len(), 3);
    assert!(contract.tasks.contains_key("check"));
    Ok(())
}

#[test]
fn every_section_of_the_schema_parses() -> Test {
    let contract = valid("all-sections")?;
    assert_eq!(contract.deps.as_ref().map_or(0, |d| d.rule.len()), 3);
    assert_eq!(contract.rule.len(), 4);
    assert_eq!(contract.waiver.len(), 2);
    assert_eq!(contract.project.len(), 3);
    assert!(contract.toolchain.is_some());
    assert!(contract.env.is_some());
    assert!(contract.hooks.is_some());
    assert!(contract.agents.is_some());
    assert!(contract.ci.is_some());
    assert!(contract.licences.is_some());
    assert_eq!(contract.ecosystems.len(), 2);
    assert_eq!(contract.workflows.len(), 1);
    assert_eq!(contract.locked, ["env.mode", "licences.default"]);
    Ok(())
}

#[test]
fn ready_when_is_a_table_of_probes_and_interactive_a_boolean() -> Test {
    let contract = valid("ready-when")?;
    let ready = |name: &str| contract.tasks.get(name).and_then(|t| t.ready_when.as_ref());
    assert_eq!(ready("api").and_then(|r| r.port), Some(8080));
    assert_eq!(
        ready("logged").and_then(|r| r.log.as_deref()),
        Some("listening on")
    );
    assert_eq!(
        ready("health").and_then(|r| r.http.as_deref()),
        Some("http://localhost:3000/health")
    );
    let all = ready("all").ok_or("all")?;
    assert_eq!(all.port, Some(65535));
    assert_eq!(all.timeout.as_deref(), Some("1h"));
    assert_eq!(ready("api").and_then(|r| r.timeout.as_deref()), None);
    assert_eq!(
        contract.tasks.get("all").and_then(|t| t.interactive),
        Some(true)
    );
    assert_eq!(contract.tasks.get("api").and_then(|t| t.interactive), None);
    assert_eq!(
        contract.tasks.get("shell").and_then(|t| t.interactive),
        Some(true)
    );
    Ok(())
}

#[test]
fn valid_contracts_also_pass_the_dated_check() -> Test {
    for name in [
        "minimal",
        "forgeron",
        "fonderie",
        "all-sections",
        "ready-when",
    ] {
        let src = read("valid", name)?;
        check(&src, today()?).map_err(|d| format!("{name}: {d:?}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------

#[test]
fn dates_parse_and_count_days() -> Test {
    let a = Date::parse("2026-11-23").ok_or("a")?;
    let b = Date::parse("2027-12-31").ok_or("b")?;
    assert_eq!(a.days_until(b), 403);
    assert_eq!(b.days_until(a), -403);
    let leap = Date::parse("2028-02-29").ok_or("leap")?;
    let next = Date::parse("2028-03-01").ok_or("next")?;
    assert_eq!(leap.days_until(next), 1);
    assert!(Date::parse("2027-02-29").is_none());
    assert!(Date::parse("2026-13-01").is_none());
    assert!(Date::parse("tomorrow").is_none());
    assert!(Date::parse("2026-1-1").is_none());
    assert!(a < b);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Invalid contracts: one fixture per error code and per case
// ---------------------------------------------------------------------------------------

/// Which entry point reports the error.
#[derive(Clone, Copy)]
enum Via {
    /// `parse`: no date is known.
    Parse,
    /// `check` with today's date; `parse` alone must accept the file.
    Check,
}

struct Expect {
    fixture: &'static str,
    code: &'static str,
    via: Via,
    /// Inclusive range of the reported line.
    lines: (u32, u32),
    /// The exact column, when the position is not ambiguous.
    column: Option<u32>,
    /// Substrings the `what` line must contain.
    what: &'static [&'static str],
    /// Substrings the `what` line must not contain.
    absent: &'static [&'static str],
    /// Substrings the `fix` line must contain.
    fix: &'static [&'static str],
}

const fn expect(fixture: &'static str, code: &'static str, via: Via, line: u32) -> Expect {
    Expect {
        fixture,
        code,
        via,
        lines: (line, line),
        column: None,
        what: &[],
        absent: &[],
        fix: &[],
    }
}

const TABLE: &[Expect] = &[
    Expect {
        what: &[],
        ..expect("syntax-error", "CBK-0101", Via::Parse, 2)
    },
    Expect {
        column: Some(1),
        what: &["unknown key `pathz`", "`kinds.app`", "did you mean `paths`"],
        ..expect("unknown-key-in-kind", "CBK-0102", Via::Parse, 4)
    },
    Expect {
        column: Some(2),
        what: &["unknown key `kind`", "did you mean `kinds`"],
        ..expect("unknown-key-top-level", "CBK-0102", Via::Parse, 3)
    },
    Expect {
        column: Some(1),
        what: &[
            "unknown key `sevrity`",
            "`rule[0]`",
            "did you mean `severity`",
        ],
        ..expect("unknown-key-in-rule", "CBK-0102", Via::Parse, 6)
    },
    Expect {
        column: Some(10),
        what: &["unknown key `form`", "did you mean `from`"],
        ..expect("unknown-key-in-toolchain", "CBK-0102", Via::Parse, 4)
    },
    Expect {
        column: Some(1),
        what: &["unknown key `xylophone`"],
        absent: &["did you mean"],
        fix: &["schema", "kinds"],
        ..expect("unknown-key-no-suggestion", "CBK-0102", Via::Parse, 2)
    },
    Expect {
        column: Some(1),
        what: &["`app`", "`tool`", "apps/web"],
        ..expect("overlapping-kinds", "CBK-0103", Via::Parse, 7)
    },
    Expect {
        column: Some(1),
        what: &["`tool-crate`", "`core`"],
        ..expect("overlapping-kinds-wildcards", "CBK-0103", Via::Parse, 7)
    },
    Expect {
        column: Some(1),
        what: &["schema"],
        fix: &["schema = 1"],
        ..expect("missing-schema", "CBK-0104", Via::Parse, 1)
    },
    Expect {
        column: Some(10),
        what: &["schema", "integer"],
        ..expect("schema-not-integer", "CBK-0105", Via::Parse, 1)
    },
    Expect {
        column: Some(10),
        what: &["schema 2"],
        fix: &["upgrade"],
        ..expect("schema-newer", "CBK-0106", Via::Parse, 1)
    },
    Expect {
        column: Some(10),
        what: &["schema 0"],
        ..expect("schema-zero", "CBK-0106", Via::Parse, 1)
    },
    Expect {
        column: Some(8),
        what: &["`name`"],
        ..expect("wrong-type", "CBK-0107", Via::Parse, 2)
    },
    Expect {
        lines: (3, 4),
        what: &["`id`", "`rule[0]`"],
        ..expect("missing-field", "CBK-0107", Via::Parse, 3)
    },
    Expect {
        column: Some(12),
        what: &["https://example.com/policy", "`extends`"],
        fix: &["gh:", "git:", "path:"],
        ..expect("invalid-extends", "CBK-0108", Via::Parse, 2)
    },
    Expect {
        column: Some(11),
        what: &["soon", "timeout"],
        ..expect("invalid-timeout", "CBK-0108", Via::Parse, 5)
    },
    Expect {
        column: Some(26),
        what: &[".env"],
        ..expect("env-file-is-secret", "CBK-0108", Via::Parse, 4)
    },
    Expect {
        column: Some(8),
        what: &["stirct", "did you mean `strict`"],
        ..expect("invalid-enum-value", "CBK-0108", Via::Parse, 4)
    },
    Expect {
        column: Some(6),
        what: &["`same`", "rule"],
        ..expect("duplicate-rule-id", "CBK-0109", Via::Parse, 8)
    },
    Expect {
        column: Some(6),
        what: &["`same`", "deps.rule"],
        ..expect("duplicate-deps-rule-id", "CBK-0109", Via::Parse, 8)
    },
    Expect {
        lines: (3, 4),
        what: &["`owner`", "waiver"],
        ..expect("waiver-incomplete", "CBK-0110", Via::Parse, 3)
    },
    Expect {
        column: Some(11),
        what: &["2026-03-01", "expired"],
        ..expect("waiver-expired", "CBK-0111", Via::Check, 7)
    },
    Expect {
        column: Some(11),
        what: &["212 days", "90"],
        ..expect("waiver-too-long", "CBK-0112", Via::Parse, 7)
    },
    Expect {
        column: Some(11),
        what: &["403 days", "90"],
        ..expect("waiver-too-long-from-today", "CBK-0112", Via::Check, 6)
    },
    Expect {
        column: Some(11),
        what: &["tomorrow", "date"],
        ..expect("waiver-bad-date", "CBK-0113", Via::Parse, 5)
    },
    Expect {
        column: Some(1),
        what: &["`expr`", "`delegate`"],
        ..expect("rule-two-levels", "CBK-0114", Via::Parse, 6)
    },
    Expect {
        lines: (3, 4),
        what: &["`none`", "one of"],
        ..expect("rule-no-level", "CBK-0114", Via::Parse, 3)
    },
    Expect {
        column: Some(1),
        what: &["`deny`", "`allow_only`"],
        ..expect("deps-rule-two-forms", "CBK-0114", Via::Parse, 6)
    },
    Expect {
        column: Some(1),
        what: &["`run`", "`script`"],
        ..expect("task-run-and-script", "CBK-0114", Via::Parse, 5)
    },
    Expect {
        what: &["`ready_when`", "port", "log", "http"],
        ..expect("ready-when-no-probe", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["`ready_when`", "port", "log", "http"],
        ..expect("ready-when-empty-table", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["`0`", "ready_when.port", "1 to 65535"],
        ..expect("ready-when-port-zero", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["`65536`", "ready_when.port"],
        ..expect("ready-when-port-too-big", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["ready_when.log", "empty"],
        ..expect("ready-when-empty-log", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["https://localhost:3000", "ready_when.http"],
        fix: &["http://"],
        ..expect("ready-when-https", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["ready_when.http", "user"],
        ..expect("ready-when-userinfo", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["ready_when.http", "host"],
        ..expect("ready-when-no-host", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["`2h`", "ready_when.timeout", "1h"],
        ..expect("ready-when-timeout-too-long", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["`soon`", "ready_when.timeout"],
        ..expect("ready-when-bad-timeout", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        what: &["unknown key `probe`", "ready_when"],
        ..expect("ready-when-unknown-key", "CBK-0102", Via::Parse, 6)
    },
    Expect {
        what: &["ready_when", "table"],
        fix: &["port", "log", "http"],
        ..expect("ready-when-string-form", "CBK-0108", Via::Parse, 6)
    },
    Expect {
        column: Some(8),
        what: &["^24.0.0", "node"],
        ..expect("toolchain-range", "CBK-0115", Via::Parse, 4)
    },
];

fn diagnose(case: &Expect) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    let src = read("invalid", case.fixture)?;
    match case.via {
        Via::Parse => match parse(&src) {
            Ok(_) => Err(format!("{}: parse accepted an invalid contract", case.fixture).into()),
            Err(diagnostics) => Ok(diagnostics),
        },
        Via::Check => {
            if let Err(diagnostics) = parse(&src) {
                return Err(format!(
                    "{}: parse alone must accept it (it needs a date): {diagnostics:?}",
                    case.fixture
                )
                .into());
            }
            match check(&src, today()?) {
                Ok(_) => Err(format!("{}: check accepted it", case.fixture).into()),
                Err(diagnostics) => Ok(diagnostics),
            }
        }
    }
}

fn verify(case: &Expect) -> Test {
    let diagnostics = diagnose(case)?;
    let found = diagnostics
        .iter()
        .find(|d| d.code == case.code)
        .ok_or_else(|| format!("{}: no {} in {diagnostics:?}", case.fixture, case.code))?;
    assert_eq!(
        diagnostics.len(),
        1,
        "{}: exactly one diagnostic expected, got {diagnostics:?}",
        case.fixture
    );
    for text in case.what {
        assert!(
            found.what.contains(text),
            "{}: `what` lacks {text:?}: {}",
            case.fixture,
            found.what
        );
    }
    for text in case.absent {
        assert!(
            !found.what.contains(text),
            "{}: `what` must not contain {text:?}: {}",
            case.fixture,
            found.what
        );
    }
    for text in case.fix {
        assert!(
            found.fix.contains(text),
            "{}: `fix` lacks {text:?}: {}",
            case.fixture,
            found.fix
        );
    }
    let location = found
        .location
        .ok_or_else(|| format!("{}: no location", case.fixture))?;
    assert!(
        (case.lines.0..=case.lines.1).contains(&location.line),
        "{}: line {} not in {:?}",
        case.fixture,
        location.line,
        case.lines
    );
    if let Some(column) = case.column {
        assert_eq!(location.column, column, "{}: column", case.fixture);
    }
    // The error standard (DEC-0039): code, what, why, fix, docs.
    assert!(found.code.starts_with("CBK-01") && found.code.len() == 8);
    assert!(!found.what.is_empty() && !found.why.is_empty() && !found.fix.is_empty());
    assert!(found.docs.starts_with("https://") && found.docs.ends_with(found.code));
    assert!(!found.what.contains('\n'), "`what` is one line");
    Ok(())
}

#[test]
fn every_invalid_fixture_reports_its_code_message_and_position() -> Test {
    for case in TABLE {
        verify(case)?;
    }
    Ok(())
}

#[test]
fn every_parse_time_error_code_has_a_fixture() {
    let covered: Vec<&str> = TABLE.iter().map(|e| e.code).collect();
    for number in 101..=115 {
        let code = format!("CBK-0{number}");
        assert!(covered.contains(&code.as_str()), "no fixture for {code}");
    }
}

#[test]
fn every_invalid_fixture_file_is_in_the_table() -> Test {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/contract/invalid");
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let stem = name.trim_end_matches(".toml");
        assert!(
            TABLE.iter().any(|e| e.fixture == stem),
            "{name} is not covered by the table"
        );
    }
    Ok(())
}

#[test]
fn a_waiver_lasting_longer_than_90_days_is_fine_when_the_policy_allows_it() -> Test {
    let src = "schema = 1\n\n[policy]\nwaiver_max_days = 400\n\n[[waiver]]\nrule = \"r\"\n\
               reason = \"x\"\ncreated = \"2026-11-01\"\nexpires = \"2027-06-01\"\nowner = \"@o\"\n";
    check(src, today()?).map_err(|d| format!("{d:?}"))?;
    Ok(())
}

#[test]
fn a_waiver_expiring_today_is_not_expired() -> Test {
    let src = "schema = 1\n\n[[waiver]]\nrule = \"r\"\nreason = \"x\"\nexpires = \"2026-11-23\"\nowner = \"@o\"\n";
    check(src, today()?).map_err(|d| format!("{d:?}"))?;
    Ok(())
}

#[test]
fn several_problems_are_all_reported() -> Test {
    let src = "schema = 1\n\n[[rule]]\nid = \"a\"\nexpr = \"1\"\n\n[[rule]]\nid = \"a\"\nexpr = \"1\"\n\n\
               [[rule]]\nid = \"b\"\n";
    let diagnostics = parse(src).err().ok_or("accepted")?;
    let codes: Vec<&str> = diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["CBK-0109", "CBK-0114"]);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Rendering (design/10 section 4)
// ---------------------------------------------------------------------------------------

#[test]
fn the_first_line_of_a_rendered_error_is_self_sufficient() -> Test {
    let src = read("invalid", "unknown-key-in-kind")?;
    let diagnostics = parse(&src).err().ok_or("accepted")?;
    let diagnostic = diagnostics.first().ok_or("none")?;
    let text = diagnostic.render("codebase.toml", &src);
    let first = text.lines().next().ok_or("empty")?;
    assert_eq!(first, format!("error[CBK-0102]: {}", diagnostic.what));
    assert!(text.contains("--> codebase.toml:4:1"), "{text}");
    assert!(text.contains("4 | pathz = [\"apps/*\"]"), "{text}");
    assert!(text.contains("^^^^^"), "{text}");
    assert!(text.contains("= why: "), "{text}");
    assert!(text.contains("= fix: "), "{text}");
    assert!(
        text.contains(&format!("= docs: {}", diagnostic.docs)),
        "{text}"
    );
    Ok(())
}

#[test]
fn positions_do_not_depend_on_line_endings() -> Test {
    let src = read("invalid", "unknown-key-in-kind")?.replace('\n', "\r\n");
    let diagnostics = parse(&src).err().ok_or("accepted")?;
    let location = diagnostics
        .first()
        .and_then(|d| d.location)
        .ok_or("no location")?;
    assert_eq!((location.line, location.column), (4, 1));
    Ok(())
}

#[test]
fn columns_count_characters_not_bytes() -> Test {
    let src = "schema = 1\nname = \"é\"\nxylophone = true\n";
    let diagnostics = parse(src).err().ok_or("accepted")?;
    let location = diagnostics
        .first()
        .and_then(|d| d.location)
        .ok_or("no location")?;
    assert_eq!((location.line, location.column), (3, 1));
    let src = "schema = 1\nextends = [\"gh:é/x@v1\", \"https://x\"]\n";
    let diagnostics = parse(src).err().ok_or("accepted")?;
    let location = diagnostics
        .first()
        .and_then(|d| d.location)
        .ok_or("no location")?;
    // `extends = [` is 11 characters, `"gh:é/x@v1"` is 11 more, then `, `.
    assert_eq!((location.line, location.column), (2, 25));
    Ok(())
}
