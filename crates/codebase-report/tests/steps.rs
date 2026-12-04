//! MIS-0052, milestone J1: a workflow run as checks (DEC-0059). The model and its renderings are
//! pure: the final block, the transition lines, the live frame, the Markdown and the bodies of
//! the check runs of a fixture outcome equal the goldens of `tests/steps/`, written by hand
//! from the words of the mission before the code.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_report::steps::{
    Culprit, End, Ended, MAX_CHECK_RUNS, Status, TaskEnd, TaskLine, Why, check_runs, done_of,
    end_line, final_block, frame, instances, line, mark, markdown, phrase, start_line, totals,
    word,
};
use serde_json::{Value, json};

type Test = Result<(), Box<dyn Error>>;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn golden(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/steps")
            .join(name),
    )?)
}

fn task(id: &str, state: TaskEnd, attempts: u32, duration_ms: u64, how: &str) -> TaskLine {
    TaskLine {
        id: id.to_owned(),
        state,
        attempts,
        duration_ms,
        how: how.to_owned(),
    }
}

fn ended(
    id: &str,
    gate: bool,
    needs: &[usize],
    end: End,
    flaky: bool,
    duration_ms: Option<u64>,
    tasks: Vec<TaskLine>,
) -> Ended {
    Ended {
        workflow: "check".to_owned(),
        id: id.to_owned(),
        gate,
        needs: needs.to_vec(),
        end,
        flaky,
        duration_ms,
        tasks,
    }
}

/// Every state and skip reason of DEC-0057 and DEC-0058, a gate that fails and one that passes.
fn mixed() -> Vec<Ended> {
    vec![
        ended(
            "fmt",
            false,
            &[],
            End::Success,
            false,
            Some(1_200),
            vec![task("a#fmt", TaskEnd::Ok, 1, 1_200, "")],
        ),
        ended(
            "clippy",
            false,
            &[],
            End::Failure,
            false,
            Some(31_000),
            vec![task("x#clippy", TaskEnd::Failed, 2, 31_000, "exit 101")],
        ),
        ended(
            "test (linux)",
            false,
            &[],
            End::Success,
            true,
            Some(4_200),
            vec![
                task("a#test", TaskEnd::Flaky, 2, 4_200, ""),
                task("b#test", TaskEnd::Ok, 1, 3_000, ""),
            ],
        ),
        ended(
            "test (darwin-arm64)",
            false,
            &[],
            End::Skipped(Why::Platform("darwin-arm64".to_owned())),
            false,
            None,
            vec![],
        ),
        ended(
            "docs",
            false,
            &[],
            End::Skipped(Why::When),
            false,
            None,
            vec![],
        ),
        ended(
            "lint",
            false,
            &[],
            End::Skipped(Why::NotAffected),
            false,
            None,
            vec![],
        ),
        ended(
            "deploy",
            false,
            &[1],
            End::Skipped(Why::Blocked("clippy".to_owned())),
            false,
            None,
            vec![task("x#deploy", TaskEnd::Skipped, 0, 0, "")],
        ),
        ended(
            "late",
            false,
            &[],
            End::Skipped(Why::AfterFailure),
            false,
            None,
            vec![task("x#late", TaskEnd::Skipped, 0, 0, "")],
        ),
        ended(
            "slow",
            false,
            &[],
            End::TimedOut,
            false,
            Some(300_000),
            vec![task("y#slow", TaskEnd::TimedOut, 1, 300_000, "")],
        ),
        ended(
            "stop",
            false,
            &[],
            End::Cancelled,
            false,
            Some(2_000),
            vec![task("z#stop", TaskEnd::Interrupted, 1, 2_000, "")],
        ),
        ended(
            "done",
            true,
            &[0, 1, 2, 3],
            End::Failure,
            false,
            None,
            vec![],
        ),
        ended(
            "ok-gate",
            true,
            &[0, 2, 3, 4],
            End::Success,
            false,
            None,
            vec![],
        ),
    ]
}

#[test]
fn the_final_block_equals_its_golden() -> Test {
    let model = instances(&mixed());
    assert_eq!(final_block(&model), golden("final.txt")?);
    Ok(())
}

