//! `codebase explain hash <target>... [--platform <id>] [--affected --base <rev>] [--format
//! text|json]`: the key of each task of the plan, every component with its digest, the inputs it
//! selected, and what the key leaves out (MIS-0054, DEC-0060 8, `docs/cache.md`). Nothing is run,
//! stored or written.
//!
//! Exit codes: 0 printed (a task with no key is printed with its reason, not an error); 1 a plan
//! error; 2 the contract is invalid or the usage is wrong; 4 the environment (no `git`, not a
//! repository, a tool of the toolchain that is not installed).

use std::collections::HashMap;
use std::path::Path;
use std::process::ExitCode;

use codebase_cache::key::report::{
    BuiltinReport, ComponentReport, DigestReport, EnvReport, FileReport, HashedReport, LeftOut,
    LinkReport, Report, TaskReport,
};
use codebase_cache::key::{Command, Components, Named, Sum, key, parts};
use codebase_store::home_from_env;
use codebase_tools::Platform;

use crate::cache::gather::{Gathered, Setup};
use crate::cache::tree::DiskTree;
use crate::exec::{
    Environment, System, fail, is_kept, ordered_tools, platform_or_fail, store_diagnostic, tools_of,
};
use crate::plan::{Format, build_with_workspace};
use crate::tool_common::{load_contract, load_lock};
use crate::workspace::EXIT_ENVIRONMENT;

/// What `explain hash` was given.
pub(crate) struct Options<'a> {
    pub(crate) targets: &'a [&'a str],
    pub(crate) affected: Option<&'a str>,
    pub(crate) platform: Option<Platform>,
    pub(crate) format: Format,
}

