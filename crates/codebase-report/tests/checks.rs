//! MIS-0040, milestone J2: the payloads of a check run of the GitHub Checks API, from the
//! findings (`research/github-reporting-limits.md`, F1 and F3). Pure: nothing is sent here.
//!
//! The golden `tests/expect/ci/checks-sample.json` was written by hand from the contract and
//! F3 before the code that renders it.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_model::Finding;
use codebase_model::contract::Severity;
use codebase_report::{
    ANNOTATION_MESSAGE_MAX_BYTES, ANNOTATION_TITLE_MAX_CHARS, ANNOTATIONS_PER_REQUEST,
    CHECK_RUN_NAME, CheckRun, Conclusion, OUTPUT_TEXT_MAX_CHARS, check_run,
};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// The five findings of `formats.rs`, in the order of the report.
fn sample() -> Vec<Finding> {
    let mut delegated = Finding::new(
        "import-rules",
        "CBK-0350",
        Severity::Error,
        "`src/a.js` must not import `src/b.js` (no-cross)",
        "the rule `no-cross` of dependency-cruiser forbids it",
        "remove the import, or change `.dependency-cruiser.cjs` with the owner of the rule",
    )
    .at("src/a.js", Some(7));
    delegated.detail = Some("tool: dependency-cruiser\nrule: no-cross".to_owned());
    vec![
        Finding::new(
            "extends",
            "CBK-0341",
            Severity::Info,
            "`extends` is not resolved by this version",
            "the layers named by `extends` carry rules",
            "none yet",
        ),
        Finding::new(
            "forbids-env-files",
            "CBK-0311",
            Severity::Warning,
            "`docs/a b,c:d é.md` is a file this project must not have",
            "an env file is a secret waiting to be committed",
            "delete `docs/a b,c:d é.md`",
        )
        .at("docs/a b,c:d é.md", None),
        delegated,
        Finding::new(
            "required-files",
            "CBK-0310",
            Severity::Error,
            "`apps/web` is missing `README.md`",
            "every project of this kind has this file",
            "create the file `apps/web/README.md`",
        )
        .in_project("apps/web")
        .at("apps/web/README.md", None),
        Finding::new(
            "versions-exact",
            "CBK-0319",
            Severity::Warning,
            "`typescript` is `^5.4` in `packages/a` (100% of versions must be exact)",
            "a range lets two installs differ",
            "write `5.4.5`",
        )
        .in_project("packages/a")
        .at("packages/a/package.json", Some(12)),
    ]
}

fn parse(text: &str) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(text)?)
}

/// The three kinds of payloads of `run`, as one document.
fn payloads(run: &CheckRun) -> Result<Value, Box<dyn Error>> {
    let updates = run
        .update_bodies()
        .iter()
        .map(|body| parse(body))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::json!({
        "create": parse(&run.create_body(SHA))?,
        "updates": updates,
        "complete": parse(&run.complete_body())?,
    }))
}

#[test]
fn the_payloads_of_the_sample_are_the_golden_ones() -> Test {
    let expected = parse(&fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/expect/ci/checks-sample.json"),
    )?)?;
    assert_eq!(payloads(&check_run(&sample()))?, expected);
    assert_eq!(CHECK_RUN_NAME, "codebase check");
    Ok(())
}

/// `count` errors, each with a path and a line, numbered in report order.
fn numbered(count: usize) -> Vec<Finding> {
    (0..count)
        .map(|index| {
            Finding::new(
                "r",
                "CBK-0310",
                Severity::Error,
                format!("m{index}"),
                "w",
                "f",
            )
            .at(&format!("f{index}.txt"), Some(2))
        })
        .collect()
}

#[test]
fn annotations_go_in_batches_of_at_most_50_in_report_order() -> Test {
    assert_eq!(ANNOTATIONS_PER_REQUEST, 50);
    for (count, batches) in [(0, 0), (1, 1), (50, 1), (51, 2), (120, 3)] {
        let findings = numbered(count);
        let run = check_run(&findings);
        assert_eq!(run.batches.len(), batches, "{count} findings");
        let mut next = 0;
        for batch in &run.batches {
            assert!(batch.annotations.len() <= 50);
            assert!(!batch.annotations.is_empty());
            assert_eq!(batch.annotations.len(), batch.findings.len());
            for (annotation, &at) in batch.annotations.iter().zip(&batch.findings) {
                assert_eq!(at, next, "report order");
                assert_eq!(annotation.message, format!("m{at}\nfix: f"));
                assert_eq!(annotation.path, format!("f{at}.txt"));
                next += 1;
            }
        }
        assert_eq!(next, count);

        // One `PATCH` per batch, at least one: the last completes the check run.
        let updates = run.update_bodies();
        assert_eq!(updates.len(), batches.max(1));
        for (position, body) in updates.iter().enumerate() {
            let body = parse(body)?;
            let annotations = body
                .pointer("/output/annotations")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            assert_eq!(
                annotations,
                run.batches.get(position).map_or(0, |b| b.annotations.len())
            );
            let last = position + 1 == updates.len();
            assert_eq!(
                body.get("status"),
                last.then(|| Value::from("completed")).as_ref()
            );
            assert_eq!(
                body.get("conclusion"),
                last.then(|| Value::from(if count == 0 { "success" } else { "failure" }))
                    .as_ref()
            );
        }
        // The creation carries no annotation.
        let create = parse(&run.create_body(SHA))?;
        assert_eq!(create.pointer("/output/annotations"), None);
        assert_eq!(create.get("status"), Some(&Value::from("in_progress")));
    }
    Ok(())
}

