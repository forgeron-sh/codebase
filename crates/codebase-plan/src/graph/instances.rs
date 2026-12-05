//! The instances of a step with a `matrix` or a `when` (DEC-0058, MIS-0051): the step is
//! expanded into one node per combination of its axes, the `when` of each is evaluated, and the
//! tasks of an instance with literal axes become task instances. Pure: the values a `when`
//! reads are given by the caller.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use codebase_model::contract::{MAX_INSTANCES, StepTable, axis_values};
use codebase_rules::when::{WhenInstance, WhenUses, WhenValues, compile};

use super::{Graph, Key, Projects, Selection, StepNode, id};
use crate::codes;
use crate::reference::Selected;
use crate::resolve::{Draft, Resolved};
use crate::types::{Error, SkipReason, WhenInputs, WorkflowStep};

/// What the expansion reads besides the contract and the workspace.
pub(super) struct Eval<'a> {
    pub(super) values: &'a WhenValues,
    /// With `--affected`, the ids of the affected tasks (the tasks, not their instances).
    pub(super) affected: Option<&'a BTreeSet<String>>,
    /// When the `when` evaluations of the plan must have ended (MIS-0060), and how long that
    /// is, for the message.
    pub(super) until: Instant,
    pub(super) total: Duration,
    /// Set once the total deadline has passed: no `when` is evaluated after it.
    pub(super) stopped: Cell<bool>,
}

impl Eval<'_> {
    /// The error of a plan whose `when` evaluations passed their total deadline, at `label`.
    fn past_deadline(&self, subject: &str, label: &str, base: &StepNode) -> Error {
        self.stopped.set(true);
        Error::new(
            codebase_rules::codes::WHEN_BUDGET,
            format!(
                "{subject}: the `when` evaluations of the plan passed their total deadline of {} s at the instance `{label}`",
                self.total.as_secs_f64()
            ),
            "the `when` of every instance of a plan are evaluated before any task starts, and together they may take at most this long, so that a plan always ends",
            "make the expressions simpler, or the matrix smaller",
            base.origin.clone(),
        )
    }
}

/// The ids of either libc that `--platform` accepts (MIS-0060).
const ALIASES: [&str; 2] = ["linux-x64", "linux-arm64"];

/// Whether the `platform` value of an instance is the run's platform `run`: the same id, or
/// the same system and architecture when one of the two is an alias of either libc
/// (`linux-x64` is `linux-x64-gnu` and `linux-x64-musl`), as `--platform` reads it.
fn same_platform(value: &str, run: &str) -> bool {
    let base = |id: &str| {
        id.strip_suffix("-gnu")
            .or_else(|| id.strip_suffix("-musl"))
            .unwrap_or(id)
            .to_owned()
    };
    value == run
        || ((ALIASES.contains(&value) || ALIASES.contains(&run)) && base(value) == base(run))
}

/// The name of the instance of the task `name` with the literal axes `literal`.
fn instance_name(name: &str, literal: &BTreeMap<String, String>) -> String {
    let axes: Vec<String> = literal.iter().map(|(a, v)| format!("{a}={v}")).collect();
    format!("{name}[{}]", axes.join(","))
}

/// Makes the task instance `instance` of the task `base` a task of the plan, needing what
/// `base` needs.
pub(super) fn add(
    resolved: &mut Resolved<'_>,
    graph: &mut Graph,
    instance: &Key,
    base: &Key,
    literal: &BTreeMap<String, String>,
) {
    let Some(draft) = resolved.drafts.get(base) else {
        return;
    };
    let mut task = draft.task.clone();
    task.id = id(instance);
    task.matrix.clone_from(literal);
    let made = Draft {
        task,
        needs: draft.needs.clone(),
        needs_scope: draft.needs_scope.clone(),
    };
    let edges = graph.needs.get(base).cloned().unwrap_or_default();
    resolved.drafts.insert(instance.clone(), made);
    graph.needs.insert(instance.clone(), edges);
}

