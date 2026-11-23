//! Workspace model: projects, kinds, edges, provenance. No I/O.
//!
//! The model is built from a [`contract::Contract`] and from what the ecosystem readers
//! found ([`Discovered`]), through the [`FileSource`] trait: this crate never reads the
//! disk or git. It also re-exports the contract crate as [`contract`], for the crates that
//! may only depend on the model.

mod assemble;
pub mod codes;
mod finding;
mod locate;
mod native;
mod path;
mod source;
mod types;

pub use assemble::{CONTRACT_FILE, assemble};
pub use codebase_contract as contract;
pub use finding::{DOCS_RULES, Finding};
pub use locate::{Locator, Step};
pub use native::{Discovered, NativeWorkspace, Package, PackageEdge};
pub use path::{dir_of, glob_matches, join, line_at};
pub use source::{FileSource, MemorySource, SourceError};
pub use types::{
    Edge, EdgeSource, ManifestRef, Member, Notice, Project, SCHEMA, Scope, Workspace, json_schema,
};
