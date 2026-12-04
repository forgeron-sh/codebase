//! The provenance of the fields: which of the texts the contract was merged from states a
//! key, and at which line. The merged contract carries no lines and cannot tell a list that
//! is stated empty from one that is not stated; the texts can.
//!
//! Each text is parsed once and every key and array entry indexed with its line, so that a
//! lookup does not walk the document again: a repository with thousands of tasks asks
//! thousands of them.

use std::collections::{HashMap, HashSet};

use codebase_model::contract::{Contract, StepEntry, Task};
use toml::Spanned;
use toml::de::{DeTable, DeValue};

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

/// One step of a path through a document.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Seg {
    Key(String),
    Index(usize),
}

impl Scope {
    fn path(&self, field: Option<&str>) -> Vec<Seg> {
        let key = |s: &str| Seg::Key(s.to_owned());
        let mut path = match self {
            Self::Inherited(name) => vec![key("tasks"), key(name)],
            Self::Project(project, name) => {
                vec![key("project"), key(project), key("tasks"), key(name)]
            }
        };
        path.extend(field.map(key));
        path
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
        "reports" => &task.reports,
        "needs" => &task.needs,
        "protected" => &task.protected,
        _ => &[],
    }
}

/// The line of every key and array entry of a text, by path.
fn index(text: &str) -> HashMap<Vec<Seg>, u32> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line = |offset: usize| -> u32 {
        let count = starts.partition_point(|start| *start <= offset);
        u32::try_from(count.max(1)).unwrap_or(u32::MAX)
    };
    let mut out = HashMap::new();
    if let Ok(root) = DeTable::parse(text) {
        let mut path = Vec::new();
        walk_table(root.get_ref(), &mut path, &line, &mut out);
    }
    out
}

fn walk_table(
    table: &DeTable<'_>,
    path: &mut Vec<Seg>,
    line: &dyn Fn(usize) -> u32,
    out: &mut HashMap<Vec<Seg>, u32>,
) {
    for (key, value) in table {
        path.push(Seg::Key(key.get_ref().to_string()));
        out.insert(path.clone(), line(key.span().start));
        walk_value(value, path, line, out);
        path.pop();
    }
}

fn walk_value(
    value: &Spanned<DeValue<'_>>,
    path: &mut Vec<Seg>,
    line: &dyn Fn(usize) -> u32,
    out: &mut HashMap<Vec<Seg>, u32>,
) {
    if let Some(table) = value.get_ref().as_table() {
        walk_table(table, path, line, out);
    } else if let Some(array) = value.get_ref().as_array() {
        for (i, item) in array.iter().enumerate() {
            path.push(Seg::Index(i));
            out.insert(path.clone(), line(item.span().start));
            walk_value(item, path, line, out);
            path.pop();
        }
    }
}

struct Item<'a> {
    layer: Option<&'a str>,
    file: &'a str,
    lines: HashMap<Vec<Seg>, u32>,
    contract: Option<Contract>,
}

impl Item<'_> {
    fn origin(&self, line: u32) -> Origin {
        Origin {
            file: self.file.to_owned(),
            layer: self.layer.map(str::to_owned),
            line,
        }
    }
}

