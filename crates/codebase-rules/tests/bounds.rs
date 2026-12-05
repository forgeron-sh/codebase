//! MIS-0060 J1: no CEL text aborts the process. A `when` and a level-2 rule are refused before
//! they are parsed when the text is longer than 8192 bytes or nests more than 32 levels deep, with
//! the syntax code of each (`CBK-0578` for a `when`, `CBK-0303` for a rule) and a message that
//! names the bound and its value. Before MIS-0060 the first three texts below aborted the test
//! process (a stack overflow, an allocation failure). The chained `map` at the depth bound ends
//! within the deadline, and every expression of `layers/`, `examples/` and `tests/fixtures/`
//! is still compiles.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use codebase_model::contract::{Date, parse};
use codebase_model::{MemorySource, SCHEMA, Workspace};
use codebase_rules::codes;
use codebase_rules::when::{WhenInstance, WhenValues, compile};
use codebase_rules::{Failure, Input, evaluate};

type Test = Result<(), Box<dyn Error>>;

/// The bounds `docs/plan.md` and `docs/cli.md` name.
const BYTES: usize = 8192;
const DEPTH: usize = 32;

/// `['a']` and `count` calls of `.map(s, s + s)`, each doubling the string, then a test.
fn chained_maps(count: usize) -> String {
    format!("['a']{}.size() > 0", ".map(s, s + s)".repeat(count))
}

/// The texts of NB-0101 N1 and one byte over the length bound, with the bound each passes.
fn hostile() -> Vec<(&'static str, String, &'static str)> {
    vec![
        (
            "80 nested parentheses",
            format!("{}true{}", "(".repeat(80), ")".repeat(80)),
            "32 levels",
        ),
        (
            "100 nested brackets",
            format!("{}true{} == []", "[".repeat(100), "]".repeat(100)),
            "32 levels",
        ),
        ("34 chained maps", chained_maps(34), "32 levels"),
        (
            "one byte over the length bound",
            format!("true{}", " ".repeat(BYTES - 3)),
            "8192 bytes",
        ),
    ]
}

/// The diagnostics of a contract with one level-2 rule whose expression is `expr`.
fn rule_errors(expr: &str) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let text = format!("schema = 1\n\n[[rule]]\nid = \"probe\"\nexpr = '''{expr}'''\n");
    let parsed = parse(&text).map_err(|d| format!("{d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: Vec::new(),
        edges: Vec::new(),
        notices: Vec::new(),
    };
    let source = MemorySource::new();
    let input = Input {
        contract: &parsed,
        contract_text: Some(&text),
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 12, 5).ok_or("the test date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    match evaluate(&input) {
        Err(Failure::Contract(diagnostics)) => Ok(diagnostics
            .into_iter()
            .map(|d| (d.code.to_owned(), d.what))
            .collect()),
        other => Err(format!("a contract failure was expected, got {other:?}").into()),
    }
}

#[test]
fn a_hostile_when_is_a_syntax_error_that_names_the_bound() {
    for (label, text, bound) in hostile() {
        let Err(error) = compile(&text) else {
            panic!("{label}: accepted");
        };
        assert_eq!(error.code, codes::WHEN_SYNTAX, "{label}: {error}");
        assert!(error.what.contains("bound"), "{label}: {}", error.what);
        assert!(error.what.contains(bound), "{label}: {}", error.what);
    }
}

#[test]
fn a_hostile_rule_is_cbk_0303_that_names_the_bound() -> Test {
    for (label, text, bound) in hostile() {
        let errors = rule_errors(&text)?;
        assert_eq!(errors.len(), 1, "{label}: {errors:?}");
        let (code, what) = errors.first().ok_or("one error")?;
        assert_eq!(code, codes::EXPRESSION, "{label}: {what}");
        assert!(what.contains("bound"), "{label}: {what}");
        assert!(what.contains(bound), "{label}: {what}");
    }
    Ok(())
}

#[test]
fn the_length_bound_itself_is_accepted() {
    let text = format!("true{}", " ".repeat(BYTES - 4));
    assert_eq!(text.len(), BYTES);
    assert!(compile(&text).is_ok());
}

/// The parser and the evaluator recurse once per level: run as the binary does, on a stack the
/// size of a main thread (8 MiB), not on the 2 MiB of a test thread.
fn on_a_main_thread_stack<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Box<dyn Error>> {
    let handle = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(work)?;
    handle.join().map_err(|_| "the thread panicked".into())
}

