//! Milestone J2 acceptance check (MIS-0041): JUnit XML reports read into test outcomes.
//!
//! Each of the six real reports of spike S6 (`tests/fixtures/junit/<runner>/`, written by
//! vitest 5.1.2, cargo-nextest 0.9.152 and bun test 1.4.5) gives its golden list of cases,
//! written from reading the reports by eye (`tests/expect/<runner>-<report>.txt` of this
//! crate): identity, occurrence, outcome, message. nextest's rerun inside one report is
//! `flaky`; a failure followed by a pass across two attempts is `flaky`. A report with a DTD
//! (an external entity, the "billion laughs") is refused, reading nothing; a truncated, empty,
//! non-UTF-8 or non-XML report is an error, never a panic.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use codebase_junit::{Case, Outcome, Test as Merged, merge, parse, renumber};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sample(runner: &str, report: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        root()
            .join("tests/fixtures/junit")
            .join(runner)
            .join(format!("{report}.xml")),
    )?)
}

fn outcome(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Passed => "passed",
        Outcome::Failed => "failed",
        Outcome::Skipped => "skipped",
        Outcome::Flaky => "flaky",
    }
}

/// One line per case, as the goldens are written.
fn lines(cases: &[Case]) -> String {
    cases
        .iter()
        .map(|case| {
            format!(
                "{} | {} | {} | {} | {} | {:?}\n",
                case.suites.join(" / "),
                case.classname,
                case.name,
                case.occurrence,
                outcome(case.outcome),
                case.message
            )
        })
        .collect()
}

#[test]
fn each_sample_gives_its_golden_cases() -> Test {
    for runner in ["vitest", "nextest", "bun"] {
        for report in ["report", "report-retry"] {
            let cases =
                parse(&sample(runner, report)?).map_err(|e| format!("{runner}/{report}: {e}"))?;
            let golden = fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/expect")
                    .join(format!("{runner}-{report}.txt")),
            )?
            .replace("\r\n", "\n");
            assert_eq!(lines(&cases), golden, "{runner}/{report}");
            // A pass, a failure and a skip in each.
            for wanted in [Outcome::Passed, Outcome::Failed, Outcome::Skipped] {
                assert!(
                    cases.iter().any(|c| c.outcome == wanted),
                    "{runner}/{report}: no {wanted:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_rerun_inside_a_nextest_report_is_flaky() -> Test {
    let cases = parse(&sample("nextest", "report-retry")?)?;
    let flaky: Vec<&Case> = cases
        .iter()
        .filter(|c| c.outcome == Outcome::Flaky)
        .collect();
    assert_eq!(flaky.len(), 1);
    assert_eq!(flaky[0].name, "math::fails_once_then_passes");
    // The test that failed twice (`<failure>` and `<rerunFailure>`) is failed.
    let twice = cases
        .iter()
        .find(|c| c.name == "math::subtracts_wrongly")
        .ok_or("no case")?;
    assert_eq!(twice.outcome, Outcome::Failed);
    Ok(())
}

fn find<'t>(tests: &'t [Merged], name: &str) -> Result<&'t Merged, Box<dyn Error>> {
    tests
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("no test {name}").into())
}

#[test]
fn a_failure_then_a_pass_across_attempts_is_flaky() -> Test {
    for runner in ["vitest", "bun", "nextest"] {
        let first = parse(&sample(runner, "report")?)?;
        let second = parse(&sample(runner, "report-retry")?)?;
        let tests = merge(&[(1, first), (2, second)]);
        assert_eq!(tests.len(), 4, "{runner}");
        let name = |vitest: &'static str, nextest: &'static str, bun: &'static str| match runner {
            "vitest" => vitest,
            "nextest" => nextest,
            _ => bun,
        };
        let flaky = find(
            &tests,
            name(
                "math > fails once then passes",
                "math::fails_once_then_passes",
                "fails once then passes",
            ),
        )?;
        assert_eq!(flaky.outcome, Outcome::Flaky, "{runner}");
        assert_eq!(
            flaky.attempts.first(),
            Some(&(1, Outcome::Failed)),
            "{runner}"
        );
        assert_eq!(flaky.attempts.len(), 2, "{runner}");
        assert!(flaky.message.is_some(), "{runner}");
        let failed = find(
            &tests,
            name(
                "math > subtracts wrongly",
                "math::subtracts_wrongly",
                "subtracts wrongly",
            ),
        )?;
        assert_eq!(failed.outcome, Outcome::Failed, "{runner}");
        assert_eq!(
            failed.attempts,
            [(1, Outcome::Failed), (2, Outcome::Failed)],
            "{runner}"
        );
        let passed = find(&tests, name("math > adds", "math::adds", "adds"))?;
        assert_eq!(passed.outcome, Outcome::Passed, "{runner}");
        assert_eq!(passed.message, None);
        let skipped = find(
            &tests,
            name(
                "math > divides later",
                "math::divides_later",
                "divides later",
            ),
        )?;
        assert_eq!(skipped.outcome, Outcome::Skipped, "{runner}");
    }
    Ok(())
}