/// The texts of the merge, parsed and indexed once.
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
                    lines: index(source.text),
                    // The texts were validated by the caller; deserialising is enough here, and
                    // the checks of `parse` cost as much again on a large contract.
                    contract: toml::from_str(source.text).ok(),
                })
                .collect(),
        }
    }

    /// Every text that states the table of `scope` (no `field`) or its key `field`, in the
    /// order of the merge, each with its position in that order.
    pub(crate) fn stated(&self, scope: &Scope, field: Option<&str>) -> Vec<(usize, Origin)> {
        let path = scope.path(field);
        self.items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| item.lines.get(&path).map(|line| (i, item.origin(*line))))
            .collect()
    }

    /// [`Sources::stated`] without the positions.
    pub(crate) fn origins(&self, scope: &Scope, field: Option<&str>) -> Vec<Origin> {
        self.stated(scope, field)
            .into_iter()
            .map(|(_, origin)| origin)
            .collect()
    }

    /// The last text whose list `field` of `scope` holds `value`, at the line of the entry.
    pub(crate) fn entry(&self, scope: &Scope, field: &str, value: &str) -> Option<Origin> {
        self.items.iter().rev().find_map(|item| {
            let task = scope.task_in(item.contract.as_ref()?)?;
            let index = list(task, field).iter().position(|v| v == value)?;
            let mut path = scope.path(Some(field));
            path.push(Seg::Index(index));
            item.lines.get(&path).map(|line| item.origin(*line))
        })
    }

    /// The last text that states the workflow `workflow`, at the line of its key.
    pub(crate) fn workflow(&self, workflow: &str) -> Option<Origin> {
        let path = vec![
            Seg::Key("workflows".to_owned()),
            Seg::Key(workflow.to_owned()),
        ];
        self.items
            .iter()
            .rev()
            .find_map(|item| item.lines.get(&path).map(|line| item.origin(*line)))
    }

    /// Where each of `steps`, the steps of the workflow `workflow` in the merged contract, is
    /// written: the entry of the text it comes from (MIS-0036).
    ///
    /// The rule is the merge's own (`merge_arrays` of `codebase-contract`), replayed over the
    /// lists of the texts in the order of the merge, each entry keeping its text and position:
    ///
    /// - while no text has given a non-empty list, the first that does gives it whole, as it is
    ///   written (a step written twice in it is kept twice, each at its own entry);
    /// - each later text first drops the entries that start with `!` and those its own `"!x"`
    ///   entries name, then appends each of its entries that does not start with `!` and is
    ///   not in the list yet (a step already there keeps the entry it came from);
    /// - a text that does not state the workflow (or an empty list) changes nothing: the
    ///   merge leaves an absent key alone, so a `!` entry of the first text stays.
    ///
    /// So with layer one `ci = ["all", "all"]` and layer two `ci = ["x", "all"]` the merged
    /// steps are `["all", "all", "x"]`: both `all` point at layer one, `x` at layer two.
    ///
    /// When the replayed list is not the merged one (the caller merged the texts another way),
    /// each step falls back to a search: the n-th occurrence of a value is the n-th occurrence
    /// of it in the last text whose list holds it that many times, else its last occurrence in
    /// the last text that holds it. Each text's list is read once, so that the lines of
    /// thousands of steps cost no more than the steps.
    pub(crate) fn steps(&self, workflow: &str, steps: &[StepEntry]) -> Vec<Option<Origin>> {
        let lists: Vec<&[StepEntry]> = self
            .items
            .iter()
            .map(|item| {
                item.contract
                    .as_ref()
                    .and_then(|contract| contract.workflows.get(workflow))
                    .map_or(&[][..], |w| w.steps.as_slice())
            })
            .collect();
        let line = |item: &Item<'_>, index: usize| {
            let path = vec![
                Seg::Key("workflows".to_owned()),
                Seg::Key(workflow.to_owned()),
                Seg::Key("steps".to_owned()),
                Seg::Index(index),
            ];
            item.lines.get(&path).map(|line| item.origin(*line))
        };
        let replayed = replay(&lists);
        if replayed.len() == steps.len()
            && replayed
                .iter()
                .zip(steps)
                .all(|((value, _, _, _), step)| *value == step.id())
        {
            return replayed
                .into_iter()
                .map(|(_, _, text, index)| line(self.items.get(text)?, index))
                .collect();
        }
        // For each text, the positions of each value in its list of steps, in order.
        let positions: Vec<HashMap<&str, Vec<usize>>> = lists
            .iter()
            .map(|list| {
                let mut found: HashMap<&str, Vec<usize>> = HashMap::new();
                for (index, step) in list.iter().enumerate() {
                    found.entry(step.id()).or_default().push(index);
                }
                found
            })
            .collect();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        steps
            .iter()
            .map(StepEntry::id)
            .map(|value| {
                let count = seen.entry(value).or_default();
                let occurrence = *count;
                *count += 1;
                let texts = || self.items.iter().zip(&positions).rev();
                texts()
                    .find_map(|(item, found)| line(item, *found.get(value)?.get(occurrence)?))
                    .or_else(|| {
                        texts().find_map(|(item, found)| line(item, *found.get(value)?.last()?))
                    })
            })
            .collect()
    }

    /// Whether the last text that states `inputs` of `scope` starts it with `"!replace"`.
    /// The merge of layers drops entries that start with `!`, so the merged contract may
    /// have lost the marker.
    pub(crate) fn replaces_inputs(&self, scope: &Scope) -> bool {
        let path = scope.path(Some("inputs"));
        self.items
            .iter()
            .rev()
            .find(|item| item.lines.contains_key(&path))
            .and_then(|item| scope.task_in(item.contract.as_ref()?))
            .is_some_and(|task| task.inputs.first().is_some_and(|i| i == REPLACE))
    }
}

