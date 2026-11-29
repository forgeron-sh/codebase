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

/// The contract with the rules of its layers, and no `extends` left to resolve.
pub(crate) fn resolve(contract: Contract) -> Result<Contract, Vec<Diagnostic>> {
    resolve_with_fragments(contract).map(|(contract, _)| contract)
}

/// [`resolve`], and the fragments of the layers in the order they were merged, for the
/// provenance of what they set.
pub(crate) fn resolve_with_fragments(
    contract: Contract,
) -> Result<(Contract, Vec<Fragment>), Vec<Diagnostic>> {
    if contract.extends.is_empty() {
        return Ok((contract, Vec::new()));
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
    let mut merged = Contract {
        schema: contract.schema,
        ..Contract::default()
    };
    let mut merged_fragments = Vec::new();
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
            let fragment = parse(&text).map_err(|diagnostics| {
                let first = diagnostics
                    .first()
                    .map_or_else(String::new, |d| d.what.clone());
                problem(
                    format!("`{path}` of the layer `{source}` is not a contract fragment: {first}"),
                    "fix the rule of the layer",
                )
            })?;
            merged = merge(&merged, &fragment)?;
            merged_fragments.push(Fragment {
                layer: source.clone(),
                path: path.to_owned(),
                text,
            });
        }
    }
    let mut own = contract;
    own.extends.clear();
    Ok((merge(&merged, &own)?, merged_fragments))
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
