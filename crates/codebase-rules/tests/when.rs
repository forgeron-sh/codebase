//! MIS-0051 J3: the `when` API 1 (DEC-0058). It binds `env`, `ci`, `git`, `platform`,
//! `workflow`, `matrix` and `affected`, and nothing of the rule API. Each expression has an
//! expected bool; what is not bound, a result that is not a bool, a runtime error and the
//! budget of DEC-0049 each give their code, and nothing is run.

use std::collections::BTreeMap;
use std::error::Error;
use std::time::{Duration, Instant};

use codebase_rules::codes;
use codebase_rules::when::{WHEN_API, When, WhenInstance, WhenValues, compile};

type Test = Result<(), Box<dyn Error>>;

fn values() -> WhenValues {
    WhenValues {
        env: BTreeMap::from([
            ("MODE".to_owned(), "fast".to_owned()),
            ("EMPTY".to_owned(), String::new()),
        ]),
        ci: true,
        git_branch: "feature/x".to_owned(),
        git_sha: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        platform_id: "linux-x64-gnu".to_owned(),
        platform_os: "linux".to_owned(),
        platform_arch: "x64".to_owned(),
        ..WhenValues::default()
    }
}

fn matrix() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("target".to_owned(), "wasm".to_owned()),
        ("project".to_owned(), "crates/a".to_owned()),
    ])
}

fn run(text: &str, values: &WhenValues, affected: bool) -> Result<bool, (String, String)> {
    let matrix = matrix();
    let instance = WhenInstance {
        workflow: "ci",
        matrix: &matrix,
        affected,
    };
    let when: When = compile(text).map_err(|e| (e.code.to_owned(), e.what))?;
    when.evaluate(values, &instance)
        .map_err(|e| (e.code.to_owned(), e.describe()))
}

#[test]
fn the_api_has_a_version() {
    assert_eq!(WHEN_API, 1);
}

/// Every binding, with its expected bool.
#[test]
fn each_binding_gives_its_value() -> Test {
    let table: [(&str, bool); 34] = [
        ("ci", true),
        ("!ci", false),
        ("affected", true),
        ("git.branch == 'feature/x'", true),
        ("git.branch.startsWith('feature/')", true),
        ("git.branch == 'main'", false),
        ("git.sha.size() == 40", true),
        ("git.sha.startsWith('0123')", true),
        ("platform.id == 'linux-x64-gnu'", true),
        ("platform.os == 'linux' && platform.arch == 'x64'", true),
        ("platform.os == 'windows'", false),
        ("workflow == 'ci'", true),
        ("workflow == 'check'", false),
        ("matrix.target == 'wasm'", true),
        ("matrix['target'] == 'wasm'", true),
        ("matrix.project == 'crates/a'", true),
        ("has(matrix.target)", true),
        ("has(matrix.node)", false),
        ("size(matrix) == 2", true),
        ("env.MODE == 'fast'", true),
        ("env['MODE'] == 'fast'", true),
        ("has(env.MODE)", true),
        ("has(env.EMPTY) && env.EMPTY == ''", true),
        // A declared name that is not set is absent.
        ("has(env.UNSET)", false),
        ("!has(env.UNSET) || env.UNSET == 'x'", true),
        ("ci && affected && git.branch != ''", true),
        ("['a', 'b'].exists(x, x == 'b')", true),
        ("['a', 'b'].all(x, x == 'a')", false),
        ("[1, 2, 3].map(x, x * 2).filter(x, x > 2).size() == 2", true),
        ("true ? ci : false", true),
        ("platform.id in ['darwin-arm64', 'linux-x64-gnu']", true),
        ("git.branch == '' ? false : true", true),
        ("string(1) == '1'", true),
        ("'x' + 'y' == 'xy'", true),
    ];
    for (text, want) in table {
        assert_eq!(run(text, &values(), true), Ok(want), "{text}");
    }
    Ok(())
}

#[test]
fn affected_and_ci_follow_the_values_given() {
    assert_eq!(run("affected", &values(), false), Ok(false));
    assert_eq!(run("affected", &values(), true), Ok(true));
    let mut v = values();
    v.ci = false;
    assert_eq!(run("ci", &v, true), Ok(false));
}