#[test]
fn the_final_outcome_is_the_last_attempts() -> Test {
    let case = |outcome, message: Option<&str>| Case {
        suites: vec!["s".to_owned()],
        classname: "c".to_owned(),
        name: "t".to_owned(),
        occurrence: 0,
        outcome,
        message: message.map(str::to_owned),
    };
    // A pass then a failure: failed, with the failure's message.
    let tests = merge(&[
        (1, vec![case(Outcome::Passed, None)]),
        (2, vec![case(Outcome::Failed, Some("boom"))]),
    ]);
    assert_eq!(tests.len(), 1);
    assert_eq!(tests[0].outcome, Outcome::Failed);
    assert_eq!(tests[0].message.as_deref(), Some("boom"));
    // A test only in the first attempt's reports keeps that outcome.
    let other = Case {
        name: "u".to_owned(),
        ..case(Outcome::Passed, None)
    };
    let tests = merge(&[
        (1, vec![case(Outcome::Failed, Some("x")), other.clone()]),
        (3, vec![case(Outcome::Passed, None)]),
    ]);
    assert_eq!(tests[0].outcome, Outcome::Flaky);
    assert_eq!(
        tests[0].attempts,
        [(1, Outcome::Failed), (3, Outcome::Passed)]
    );
    assert_eq!(tests[1].name, "u");
    assert_eq!(tests[1].outcome, Outcome::Passed);
    assert_eq!(tests[1].attempts, [(1, Outcome::Passed)]);
    Ok(())
}

#[test]
fn the_same_identity_twice_is_kept_apart_by_its_occurrence() -> Test {
    let report = b"<testsuites><testsuite name=\"s\">\
        <testcase classname=\"c\" name=\"t\"/>\
        <testcase classname=\"c\" name=\"t\"><failure message=\"second\"/></testcase>\
        <testcase classname=\"c\" name=\"u\"/>\
        </testsuite></testsuites>";
    let cases = parse(report)?;
    let occurrences: Vec<(String, u32)> = cases
        .iter()
        .map(|c| (c.name.clone(), c.occurrence))
        .collect();
    assert_eq!(
        occurrences,
        [
            ("t".to_owned(), 0),
            ("t".to_owned(), 1),
            ("u".to_owned(), 0)
        ]
    );
    // Two reports of one attempt: numbered across both.
    let mut both = parse(report)?;
    both.extend(parse(report)?);
    renumber(&mut both);
    let numbers: Vec<u32> = both.iter().map(|c| c.occurrence).collect();
    assert_eq!(numbers, [0, 1, 0, 2, 3, 1]);
    Ok(())
}

#[test]
fn shapes_the_runners_write_are_read_and_unknown_elements_ignored() -> Test {
    // No `<testsuites>` root, no `time`, an unknown element and an unknown attribute.
    let report = "\u{feff}<?xml version=\"1.0\"?>\n<testsuite name=\"only\" extra=\"1\">\
        <properties><property name=\"a\" value=\"b\"/></properties>\
        <testcase name=\"t\"><error message=\"bad\" type=\"E\">trace</error><system-out>out</system-out></testcase>\
        <testcase classname=\"k\" name=\"skip\"><skipped message=\"later\"/></testcase>\
        <whatever/>\
        </testsuite>";
    let cases = parse(report.as_bytes())?;
    assert_eq!(cases.len(), 2);
    assert_eq!(cases[0].suites, ["only"]);
    assert_eq!(cases[0].classname, "");
    assert_eq!(cases[0].outcome, Outcome::Failed);
    assert_eq!(cases[0].message.as_deref(), Some("bad"));
    assert_eq!(cases[1].outcome, Outcome::Skipped);
    assert_eq!(cases[1].message, None);
    // An empty `<testsuites/>` holds no case, and is no error.
    assert_eq!(parse(b"<testsuites/>")?, Vec::<Case>::new());
    Ok(())
}