#[test]
fn the_transition_lines_equal_their_golden() -> Test {
    let model = instances(&mixed());
    let ends: String = model.iter().map(end_line).collect();
    assert_eq!(ends, golden("end-lines.txt")?);
    let first = model.first().ok_or("no instance")?;
    assert_eq!(start_line(first), "codebase: check / fmt: in progress\n");
    Ok(())
}

#[test]
fn the_markdown_equals_its_golden() -> Test {
    let model = instances(&mixed());
    assert_eq!(markdown(&model, 1 << 20), golden("markdown.md")?);
    Ok(())
}

#[test]
fn the_check_run_bodies_equal_their_golden() -> Test {
    let model = instances(&mixed());
    let runs = check_runs(&model, SHA);
    let expected: Value = serde_json::from_str(&golden("checks.json")?)?;
    let expected = expected.as_array().ok_or("not an array")?;
    assert_eq!(runs.len(), expected.len());
    for (run, want) in runs.iter().zip(expected) {
        let body: Value = serde_json::from_str(&run.body)?;
        assert_eq!(
            body,
            json!({
                "name": want["name"],
                "head_sha": SHA,
                "status": "completed",
                "conclusion": want["conclusion"],
                "output": {"title": want["title"], "summary": want["summary"]},
            })
        );
        assert_eq!(Value::from(run.name.as_str()), want["name"]);
    }
    Ok(())
}

#[test]
fn a_check_run_never_holds_a_line_of_a_tasks_output() -> Test {
    // The model has no field for the output of a task: what a task printed cannot reach a
    // check run. The text of a task is its id, its state, its attempts and its duration only.
    let model = instances(&mixed());
    let runs = check_runs(&model, SHA);
    assert_eq!(runs.len(), 12);
    for run in runs {
        let body: Value = serde_json::from_str(&run.body)?;
        let summary = body["output"]["summary"].as_str().ok_or("no summary")?;
        for line in summary.lines() {
            assert!(
                line == "no task" || line.starts_with("- "),
                "unexpected line `{line}`"
            );
        }
    }
    Ok(())
}

#[test]
fn done_of_names_the_culprit_of_a_failure() {
    let steps = mixed();
    let clippy = done_of(1, &steps);
    assert_eq!(
        clippy.culprit,
        Some(Culprit::Task {
            id: "x#clippy".to_owned(),
            how: "exit 101".to_owned()
        })
    );
    let gate = done_of(10, &steps);
    assert_eq!(
        gate.culprit,
        Some(Culprit::Step {
            id: "clippy".to_owned(),
            word: "failure"
        })
    );
    assert_eq!(done_of(11, &steps).culprit, None);
    assert_eq!(word(&End::TimedOut), "timed_out");
    assert_eq!(word(&End::Skipped(Why::When)), "skipped");
}

#[test]
fn a_gate_behind_a_blocked_step_names_the_step_that_blocked_it() {
    // `a` failed, `b` was blocked by `a`, `c` by `b`; the gate needs `c` only.
    let steps = vec![
        ended("a", false, &[], End::Failure, false, Some(500), vec![]),
        ended(
            "b",
            false,
            &[0],
            End::Skipped(Why::Blocked("a".to_owned())),
            false,
            None,
            vec![],
        ),
        ended(
            "c",
            false,
            &[1],
            End::Skipped(Why::Blocked("b".to_owned())),
            false,
            None,
            vec![],
        ),
        ended("g", true, &[2], End::Failure, false, None, vec![]),
    ];
    assert_eq!(
        done_of(3, &steps).culprit,
        Some(Culprit::Step {
            id: "a".to_owned(),
            word: "failure"
        })
    );
    assert_eq!(phrase(&instances(&steps)[3], 0), "failing: a failure");
    // A step blocked by a task, not a step of the workflow, stops the walk there.
    let steps = vec![
        ended(
            "b",
            false,
            &[],
            End::Skipped(Why::Blocked("p#build".to_owned())),
            false,
            None,
            vec![],
        ),
        ended("g", true, &[0], End::Failure, false, None, vec![]),
    ];
    assert_eq!(phrase(&instances(&steps)[1], 0), "failing: b skipped");
}

