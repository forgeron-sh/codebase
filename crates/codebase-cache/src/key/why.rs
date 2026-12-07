//! Why a key differs from another (MIS-0056): the first component, in the order of the
//! preimage, that is not the same, said in one sentence.
//!
//! Only what the preimage holds is said: a path, a name, a symbolic link's target, and the first
//! four digits of two digests. A value of a `hashed` variable is not in the preimage (only its
//! SHA-256 is), so it cannot be said here (DEC-0062 4).

use std::collections::BTreeMap;

use super::{Command, Components, EngineKey, EnvHashed, InputFile, Link, Named, Sum};

/// What `--summarize` says of a task that has no earlier record to compare with.
pub const NO_EARLIER: &str = "no earlier record";

/// Four hexadecimal digits of a digest and an ellipsis.
fn short(sum: &Sum) -> String {
    let hex = sum.hex();
    format!("{}…", hex.get(..4).unwrap_or(&hex))
}

fn changed(old: &Sum, new: &Sum) -> String {
    format!("({} → {})", short(old), short(new))
}

/// The first of two lists of named digests, merged by name, where the two differ.
fn named_difference(label: &str, verb: &str, old: &[Named], new: &[Named]) -> Option<String> {
    let old: BTreeMap<&str, &Sum> = old.iter().map(|n| (n.name.as_str(), &n.digest)).collect();
    let new: BTreeMap<&str, &Sum> = new.iter().map(|n| (n.name.as_str(), &n.digest)).collect();
    let mut names: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .find_map(|name| match (old.get(name), new.get(name)) {
            (Some(before), Some(after)) if before != after => {
                Some(format!("{label} {name} {verb} {}", changed(before, after)))
            }
            (None, Some(_)) => Some(format!("{label} {name} was added")),
            (Some(_), None) => Some(format!("{label} {name} was removed")),
            (Some(_) | None, Some(_) | None) => None,
        })
}

/// The first of two sorted lists of words where the two differ: the first word that is in one
/// and not in the other.
fn word_difference(label: &str, old: &[String], new: &[String]) -> Option<String> {
    let mut words: Vec<&String> = old.iter().chain(new.iter()).collect();
    words.sort_unstable();
    words.dedup();
    words
        .into_iter()
        .find_map(|word| match (old.contains(word), new.contains(word)) {
            (false, true) => Some(format!("{label} {word} was added")),
            (true, false) => Some(format!("{label} {word} was removed")),
            (true, true) | (false, false) => None,
        })
}

