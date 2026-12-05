//! `extends` of `codebase.toml` (design/02 sections 3.1 and 6) and `codebase lock`.
//!
//! A layer carries rules as contract fragments in `rules/<rule>/rule.toml`. `check` resolves
//! each source of `extends`, refuses a layer whose content is not the one `codebase.lock`
//! pinned (DEC-0015), merges the fragments in the order of `extends`, and puts the repository's
//! own contract on top: the merge semantics of design/02 section 6, in `codebase-contract`.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::ExitCode;

use codebase_contract::{Contract, Diagnostic, merge, parse};
use codebase_model::CONTRACT_FILE;
use codebase_plan::{Source, workflow_errors};
use codebase_template::{LayerSource, Lock, LockedLayer, codes, write_atomic};

use crate::layers::{Failure, Resolved, Resolver};
use crate::workspace::{EXIT_CONTRACT, fail};

pub(crate) const LOCK_FILE: &str = "codebase.lock";
const WHY: &str =
    "codebase.lock pins every layer that `extends` names by the hash of its content (DEC-0015)";

fn problem(what: impl Into<String>, fix: impl Into<String>) -> Vec<Diagnostic> {
    vec![Diagnostic::new(codes::LOCK, what, WHY, fix, None)]
}

fn describe(failure: &Failure) -> String {
    match failure {
        Failure::Template(error) | Failure::Invalid(error) => error.diagnostic.what.clone(),
        Failure::Git(error) => error.message.clone(),
        Failure::Message(text) => text.clone(),
    }
}

/// The layers `extends` names, resolved, each with the source as the contract wrote it.
fn resolve_all(contract: &Contract) -> Result<Vec<(String, Resolved)>, Vec<Diagnostic>> {
    let cwd = std::env::current_dir().map_err(|error| {
        problem(
            format!("cannot find the current directory: {error}"),
            "run the command at the root of the repository",
        )
    })?;
    let mut resolver = Resolver::new(cwd);
    let mut out = Vec::new();
    for text in &contract.extends {
        let source = LayerSource::parse(text).map_err(|error| {
            problem(
                format!("`{text}` is not a layer source: {}", error.diagnostic.what),
                "use `gh:<owner>/<repo>[//<subdir>]@<ref>`, `git:<url>[//<subdir>]@<ref>` or `path:<dir>`",
            )
        })?;
        let resolved = resolver.resolve(&source).map_err(|failure| {
            problem(
                format!("cannot resolve the layer `{text}`: {}", describe(&failure)),
                "check the source in `extends`",
            )
        })?;
        out.push((text.clone(), resolved));
    }
    Ok(out)
}

/// A contract fragment of a layer, as it was merged.
pub(crate) struct Fragment {
    /// The layer, as `extends` names it.
    pub(crate) layer: String,
    /// The path of the fragment inside the layer.
    pub(crate) path: String,
    pub(crate) text: String,
}

/// A capability or engine file of a layer (`capabilities/<name>.toml`, `engines/<name>.toml`).
pub(crate) struct LayerFile {
    /// The layer, as `extends` names it.
    pub(crate) layer: String,
    /// The path of the file inside its layer.
    pub(crate) path: String,
    pub(crate) text: String,
}

/// Everything a command that reads the capabilities needs of the contract.
pub(crate) struct Loaded {
    /// The contract of `codebase.toml` with the rules of its layers merged in.
    pub(crate) contract: Contract,
    /// The contract of `codebase.toml` alone, which the repository level of a resolution reads.
    pub(crate) own: Contract,
    pub(crate) fragments: Vec<Fragment>,
    /// The capabilities and the engines the layers define.
    pub(crate) model: codebase_contract::CapabilityModel,
    /// The engine files as the merge left them, by engine name (MIS-0098).
    pub(crate) engine_sources: BTreeMap<String, crate::engine_tasks::EngineSource>,
}

/// The contract of `codebase.toml` (`contract`, read from `text`) with the rules of its layers,
/// and the fragments of the layers in the order they were merged, as a command loads it: a
/// layer that cannot be resolved, and a workflow problem of the merged contract, are printed
/// and give exit 2.
///
/// Every command that loads the contract comes here after its own parse: `check`,
/// `commit-msg`, `plan` and `run` through `check.rs`, and `tool add`, `tool outdated`,
/// `setup` (and its alias `install`), `exec`, `doctor` and the tools step of `run` through
/// `tool_common.rs` (MIS-0036), so none of them accepts a merged contract another refuses.
pub(crate) fn load(contract: Contract, text: &str) -> Result<(Contract, Vec<Fragment>), ExitCode> {
    load_full(contract, text).map(|loaded| (loaded.contract, loaded.fragments))
}