#[test]
fn a_detached_head_has_an_empty_branch() {
    let mut v = values();
    v.git_branch = String::new();
    assert_eq!(run("git.branch == ''", &v, true), Ok(true));
    assert_eq!(run("git.branch.size() == 0", &v, true), Ok(true));
    assert_eq!(run("git.branch == 'main'", &v, true), Ok(false));
}

#[test]
fn the_matrix_of_a_step_without_one_is_empty() -> Test {
    let empty = BTreeMap::new();
    let instance = WhenInstance {
        workflow: "ci",
        matrix: &empty,
        affected: true,
    };
    let when = compile("size(matrix) == 0 && !has(matrix.target)")?;
    assert!(when.evaluate(&values(), &instance)?);
    Ok(())
}

#[test]
fn the_rule_api_is_not_bound() {
    for text in [
        "project.path == 'x'",
        "ws.files.size() > 0",
        "ws.exists('x')",
        "project.kind == 'crate'",
        // Not reached by short-circuit evaluation, still refused.
        "false && project.path == 'x'",
        "true || ws.files.size() > 0",
        "[1].all(x, project.name == 'x')",
        "undefined_name",
    ] {
        let Err((code, what)) = run(text, &values(), true) else {
            panic!("{text} was accepted");
        };
        assert_eq!(code, codes::WHEN_ERROR, "{text}: {what}");
        assert!(what.contains("is not part of the API"), "{text}: {what}");
    }
    let Err((_, what)) = run("ci && project.path == 'x'", &values(), true) else {
        panic!("accepted");
    };
    assert!(what.contains("`project`") && what.contains("1:7"), "{what}");
}

#[test]
fn a_comprehension_variable_is_not_a_name_outside_the_api() {
    assert_eq!(
        run("[1, 2].exists(project, project == 2)", &values(), true),
        Ok(true)
    );
}

#[test]
fn a_result_that_is_not_a_bool_is_refused() {
    for text in [
        "1",
        "'yes'",
        "git.branch",
        "[true]",
        "null",
        "matrix",
        "1 + 1",
    ] {
        let Err((code, what)) = run(text, &values(), true) else {
            panic!("{text} was accepted");
        };
        assert_eq!(code, codes::WHEN_NOT_BOOL, "{text}: {what}");
        assert!(what.contains("not a bool"), "{what}");
    }
}

#[test]
fn a_runtime_error_is_an_error_with_a_place() {
    for (text, fragment) in [
        ("env.UNSET == 'x'", "no such key"),
        ("1 / 0 == 1", "division by zero"),
        ("matrix.node == 'x'", "no such key"),
        ("[1][3] == 1", "out of bounds"),
        ("git.nothing == 'x'", "no such key"),
    ] {
        let Err((code, what)) = run(text, &values(), true) else {
            panic!("{text} was accepted");
        };
        assert_eq!(code, codes::WHEN_ERROR, "{text}: {what}");
        assert!(what.contains(fragment), "{text}: {what}");
    }
    let Err((_, what)) = run("ci && env.UNSET == 'x'", &values(), true) else {
        panic!("accepted");
    };
    assert!(what.contains("at 1:"), "{what}");
}

#[test]
fn a_text_that_is_not_cel_is_a_syntax_error_with_a_position() {
    for text in [
        "ci &&",
        "git.branch ==",
        "(",
        "'unterminated",
        "",
        "   ",
        "a b",
    ] {
        let Err((code, what)) = run(text, &values(), true) else {
            panic!("{text:?} was accepted");
        };
        assert_eq!(code, codes::WHEN_SYNTAX, "{text:?}: {what}");
    }
    let Err(error) = compile("ci &&\n  ) ") else {
        panic!("accepted");
    };
    assert!(error.position.is_some(), "{error:?}");
    assert!(error.what.contains("2:"), "{error:?}");
}

