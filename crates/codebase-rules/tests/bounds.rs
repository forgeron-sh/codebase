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