#[test]
fn levels_and_lines() {
    let findings = vec![
        Finding::new("r", "CBK-0310", Severity::Error, "e", "w", "f").at("a", Some(3)),
        Finding::new("r", "CBK-0310", Severity::Warning, "w", "w", "f").at("a", None),
        Finding::new("r", "CBK-0310", Severity::Info, "i", "w", "f").at("a", Some(9)),
    ];
    let run = check_run(&findings);
    let got: Vec<(&str, u32, u32)> = run
        .batches
        .iter()
        .flat_map(|batch| &batch.annotations)
        .map(|a| (a.annotation_level, a.start_line, a.end_line))
        .collect();
    assert_eq!(
        got,
        vec![("failure", 3, 3), ("warning", 1, 1), ("notice", 9, 9)]
    );
}

#[test]
fn findings_without_a_path_are_in_the_summary_only() {
    let findings = vec![
        Finding::new(
            "lone",
            "CBK-0341",
            Severity::Error,
            "no file here",
            "w",
            "do x",
        ),
        Finding::new("r", "CBK-0310", Severity::Warning, "a file", "w", "f").at("a.txt", None),
    ];
    let run = check_run(&findings);
    let annotated: Vec<_> = run.batches.iter().flat_map(|b| &b.findings).collect();
    assert_eq!(annotated, vec![&1]);
    assert!(
        run.summary
            .contains("- error CBK-0341 lone: no file here (fix: do x)"),
        "{}",
        run.summary
    );
    assert!(!run.summary.contains("a file"), "{}", run.summary);
    assert_eq!(run.conclusion, Conclusion::Failure);
}

#[test]
fn conclusions() {
    let error = Finding::new("r", "CBK-0310", Severity::Error, "m", "w", "f");
    let warning = Finding::new("r", "CBK-0310", Severity::Warning, "m", "w", "f");
    let info = Finding::new("r", "CBK-0310", Severity::Info, "m", "w", "f");
    assert_eq!(check_run(&[]).conclusion, Conclusion::Success);
    assert_eq!(
        check_run(&[]).title,
        "conform: 0 errors, 0 warnings, 0 infos"
    );
    assert_eq!(
        check_run(std::slice::from_ref(&warning)).conclusion,
        Conclusion::Neutral
    );
    assert_eq!(
        check_run(std::slice::from_ref(&info)).conclusion,
        Conclusion::Neutral
    );
    assert_eq!(
        check_run(&[info, warning, error]).conclusion,
        Conclusion::Failure
    );
    assert_eq!(Conclusion::Failure.as_str(), "failure");
    assert_eq!(Conclusion::Neutral.as_str(), "neutral");
    assert_eq!(Conclusion::Success.as_str(), "success");
}

#[test]
fn a_70000_character_message_is_cut_to_the_limit_with_the_marker() {
    // Two bytes per character: 140,000 bytes, over the 64 KB of F3.
    let long = "é".repeat(70_000);
    let finding =
        Finding::new("r", "CBK-0310", Severity::Error, long.clone(), "w", "f").at("a.txt", Some(1));
    let run = check_run(&[finding]);
    let message = run
        .batches
        .first()
        .and_then(|batch| batch.annotations.first())
        .map(|annotation| annotation.message.clone())
        .unwrap_or_default();
    assert_eq!(ANNOTATION_MESSAGE_MAX_BYTES, 64_000);
    assert!(
        message.len() <= ANNOTATION_MESSAGE_MAX_BYTES,
        "{} bytes",
        message.len()
    );
    assert!(message.len() > ANNOTATION_MESSAGE_MAX_BYTES - 8);
    let kept = message.strip_suffix('…').unwrap_or_default();
    assert!(!kept.is_empty(), "ends with the marker");
    assert!(
        long.starts_with(kept),
        "a prefix, cut on a character boundary"
    );
}

#[test]
fn a_title_and_a_summary_are_cut_to_their_limits() {
    let rule = "r".repeat(300);
    let finding =
        Finding::new(&rule, "CBK-0310", Severity::Warning, "m", "w", "f").at("a.txt", None);
    let run = check_run(&[finding]);
    let title = run
        .batches
        .first()
        .and_then(|batch| batch.annotations.first())
        .map(|annotation| annotation.title.clone())
        .unwrap_or_default();
    assert_eq!(ANNOTATION_TITLE_MAX_CHARS, 255);
    assert_eq!(title.chars().count(), 255);
    assert!(title.starts_with("CBK-0310 rrr"));
    assert!(title.ends_with('…'));

    // 100 findings with no file and a 1,000-character message: 100,000 characters of list.
    let findings: Vec<_> = (0..100)
        .map(|_| Finding::new("r", "CBK-0341", Severity::Info, "ü".repeat(1_000), "w", "f"))
        .collect();
    let run = check_run(&findings);
    assert_eq!(OUTPUT_TEXT_MAX_CHARS, 65_535);
    assert_eq!(run.summary.chars().count(), 65_535);
    assert!(run.summary.ends_with('…'));
    for body in run.update_bodies() {
        assert!(!body.is_empty());
    }
}

#[test]
fn the_same_findings_give_the_same_payloads() -> Test {
    let one = payloads(&check_run(&sample()))?;
    let two = payloads(&check_run(&sample()))?;
    assert_eq!(one, two);
    assert_eq!(
        check_run(&sample()).update_bodies(),
        check_run(&sample()).update_bodies()
    );
    Ok(())
}
