//! What an ecosystem reader finds in the manifests, before the contract is applied: the
//! packages, the native workspaces and the edges between packages. A reader fills these
//! in; [`crate::assemble`] turns them into projects, kinds and edges.

use crate::types::Scope;

/// A package: one manifest that names something other packages can depend on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// `npm` or `cargo`.
    pub ecosystem: String,
    /// The package name; empty when the manifest has none.
    pub name: String,
    /// The directory of the manifest, relative to the root of the repository (`.` at the
    /// root).
    pub dir: String,
    /// The path of the manifest file.
    pub manifest: String,
    /// `typescript`, `javascript`, `rust`.
    pub languages: Vec<String>,
}

/// A native workspace: a manifest that lists member packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeWorkspace {
    pub ecosystem: String,
    /// The directory of the root manifest.
    pub root: String,
    /// The path of the root manifest file.
    pub manifest: String,
    /// The directories of the member packages (not the root itself).
    pub members: Vec<String>,
    /// The root manifest is a package too (Cargo `[package]` next to `[workspace]`). An npm
    /// workspace root is not: it is only a shell around its members.
    pub root_is_package: bool,
}

/// A dependency of one package on another package of the repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageEdge {
    pub ecosystem: String,
    /// The directory of the dependent package.
    pub from: String,
    /// The directory of the package depended on.
    pub to: String,
    pub scope: Scope,
    pub version_req: Option<String>,
    /// The manifest the edge is written in, and the line of the dependency.
    pub manifest: String,
    pub line: u32,
}

/// Everything one ecosystem reader found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discovered {
    pub packages: Vec<Package>,
    pub workspaces: Vec<NativeWorkspace>,
    pub edges: Vec<PackageEdge>,
}

impl Discovered {
    /// Adds what another reader found.
    pub fn merge(&mut self, other: Self) {
        self.packages.extend(other.packages);
        self.workspaces.extend(other.workspaces);
        self.edges.extend(other.edges);
    }
}
