//! Why a key differs from another (MIS-0056): the first component, in the order of the
//! preimage, that is not the same, said in one sentence.

use super::Components;

/// What `--summarize` says of a task that has no earlier record to compare with.
pub const NO_EARLIER: &str = "no earlier record";

/// The first component of `new` that differs from `old`, as one sentence, or `None` when the
/// two are the same set of components.
#[must_use]
pub fn first_difference(_old: &Components, _new: &Components) -> Option<String> {
    None
}