/// The budget of DEC-0049: 200,000 comprehension iterations, nested ones included.
#[test]
fn nested_comprehensions_over_the_budget_are_an_error_not_a_hang() {
    let range: Vec<String> = (0..500).map(|n| n.to_string()).collect();
    let list = format!("[{}]", range.join(", "));
    // 500 x 500 = 250,000 iterations.
    let text = format!("{list}.all(a, {list}.all(b, a >= 0 && b >= 0))");
    let started = Instant::now();
    let Err((code, what)) = run(&text, &values(), true) else {
        panic!("accepted");
    };
    assert_eq!(code, codes::WHEN_BUDGET, "{what}");
    // The budget stops it on any machine; a very slow one may reach the deadline first, which
    // has the same code.
    assert!(
        what.contains("200000") || what.contains("took too long"),
        "{what}"
    );
    assert!(started.elapsed() < Duration::from_secs(5), "took too long");
    // Three levels over literals, each 70: 343,000.
    let range: Vec<String> = (0..70).map(|n| n.to_string()).collect();
    let list = format!("[{}]", range.join(", "));
    let text = format!("{list}.all(a, {list}.all(b, {list}.all(c, a >= 0 && b >= 0 && c >= 0)))");
    let Err((code, _)) = run(&text, &values(), true) else {
        panic!("accepted");
    };
    assert_eq!(code, codes::WHEN_BUDGET);
    // Below the budget it passes: 400 x 400 = 160,000.
    let range: Vec<String> = (0..400).map(|n| n.to_string()).collect();
    let list = format!("[{}]", range.join(", "));
    let text = format!("{list}.all(a, {list}.all(b, a >= 0 && b >= 0))");
    assert_eq!(run(&text, &values(), true), Ok(true));
}

#[test]
fn the_codes_are_distinct_and_in_order() {
    assert_eq!(codes::WHEN, ["CBK-0362", "CBK-0363", "CBK-0364"]);
    assert_eq!(codes::WHEN_SYNTAX, "CBK-0578");
}

/// What an expression reads: the names of `env`, never a value, and the fields of the other
/// bindings.
#[test]
fn the_uses_of_an_expression_name_what_it_reads() -> Test {
    let when = compile(
        "has(env.A) && env['B'] == 'x' && git.branch == 'main' && platform.os == 'linux' && ci && affected && matrix.target == 'a'",
    )?;
    let uses = when.uses();
    assert_eq!(
        uses.env.iter().map(String::as_str).collect::<Vec<_>>(),
        ["A", "B"]
    );
    assert_eq!(uses.git.iter().copied().collect::<Vec<_>>(), ["branch"]);
    assert_eq!(uses.platform.iter().copied().collect::<Vec<_>>(), ["os"]);
    assert!(uses.ci && uses.affected && !uses.workflow);
    assert!(uses.matrix.contains("target"));
    let whole = compile("git.sha != '' && size(platform) == 3 && workflow == 'x'")?.uses();
    assert_eq!(whole.git.iter().copied().collect::<Vec<_>>(), ["sha"]);
    assert_eq!(
        whole.platform.iter().copied().collect::<Vec<_>>(),
        ["arch", "id", "os"]
    );
    assert!(whole.workflow);
    Ok(())
}

#[test]
fn the_static_reads_of_env_are_found_without_running_anything() -> Test {
    let reads = |text: &str| -> Result<Vec<Option<String>>, Box<dyn Error>> {
        Ok(compile(text)?
            .env_reads()
            .into_iter()
            .map(|(name, _)| name)
            .collect())
    };
    assert_eq!(
        reads("has(env.A) && env.B == 'x'")?,
        [Some("A".into()), Some("B".into())]
    );
    assert_eq!(
        reads("env['A'] == env[\"B\"]")?,
        [Some("A".into()), Some("B".into())]
    );
    // Reads that cannot be named.
    assert_eq!(reads("env[x] == 'a'").map(|r| r.len()).unwrap_or(0), 1);
    for text in [
        "env[git.branch] == 'x'",
        "size(env) == 0",
        "'A' in env",
        "[env].size() == 1",
        "env.exists(k, k == 'A')",
        "env == {}",
    ] {
        let found = reads(text)?;
        assert!(found.contains(&None), "{text}: {found:?}");
    }
    // A read of something else is no read of env.
    assert!(reads("ci && git.branch == 'main'")?.is_empty());
    assert!(reads("matrix.env == 'x'")?.is_empty());
    Ok(())
}