/// The merge of the lists of steps of the texts, in order, by the rule of [`Sources::steps`]:
/// each merged entry with its id, whether it is a string, the text (its position in `lists`)
/// and the index in that text's list it comes from. Linear in the entries: the position of
/// each id is kept in a map.
///
/// An empty slice stands for a text that does not state the workflow (`Sources::steps` gives
/// one for each such text), or for an empty list, which `parse` refuses. Such a text changes
/// nothing, as the merge leaves an absent key alone: the entries already merged stay as they
/// are, an entry that starts with `!` included, since only a later text that states the
/// workflow drops those (MIS-0038).
///
/// The rule is `merge_steps` of `codebase-contract` (MIS-0050): a table replaces the entry of
/// its id where it stands (and takes its text and index), a string whose id is listed is a
/// no-op, and a `!x` removes the strings `x` only.
fn replay<'s>(lists: &[&'s [StepEntry]]) -> Vec<(&'s str, bool, usize, usize)> {
    let mut merged: Vec<(&'s str, bool, usize, usize)> = Vec::new();
    for (text, list) in lists.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        if merged.is_empty() {
            merged = list
                .iter()
                .enumerate()
                .map(|(index, step)| (step.id(), step.is_text(), text, index))
                .collect();
            continue;
        }
        let removed: HashSet<&str> = list
            .iter()
            .filter_map(|s| match s {
                StepEntry::Text(text) => text.strip_prefix('!'),
                StepEntry::Table(_) => None,
            })
            .collect();
        merged.retain(|(id, is_text, _, _)| {
            !*is_text || (!id.starts_with('!') && !removed.contains(id))
        });
        let mut at: HashMap<&str, usize> = HashMap::new();
        for (position, (id, _, _, _)) in merged.iter().enumerate() {
            at.entry(id).or_insert(position);
        }
        for (index, step) in list.iter().enumerate() {
            if matches!(step, StepEntry::Text(text) if text.starts_with('!')) {
                continue;
            }
            let entry = (step.id(), step.is_text(), text, index);
            match at.get(step.id()).copied() {
                Some(position) => {
                    if !step.is_text()
                        && let Some(slot) = merged.get_mut(position)
                    {
                        *slot = entry;
                    }
                }
                None => {
                    at.insert(step.id(), merged.len());
                    merged.push(entry);
                }
            }
        }
    }
    merged
}

/// The first entry of an override's `inputs` that drops the inherited ones.
pub(crate) const REPLACE: &str = "!replace";

#[cfg(test)]
mod tests {
    use codebase_model::contract::{Contract, StepEntry, merge};

    use super::{Sources, replay};
    use crate::Source;

    /// The steps of `ci` in the real merge of `texts`, folded from `Contract::default()` as
    /// `extends.rs` does, and `replay` over the lists `Sources::steps` reads from them.
    fn merged_and_replayed(texts: &[&str]) -> (Vec<String>, Vec<(String, usize, usize)>) {
        let contracts: Vec<Contract> = texts
            .iter()
            .map(|text| toml::from_str(text).expect("a contract"))
            .collect();
        let merged = contracts
            .iter()
            .try_fold(Contract::default(), |merged, contract| {
                merge(&merged, contract)
            })
            .expect("the texts merge");
        let steps = merged
            .workflows
            .get("ci")
            .map(|w| w.steps.iter().map(|s| s.id().to_owned()).collect())
            .unwrap_or_default();
        // As `Sources::steps` builds them: a text that does not state the workflow gives an
        // empty slice.
        let lists: Vec<&[StepEntry]> = contracts
            .iter()
            .map(|c| {
                c.workflows
                    .get("ci")
                    .map_or(&[][..], |w| w.steps.as_slice())
            })
            .collect();
        let replayed = replay(&lists)
            .into_iter()
            .map(|(value, _, text, index)| (value.to_owned(), text, index))
            .collect();
        (steps, replayed)
    }

    /// MIS-0038 J3: the empty branch of `replay` is reached by a text that does not state the
    /// workflow, and decides there. The first text that states it is inserted whole by the
    /// merge, its `!a` entry included; a later text without the workflow leaves it alone. Without
    /// the branch, `replay` would drop `!a` at the second text.
    #[test]
    fn a_text_without_the_workflow_changes_nothing_as_in_the_real_merge() {
        let none = "schema = 1\n";
        let first = "schema = 1\n\n[workflows.ci]\nsteps = [\n  \"!a\",\n  \"b\",\n]\n";
        let other = "schema = 1\n\n[workflows.other]\nsteps = [\"x\"]\n";
        let later = "schema = 1\n\n[workflows.ci]\nsteps = [\"!b\", \"c\"]\n";

        let (steps, replayed) = merged_and_replayed(&[none, first, other]);
        assert_eq!(steps, ["!a", "b"], "the real merge keeps the `!` entry");
        assert_eq!(
            replayed,
            [("!a".to_owned(), 1, 0), ("b".to_owned(), 1, 1)],
            "the values and (text, index) pairs are those of the merge"
        );
        let values: Vec<&str> = replayed.iter().map(|(v, _, _)| v.as_str()).collect();
        assert_eq!(values, steps);

        // A later text that states the workflow drops `!` entries, in both.
        let (steps, replayed) = merged_and_replayed(&[first, other, later]);
        assert_eq!(steps, ["c"]);
        assert_eq!(replayed, [("c".to_owned(), 2, 1)]);

        // `Sources::steps` takes the replay: each step at its own entry of `first`.
        let sources = [none, first, other].map(|text| Source {
            layer: Some("layer"),
            file: "codebase.toml",
            text,
        });
        let lines: Vec<Option<u32>> = Sources::new(&sources)
            .steps("ci", &["!a".into(), "b".into()])
            .into_iter()
            .map(|origin| origin.map(|o| o.line))
            .collect();
        assert_eq!(lines, [Some(5), Some(6)]);
    }
}
