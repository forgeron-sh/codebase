//! Questions and answers (design/04 section 3, design/10 section 1): at most six asked
//! questions, each with a default; typed values; validation; defaults that are templates of the
//! built-in values and of earlier answers.

use std::collections::BTreeMap;
use std::error::Error;

use codebase_model::MemorySource;
use codebase_template::{Answer, Answers, Layer, codes};

type Test = Result<(), Box<dyn Error>>;

fn layer(name: &str, questions: &str) -> Result<Layer, Box<dyn Error>> {
    let source = MemorySource::new().with(
        "layer.toml",
        format!("name = \"{name}\"\nversion = \"1.0.0\"\nschema = 1\n{questions}\n"),
    );
    Ok(Layer::load(&source)?)
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

const QUESTIONS: &str = r#"
[[question]]
id = "project_name"
type = "str"
default = "{{ dir_name }}"
validate = "^[a-z][a-z0-9-]{1,40}$"

[[question]]
id = "title"
type = "str"
default = "The {{ project_name | pascal }} project"

[[question]]
id = "licence"
type = "choice"
choices = ["Apache-2.0", "MIT"]
default = "MIT"

[[question]]
id = "with_ci"
type = "bool"
default = "true"

[[question]]
id = "workers"
type = "int"
default = "4"

[[question]]
id = "logo"
type = "path?"
"#;

#[test]
fn defaults_are_templates_of_the_builtins_and_of_earlier_answers() -> Test {
    let layers = [layer("base", QUESTIONS)?];
    let answers = Answers::resolve(
        &layers,
        &BTreeMap::new(),
        &map(&[("dir_name", "acme-tools")]),
    )?;
    assert_eq!(
        answers.get("project_name"),
        Some(&Answer::Str("acme-tools".to_owned()))
    );
    assert_eq!(
        answers.get("title"),
        Some(&Answer::Str("The AcmeTools project".to_owned()))
    );
    assert_eq!(answers.get("licence"), Some(&Answer::Str("MIT".to_owned())));
    assert_eq!(answers.get("with_ci"), Some(&Answer::Bool(true)));
    assert_eq!(answers.get("workers"), Some(&Answer::Int(4)));
    assert_eq!(answers.get("logo"), Some(&Answer::None));
    Ok(())
}

#[test]
fn given_values_are_typed_and_checked() -> Test {
    let layers = [layer("base", QUESTIONS)?];
    let builtins = map(&[("dir_name", "demo")]);
    let answers = Answers::resolve(
        &layers,
        &map(&[
            ("project_name", "my-shop"),
            ("licence", "Apache-2.0"),
            ("with_ci", "false"),
            ("workers", "16"),
            ("logo", "assets/logo.svg"),
        ]),
        &builtins,
    )?;
    assert_eq!(
        answers.get("project_name"),
        Some(&Answer::Str("my-shop".to_owned()))
    );
    assert_eq!(answers.get("with_ci"), Some(&Answer::Bool(false)));
    assert_eq!(answers.get("workers"), Some(&Answer::Int(16)));
    assert_eq!(
        answers.get("logo"),
        Some(&Answer::Str("assets/logo.svg".to_owned()))
    );
    for (id, bad) in [
        ("project_name", "Not Valid"),
        ("licence", "GPL-3.0-only"),
        ("with_ci", "maybe"),
        ("workers", "many"),
        ("nope", "x"),
    ] {
        let error = Answers::resolve(&layers, &map(&[(id, bad)]), &builtins)
            .err()
            .ok_or("an invalid answer must be refused")?;
        assert_eq!(
            error.diagnostic.code,
            codes::QUESTION,
            "{id}={bad}: {error}"
        );
        assert!(error.to_string().contains(id), "{error}");
    }
    assert_eq!(codes::QUESTION, "CBK-0402");
    Ok(())
}

#[test]
fn a_default_that_does_not_validate_is_an_error_naming_the_question() -> Test {
    let layers = [layer("base", QUESTIONS)?];
    let error = Answers::resolve(&layers, &BTreeMap::new(), &map(&[("dir_name", "Bad Name")]))
        .err()
        .ok_or("the default must be checked too")?;
    assert_eq!(error.diagnostic.code, codes::QUESTION);
    assert!(error.to_string().contains("project_name"), "{error}");
    Ok(())
}

fn many(count: usize, hidden: usize) -> String {
    let mut text = String::new();
    for index in 0..count {
        text.push_str(&format!(
            "[[question]]\nid = \"q{index}\"\ntype = \"str\"\ndefault = \"d\"\n"
        ));
        if index < hidden {
            text.push_str("ask = false\n");
        }
    }
    text
}

#[test]
fn at_most_six_questions_are_asked() -> Test {
    let six = [layer("base", &many(6, 0))?];
    assert!(Answers::resolve(&six, &BTreeMap::new(), &BTreeMap::new()).is_ok());
    let seven = [layer("base", &many(7, 0))?];
    let error = Answers::resolve(&seven, &BTreeMap::new(), &BTreeMap::new())
        .err()
        .ok_or("seven asked questions are too many")?;
    assert_eq!(error.diagnostic.code, codes::TOO_MANY_QUESTIONS);
    assert_eq!(codes::TOO_MANY_QUESTIONS, "CBK-0410");
    // A question with `ask = false` is answered with its default and is not counted.
    let hidden = [layer("base", &many(9, 3))?];
    assert!(Answers::resolve(&hidden, &BTreeMap::new(), &BTreeMap::new()).is_ok());
    // The count is over all the layers.
    let a = layer("a", &many(4, 0).replace("\"q", "\"a"))?;
    let b = layer("b", &many(4, 0).replace("\"q", "\"b"))?;
    assert!(Answers::resolve(&[a, b], &BTreeMap::new(), &BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn a_question_with_no_default_is_refused_when_loading_the_layer() {
    let source = MemorySource::new().with(
        "layer.toml",
        "name = \"x\"\nversion = \"1.0.0\"\nschema = 1\n[[question]]\nid = \"a\"\ntype = \"str\"\n",
    );
    let error = Layer::load(&source).err();
    assert!(
        error.is_some_and(|e| e.diagnostic.code == codes::LAYER && e.to_string().contains("default")),
        "every question has a default"
    );
}

#[test]
fn the_same_question_in_two_layers_is_asked_once_and_a_clash_is_an_error() -> Test {
    let q = "[[question]]\nid = \"licence\"\ntype = \"choice\"\nchoices = [\"MIT\", \"Apache-2.0\"]\ndefault = \"MIT\"\n";
    let a = layer("a", q)?;
    let b = layer("b", q)?;
    let answers = Answers::resolve(&[a.clone(), b], &BTreeMap::new(), &BTreeMap::new())?;
    assert_eq!(answers.get("licence"), Some(&Answer::Str("MIT".to_owned())));
    let other = layer(
        "c",
        "[[question]]\nid = \"licence\"\ntype = \"bool\"\ndefault = \"true\"\n",
    )?;
    let error = Answers::resolve(&[a, other], &BTreeMap::new(), &BTreeMap::new())
        .err()
        .ok_or("two layers disagree about a question")?;
    assert_eq!(error.diagnostic.code, codes::QUESTION);
    Ok(())
}

#[test]
fn layer_toml_mistakes_are_diagnosed() {
    for (text, needle) in [
        ("name = \"x\"\nversion = \"1.0.0\"\nschema = 2\n", "schema"),
        (
            "name = \"x\"\nversion = \"1.0.0\"\nschema = 1\nnope = 1\n",
            "nope",
        ),
        ("name = \"X Y\"\nversion = \"1.0.0\"\nschema = 1\n", "name"),
        (
            "name = \"x\"\nversion = \"1.0.0\"\nschema = 1\n[[question]]\nid = \"a\"\ntype = \"wat\"\ndefault = \"x\"\n",
            "wat",
        ),
        (
            "name = \"x\"\nversion = \"1.0.0\"\nschema = 1\n[files.\"a\"]\nownership = \"owned\"\n",
            "owned",
        ),
        ("not toml [", "toml"),
    ] {
        let error = Layer::load(&MemorySource::new().with("layer.toml", text)).err();
        let Some(error) = error else {
            panic!("`{text}` must be refused");
        };
        assert_eq!(error.diagnostic.code, codes::LAYER, "{text}");
        assert!(
            error.to_string().to_lowercase().contains(needle),
            "{text}: {error}"
        );
    }
    let missing = Layer::load(&MemorySource::new()).err();
    assert!(missing.is_some_and(|e| e.diagnostic.code == codes::LAYER));
    assert_eq!(codes::LAYER, "CBK-0400");
}