#[test]
fn a_gate_over_a_cancelled_or_skipped_step_names_its_word() {
    let steps = vec![
        ended("a", false, &[], End::Cancelled, false, Some(1_000), vec![]),
        ended(
            "b",
            false,
            &[0],
            End::Skipped(Why::AfterFailure),
            false,
            None,
            vec![],
        ),
        ended("g1", true, &[0], End::Failure, false, None, vec![]),
        ended("g2", true, &[1], End::Failure, false, None, vec![]),
    ];
    let model = instances(&steps);
    assert_eq!(
        phrase(&model[2], 0),
        "failing: a cancelled",
        "{:?}",
        model[2]
    );
    assert_eq!(phrase(&model[3], 0), "failing: b skipped");
}

#[test]
fn the_phrases_of_a_run_that_has_not_ended() {
    let mut model = instances(&mixed());
    model.truncate(3);
    model[0].status = Status::Queued;
    model[1].status = Status::Waiting(vec!["fmt".to_owned(), "clippy".to_owned()]);
    model[2].status = Status::InProgress {
        done: 3,
        total: 12,
        since_ms: 1_000,
    };
    assert_eq!(phrase(&model[0], 5_000), "queued");
    assert_eq!(phrase(&model[1], 5_000), "waiting for fmt, clippy");
    assert_eq!(
        phrase(&model[2], 13_000),
        "in progress: 3 of 12 tasks, 12.0s"
    );
    assert_eq!(mark(&model[0].status), '.');
    assert_eq!(mark(&model[1].status), '.');
    assert_eq!(mark(&model[2].status), '*');
    assert_eq!(
        line(&model[2], 13_000),
        "* check / test (linux)  in progress: 3 of 12 tasks, 12.0s"
    );
}

#[test]
fn the_marks_are_the_five_of_the_contract() {
    let model = instances(&mixed());
    let marks: String = model.iter().map(|i| mark(&i.status)).collect();
    assert_eq!(marks, "✓✗✓-----✗!✗✓");
    assert_eq!(marks.chars().count(), 12);
}

#[test]
fn a_frame_is_cut_to_the_width_on_a_character_boundary_and_colour_is_optional() {
    let model = instances(&mixed());
    let plain = frame(&model, 0, 20, false);
    assert_eq!(plain.len(), model.len());
    for text in &plain {
        assert!(text.chars().count() <= 19, "`{text}` is too wide");
        assert!(!text.contains('\u{1b}'));
    }
    assert_eq!(plain[0], "✓ check / fmt  succ");
    let coloured = frame(&model, 0, 80, true);
    assert!(coloured.iter().all(|text| text.contains("\u{1b}[")));
    // Without the escape sequences, the coloured lines are the plain ones.
    let strip = |text: &str| {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    };
    let wide = frame(&model, 0, 80, false);
    assert_eq!(coloured.iter().map(|t| strip(t)).collect::<Vec<_>>(), wide);
    assert_eq!(
        wide[1],
        "✗ check / clippy  failing after 31.0s: x#clippy exit 101"
    );
}

#[test]
fn a_control_character_and_a_bar_in_an_id_are_escaped() {
    let steps = vec![ended(
        "a\u{1b}[31m|b_`c",
        false,
        &[],
        End::Success,
        false,
        Some(100),
        vec![],
    )];
    let model = instances(&steps);
    let text = line(&model[0], 0);
    assert!(!text.contains('\u{1b}'), "{text}");
    assert!(text.contains("\\u{1b}[31m|b_`c"), "{text}");
    let md = markdown(&model, 1 << 20);
    assert!(!md.contains('\u{1b}'));
    assert!(md.contains("\\\\u{1b}\\[31m\\|b\\_\\`c"), "{md}");
    let runs = check_runs(&model, SHA);
    assert!(!runs[0].body.contains("\\u001b"), "{}", runs[0].body);
    assert!(runs[0].name.contains("\\u{1b}"), "{}", runs[0].name);
}

