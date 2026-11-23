//! The answers of the target version: the recorded answers, plus the answers to the questions
//! the target layers added (design/04 section 5.1).

use std::collections::BTreeMap;

use codebase_template::{
    Answer, Answers, Layer, TemplateError, check_answer, codes, default_text, questions,
};

use crate::Result;

/// `A_new` and what changed against the recorded answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAnswers {
    pub answers: Answers,
    /// The questions that had no recorded answer, in the order they are asked.
    pub added: Vec<String>,
    /// The recorded answers of questions that no target layer asks, sorted.
    pub dropped: Vec<String>,
}

fn refused(what: String, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::QUESTION,
        what,
        "an update answers the new questions only; an answer that exists is not asked again",
        fix,
    )
}

/// Works out `A_new`: every recorded answer of a question the layers still ask, and for each
/// question without one, the answer in `given` or else its default. `builtins` are the values
/// the defaults may use (such as `today`).
///
/// # Errors
///
/// `given` answers a question that is already answered (answers change through
/// `codebase.toml`, not through update) or that no layer asks; an answer is not acceptable.
pub fn new_answers(
    recorded: &BTreeMap<String, Answer>,
    layers: &[Layer],
    given: &BTreeMap<String, String>,
    builtins: &BTreeMap<String, String>,
) -> Result<NewAnswers> {
    let asked = questions(layers)?;
    for id in given.keys() {
        if recorded.contains_key(id) {
            return Err(refused(
                format!("`{id}` is already answered, update does not take another answer"),
                "change the answer in `codebase.toml`, then update",
            ));
        }
        if !asked.iter().any(|question| &question.id == id) {
            return Err(refused(
                format!("`{id}` is not a question of the layers this update goes to"),
                &format!(
                    "the new questions are: {}",
                    asked
                        .iter()
                        .filter(|question| !recorded.contains_key(&question.id))
                        .map(|question| question.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
    }
    let mut values: BTreeMap<String, Answer> = BTreeMap::new();
    let mut added = Vec::new();
    for question in &asked {
        if let Some(answer) = recorded.get(&question.id) {
            values.insert(question.id.clone(), answer.clone());
            continue;
        }
        let raw = match given.get(&question.id) {
            Some(raw) => raw.clone(),
            None => default_text(question, builtins, &values)?.unwrap_or_default(),
        };
        let answer = check_answer(question, &raw)?;
        values.insert(question.id.clone(), answer);
        added.push(question.id.clone());
    }
    let dropped = recorded
        .keys()
        .filter(|id| !asked.iter().any(|question| &question.id == *id))
        .cloned()
        .collect();
    Ok(NewAnswers {
        answers: Answers::from_values(values),
        added,
        dropped,
    })
}
