//! MIS-0041 J4: the workflow commands of flaky tasks and flaky tests.

use codebase_report::{Flaky, flaky_to_github};

#[test]
fn a_flaky_task_and_a_flaky_test() {
    let out = flaky_to_github(&[
        Flaky::Task {
            id: "packages/sdk#test",
            attempt: 2,
            of: 3,
        },
        Flaky::Test {
            test: "math / adds",
            id: "packages/sdk#test",
        },
    ]);
    insta::assert_snapshot!("flaky_github", out);
}

#[test]
fn names_are_escaped_as_workflow_command_data() {
    let out = flaky_to_github(&[
        Flaky::Task {
            id: "a%b:c,d\ne\rf#test",
            attempt: 2,
            of: 2,
        },
        Flaky::Test {
            test: "100% sure: x, y\nz",
            id: "p#t",
        },
    ]);
    assert_eq!(
        out,
        "::warning title=flaky::flaky: a%25b:c,d%0Ae%0Df#test passed on attempt 2 of 2\n\
         ::warning title=flaky::flaky: 100%25 sure: x, y%0Az in p#t failed then passed\n"
    );
    // One line per item: a name cannot start a workflow command of its own.
    assert_eq!(out.lines().count(), 2);
    assert!(
        out.lines()
            .all(|line| line.starts_with("::warning title=flaky::"))
    );
}

#[test]
fn nothing_flaky_prints_nothing() {
    assert_eq!(flaky_to_github(&[]), "");
}

#[test]
fn ten_items_have_no_notice_and_eleven_have_one() {
    let ids: Vec<String> = (0..11).map(|n| format!("p{n}#test")).collect();
    let items: Vec<Flaky<'_>> = ids
        .iter()
        .map(|id| Flaky::Task {
            id,
            attempt: 2,
            of: 2,
        })
        .collect();
    let ten = flaky_to_github(&items[..10]);
    assert_eq!(ten.lines().count(), 10);
    assert!(!ten.contains("::notice"));
    let eleven = flaky_to_github(&items);
    let lines: Vec<&str> = eleven.lines().collect();
    assert_eq!(lines.len(), 12);
    assert!(lines[..11].iter().all(|l| l.starts_with("::warning ")));
    insta::assert_snapshot!("flaky_notice", lines[11]);
}