#[test]
fn the_markdown_never_passes_its_limit_and_says_how_many_rows_it_left_out() {
    let steps: Vec<Ended> = (0..200)
        .map(|n| {
            ended(
                &format!("unit ({n})"),
                false,
                &[],
                End::Success,
                false,
                Some(1_000),
                vec![],
            )
        })
        .collect();
    let model = instances(&steps);
    let full = markdown(&model, 1 << 20);
    for limit in [300, 1_000, 3_000, full.len() - 1, full.len()] {
        let cut = markdown(&model, limit);
        assert!(cut.len() <= limit, "{} > {limit}", cut.len());
        if limit < full.len() {
            let last = cut.trim_end().lines().last().unwrap_or_default();
            assert!(last.contains("more checks not shown"), "{last}");
            let left_out: usize = last
                .split(|c: char| !c.is_ascii_digit())
                .find_map(|part| part.parse().ok())
                .unwrap_or(0);
            let rows = cut.lines().filter(|l| l.starts_with("| ✓ |")).count();
            assert_eq!(rows + left_out, 200, "{cut}");
        } else {
            assert_eq!(cut, full);
        }
    }
}

#[test]
fn fifty_one_instances_give_one_check_run_with_the_table() -> Test {
    let mut steps: Vec<Ended> = (1..=51)
        .map(|n| {
            ended(
                &format!("unit (p{n:02})"),
                false,
                &[],
                End::Success,
                false,
                Some(1_000),
                vec![task(&format!("p{n:02}#unit"), TaskEnd::Ok, 1, 1_000, "")],
            )
        })
        .collect();
    let runs = check_runs(&instances(&steps), SHA);
    assert_eq!(runs.len(), 1);
    let body: Value = serde_json::from_str(&runs[0].body)?;
    assert_eq!(body["name"], "check");
    assert_eq!(body["conclusion"], "success");
    assert_eq!(body["status"], "completed");
    let summary = body["output"]["summary"].as_str().ok_or("no summary")?;
    assert!(summary.contains("| ✓ | unit (p51) | success | 1.0s |  |"));
    assert!(
        !summary.contains("p51#unit"),
        "no per-task line in the table"
    );
    assert_eq!(
        body["output"]["title"],
        "51 checks: 51 successful, 0 failing, 0 skipped, 0 cancelled"
    );
    // 50 instances still get one check run each.
    steps.pop();
    assert_eq!(MAX_CHECK_RUNS, 50);
    assert_eq!(check_runs(&instances(&steps), SHA).len(), 50);
    // One failing instance makes the check run of the table fail.
    steps.push(ended(
        "bad",
        false,
        &[],
        End::Failure,
        false,
        Some(1),
        vec![],
    ));
    steps.push(ended(
        "more",
        false,
        &[],
        End::Success,
        false,
        Some(1),
        vec![],
    ));
    let runs = check_runs(&instances(&steps), SHA);
    assert_eq!(runs.len(), 1);
    let body: Value = serde_json::from_str(&runs[0].body)?;
    assert_eq!(body["conclusion"], "failure");
    Ok(())
}

/// A small generator with fixed seeds: no clock, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> usize {
        usize::try_from(self.next() % n).unwrap_or(0)
    }
}

fn random_run(rng: &mut Rng) -> Vec<Ended> {
    let count = 1 + rng.below(14);
    (0..count)
        .map(|index| {
            let gate = index > 0 && rng.below(5) == 0;
            let end = match rng.below(9) {
                0..=2 => End::Success,
                3 => End::Failure,
                4 => End::TimedOut,
                5 => End::Cancelled,
                6 => End::Skipped(Why::When),
                7 => End::Skipped(Why::Blocked(format!("s{}", rng.below(4)))),
                _ => End::Skipped(Why::Platform("linux-x64-gnu".to_owned())),
            };
            let needs = if gate {
                (0..index).filter(|_| rng.below(2) == 0).collect()
            } else {
                Vec::new()
            };
            let tasks = if gate {
                Vec::new()
            } else {
                let failed = matches!(end, End::Failure);
                let timed = matches!(end, End::TimedOut);
                vec![task(
                    &format!("p#t{index}"),
                    if failed {
                        TaskEnd::Failed
                    } else if timed {
                        TaskEnd::TimedOut
                    } else {
                        TaskEnd::Ok
                    },
                    1,
                    u64::try_from(rng.below(90_000)).unwrap_or(0),
                    if failed { "exit 2" } else { "" },
                )]
            };
            Ended {
                workflow: "w".to_owned(),
                id: format!("s{index}"),
                gate,
                needs,
                flaky: false,
                duration_ms: if gate || rng.below(3) == 0 {
                    None
                } else {
                    Some(u64::try_from(rng.below(90_000)).unwrap_or(0))
                },
                end: if gate && !matches!(end, End::Success | End::Failure) {
                    End::Failure
                } else {
                    end
                },
                tasks,
            }
        })
        .collect()
}

