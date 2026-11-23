//! The error codes of the model (`CBK-02xx`, design/10 section 4). The contract's own
//! `CBK-0103` (a path that two kinds match) is reported here too, see
//! [`codebase_contract::codes::OVERLAPPING_KINDS`].

/// A manifest cannot be read or parsed. The location, when there is one, is a line and a
/// column of that manifest (named in the message), not of `codebase.toml`.
pub const MANIFEST: &str = "CBK-0200";
/// A `depends_on` of the contract names no project.
pub const UNKNOWN_DEPENDENCY: &str = "CBK-0201";
/// A project has a recognised manifest and matches no kind (a notice, not an error).
pub const UNCLASSIFIED: &str = "CBK-0202";
/// The files of the repository cannot be listed.
pub const SOURCE: &str = "CBK-0203";
