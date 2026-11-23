//! The npm reader: `package.json`, `workspaces` globs, and the edges between the packages
//! of the repository (`workspace:` ranges, `file:` and `link:` paths, registry ranges the
//! package of the repository satisfies). Works for npm, bun, pnpm-compatible and yarn
//! manifests alike. No lockfile, no `node_modules`, no registry.

use std::collections::{BTreeMap, BTreeSet};

use codebase_model::contract::{Diagnostic, Location};
use codebase_model::{
    Discovered, FileSource, NativeWorkspace, Package, PackageEdge, Scope, dir_of, glob_matches,
    join,
};

use crate::json::{self, Json};
use crate::{Ecosystem, manifest_error};

pub(crate) struct Npm;

const MANIFEST: &str = "package.json";

/// The dependency tables of a `package.json` and what each one means.
const TABLES: [(&str, Scope); 4] = [
    ("dependencies", Scope::Runtime),
    ("devDependencies", Scope::Dev),
    ("peerDependencies", Scope::Runtime),
    ("optionalDependencies", Scope::Runtime),
];

struct Manifest {
    path: String,
    dir: String,
    json: Json,
}

fn is_manifest(path: &str) -> bool {
    (path == MANIFEST || path.ends_with("/package.json"))
        && !path.starts_with("node_modules/")
        && !path.contains("/node_modules/")
}

impl Ecosystem for Npm {
    fn name(&self) -> &'static str {
        "npm"
    }

    fn read(
        &self,
        files: &[String],
        source: &dyn FileSource,
    ) -> Result<Discovered, Vec<Diagnostic>> {
        let mut errors = Vec::new();
        let mut manifests = Vec::new();
        for path in files.iter().filter(|p| is_manifest(p)) {
            let text = match source.read(path) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(error) => {
                    errors.push(manifest_error(path, &error.message, None));
                    continue;
                }
            };
            match json::parse(&text) {
                Ok(json) if json.as_object().is_some() => manifests.push(Manifest {
                    path: path.clone(),
                    dir: dir_of(path).to_owned(),
                    json,
                }),
                Ok(_) => errors.push(manifest_error(path, "the document is not an object", None)),
                Err(error) => errors.push(manifest_error(
                    path,
                    &format!(
                        "{} (line {}, column {})",
                        error.message, error.line, error.column
                    ),
                    Some(Location {
                        line: error.line,
                        column: error.column,
                        length: 1,
                    }),
                )),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let file_set: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        Ok(discover(&manifests, &file_set))
    }
}

fn str_member<'a>(json: &'a Json, key: &str) -> Option<&'a str> {
    json.get(key)?.value.as_str()
}

fn discover(manifests: &[Manifest], files: &BTreeSet<&str>) -> Discovered {
    let mut found = Discovered::default();
    // Package names to directories. The first path in sorted order wins a duplicate name.
    let mut by_name: BTreeMap<&str, &Manifest> = BTreeMap::new();
    let mut by_dir: BTreeMap<&str, &Manifest> = BTreeMap::new();
    for manifest in manifests {
        by_dir.insert(&manifest.dir, manifest);
        if let Some(name) = str_member(&manifest.json, "name") {
            by_name.entry(name).or_insert(manifest);
        }
    }
    for manifest in manifests {
        found.packages.push(Package {
            ecosystem: "npm".to_owned(),
            name: str_member(&manifest.json, "name").unwrap_or("").to_owned(),
            dir: manifest.dir.clone(),
            manifest: manifest.path.clone(),
            languages: vec![language(manifest, files).to_owned()],
        });
        if let Some(patterns) = workspace_patterns(&manifest.json) {
            found.workspaces.push(NativeWorkspace {
                ecosystem: "npm".to_owned(),
                root: manifest.dir.clone(),
                manifest: manifest.path.clone(),
                members: members(manifest, &patterns, manifests),
                root_is_package: false,
            });
        }
        for (table, scope) in TABLES {
            let Some(entries) = manifest.json.get(table).and_then(|m| m.value.as_object()) else {
                continue;
            };
            for entry in entries {
                let Some(spec) = entry.value.as_str() else {
                    continue;
                };
                let Some(target) = resolve(&entry.key, spec, manifest, &by_name, &by_dir) else {
                    continue;
                };
                if target.dir == manifest.dir {
                    continue;
                }
                found.edges.push(PackageEdge {
                    ecosystem: "npm".to_owned(),
                    from: manifest.dir.clone(),
                    to: target.dir.clone(),
                    scope,
                    version_req: Some(spec.to_owned()),
                    manifest: manifest.path.clone(),
                    line: entry.line,
                });
            }
        }
    }
    found
}

