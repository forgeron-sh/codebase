//! Layers, templates, composition and the lock (design/04, MIS-0006).
//!
//! A layer is a directory ([`Layer`]); the layers of a shape render with the answers to their
//! questions ([`render`]) into the files of a new repository; `codebase add` renders the kind
//! template of a layer ([`render_kind`]). Rendering is a pure function of the layers and the
//! answers: no clock, no environment, no disk, no network, sorted iteration, LF line endings,
//! so the same layer commit and answers give the same bytes on every system, which is what
//! the update algorithm relies on (design/04 section 2). The template engine is MiniJinja
//! (DEC-0013, DEC-0047); it is used from this crate only.
//!
//! Reading a directory ([`read_directory`]) and the whole-or-absent write of the lock and the
//! contract ([`write_atomic`]) are the only file access here; fetching layers from git is the
//! job of `codebase-vcs`, and the binary joins the two.

mod answers;
mod atomic;
mod digest;
mod engine;
mod error;
mod extends;
mod fsdir;
mod layer;
mod lock;
mod migration;
mod patch;
mod regions;
mod render;
mod shape;
mod source;

pub use answers::{Answer, Answers, MAX_ASKED, check_answer, default_text, questions};
pub use atomic::{Staged, stage, write_atomic};
pub use digest::sha256_hex;
pub use error::{Result, TemplateError, codes};
pub use extends::{ReferenceChange, Rewritten, rewrite_extends};
pub use fsdir::read_directory;
pub use layer::{
    FileDecl, InsertSpec, KindSpec, Layer, Merge, Ownership, PatchFormat, PatchSpec, PatchTarget,
    Question, QuestionKind,
};
pub use lock::{AnswersFile, Lock, LockedFile, LockedLayer, ProjectRecord};
pub use migration::{Migration, Phase, Requirement, Step, Version};
pub use patch::{
    KeyConflict, KeyMerge, merge_keys, merge_keys_kept, replace_text, set_json_key, set_toml_key,
};
pub use regions::{Region, merge_regions};
pub use render::{
    GeneratedFile, Insert, KindOutput, PatchRecord, Rendered, apply_insert, render, render_kind,
    render_with,
};
pub use shape::Shape;
pub use source::{LayerSource, Pin, Verdict, verify_pin};