#[test]
fn the_chained_map_at_the_depth_bound_ends_within_the_deadline() -> Test {
    assert_eq!(codebase_rules::MAX_EXPR_DEPTH, DEPTH);
    assert_eq!(codebase_rules::MAX_EXPR_BYTES, BYTES);
    // The longest chain of `map` calls within the bound: 9, each call weighing 3 (the link,
    // the bracket and the `+` it holds).
    let calls = (1..40)
        .take_while(|calls| codebase_rules::bounded(&chained_maps(*calls)).is_ok())
        .last()
        .ok_or("no chain is within the bound")?;
    assert_eq!(calls, 9);
    assert!(
        compile(&chained_maps(calls + 1)).is_err(),
        "one more call passes the bound"
    );
    let at_bound = chained_maps(calls);
    let (result, elapsed) = on_a_main_thread_stack(move || {
        let started = Instant::now();
        let result = compile(&at_bound).map(|when| {
            let matrix = BTreeMap::new();
            let instance = WhenInstance {
                workflow: "check",
                matrix: &matrix,
                affected: true,
            };
            when.evaluate(&WhenValues::default(), &instance)
        });
        (result, started.elapsed())
    })?;
    eprintln!("the chained map at the depth bound: {elapsed:?}");
    match result {
        // A result, or a finding of the budget: never an abort.
        Ok(Ok(value)) => assert!(value),
        Ok(Err(error)) => assert_eq!(error.code, codes::WHEN_BUDGET, "{error}"),
        Err(error) => panic!("refused at the bound: {error}"),
    }
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    Ok(())
}

/// A term may not multiply what it builds past the bound by spreading its operators over the
/// calls of a chain: what a closed bracket held counts in the term around it.
#[test]
fn a_chain_of_calls_that_each_multiply_a_string_is_refused() {
    // 16 times per call, 8 calls: 4 GiB, within the depth of each bracket alone.
    let body = vec!["s"; 16].join(" + ");
    let text = format!("['a']{}.size() > 0", format!(".map(s, {body})").repeat(8));
    let Err(error) = compile(&text) else {
        panic!("accepted");
    };
    assert_eq!(error.code, codes::WHEN_SYNTAX);
    assert!(error.what.contains("32 levels"), "{}", error.what);
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every string under a key `expr` or `when` of a TOML file under `dir`.
fn expressions(dir: &Path, found: &mut Vec<(PathBuf, String)>) -> Test {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            expressions(&path, found)?;
        } else if path.extension().is_some_and(|e| e == "toml") {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(value) = text.parse::<toml::Table>() else {
                continue;
            };
            let mut stack: Vec<toml::Value> = vec![toml::Value::Table(value)];
            while let Some(value) = stack.pop() {
                match value {
                    toml::Value::Table(table) => {
                        for (key, value) in table {
                            if let (true, toml::Value::String(text)) =
                                (key == "expr" || key == "when", &value)
                            {
                                found.push((path.clone(), text.clone()));
                            }
                            stack.push(value);
                        }
                    }
                    toml::Value::Array(items) => stack.extend(items),
                    toml::Value::String(_)
                    | toml::Value::Integer(_)
                    | toml::Value::Float(_)
                    | toml::Value::Boolean(_)
                    | toml::Value::Datetime(_) => {}
                }
            }
        }
    }
    Ok(())
}

#[test]
fn every_expression_of_the_layers_the_examples_and_the_fixtures_is_within_the_bounds() -> Test {
    let mut found = Vec::new();
    for dir in ["layers", "examples", "tests/fixtures"] {
        expressions(&root().join(dir), &mut found)?;
    }
    assert!(found.len() >= 20, "{} expressions found", found.len());
    for (path, text) in &found {
        if let Err(error) = compile(text) {
            panic!("{}: `{text}`: {error}", path.display());
        }
    }
    Ok(())
}

#[test]
fn brackets_in_strings_and_comments_are_not_counted() {
    let deep = "(".repeat(40);
    for text in [
        format!("'{deep}' != ''"),
        format!("\"{deep}\" != ''"),
        format!("'''{deep}''' != ''"),
        format!("r'\\' != '{deep}'"),
        format!("true // {deep}\n"),
    ] {
        assert!(compile(&text).is_ok(), "{text}");
    }
}

