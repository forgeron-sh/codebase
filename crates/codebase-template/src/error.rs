//! The errors of this crate: one [`Diagnostic`] (DEC-0039) with the file and the text it points
//! into, when there is one. The codes are `CBK-04xx`; `CBK-0412` is the update mission's
//! (the base of a file cannot be reproduced, `design/04` section 5.4).

use std::error::Error;
use std::fmt;

use codebase_model::contract::{Diagnostic, Location};

/// The error codes of layers, rendering, composition and distribution.
pub mod codes {
    /// `layer.toml` or the layer's tree is invalid.
    pub const LAYER: &str = "CBK-0400";
    /// A file of a layer, a shape or an answers file cannot be read.
    pub const UNREADABLE: &str = "CBK-0401";
    /// An answer, a question or a name that is not acceptable.
    pub const QUESTION: &str = "CBK-0402";
    /// A template that does not render.
    pub const RENDER: &str = "CBK-0403";
    /// Two layers produce the same file and neither may win.
    pub const MANAGED_CONFLICT: &str = "CBK-0404";
    /// A `[files]` declaration of `layer.toml` that makes no sense.
    pub const DECLARATION: &str = "CBK-0405";
    /// The content of a layer is not what the lock recorded.
    pub const MOVED_TAG: &str = "CBK-0406";
    /// A layer source that cannot be parsed.
    pub const SOURCE: &str = "CBK-0407";
    /// A directory that is not empty, or a project that already exists.
    pub const NOT_EMPTY: &str = "CBK-0408";
    /// A kind or a shape that no layer defines, or that two layers define.
    pub const UNKNOWN_KIND: &str = "CBK-0409";
    /// More than six questions would be asked.
    pub const TOO_MANY_QUESTIONS: &str = "CBK-0410";
    /// `codebase.lock` or `.codebase/answers.toml` is missing or invalid.
    pub const LOCK: &str = "CBK-0411";
    /// The old render of a file does not match the hash recorded for it: update has no base
    /// to merge from (design/04 section 5.4).
    pub const BASE_NOT_REPRODUCED: &str = "CBK-0412";
    /// A structured patch that cannot be applied.
    pub const PATCH: &str = "CBK-0413";
    /// The working tree has changes: an update would mix them with the layers' (design/04
    /// section 5.1).
    pub const DIRTY_TREE: &str = "CBK-0414";
    /// The directory is not a git work tree, so an update could not be undone.
    pub const NOT_A_WORK_TREE: &str = "CBK-0415";
    /// An update names a layer that `codebase.lock` does not have.
    pub const UNKNOWN_LAYER: &str = "CBK-0416";
    /// A new question has no answer and no default, and nothing can ask it.
    pub const NEEDS_ANSWER: &str = "CBK-0417";
    /// `extends` of `codebase.toml` cannot be read or rewritten.
    pub const EXTENDS: &str = "CBK-0418";
    /// A migration with a `command` step: refused, whatever the contract says (design/04
    /// section 8).
    pub const MIGRATION_COMMAND: &str = "CBK-0425";
    /// A migration step that cannot apply to the repository.
    pub const MIGRATION_STEP: &str = "CBK-0426";
}

/// An error with everything DEC-0039 asks for, and the text its location is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateError {
    /// Boxed so that a `Result` of this crate stays small.
    pub diagnostic: Box<Diagnostic>,
    /// The file the location is in, and the text it points into.
    context: Option<Box<(String, String)>>,
}

impl TemplateError {
    #[must_use]
    pub fn new(
        code: &'static str,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            diagnostic: Box::new(Diagnostic::new(code, what, why, fix, None)),
            context: None,
        }
    }

    /// The same error, pointing at `line` (1-based) of `source`, which is `file`.
    #[must_use]
    pub fn at(mut self, file: &str, source: &str, line: Option<usize>) -> Self {
        self.context = Some(Box::new((file.to_owned(), source.to_owned())));
        if let Some(line) = line.and_then(|line| u32::try_from(line).ok()) {
            let length = source
                .lines()
                .nth(usize::try_from(line.saturating_sub(1)).unwrap_or(usize::MAX))
                .map_or(1, |text| {
                    u32::try_from(text.chars().count()).unwrap_or(1).max(1)
                });
            self.diagnostic.location = Some(Location {
                line,
                column: 1,
                length,
            });
        }
        self
    }

    /// The text of the error for a terminal, with its location when it has one.
    #[must_use]
    pub fn rendered(&self) -> String {
        match &self.context {
            Some(context) => self.diagnostic.render(&context.0, &context.1),
            None => self.diagnostic.render("", ""),
        }
    }
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rendered().trim_end())
    }
}

impl Error for TemplateError {}

/// A result of this crate.
pub type Result<T> = std::result::Result<T, TemplateError>;