pub(crate) fn run(options: &Options<'_>) -> ExitCode {
    match explain(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

/// The identity of the toolchain of the repository for `platform` (`codebase-identity/1`): its
/// digest, and the text `sha256:<hex>` a report prints. The key of a task holds it
/// (DEC-0060 4).
pub(crate) fn toolchain_identity(platform: Platform) -> Result<(Sum, String), ExitCode> {
    let loaded = load_contract()?;
    let locked = load_lock()?.map(|(_, lock)| lock.tools).unwrap_or_default();
    let ordered = ordered_tools(&loaded);
    let toolchain = tools_of(&ordered, &locked, platform).map_err(|d| fail(&d))?;
    let home = home_from_env(None).map_err(|error| fail(&[store_diagnostic(&error)]))?;
    let identity = crate::identity::compute(&loaded, &toolchain, &home, platform)
        .map_err(|diagnostics| fail(&diagnostics))?;
    let sum = identity
        .hash
        .strip_prefix("sha256:")
        .and_then(Sum::from_hex)
        .ok_or_else(|| {
            crate::print::stderr("error: the toolchain identity is not a SHA-256\n");
            ExitCode::from(EXIT_ENVIRONMENT)
        })?;
    Ok((sum, identity.hash))
}

/// The key of each task of the plan of `targets` for this system, in plan order: what `explain
/// hash` prints, as data, for `cache verify`. `None` for a task with no key. Nothing is run,
/// stored or written.
pub(crate) fn task_keys(targets: &[&str]) -> Result<Vec<(String, Option<Sum>)>, ExitCode> {
    let platform = platform_or_fail(None)?;
    let (plan, contract, workspace) = build_with_workspace(targets, None, Some(platform))?;
    let (toolchain_sum, _) = toolchain_identity(platform)?;
    let tree = DiskTree::open(Path::new(".")).map_err(|error| {
        crate::print::stderr(&format!(
            "error: the files of the repository cannot be listed: {}\n",
            error.message
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let inherited: Environment = std::env::vars_os().collect();
    let setup = Setup::new(
        platform,
        &contract,
        &workspace,
        &tree,
        toolchain_sum,
        &inherited,
        System::host(),
    );
    let mut keys: HashMap<String, Option<Sum>> = HashMap::new();
    let mut found = Vec::new();
    for task in &plan.tasks {
        let gathered = setup.gather(task, &keys);
        let key = task_report(&task.id, &gathered, &[])
            .key
            .as_deref()
            .and_then(Sum::from_hex);
        keys.insert(task.id.clone(), key);
        found.push((task.id.clone(), key));
    }
    Ok(found)
}

fn explain(options: &Options<'_>) -> Result<(), ExitCode> {
    let platform = platform_or_fail(options.platform)?;
    let (plan, contract, workspace) =
        build_with_workspace(options.targets, options.affected, Some(platform))?;
    let (toolchain_sum, toolchain_text) = toolchain_identity(platform)?;
    let tree = DiskTree::open(Path::new(".")).map_err(|error| {
        crate::print::stderr(&format!(
            "error: the files of the repository cannot be listed: {}\n",
            error.message
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let inherited: Environment = std::env::vars_os().collect();
    let system = System::host();
    let setup = Setup::new(
        platform,
        &contract,
        &workspace,
        &tree,
        toolchain_sum,
        &inherited,
        system,
    );
    let mut allowlist: Vec<String> = inherited
        .iter()
        .filter_map(|(name, _)| name.to_str())
        .filter(|name| is_kept(name, system) && !name.eq_ignore_ascii_case("PATH"))
        .map(str::to_owned)
        .collect();
    allowlist.sort();
    allowlist.dedup();

    let mut keys: HashMap<String, Option<Sum>> = HashMap::new();
    let mut tasks = Vec::new();
    for task in &plan.tasks {
        let gathered = setup.gather(task, &keys);
        let report = task_report(&task.id, &gathered, &allowlist);
        keys.insert(
            task.id.clone(),
            report.key.as_deref().and_then(Sum::from_hex),
        );
        tasks.push(report);
    }
    let report = Report {
        schema: codebase_cache::key::report::SCHEMA.to_owned(),
        key_schema: codebase_cache::key::SCHEMA,
        platform: platform.id().to_owned(),
        targets: plan.targets.clone(),
        toolchain: toolchain_text,
        tasks,
        builtins: plan
            .builtins
            .iter()
            .map(|builtin| BuiltinReport {
                id: builtin.id.clone(),
                reason: "a built-in step is never cached".to_owned(),
            })
            .collect(),
    };
    match options.format {
        Format::Text => crate::print::stdout(&report.to_text()),
        Format::Json => crate::print::stdout(&report.to_json()),
    }
    Ok(())
}

fn left_out() -> Vec<LeftOut> {
    let entries = [
        (
            "values of pass",
            "only the names of `pass` are in the key; a value never is",
        ),
        (
            "allowlist of the strict environment",
            "the variables the strict environment keeps (TERM, HOME and the like) are not in the key",
        ),
        ("timeout", "it does not change what the task produces"),
        ("retries", "it does not change what the task produces"),
        ("resources", "they do not change what the task produces"),
        ("reports", "they are read after the task, not before"),
        (
            "absolute path of the repository",
            "a key is the same in every clone, in any directory",
        ),
        ("user", "a key is the same for every user"),
        (
            "time",
            "a key does not change with the date or a file's mtime",
        ),
        (
            "files its needs generate",
            "the key is computed when the task is ready; explain hash reads the files present now, before any task ran",
        ),
    ];
    entries
        .into_iter()
        .map(|(what, why)| LeftOut {
            what: what.to_owned(),
            why: why.to_owned(),
        })
        .collect()
}

fn digest(named: &[Named]) -> Vec<DigestReport> {
    named
        .iter()
        .map(|n| DigestReport {
            name: n.name.clone(),
            digest: n.digest.hex(),
        })
        .collect()
}

fn task_report(id: &str, gathered: &Gathered, allowlist: &[String]) -> TaskReport {
    let mut report = TaskReport {
        id: id.to_owned(),
        key: None,
        no_key: gathered.no_key.clone(),
        components: Vec::new(),
        inputs: Vec::new(),
        symlinks: Vec::new(),
        needs: Vec::new(),
        dependency_projects: Vec::new(),
        manifests: Vec::new(),
        lockfiles: Vec::new(),
        global: Vec::new(),
        outputs: Vec::new(),
        env: EnvReport {
            hashed: Vec::new(),
            passed: Vec::new(),
            files: Vec::new(),
            allowlist_set: Vec::new(),
        },
        left_out: left_out(),
        warnings: gathered.warnings.clone(),
    };
    let Some(c) = &gathered.components else {
        return report;
    };
    report.key = Some(key(c).hex());
    report.components = parts(c)
        .into_iter()
        .map(|part| ComponentReport {
            name: part.name.to_owned(),
            summary: summary(part.name, part.count, c),
            digest: Sum::of(&part.bytes).hex(),
        })
        .collect();
    let mut inputs: Vec<_> = c.inputs.iter().collect();
    inputs.sort();
    report.inputs = inputs
        .into_iter()
        .map(|file| FileReport {
            path: file.path.clone(),
            executable: file.executable,
            digest: file.digest.hex(),
        })
        .collect();
    let mut links: Vec<_> = c.input_symlinks.iter().collect();
    links.sort();
    report.symlinks = links
        .into_iter()
        .map(|link| LinkReport {
            path: link.path.clone(),
            target: link.target.clone(),
        })
        .collect();
    report.needs = sorted(&c.dep_keys);
    report.dependency_projects = sorted(&c.dep_projects);
    report.manifests = sorted(&c.manifests);
    report.lockfiles = sorted(&c.lockfiles);
    report.global = sorted(&c.global);
    let mut outputs = c.outputs_decl.clone();
    outputs.sort();
    report.outputs = outputs;
    let mut hashed: Vec<_> = c.env_hashed.iter().collect();
    hashed.sort();
    report.env = EnvReport {
        hashed: hashed
            .into_iter()
            .map(|var| HashedReport {
                name: var.name.clone(),
                set: var.value.is_some(),
                digest: var.value.map(|value| value.hex()),
            })
            .collect(),
        passed: {
            let mut names = c.env_pass_names.clone();
            names.sort();
            names
        },
        files: digest(&c.env_files),
        allowlist_set: allowlist.to_vec(),
    };
    report
}

fn sorted(named: &[Named]) -> Vec<DigestReport> {
    let mut named = named.to_vec();
    named.sort();
    digest(&named)
}

/// A short account of a component for the text form.
fn summary(name: &str, count: Option<usize>, c: &Components) -> String {
    if let Some(count) = count {
        return if count == 1 {
            "1 entry".to_owned()
        } else {
            format!("{count} entries")
        };
    }
    match name {
        "platform" => c.platform.clone(),
        "task" => {
            if c.matrix.is_empty() {
                format!("{}#{}", c.project, c.task)
            } else {
                format!("{}#{} ({} axes)", c.project, c.task, c.matrix.len())
            }
        }
        "command" => match &c.command {
            Command::Run { segments } => format!("run, {} process(es)", segments.len()),
            Command::Script { shell, .. } => format!("script, {shell}"),
        },
        "cwd" => c.cwd.clone(),
        "toolchain" => "codebase-identity/1".to_owned(),
        "options" => format!(
            "network {}, {} protected",
            c.options.network.as_deref().unwrap_or("unset"),
            c.options.protected.len()
        ),
        "engine" => c.engine.as_ref().map_or_else(String::new, |engine| {
            let head = format!(
                "{} by {} ({})",
                engine.capability, engine.engine, engine.mode
            );
            match &engine.config {
                Some(config) => format!("{head}, config sha256:{}", config.hex()),
                None => head,
            }
        }),
        _ => String::new(),
    }
}