// MIS-0065 K1 (NB-0114 N3, N8, N9): the parse runs on a thread with a known stack, every prefix
// operator and every level of a ternary counts.

/// `text` padded with trailing spaces to exactly the byte bound.
fn at_the_byte_bound(text: &str) -> String {
    format!("{text}{}", " ".repeat(BYTES - text.len()))
}

/// The longest text of a construct that is within the depth bound: `make(n)` for the greatest
/// `n` that passes, which is at least `least` (so that the text is near the bound).
fn deepest(make: impl Fn(usize) -> String, least: usize) -> String {
    let n = (1..200)
        .take_while(|n| codebase_rules::bounded(&make(*n)).is_ok())
        .last()
        .unwrap_or(0);
    assert!(n >= least, "only {n} levels are within the bound");
    assert!(codebase_rules::bounded(&make(n + 1)).is_err());
    make(n)
}

/// Texts at both bounds: the byte bound and the deepest nesting each construct gets.
fn at_both_bounds() -> Vec<(&'static str, String)> {
    vec![
        (
            "nested parentheses",
            deepest(|n| format!("{}true{}", "(".repeat(n), ")".repeat(n)), 30),
        ),
        (
            "nested brackets",
            deepest(
                |n| format!("{}true{} == []", "[".repeat(n), "]".repeat(n)),
                20,
            ),
        ),
        (
            "chained not",
            deepest(|n| format!("{}true", "!".repeat(n)), 30),
        ),
        ("chained maps", deepest(chained_maps, 8)),
        (
            "nested ternaries",
            deepest(|n| format!("{}true", "true ? true : ".repeat(n)), 30),
        ),
    ]
    .into_iter()
    .map(|(label, text)| (label, at_the_byte_bound(&text)))
    .collect()
}

/// The parser of the `cel` crate needs a stack of its own in a debug build: about 12 nested
/// parentheses overflow the 2 MiB of a test thread. A text at the bounds parses all the same,
/// because `compile` parses on a thread whose stack size is a constant of the crate.
#[test]
fn a_text_at_both_bounds_parses_on_the_two_mebibytes_of_a_test_thread() {
    for (label, text) in at_both_bounds() {
        assert_eq!(text.len(), BYTES, "{label}");
        if let Err(error) = compile(&text) {
            panic!("{label}: {error}");
        }
    }
}

/// The same texts as a level-2 rule.
#[test]
fn a_rule_at_both_bounds_compiles_on_the_two_mebibytes_of_a_test_thread() -> Test {
    for (label, text) in at_both_bounds() {
        let errors = rule_errors(&text);
        // A rule over no project is a failure of the contract only if it cannot be compiled.
        if let Ok(errors) = errors {
            assert!(
                errors.iter().all(|(_, what)| !what.contains("bound")),
                "{label}: {errors:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn forty_chained_prefix_operators_are_refused_with_the_bound_not_the_parsers() {
    for (label, text) in [
        ("40 !", format!("{}true", "!".repeat(40))),
        ("40 -", format!("{}1 > 0", "-".repeat(40))),
        ("mixed", format!("{}1 > 0", "!-".repeat(20))),
    ] {
        let Err(error) = compile(&text) else {
            panic!("{label}: accepted");
        };
        assert_eq!(error.code, codes::WHEN_SYNTAX, "{label}");
        assert!(error.what.contains("32 levels"), "{label}: {}", error.what);
    }
}

#[test]
fn a_right_nested_ternary_over_the_bound_gets_the_bounds_message() {
    for levels in [33, 40, 200] {
        let text = format!("{}true", "true ? true : ".repeat(levels));
        let Err(error) = compile(&text) else {
            panic!("{levels} levels: accepted");
        };
        assert_eq!(error.code, codes::WHEN_SYNTAX, "{levels}");
        assert!(error.what.contains("32 levels"), "{levels}: {}", error.what);
        assert!(
            !error.what.contains("Syntax error"),
            "{levels}: the parser's message: {}",
            error.what
        );
    }
}

#[test]
fn a_ternary_in_a_list_or_a_call_does_not_count_the_ternaries_of_its_neighbours() {
    // Each of these ternaries is alone in its term: 40 of them side by side are not nested.
    let items = vec!["true ? 1 : 2"; 40].join(", ");
    assert!(compile(&format!("[{items}].size() > 0")).is_ok());
}