/// [`load`], with what `codebase capabilities` also needs: the contract alone, the capability
/// and engine files of the layers and the model they make. The capabilities the merged contract
/// names are checked here, with the workflows: a name no layer defines is a contract error of
/// every command (MIS-0093).
pub(crate) fn load_full(contract: Contract, text: &str) -> Result<Loaded, ExitCode> {
    let own = contract.clone();
    let (contract, fragments, files) = resolve_with_fragments(contract)
        .map_err(|diagnostics| fail(CONTRACT_FILE, text, &diagnostics, EXIT_CONTRACT))?;
    merged_workflows(&contract, text, &fragments)?;
    let model = crate::capabilities::check_merged(&contract, text, &files)?;
    let engine_sources = crate::engine_tasks::engine_sources(&files);
    Ok(Loaded {
        contract,
        own,
        fragments,
        model,
        engine_sources,
    })
}

/// The workflow problems (CBK-0539) of the merged contract, which each text alone may not show:
/// a workflow of a layer named like a task of the repository, or the reverse. They are found by
/// the function `codebase plan` uses, reported as it reports them (the text and line of the
/// workflow or step), and are contract errors: exit 2 (DEC-0039).
fn merged_workflows(
    contract: &Contract,
    text: &str,
    fragments: &[Fragment],
) -> Result<(), ExitCode> {
    let mut sources: Vec<Source<'_>> = fragments
        .iter()
        .map(|fragment| Source {
            layer: Some(fragment.layer.as_str()),
            file: fragment.path.as_str(),
            text: fragment.text.as_str(),
        })
        .collect();
    sources.push(Source {
        layer: None,
        file: CONTRACT_FILE,
        text,
    });
    let errors = workflow_errors(contract, &sources);
    if errors.is_empty() {
        return Ok(());
    }
    for error in &errors {
        crate::print::stderr(&error.render());
    }
    if errors.len() > 1 {
        crate::print::stderr(&format!("error: {} problems\n", errors.len()));
    }
    Err(ExitCode::from(EXIT_CONTRACT))
}

/// The contract with the rules of its layers, and the fragments of the layers in the order
/// they were merged, for the provenance of what they set.
fn resolve_with_fragments(
    contract: Contract,
) -> Result<(Contract, Vec<Fragment>, Vec<LayerFile>), Vec<Diagnostic>> {
    if contract.extends.is_empty() {
        return Ok((contract, Vec::new(), Vec::new()));
    }
    let layers = resolve_all(&contract)?;
    let lock = match fs::read_to_string(LOCK_FILE) {
        Ok(text) => Lock::parse(&text).map_err(|error| {
            problem(
                format!("`{LOCK_FILE}` is not valid: {}", error.diagnostic.what),
                "fix or remove the file by hand, then run `codebase lock`",
            )
        })?,
        Err(_) => {
            return Err(problem(
                format!("`{LOCK_FILE}` is missing, and `extends` names layers"),
                "run `codebase lock` to pin the layers, and commit the file",
            ));
        }
    };
    let mut merged_fragments = Vec::new();
    let mut layer_files = Vec::new();
    for (source, resolved) in &layers {
        let pinned = lock.layers.iter().find(|layer| &layer.source == source);
        match pinned {
            None => {
                return Err(problem(
                    format!("the layer `{source}` is not in `{LOCK_FILE}`"),
                    "run `codebase lock` to pin it, and commit the file",
                ));
            }
            Some(pinned) if pinned.tree != resolved.pin.tree => {
                return Err(problem(
                    format!(
                        "the layer `{source}` is not what `{LOCK_FILE}` pinned (locked {}, found {})",
                        pinned.tree, resolved.pin.tree
                    ),
                    "if the change is expected, run `codebase lock` and commit the file; otherwise restore the layer",
                ));
            }
            Some(_) => {}
        }
        let layer = &resolved.layer;
        let fragments: Vec<&str> = layer
            .paths()
            .filter(|path| {
                path.strip_prefix("rules/").is_some_and(|rest| {
                    rest.ends_with("/rule.toml") && rest.matches('/').count() == 1
                })
            })
            .collect();
        for path in fragments {
            let text = layer
                .file(path)
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .unwrap_or_default();
            merged_fragments.push(Fragment {
                layer: source.clone(),
                path: path.to_owned(),
                text,
            });
        }
        for path in layer.paths().filter(|path| is_capability_file(path)) {
            layer_files.push(LayerFile {
                layer: source.clone(),
                path: path.to_owned(),
                text: layer
                    .file(path)
                    .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                    .unwrap_or_default(),
            });
        }
    }
    Ok((
        merge_fragments(contract, &merged_fragments)?,
        merged_fragments,
        layer_files,
    ))
}