/// `typescript` when the package has a `tsconfig.json` or depends on `typescript`,
/// `javascript` otherwise.
fn language(manifest: &Manifest, files: &BTreeSet<&str>) -> &'static str {
    let tsconfig = if manifest.dir == "." {
        "tsconfig.json".to_owned()
    } else {
        format!("{}/tsconfig.json", manifest.dir)
    };
    let depends_on_typescript = ["dependencies", "devDependencies"].iter().any(|table| {
        manifest
            .json
            .get(table)
            .is_some_and(|m| m.value.get("typescript").is_some())
    });
    if files.contains(tsconfig.as_str()) || depends_on_typescript {
        "typescript"
    } else {
        "javascript"
    }
}

/// The globs of `workspaces`, as an array or as `{ "packages": [...] }`.
fn workspace_patterns(json: &Json) -> Option<Vec<String>> {
    let value = &json.get("workspaces")?.value;
    let list = match value {
        Json::Array(_) => value.as_array(),
        Json::Object(_) => value.get("packages").and_then(|m| m.value.as_array()),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::String(_) => None,
    };
    Some(
        list.unwrap_or_default()
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
    )
}

/// The directories of the packages the globs select (`!glob` removes).
fn members(root: &Manifest, patterns: &[String], manifests: &[Manifest]) -> Vec<String> {
    let anchored = |pattern: &str| -> String {
        let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
        let pattern = pattern.strip_suffix("/package.json").unwrap_or(pattern);
        if root.dir == "." {
            pattern.to_owned()
        } else {
            format!("{}/{pattern}", root.dir)
        }
    };
    let (excluded, included): (Vec<&String>, Vec<&String>) =
        patterns.iter().partition(|p| p.starts_with('!'));
    let included: Vec<String> = included.iter().map(|p| anchored(p)).collect();
    let excluded: Vec<String> = excluded
        .iter()
        .map(|p| anchored(p.trim_start_matches('!')))
        .collect();
    let mut dirs: Vec<String> = manifests
        .iter()
        .filter(|m| m.dir != root.dir)
        .filter(|m| included.iter().any(|g| glob_matches(g, &m.dir)))
        .filter(|m| !excluded.iter().any(|g| glob_matches(g, &m.dir)))
        .map(|m| m.dir.clone())
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

/// The package of the repository a dependency `name: spec` of `from` points at, if any.
fn resolve<'a>(
    name: &str,
    spec: &str,
    from: &Manifest,
    by_name: &BTreeMap<&str, &'a Manifest>,
    by_dir: &BTreeMap<&str, &'a Manifest>,
) -> Option<&'a Manifest> {
    if spec.starts_with("workspace:") {
        return by_name.get(name).copied();
    }
    if let Some(path) = spec
        .strip_prefix("file:")
        .or_else(|| spec.strip_prefix("link:"))
    {
        let dir = join(&from.dir, path)?;
        return by_dir.get(dir.as_str()).copied();
    }
    // `npm:real-name@range` installs another package under this name.
    let (real, range) = match spec.strip_prefix("npm:") {
        Some(alias) => match alias.rfind('@').filter(|i| *i > 0) {
            Some(at) => (alias.get(..at)?, alias.get(at + 1..)?),
            None => (alias, ""),
        },
        None => (name, spec),
    };
    let target = by_name.get(real).copied()?;
    let version = target
        .json
        .get("version")
        .and_then(|m| m.value.as_str())
        .unwrap_or("0.0.0");
    crate::semver::satisfies(range, version)
        .unwrap_or(false)
        .then_some(target)
}