/// For 500 generated environments from fixed seeds: the names set in the caller's environment
/// that are not given to the API are never visible, and each given name is.
#[test]
fn a_name_that_is_not_given_is_never_visible() -> Test {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for case in 0..500_u32 {
        let count = usize::try_from(next() % 12)?;
        let mut all: Vec<String> = Vec::new();
        for _ in 0..count {
            let length = 1 + usize::try_from(next() % 10)?;
            let alphabet: Vec<char> = ('A'..='Z').chain('0'..='9').chain(['_']).collect();
            let name: String = (0..length)
                .filter_map(|_| {
                    let at = usize::try_from(next() % 37).ok()?;
                    alphabet.get(at).copied()
                })
                .collect();
            if name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                continue;
            }
            all.push(name);
        }
        all.sort();
        all.dedup();
        // Half of them are given to the API (declared and set).
        let mut v = values();
        v.env.clear();
        let mut given = Vec::new();
        for (index, name) in all.iter().enumerate() {
            if next() % 2 == 0 || index == 0 && case % 7 == 0 {
                v.env.insert(name.clone(), format!("v{index}"));
                given.push(name.clone());
            }
        }
        for name in &all {
            let text = format!("has(env.{name})");
            let want = given.contains(name);
            assert_eq!(run(&text, &v, true), Ok(want), "case {case}: {text}");
            let text = format!("'{name}' in env");
            assert_eq!(run(&text, &v, true), Ok(want), "case {case}: {text}");
        }
    }
    Ok(())
}

/// MIS-0094: `hook` and `staged` (`staged.any(glob)`, `staged.all(glob)`, `staged.count`).
#[test]
fn hook_and_staged_are_part_of_the_api() -> Test {
    let hooked = WhenValues {
        hook: "pre-commit".to_owned(),
        staged: vec![
            "a/main.rs".to_owned(),
            "a/lib.rs".to_owned(),
            "docs/x.md".to_owned(),
        ],
        ..values()
    };
    let table: [(&str, bool); 12] = [
        ("hook == 'pre-commit'", true),
        ("hook == 'commit-msg'", false),
        ("staged.count == 3", true),
        ("staged.count > 3", false),
        ("staged.any('**/*.rs')", true),
        ("staged.any('**/*.py')", false),
        ("staged.all('**/*.rs')", false),
        ("staged.all('**/*')", true),
        ("staged.any('docs/**') && hook != ''", true),
        ("staged.count == 0 || staged.any('a/*.rs')", true),
        ("!staged.any('zzz/**')", true),
        ("hook == 'pre-commit' && staged.all('**/*') && ci", true),
    ];
    for (text, expected) in table {
        assert_eq!(run(text, &hooked, false), Ok(expected), "{text}");
    }
    Ok(())
}

#[test]
fn outside_a_hook_run_hook_is_empty_and_staged_is_empty() {
    let plain = values();
    assert_eq!(run("hook == ''", &plain, false), Ok(true));
    assert_eq!(run("staged.count == 0", &plain, false), Ok(true));
    assert_eq!(run("staged.any('**/*')", &plain, false), Ok(false));
    assert_eq!(
        run("staged.all('**/*')", &plain, false),
        Ok(false),
        "all of nothing is false: no file to be the one"
    );
}

#[test]
fn a_name_outside_the_api_is_still_cbk_0362() {
    for text in ["stage.count == 0", "hooks == ''", "staged.any('*') && nope"] {
        let error = run(text, &values(), false).err();
        assert_eq!(
            error.as_ref().map(|(code, _)| code.as_str()),
            Some("CBK-0362"),
            "{text}: {error:?}"
        );
    }
}

#[test]
fn what_an_expression_reads_includes_hook_and_staged() -> Test {
    let uses = compile("hook == 'pre-commit' && staged.count > 0")
        .map_err(|e| e.what)?
        .uses();
    assert!(uses.hook && uses.staged, "{uses:?}");
    let uses = compile("ci").map_err(|e| e.what)?.uses();
    assert!(!uses.hook && !uses.staged, "{uses:?}");
    Ok(())
}