#[test]
fn a_message_is_cut_to_1024_bytes_on_a_character_boundary() -> Test {
    // 1023 ASCII bytes, then a 2-byte character that would end at byte 1025.
    let message = format!("{}é{}", "a".repeat(1023), "b".repeat(100));
    let report = format!(
        "<testsuites><testsuite name=\"s\"><testcase name=\"t\"><failure message=\"{message}\"/></testcase></testsuite></testsuites>"
    );
    let cases = parse(report.as_bytes())?;
    let kept = cases[0].message.clone().ok_or("no message")?;
    assert_eq!(kept, "a".repeat(1023));
    let report = report.replace(&message, &"z".repeat(5000));
    let cases = parse(report.as_bytes())?;
    assert_eq!(cases[0].message.as_ref().map(String::len), Some(1024));
    Ok(())
}

/// A directory of its own under the system's temporary directory, removed at the end.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn an_external_entity_reads_nothing() -> Test {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("cb-junit-xxe-{}", std::process::id())));
    fs::create_dir_all(&scratch.0)?;
    let canary = scratch.0.join("canary.txt");
    fs::write(&canary, "SECRET-CANARY")?;
    let url = format!(
        "file:///{}",
        canary
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    for (entity, reference) in [
        (format!("<!ENTITY e SYSTEM \"{url}\">"), "&e;"),
        (format!("<!ENTITY % p SYSTEM \"{url}\"> %p;"), "x"),
        (
            "<!ENTITY e SYSTEM \"http://127.0.0.1:9/x\">".to_owned(),
            "&e;",
        ),
    ] {
        let report = format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE testsuites [{entity}]>\n<testsuites><testsuite name=\"s\"><testcase classname=\"c\" name=\"{reference}\"><failure message=\"{reference}\"/></testcase></testsuite></testsuites>\n"
        );
        let result = parse(report.as_bytes());
        let error = result.err().ok_or("a report with a DTD was read")?;
        assert!(error.to_string().contains("DTD"), "{error}");
        assert!(!error.to_string().contains("SECRET-CANARY"));
    }
    Ok(())
}

#[test]
fn the_billion_laughs_is_refused_at_once() -> Test {
    let mut entities = String::from("<!ENTITY lol \"lol\">");
    for level in 1..=9 {
        let previous = if level == 1 {
            "lol".to_owned()
        } else {
            format!("lol{}", level - 1)
        };
        entities.push_str(&format!(
            "<!ENTITY lol{level} \"{}\">",
            format!("&{previous};").repeat(10)
        ));
    }
    let report = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE testsuites [{entities}]>\n<testsuites><testsuite name=\"s\"><testcase classname=\"c\" name=\"&lol9;\"/></testsuite></testsuites>\n"
    );
    let start = Instant::now();
    let result = parse(report.as_bytes());
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(result.is_err(), "the billion laughs was read");
    Ok(())
}

#[test]
fn a_broken_report_is_an_error_not_a_panic() -> Test {
    let whole = sample("nextest", "report-retry")?;
    // Every truncation of a real report: an error or, for none of them, a panic.
    for cut in (0..whole.len()).step_by(97) {
        let part = whole.get(..cut).ok_or("cut")?;
        assert!(parse(part).is_err(), "cut at {cut} was read");
    }
    for (bytes, what) in [
        (&b""[..], "empty"),
        (b"not xml at all", "text"),
        (b"{\"json\": true}", "JSON"),
        (b"<html><body>no</body></html>", "another root"),
        (
            b"<testsuites><testsuite name=\"\xff\xfe\"/></testsuites>",
            "not UTF-8",
        ),
        (
            b"<testsuites><testcase name=\"a\"></testsuites>",
            "mismatched",
        ),
    ] {
        let error = parse(bytes).err().ok_or(what)?;
        assert!(!error.to_string().is_empty(), "{what}");
    }
    Ok(())
}
