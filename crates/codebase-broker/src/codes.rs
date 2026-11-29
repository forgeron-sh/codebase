//! The error codes of the resource broker (MIS-0027), `CBK-0536` onwards. Every code is
//! described once in `docs/resources.md`.

/// A `resources.class` that is not a valid class name.
pub const CLASS_NAME: &str = "CBK-0536";
/// `$CODEBASE_HOME/config.toml` cannot be read, or holds what this version does not read.
pub const CONFIG: &str = "CBK-0537";
/// A slot file cannot be created, opened or locked for another reason than another holder.
pub const SLOT: &str = "CBK-0538";

/// Every code of `docs/resources.md`, in order.
pub const ALL: [&str; 3] = [CLASS_NAME, CONFIG, SLOT];
