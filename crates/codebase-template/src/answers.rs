//! Questions and answers (design/04 section 3, design/10 section 1): at most six questions
//! are asked, each has a default, defaults are templates of the built-in values and of the
//! earlier answers, and every answer is typed and checked.

use std::collections::BTreeMap;
use std::fmt;

use minijinja::Value;
use regex::Regex;

use crate::engine::Engine;
use crate::error::{Result, TemplateError, codes};
use crate::layer::{Layer, Question, QuestionKind};

/// How many questions `codebase new` may ask (design/10 section 1).
pub const MAX_ASKED: usize = 6;

/// The value of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Str(String),
    Bool(bool),
    Int(i64),
    /// An optional path that was not given.
    None,
}

impl Answer {
    pub(crate) fn to_value(&self) -> Value {
        match self {
            Self::Str(text) => Value::from(text.as_str()),
            Self::Bool(value) => Value::from(*value),
            Self::Int(value) => Value::from(*value),
            Self::None => Value::from(()),
        }
    }
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Str(text) => f.write_str(text),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Int(value) => write!(f, "{value}"),
            Self::None => Ok(()),
        }
    }
}

/// The answers of a repository, by question id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    values: BTreeMap<String, Answer>,
}

fn question_error(what: String, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::QUESTION,
        what,
        "every question has a typed answer that its definition accepts",
        fix,
    )
}

/// The questions of the layers, in order, each id once.
///
/// # Errors
///
/// Two layers define the same id differently, or more than six questions would be asked.
pub fn questions(layers: &[Layer]) -> Result<Vec<Question>> {
    let mut out: Vec<Question> = Vec::new();
    for layer in layers {
        for question in layer.questions() {
            match out.iter().find(|q| q.id == question.id) {
                None => out.push(question.clone()),
                Some(known) => {
                    if known.kind != question.kind
                        || known.choices != question.choices
                        || known.default != question.default
                    {
                        return Err(question_error(
                            format!(
                                "layer `{}` defines question `{}` differently from an earlier layer",
                                layer.name(),
                                question.id
                            ),
                            "give the question the same type, choices and default in both layers, or rename one",
                        ));
                    }
                }
            }
        }
    }
    let asked = out.iter().filter(|q| q.ask).count();
    if asked > MAX_ASKED {
        return Err(TemplateError::new(
            codes::TOO_MANY_QUESTIONS,
            format!("these layers ask {asked} questions, the limit is {MAX_ASKED}"),
            "`codebase new` asks at most six questions, each with a default (design/10 section 1)",
            "set `ask = false` on the questions that the defaults answer well",
        ));
    }
    Ok(out)
}

/// Checks one answer against its question and types it.
///
/// # Errors
///
/// The text is not acceptable (`CBK-0402`).
pub fn check_answer(question: &Question, raw: &str) -> Result<Answer> {
    let id = &question.id;
    let refuse = |why: String, fix: String| {
        TemplateError::new(
            codes::QUESTION,
            format!("`{raw}` is not an acceptable answer to `{id}`: {why}"),
            "every question has a typed answer that its definition accepts",
            fix,
        )
    };
    match question.kind {
        QuestionKind::Str => {
            if let Some(pattern) = &question.validate {
                let matches = Regex::new(pattern).is_ok_and(|re| re.is_match(raw));
                if !matches {
                    return Err(refuse(
                        format!("it does not match `{pattern}`"),
                        format!("answer `{id}` with text that matches `{pattern}`"),
                    ));
                }
            }
            Ok(Answer::Str(raw.to_owned()))
        }
        QuestionKind::Choice => {
            if question.choices.iter().any(|choice| choice == raw) {
                Ok(Answer::Str(raw.to_owned()))
            } else {
                Err(refuse(
                    format!("it is not one of {}", question.choices.join(", ")),
                    format!("answer `{id}` with one of {}", question.choices.join(", ")),
                ))
            }
        }
        QuestionKind::Bool => match raw {
            "true" => Ok(Answer::Bool(true)),
            "false" => Ok(Answer::Bool(false)),
            _ => Err(refuse(
                "it is not `true` or `false`".to_owned(),
                format!("answer `{id}` with `true` or `false`"),
            )),
        },
        QuestionKind::Int => raw.parse::<i64>().map(Answer::Int).map_err(|_| {
            refuse(
                "it is not an integer".to_owned(),
                format!("answer `{id}` with a whole number"),
            )
        }),
        QuestionKind::OptPath => Ok(if raw.is_empty() {
            Answer::None
        } else {
            Answer::Str(raw.to_owned())
        }),
    }
}

