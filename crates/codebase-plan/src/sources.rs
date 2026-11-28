//! The provenance of the fields: which of the texts the contract was merged from states a
//! key, and at which line. The merged contract carries no lines and cannot tell a list that
//! is stated empty from one that is not stated; the texts can.

use codebase_model::contract::{Contract, Task, parse};
use codebase_model::{Locator, Step};

use crate::Source;
use crate::types::Origin;

/// Which table of the contract holds a task.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Scope {
    /// `[tasks.<name>]`.
    Inherited(String),
    /// `[project."<key>".tasks.<name>]`.
    Project(String, String),
}

impl Scope {
    fn steps<'s>(&'s self, field: Option<&'s str>) -> Vec<Step<'s>> {
        let mut steps = match self {
            Self::Inherited(name) => vec![Step::Key("tasks"), Step::Key(name)],
            Self::Project(key, name) => vec![
                Step::Key("project"),
                Step::Key(key),
                Step::Key("tasks"),
                Step::Key(name),
            ],
        };
        steps.extend(field.map(Step::Key));
        steps
    }

    /// The task of this scope in a contract.
    pub(crate) fn task_in<'c>(&self, contract: &'c Contract) -> Option<&'c Task> {
        match self {
            Self::Inherited(name) => contract.tasks.get(name),
            Self::Project(key, name) => contract.project.get(key)?.tasks.get(name),
        }
    }
}

/// The lists of a task whose entries can be found again in a text.
pub(crate) fn list<'t>(task: &'t Task, field: &str) -> &'t [String] {
    match field {
        "inputs" => &task.inputs,
        "outputs" => &task.outputs,
        "needs" => &task.needs,
        "protected" => &task.protected,
        _ => &[],
    }
}

struct Item<'a> {
    layer: Option<&'a str>,
    file: &'a str,
    locator: Locator<'a>,
    contract: Option<Contract>,
}

/// The texts of the merge, parsed once.
pub(crate) struct Sources<'a> {
    items: Vec<Item<'a>>,
}

impl<'a> Sources<'a> {
    pub(crate) fn new(sources: &[Source<'a>]) -> Self {
        Self {
            items: sources
                .iter()
                .map(|source| Item {
                    layer: source.layer,
                    file: source.file,
                    locator: Locator::new(Some(source.text)),
                    contract: parse(source.text).ok(),
                })
                .collect(),
        }
    }

    fn origin(item: &Item<'a>, line: u32) -> Origin {
        Origin {
            file: item.file.to_owned(),
            layer: item.layer.map(str::to_owned),
            line,
        }
    }

    /// Every text that states the table of `scope` (no `field`) or its key `field`, in the
    /// order of the merge.
    pub(crate) fn origins(&self, scope: &Scope, field: Option<&str>) -> Vec<Origin> {
        let steps = scope.steps(field);
        self.items
            .iter()
            .filter_map(|item| {
                item.locator
                    .line(&steps)
                    .map(|line| Self::origin(item, line))
            })
            .collect()
    }

    /// The last text whose list `field` of `scope` holds `value`, at the line of the entry.
    pub(crate) fn entry(&self, scope: &Scope, field: &str, value: &str) -> Option<Origin> {
        self.items.iter().rev().find_map(|item| {
            let task = scope.task_in(item.contract.as_ref()?)?;
            let index = list(task, field).iter().position(|v| v == value)?;
            let mut steps = scope.steps(Some(field));
            steps.push(Step::Index(index));
            item.locator
                .line(&steps)
                .map(|line| Self::origin(item, line))
        })
    }

    /// Whether the last text that states `inputs` of `scope` starts it with `"!replace"`.
    /// The merge of layers drops entries that start with `!`, so the merged contract may
    /// have lost the marker.
    pub(crate) fn replaces_inputs(&self, scope: &Scope) -> bool {
        let steps = scope.steps(Some("inputs"));
        self.items
            .iter()
            .rev()
            .find(|item| item.locator.line(&steps).is_some())
            .and_then(|item| scope.task_in(item.contract.as_ref()?))
            .is_some_and(|task| task.inputs.first().is_some_and(|i| i == REPLACE))
    }
}

/// The first entry of an override's `inputs` that drops the inherited ones.
pub(crate) const REPLACE: &str = "!replace";