/// `capabilities/<name>.toml` and `engines/<name>.toml`, at the top of a layer.
fn is_capability_file(path: &str) -> bool {
    ["capabilities/", "engines/"].iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.ends_with(".toml") && !rest.contains('/'))
    })
}

/// The fragments of the layers, in order, merged, then the repository's own contract `own` on
/// top (design/02 section 6). Also used for the contract at the merge base of `--affected`,
/// whose layers are those of `HEAD` when `extends` and their pins are the same (MIS-0039).
pub(crate) fn merge_fragments(
    own: Contract,
    fragments: &[Fragment],
) -> Result<Contract, Vec<Diagnostic>> {
    let mut merged = Contract {
        schema: own.schema,
        ..Contract::default()
    };
    for fragment in fragments {
        let parsed = parse(&fragment.text).map_err(|diagnostics| {
            let first = diagnostics
                .first()
                .map_or_else(String::new, |d| d.what.clone());
            problem(
                format!(
                    "`{}` of the layer `{}` is not a contract fragment: {first}",
                    fragment.path, fragment.layer
                ),
                "fix the rule of the layer",
            )
        })?;
        merged = merge(&merged, &parsed)?;
    }
    let mut own = own;
    own.extends.clear();
    merge(&merged, &own)
}

/// `codebase lock`: pins the layers of `extends` in `codebase.lock`.
pub(crate) fn lock() -> ExitCode {
    let text = match fs::read_to_string(Path::new(CONTRACT_FILE)) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: cannot read `{CONTRACT_FILE}`: {error}");
            return ExitCode::from(EXIT_CONTRACT);
        }
    };
    let contract = match parse(&text) {
        Ok(contract) => contract,
        Err(diagnostics) => return fail(CONTRACT_FILE, &text, &diagnostics, EXIT_CONTRACT),
    };
    let layers = match resolve_all(&contract) {
        Ok(layers) => layers,
        Err(diagnostics) => return fail(CONTRACT_FILE, &text, &diagnostics, EXIT_CONTRACT),
    };
    let locked = layers
        .iter()
        .map(|(source, resolved)| LockedLayer {
            name: resolved.layer.name().to_owned(),
            version: resolved.layer.version().to_owned(),
            source: source.clone(),
            tag: resolved.pin.tag.clone(),
            commit: resolved.pin.commit.clone(),
            tree: resolved.pin.tree.clone(),
        })
        .collect();
    // The tools and the files of a lock that is already there are not the business of
    // `extends`; a lock that cannot be read is left as it is rather than rewritten without
    // them (NB-0019, NB-0034).
    let (tools, files) = match fs::read(LOCK_FILE) {
        Err(error) if error.kind() == ErrorKind::NotFound => (Vec::new(), BTreeMap::new()),
        Err(error) => {
            return unreadable_lock(
                "",
                Diagnostic::new(
                    codes::LOCK,
                    format!("cannot read `{LOCK_FILE}`: {error}"),
                    "",
                    "",
                    None,
                ),
            );
        }
        Ok(bytes) => {
            let parsed = String::from_utf8(bytes)
                .map_err(|error| {
                    (
                        String::new(),
                        Diagnostic::new(
                            codes::LOCK,
                            format!("`{LOCK_FILE}` is not UTF-8 text: {error}"),
                            "",
                            "",
                            None,
                        ),
                    )
                })
                .and_then(|text| match Lock::parse(&text) {
                    Ok(lock) => Ok(lock),
                    Err(error) => Err((text, *error.diagnostic)),
                });
            match parsed {
                Ok(lock) => (lock.tools, lock.files),
                Err((text, diagnostic)) => return unreadable_lock(&text, diagnostic),
            }
        }
    };
    let lock = Lock {
        layers: locked,
        tools,
        files,
    };
    if let Err(error) = write_atomic(Path::new(LOCK_FILE), lock.to_toml().as_bytes()) {
        eprintln!("error: cannot write `{LOCK_FILE}`: {error}; it is as it was");
        return ExitCode::from(4);
    }
    println!("Pinned {} layer(s) in {LOCK_FILE}", layers.len());
    ExitCode::SUCCESS
}

/// Refuses a lock that exists and cannot be read: `diagnostic` says why, at its line of
/// `text`, and the command writes nothing.
fn unreadable_lock(text: &str, diagnostic: Diagnostic) -> ExitCode {
    let refused = Diagnostic {
        why: "`codebase lock` rewrites the layers and keeps the `[[tool]]` and `[files.*]` entries of the lock: rewriting a lock it cannot read would lose them".to_owned(),
        fix: "fix or remove the file by hand, then run `codebase lock` again; nothing was written"
            .to_owned(),
        ..diagnostic
    };
    fail(LOCK_FILE, text, &[refused], EXIT_CONTRACT)
}