/// The context of a default: the built-in values, then the answers so far.
fn scope(builtins: &BTreeMap<String, String>, answers: &BTreeMap<String, Answer>) -> Value {
    let mut pairs: BTreeMap<String, Value> = builtins
        .iter()
        .map(|(key, value)| (key.clone(), Value::from(value.as_str())))
        .collect();
    for (key, answer) in answers {
        pairs.insert(key.clone(), answer.to_value());
    }
    Value::from_pairs(pairs)
}

/// The default of a question, rendered with the built-in values and the earlier answers.
///
/// # Errors
///
/// The default is a template that does not render.
pub fn default_text(
    question: &Question,
    builtins: &BTreeMap<String, String>,
    answers: &BTreeMap<String, Answer>,
) -> Result<Option<String>> {
    match &question.default {
        None => Ok(None),
        Some(template) => {
            let name = format!("the default of question `{}`", question.id);
            Engine::plain()
                .render(&name, template, &scope(builtins, answers))
                .map(Some)
        }
    }
}

/// Answers `questions` in order: `given` first, then the default.
pub(crate) fn resolve_questions(
    questions: &[Question],
    given: &BTreeMap<String, String>,
    builtins: &BTreeMap<String, String>,
    known: &BTreeMap<String, Answer>,
) -> Result<BTreeMap<String, Answer>> {
    for id in given.keys() {
        if !questions.iter().any(|q| &q.id == id) {
            return Err(question_error(
                format!("`{id}` is not a question of these layers"),
                &format!(
                    "the questions are: {}",
                    questions
                        .iter()
                        .map(|q| q.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
    }
    let mut answers = known.clone();
    let mut resolved = BTreeMap::new();
    for question in questions {
        let raw = match given.get(&question.id) {
            Some(raw) => raw.clone(),
            None => default_text(question, builtins, &answers)?.unwrap_or_default(),
        };
        let answer = check_answer(question, &raw)?;
        answers.insert(question.id.clone(), answer.clone());
        resolved.insert(question.id.clone(), answer);
    }
    Ok(resolved)
}

impl Answers {
    /// Resolves the answers of `layers`: the values in `given`, else the defaults, which are
    /// templates of `builtins` (such as `dir_name` and `today`) and of earlier answers.
    ///
    /// # Errors
    ///
    /// A question is unknown, an answer is not acceptable, or too many questions are asked.
    pub fn resolve(
        layers: &[Layer],
        given: &BTreeMap<String, String>,
        builtins: &BTreeMap<String, String>,
    ) -> Result<Self> {
        let all = questions(layers)?;
        let values = resolve_questions(&all, given, builtins, &BTreeMap::new())?;
        Ok(Self { values })
    }

    /// The default that `id` would get now: the questions before it are resolved from `given`
    /// and their defaults, then its own default is rendered. For prompting.
    ///
    /// # Errors
    ///
    /// An earlier answer is not acceptable, or the default does not render.
    pub fn default_of(
        layers: &[Layer],
        id: &str,
        given: &BTreeMap<String, String>,
        builtins: &BTreeMap<String, String>,
    ) -> Result<Option<String>> {
        let all = questions(layers)?;
        let Some(index) = all.iter().position(|q| q.id == id) else {
            return Ok(None);
        };
        let before = all.get(..index).unwrap_or(&[]);
        let known_given: BTreeMap<String, String> = given
            .iter()
            .filter(|(key, _)| before.iter().any(|q| &q.id == *key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let known = resolve_questions(before, &known_given, builtins, &BTreeMap::new())?;
        match all.get(index) {
            Some(question) => default_text(question, builtins, &known),
            None => Ok(None),
        }
    }

    /// Answers read back from `.codebase/answers.toml`.
    #[must_use]
    pub fn from_values(values: BTreeMap<String, Answer>) -> Self {
        Self { values }
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Answer> {
        self.values.get(id)
    }

    #[must_use]
    pub fn values(&self) -> &BTreeMap<String, Answer> {
        &self.values
    }

    /// The render context: the answers, and the name of the layer being rendered.
    pub(crate) fn context(&self, extra: &BTreeMap<String, Value>) -> Value {
        let mut pairs: BTreeMap<String, Value> = self
            .values
            .iter()
            .map(|(key, answer)| (key.clone(), answer.to_value()))
            .collect();
        for (key, value) in extra {
            pairs.insert(key.clone(), value.clone());
        }
        Value::from_pairs(pairs)
    }
}
