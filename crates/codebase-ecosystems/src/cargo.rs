//! The Cargo reader: `Cargo.toml`, `[workspace] members` and `exclude`, and the edges
//! between the packages of the repository, which are the dependencies that name a `path`
//! (directly or through `[workspace.dependencies]` and `workspace = true`), in
//! `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]` and their
//! `[target.<cfg>.*]` forms. A dependency without a path comes from a registry or git and
//! is not an edge; `package = "real-name"` renames do not matter because a path names a
//! directory. No `cargo metadata`, no network.

use std::collections::BTreeMap;

use codebase_model::contract::{Diagnostic, Location};
use codebase_model::{
    Discovered, FileSource, NativeWorkspace, Package, PackageEdge, Scope, dir_of, glob_matches,
    join, line_at,
};
use toml::Spanned;
use toml::de::{DeString, DeTable, DeValue};

use crate::{Ecosystem, manifest_error};

pub(crate) struct Cargo;

/// The dependency tables of a manifest and what each one means. The underscore spellings
/// are accepted by Cargo too.
const TABLES: [(&str, Scope); 5] = [
    ("dependencies", Scope::Runtime),
    ("dev-dependencies", Scope::Dev),
    ("dev_dependencies", Scope::Dev),
    ("build-dependencies", Scope::Build),
    ("build_dependencies", Scope::Build),
];

/// A dependency as written in a manifest.
struct RawDep {
    key: String,
    scope: Scope,
    line: u32,
    /// `workspace = true`: the entry is inherited from `[workspace.dependencies]`.
    inherited: bool,
    path: Option<String>,
    version: Option<String>,
}

/// An entry of `[workspace.dependencies]`.
struct Shared {
    path: Option<String>,
    version: Option<String>,
}

struct WorkspaceDef {
    members: Vec<String>,
    exclude: Vec<String>,
    dependencies: BTreeMap<String, Shared>,
}

struct Parsed {
    path: String,
    dir: String,
    name: Option<String>,
    workspace: Option<WorkspaceDef>,
    deps: Vec<RawDep>,
}

type Entry<'a, 'i> = (&'a Spanned<DeString<'i>>, &'a Spanned<DeValue<'i>>);

fn entry<'a, 'i>(table: &'a DeTable<'i>, name: &str) -> Option<Entry<'a, 'i>> {
    table.iter().find(|(k, _)| k.get_ref().as_ref() == name)
}

fn text_of(table: &DeTable<'_>, name: &str) -> Option<String> {
    Some(entry(table, name)?.1.get_ref().as_str()?.to_owned())
}

fn strings(table: &DeTable<'_>, name: &str) -> Vec<String> {
    entry(table, name)
        .and_then(|(_, v)| v.get_ref().as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.get_ref().as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn raw_deps(table: &DeTable<'_>, scope: Scope, text: &str, out: &mut Vec<RawDep>) {
    for (key, value) in table {
        let Some(dep) = value.get_ref().as_table() else {
            continue;
        };
        out.push(RawDep {
            key: key.get_ref().to_string(),
            scope,
            line: line_at(text, key.span().start),
            inherited: entry(dep, "workspace")
                .and_then(|(_, v)| v.get_ref().as_bool())
                .unwrap_or(false),
            path: text_of(dep, "path"),
            version: text_of(dep, "version"),
        });
    }
}

fn parse_manifest(path: &str, text: &str) -> Result<Parsed, Vec<Diagnostic>> {
    let document = DeTable::parse(text).map_err(|error| {
        let location = error.span().map(|span| Location::of_span(text, &span));
        let message = error
            .message()
            .lines()
            .next()
            .unwrap_or("syntax error")
            .to_owned();
        vec![manifest_error(path, &message, location)]
    })?;
    let root = document.get_ref();
    let name = entry(root, "package")
        .and_then(|(_, v)| v.get_ref().as_table())
        .and_then(|package| text_of(package, "name"));
    let mut deps = Vec::new();
    for (table, scope) in TABLES {
        if let Some((_, value)) = entry(root, table)
            && let Some(table) = value.get_ref().as_table()
        {
            raw_deps(table, scope, text, &mut deps);
        }
    }
    if let Some((_, targets)) = entry(root, "target")
        && let Some(targets) = targets.get_ref().as_table()
    {
        for (_, target) in targets {
            let Some(target) = target.get_ref().as_table() else {
                continue;
            };
            for (table, scope) in TABLES {
                if let Some((_, value)) = entry(target, table)
                    && let Some(table) = value.get_ref().as_table()
                {
                    raw_deps(table, scope, text, &mut deps);
                }
            }
        }
    }
    let workspace = entry(root, "workspace")
        .and_then(|(_, v)| v.get_ref().as_table())
        .map(|ws| {
            let mut dependencies = BTreeMap::new();
            if let Some((_, shared)) = entry(ws, "dependencies")
                && let Some(shared) = shared.get_ref().as_table()
            {
                for (key, value) in shared {
                    let shared = match value.get_ref().as_table() {
                        Some(table) => Shared {
                            path: text_of(table, "path"),
                            version: text_of(table, "version"),
                        },
                        None => Shared {
                            path: None,
                            version: value.get_ref().as_str().map(str::to_owned),
                        },
                    };
                    dependencies.insert(key.get_ref().to_string(), shared);
                }
            }
            WorkspaceDef {
                members: strings(ws, "members"),
                exclude: strings(ws, "exclude"),
                dependencies,
            }
        });
    Ok(Parsed {
        path: path.to_owned(),
        dir: dir_of(path).to_owned(),
        name,
        workspace,
        deps,
    })
}

impl Ecosystem for Cargo {
    fn name(&self) -> &'static str {
        "cargo"
    }

    fn read(
        &self,
        files: &[String],
        source: &dyn FileSource,
    ) -> Result<Discovered, Vec<Diagnostic>> {
        let mut errors = Vec::new();
        let mut manifests = Vec::new();
        for path in files
            .iter()
            .filter(|p| *p == "Cargo.toml" || p.ends_with("/Cargo.toml"))
        {
            let text = match source.read(path) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(error) => {
                    errors.push(manifest_error(path, &error.message, None));
                    continue;
                }
            };
            match parse_manifest(path, &text) {
                Ok(parsed) => manifests.push(parsed),
                Err(diagnostics) => errors.extend(diagnostics),
            }
        }
        if errors.is_empty() {
            Ok(discover(&manifests))
        } else {
            Err(errors)
        }
    }
}