#[test]
fn the_totals_count_every_instance_once_and_every_line_holds_its_words() {
    for seed in 0..600_u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9).wrapping_add(7));
        let steps = random_run(&mut rng);
        let model = instances(&steps);
        assert_eq!(model.len(), steps.len(), "seed {seed}");
        let block = final_block(&model);
        let lines: Vec<&str> = block.lines().collect();
        assert_eq!(lines.len(), steps.len() + 1, "seed {seed}\n{block}");
        let total = totals(&model);
        assert_eq!(lines.last(), Some(&total.as_str()));
        let numbers: Vec<usize> = total
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|part| part.parse().ok())
            .collect();
        assert_eq!(numbers.len(), 5, "{total}");
        assert_eq!(numbers[0], steps.len(), "{total}");
        assert_eq!(numbers[1..].iter().sum::<usize>(), steps.len(), "{total}");
        for (step, text) in steps.iter().zip(&lines) {
            let (needle, mark) = match &step.end {
                End::Success => ("successful", '✓'),
                End::Failure => ("failing", '✗'),
                End::TimedOut => ("timed out after", '✗'),
                End::Cancelled => ("cancelled", '!'),
                End::Skipped(_) => ("skipped: ", '-'),
            };
            assert!(
                text.contains(needle),
                "seed {seed}: `{text}` lacks `{needle}`"
            );
            assert!(text.starts_with(mark), "`{text}`");
            assert!(text.contains(&format!("w / {}", step.id)));
            // The tasks' state words never appear in a line (no log, no task state).
            assert!(
                !text.contains("p#t") || text.contains("failing") || text.contains("timed out")
            );
        }
        let md = markdown(&model, 1 << 20);
        assert_eq!(
            md.lines()
                .filter(|l| l.starts_with("| ") && !l.starts_with("| |") && !l.starts_with("| ---"))
                .count(),
            steps.len(),
            "seed {seed}"
        );
    }
}

/// MIS-0055 J2 (DEC-0063 1): a step whose tasks were all restored from the cache says so. A
/// restored task is `ok` with no attempt; the conclusion word of GitHub stays `success`.
#[test]
fn a_step_whose_tasks_all_hit_the_cache_says_cached() -> Test {
    let hit = |id: &str| task(id, TaskEnd::Ok, 0, 40, "");
    let steps = vec![
        ended(
            "fmt",
            false,
            &[],
            End::Success,
            false,
            Some(1_200),
            vec![hit("a#fmt"), hit("b#fmt")],
        ),
        // One task ran: not cached.
        ended(
            "test",
            false,
            &[],
            End::Success,
            false,
            Some(2_000),
            vec![hit("a#test"), task("b#test", TaskEnd::Ok, 1, 2_000, "")],
        ),
        // A gate has no task: never cached.
        ended("gate", true, &[0, 1], End::Success, false, None, Vec::new()),
    ];
    let model = instances(&steps);
    let phrases: Vec<String> = model.iter().map(|i| phrase(i, 0)).collect();
    assert_eq!(
        phrases,
        vec![
            "successful in 1.2s (cached)".to_owned(),
            "successful in 2.0s".to_owned(),
            "successful".to_owned(),
        ]
    );
    let table = markdown(&model, 100_000);
    assert!(
        table.contains("| fmt | success (cached) | 1.2s |"),
        "{table}"
    );
    assert!(table.contains("| test | success | 2.0s |"), "{table}");
    assert!(table.contains("| gate | success |"), "{table}");
    let bodies = check_runs(&model, SHA);
    let first: Value = serde_json::from_str(bodies.first().map_or("", |b| b.body.as_str()))?;
    assert_eq!(first["conclusion"], json!("success"));
    let summary = first["output"]["summary"].as_str().unwrap_or("");
    assert!(summary.contains("- a#fmt: ok, cached, 0.0s"), "{summary}");
    Ok(())
}