/// What a `when` read, with the values it used (never a value of `env`).
fn inputs(uses: &WhenUses, values: &WhenValues, affected: bool) -> WhenInputs {
    WhenInputs {
        env: uses.env.iter().cloned().collect(),
        ci: uses.ci.then_some(values.ci),
        affected: uses.affected.then_some(affected),
        git: uses
            .git
            .iter()
            .map(|field| {
                let value = match *field {
                    "branch" => &values.git_branch,
                    _ => &values.git_sha,
                };
                ((*field).to_owned(), value.clone())
            })
            .collect(),
        platform: uses
            .platform
            .iter()
            .map(|field| {
                let value = match *field {
                    "id" => &values.platform_id,
                    "os" => &values.platform_os,
                    _ => &values.platform_arch,
                };
                ((*field).to_owned(), value.clone())
            })
            .collect(),
    }
}

/// The instances of the step `base`, which has a `matrix` or a `when`: one node per
/// combination of the axes (one for a step with no matrix), in axis-name order then value
/// order, each with its `when` evaluated. The tasks and built-in steps of an instance that runs
/// are added to `selection`; an instance that is skipped keeps none.
///
/// A problem of the contract (an axis that is not valid) is reported already by the problems of
/// the workflows: the step then has no instance here.
pub(super) fn expand(
    base: StepNode,
    table: &StepTable,
    (projects, eval): (&Projects<'_>, &Eval<'_>),
    selection: &mut Selection,
    errors: &mut Vec<Error>,
) -> Vec<StepNode> {
    let subject = format!(
        "workflow `{}`, step {} (`{}`)",
        base.workflow, base.position, base.id
    );
    // The axes, by name.
    let mut axes: Vec<(String, Vec<String>)> = Vec::new();
    let mut product: usize = 1;
    for (axis, value) in table.matrix.iter().flatten() {
        let values: Vec<String> = if axis == "project" {
            let Some(text) = value.as_str() else {
                return Vec::new();
            };
            let with_tasks: BTreeSet<&str> = base.keys.iter().map(|key| key.0.as_str()).collect();
            let matched: Vec<String> = match projects.select(text) {
                Selected::Project(project) => vec![project],
                Selected::Projects(projects) => projects,
                Selected::Nothing | Selected::UnknownProject | Selected::Invalid(_) => Vec::new(),
            };
            let kept: Vec<String> = matched
                .into_iter()
                .filter(|project| with_tasks.contains(project.as_str()))
                .collect();
            if kept.is_empty() {
                errors.push(Error::new(
                    codes::MATRIX_NO_INSTANCE,
                    format!(
                        "{subject}: the `project` axis of the `matrix`, `{text}`, leaves no instance: no project it selects has a task the targets of the step select"
                    ),
                    "a matrix over projects makes one instance for each project the selector matches in which the step's targets select a task, and here there is none",
                    "correct the selector (`codebase workspace` lists the projects, their kinds, tags and languages), or the targets of the step",
                    base.origin.clone(),
                ));
                return Vec::new();
            }
            kept
        } else {
            match axis_values(value) {
                Some(list) => list.into_iter().map(str::to_owned).collect(),
                None => return Vec::new(),
            }
        };
        product = product.saturating_mul(values.len());
        axes.push((axis.clone(), values));
    }
    if product > MAX_INSTANCES {
        errors.push(Error::new(
            codes::MATRIX_TOO_MANY,
            format!(
                "{subject}: the `matrix` makes {product} instances, and the most is {MAX_INSTANCES}"
            ),
            "the instances of a step are the product of its axes, and a plan of more than 256 of one step is a plan nobody can read",
            "split the step, or give an axis fewer values",
            base.origin.clone(),
        ));
        return Vec::new();
    }
    // The product of the axes, the first axis varying slowest.
    let mut combinations: Vec<Vec<(String, String)>> = vec![Vec::new()];
    for (axis, values) in &axes {
        combinations = combinations
            .iter()
            .flat_map(|prefix| {
                values.iter().map(move |value| {
                    let mut next = prefix.clone();
                    next.push((axis.clone(), value.clone()));
                    next
                })
            })
            .collect();
    }
    if eval.stopped.get() {
        return Vec::new();
    }
    let compiled = table.when.as_deref().and_then(|text| compile(text).ok());
    let uses = compiled.as_ref().map(codebase_rules::when::When::uses);
    let mut made: Vec<StepNode> = Vec::with_capacity(combinations.len());
    for combination in combinations {
        let values: BTreeMap<String, String> = combination.iter().cloned().collect();
        let label = if table.matrix.is_some() {
            let shown: Vec<&str> = combination.iter().map(|(_, v)| v.as_str()).collect();
            format!("{} ({})", base.id, shown.join(", "))
        } else {
            base.id.clone()
        };
        let literal: BTreeMap<String, String> = values
            .iter()
            .filter(|(axis, _)| axis.as_str() != "project" && axis.as_str() != "platform")
            .map(|(axis, value)| (axis.clone(), value.clone()))
            .collect();
        let selected: BTreeSet<Key> = match values.get("project") {
            Some(project) => base
                .keys
                .iter()
                .filter(|key| &key.0 == project)
                .cloned()
                .collect(),
            None => base.keys.clone(),
        };
        let affected = eval
            .affected
            .is_none_or(|set| selected.iter().any(|key| set.contains(&id(key))));
        let mut node = base.clone();
        node.id.clone_from(&label);
        if table.matrix.is_some() {
            node.matrix.clone_from(&values);
        }
        node.when.clone_from(&table.when);
        let mut reason = values
            .get("platform")
            .filter(|platform| !same_platform(platform, &eval.values.platform_id))
            .map(|_| SkipReason::Platform);
        if let Some(when) = &compiled {
            let instance = WhenInstance {
                workflow: &base.workflow,
                matrix: &values,
                affected,
            };
            if Instant::now() >= eval.until {
                errors.push(eval.past_deadline(&subject, &label, &base));
                break;
            }
            match when.evaluate_until(eval.values, &instance, Some(eval.until)) {
                Ok(value) => {
                    node.when_value = Some(value);
                    node.when_inputs = uses
                        .as_ref()
                        .map(|uses| inputs(uses, eval.values, affected));
                    if !value && reason.is_none() {
                        reason = Some(SkipReason::When);
                    }
                }
                // One error per step: its other instances are not evaluated.
                Err(_) if Instant::now() >= eval.until => {
                    errors.push(eval.past_deadline(&subject, &label, &base));
                    break;
                }
                Err(error) => {
                    errors.push(Error::new(
                        error.code,
                        format!(
                            "{subject}: `when` cannot be used for the instance `{label}`: {}",
                            crate::types::as_written(&error.describe())
                        ),
                        "`when` is evaluated once for each instance before any task starts, and must give a bool: an expression that cannot is a problem of the contract, not a false",
                        "correct the expression: the names it may use are `env` (declared names only), `ci`, `git`, `platform`, `workflow`, `matrix` and `affected`",
                        base.origin.clone(),
                    ));
                    break;
                }
            }
        }
        node.reason = reason;
        if reason.is_some() {
            node.keys.clear();
            node.builtins.clear();
            node.selected_by.clear();
            made.push(node);
            continue;
        }
        // The tasks of an instance that runs: the tasks themselves, or their instances.
        let at = WorkflowStep {
            workflow: base.workflow.clone(),
            position: base.position,
            step: label,
        };
        let mut keys: BTreeSet<Key> = BTreeSet::new();
        let mut selected_by: BTreeMap<Key, String> = BTreeMap::new();
        for key in selected {
            let target = if literal.is_empty() {
                key.clone()
            } else {
                let name = instance_name(&key.1, &literal);
                (key.0.clone(), name)
            };
            if let Some(first) = base.selected_by.get(&key) {
                selected_by.insert(target.clone(), first.clone());
            }
            if !literal.is_empty() {
                selection
                    .instances
                    .insert(target.clone(), (key.clone(), literal.clone()));
            }
            selection
                .steps
                .entry(target.clone())
                .or_default()
                .insert(at.clone());
            selection.roots.insert(target.clone());
            keys.insert(target);
        }
        for builtin in &node.builtins {
            selection
                .builtins
                .entry(builtin.clone())
                .or_default()
                .insert(at.clone());
        }
        node.keys = keys;
        node.selected_by = selected_by;
        made.push(node);
    }
    made
}