/// `pattern` (a member or exclude entry) as a glob from the root of the repository.
fn anchored(root: &str, pattern: &str) -> String {
    let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
    join(root, pattern).unwrap_or_else(|| pattern.to_owned())
}

/// The directories of the member packages of the workspace rooted at `root`.
fn members(root: &Parsed, def: &WorkspaceDef, manifests: &[Parsed]) -> Vec<String> {
    let included: Vec<String> = def.members.iter().map(|m| anchored(&root.dir, m)).collect();
    let excluded: Vec<String> = def.exclude.iter().map(|m| anchored(&root.dir, m)).collect();
    let mut dirs: Vec<String> = manifests
        .iter()
        .filter(|m| m.name.is_some() && m.dir != root.dir)
        .filter(|m| included.iter().any(|g| glob_matches(g, &m.dir)))
        .filter(|m| !excluded.iter().any(|g| glob_matches(g, &m.dir)))
        .map(|m| m.dir.clone())
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

fn discover(manifests: &[Parsed]) -> Discovered {
    let mut found = Discovered::default();
    let packages: BTreeMap<&str, &Parsed> = manifests
        .iter()
        .filter(|m| m.name.is_some())
        .map(|m| (m.dir.as_str(), m))
        .collect();
    // The workspace each package directory belongs to: its root and definition.
    let mut owner: BTreeMap<String, &Parsed> = BTreeMap::new();
    for root in manifests {
        let Some(def) = &root.workspace else {
            continue;
        };
        let member_dirs = members(root, def, manifests);
        for dir in member_dirs.iter().chain(std::iter::once(&root.dir)) {
            owner.entry(dir.clone()).or_insert(root);
        }
        found.workspaces.push(NativeWorkspace {
            ecosystem: "cargo".to_owned(),
            root: root.dir.clone(),
            manifest: root.path.clone(),
            members: member_dirs,
            root_is_package: root.name.is_some(),
        });
    }
    for manifest in manifests {
        if let Some(name) = &manifest.name {
            found.packages.push(Package {
                ecosystem: "cargo".to_owned(),
                name: name.clone(),
                dir: manifest.dir.clone(),
                manifest: manifest.path.clone(),
                languages: vec!["rust".to_owned()],
            });
        } else {
            continue;
        }
        for dep in &manifest.deps {
            let (path, version) = if dep.inherited {
                let Some(root) = owner.get(&manifest.dir) else {
                    continue;
                };
                let Some(shared) = root
                    .workspace
                    .as_ref()
                    .and_then(|w| w.dependencies.get(&dep.key))
                else {
                    continue;
                };
                (
                    shared.path.as_deref().and_then(|p| join(&root.dir, p)),
                    shared.version.clone(),
                )
            } else {
                (
                    dep.path.as_deref().and_then(|p| join(&manifest.dir, p)),
                    dep.version.clone(),
                )
            };
            let Some(target) = path.as_deref().and_then(|p| packages.get(p)) else {
                continue;
            };
            if target.dir == manifest.dir {
                continue;
            }
            found.edges.push(PackageEdge {
                ecosystem: "cargo".to_owned(),
                from: manifest.dir.clone(),
                to: target.dir.clone(),
                scope: dep.scope,
                version_req: version,
                manifest: manifest.path.clone(),
                line: dep.line,
            });
        }
    }
    found
}
