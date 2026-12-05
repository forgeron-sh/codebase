//! The diagnostic of an engine, `codebase-diagnostic/1` (DEC-0073), and the parsers that turn
//! the output of real tools into it. The crate is pure: bytes in, diagnostics out. It reads no
//! file, runs no process and has no clock.
//!
//! - [`Diagnostic`]: the one shape every engine's output becomes, a superset of
//!   [`codebase_model::Finding`] with a range and edits. [`Diagnostic::to_finding`] is the
//!   projection.
//! - Five parsers, each `parse(input, options)`: [`sarif`], [`cargo_json`], [`regex_lines`],
//!   [`json_path`] and [`unified_diff`]. A parser rejects what it does not understand with a
//!   [`ParseError`] that names where; it never returns a partial result silently.
//!
//! A parser leaves `capability`, `engine` and `engine_version` empty: the caller knows them,
//! and sets them with [`stamp`].

pub mod cargo_json;
mod columns;
mod diagnostic;
mod error;
pub mod json_path;
pub mod named;
mod paths;
pub mod regex_lines;
pub mod sarif;
pub mod unified_diff;
mod util;

pub use columns::{ColumnUnit, LineSource};
pub use diagnostic::{
    Diagnostic, DiagnosticError, Edit, Range, SCHEMA, SchemaTag, json_schema, stamp,
};
pub use error::{ParseError, Position};