fn bit(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn inputs(old: &[InputFile], new: &[InputFile]) -> Option<String> {
    let old: BTreeMap<&str, &InputFile> = old.iter().map(|f| (f.path.as_str(), f)).collect();
    let new: BTreeMap<&str, &InputFile> = new.iter().map(|f| (f.path.as_str(), f)).collect();
    let mut paths: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    paths.sort_unstable();
    paths.dedup();
    paths
        .into_iter()
        .find_map(|path| match (old.get(path), new.get(path)) {
            (Some(before), Some(after)) if before.digest != after.digest => Some(format!(
                "input {path} changed {}",
                changed(&before.digest, &after.digest)
            )),
            (Some(before), Some(after)) if before.executable != after.executable => Some(format!(
                "input {path} executable bit changed ({} → {})",
                bit(before.executable),
                bit(after.executable)
            )),
            (None, Some(_)) => Some(format!("input {path} was added")),
            (Some(_), None) => Some(format!("input {path} was removed")),
            (Some(_) | None, Some(_) | None) => None,
        })
}

fn symlinks(old: &[Link], new: &[Link]) -> Option<String> {
    let old: BTreeMap<&str, &str> = old
        .iter()
        .map(|l| (l.path.as_str(), l.target.as_str()))
        .collect();
    let new: BTreeMap<&str, &str> = new
        .iter()
        .map(|l| (l.path.as_str(), l.target.as_str()))
        .collect();
    let mut paths: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    paths.sort_unstable();
    paths.dedup();
    paths
        .into_iter()
        .find_map(|path| match (old.get(path), new.get(path)) {
            (Some(before), Some(after)) if before != after => Some(format!(
                "symlink {path} target changed ({before} → {after})"
            )),
            (None, Some(_)) => Some(format!("symlink {path} was added")),
            (Some(_), None) => Some(format!("symlink {path} was removed")),
            (Some(_) | None, Some(_) | None) => None,
        })
}

fn hashed(old: &[EnvHashed], new: &[EnvHashed]) -> Option<String> {
    let old: BTreeMap<&str, &Option<Sum>> =
        old.iter().map(|v| (v.name.as_str(), &v.value)).collect();
    let new: BTreeMap<&str, &Option<Sum>> =
        new.iter().map(|v| (v.name.as_str(), &v.value)).collect();
    let mut names: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .find_map(|name| match (old.get(name), new.get(name)) {
            (Some(before), Some(after)) if before != after => Some(match (before, after) {
                (Some(before), Some(after)) => {
                    format!("hashed variable {name} changed {}", changed(before, after))
                }
                (None, Some(after)) => {
                    format!("hashed variable {name} is now set ({})", short(after))
                }
                (Some(_) | None, None) => format!("hashed variable {name} is now unset"),
            }),
            (None, Some(_)) => Some(format!("hashed variable {name} was added to the contract")),
            (Some(_), None) => Some(format!(
                "hashed variable {name} was removed from the contract"
            )),
            (Some(_) | None, Some(_) | None) => None,
        })
}

fn env_files(old: &[Named], new: &[Named]) -> Option<String> {
    if let Some(sentence) = named_difference("environment file", "changed", old, new) {
        return Some(sentence);
    }
    // The same files with the same bytes, applied in another order: the last one that sets a
    // variable wins, so the order is part of the meaning.
    (old != new).then(|| "the environment files are applied in another order".to_owned())
}

fn matrix(old: &[(String, String)], new: &[(String, String)]) -> Option<String> {
    let old: BTreeMap<&str, &str> = old.iter().map(|(a, v)| (a.as_str(), v.as_str())).collect();
    let new: BTreeMap<&str, &str> = new.iter().map(|(a, v)| (a.as_str(), v.as_str())).collect();
    let mut axes: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    axes.sort_unstable();
    axes.dedup();
    axes.into_iter()
        .find_map(|axis| match (old.get(axis), new.get(axis)) {
            (Some(before), Some(after)) if before != after => {
                Some(format!("matrix value {axis} changed ({before} → {after})"))
            }
            (None, Some(_)) => Some(format!("matrix axis {axis} was added")),
            (Some(_), None) => Some(format!("matrix axis {axis} was removed")),
            (Some(_) | None, Some(_) | None) => None,
        })
}

fn same_command(old: &Command, new: &Command) -> bool {
    old == new
}

fn engine(old: Option<&EngineKey>, new: Option<&EngineKey>) -> Option<String> {
    match (old, new) {
        (None, None) => None,
        (Some(old), Some(new)) if old == new => None,
        (Some(old), Some(new)) => Some(if old.engine != new.engine {
            format!(
                "engine of {} changed ({} → {})",
                new.capability, old.engine, new.engine
            )
        } else if old.file != new.file {
            format!(
                "engine file of {} changed {}",
                new.engine,
                changed(&old.file, &new.file)
            )
        } else if old.settings != new.settings {
            format!(
                "settings of {} changed {}",
                new.capability,
                changed(&old.settings, &new.settings)
            )
        } else if old.config != new.config {
            format!(
                "rendered config of {} changed {}",
                new.capability,
                match (&old.config, &new.config) {
                    (Some(old), Some(new)) => changed(old, new),
                    (Some(_), None) => "(no longer rendered)".to_owned(),
                    (None, Some(_)) => "(now rendered)".to_owned(),
                    (None, None) => String::new(),
                }
            )
        } else {
            format!(
                "engine mode of {} changed ({} → {})",
                new.capability, old.mode, new.mode
            )
        }),
        (None, Some(new)) => Some(format!(
            "{} is now run by the engine {}",
            new.capability, new.engine
        )),
        (Some(old), None) => Some(format!(
            "{} is no longer run by the engine {}",
            old.capability, old.engine
        )),
    }
}

/// The first component of `new`, in the order of the preimage, that differs from `old`, as one
/// sentence, or `None` when the two are the same set of components.
#[must_use]
pub fn first_difference(old: &Components, new: &Components) -> Option<String> {
    let (old, new) = (old.normalised(), new.normalised());
    if old.platform != new.platform {
        return Some(format!(
            "platform changed ({} → {})",
            old.platform, new.platform
        ));
    }
    if old.project != new.project || old.task != new.task {
        return Some(format!(
            "task changed ({}#{} → {}#{})",
            old.project, old.task, new.project, new.task
        ));
    }
    if let Some(sentence) = matrix(&old.matrix, &new.matrix) {
        return Some(sentence);
    }
    if !same_command(&old.command, &new.command) {
        return Some("command changed".to_owned());
    }
    if old.cwd != new.cwd {
        return Some(format!(
            "working directory changed ({} → {})",
            old.cwd, new.cwd
        ));
    }
    if old.toolchain != new.toolchain {
        return Some(format!(
            "toolchain changed {}",
            changed(&old.toolchain, &new.toolchain)
        ));
    }
    hashed(&old.env_hashed, &new.env_hashed)
        .or_else(|| word_difference("pass name", &old.env_pass_names, &new.env_pass_names))
        .or_else(|| env_files(&old.env_files, &new.env_files))
        .or_else(|| inputs(&old.inputs, &new.inputs))
        .or_else(|| symlinks(&old.input_symlinks, &new.input_symlinks))
        .or_else(|| {
            named_difference(
                "needed task",
                "changed its key",
                &old.dep_keys,
                &new.dep_keys,
            )
        })
        .or_else(|| {
            named_difference(
                "dependency project",
                "changed",
                &old.dep_projects,
                &new.dep_projects,
            )
        })
        .or_else(|| named_difference("manifest", "changed", &old.manifests, &new.manifests))
        .or_else(|| named_difference("lockfile", "changed", &old.lockfiles, &new.lockfiles))
        .or_else(|| named_difference("global file", "changed", &old.global, &new.global))
        .or_else(|| word_difference("output glob", &old.outputs_decl, &new.outputs_decl))
        .or_else(|| engine(old.engine.as_ref(), new.engine.as_ref()))
        .or_else(|| {
            if old.options.network != new.options.network {
                let say = |network: &Option<String>| {
                    network.clone().unwrap_or_else(|| "not stated".to_owned())
                };
                Some(format!(
                    "network changed ({} → {})",
                    say(&old.options.network),
                    say(&new.options.network)
                ))
            } else if old.options.protected != new.options.protected {
                Some("protected paths changed".to_owned())
            } else {
                None
            }
        })
}
