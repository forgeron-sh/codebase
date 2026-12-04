//! What `cache verify` compares (MIS-0056 J4, `design/06` §15 C6). This commit holds the
//! signature only; the next one holds the code.

use crate::record::ActionResult;

/// The first difference between the outputs of a record and the outputs of the same task run
/// again, as a sentence; `None` when the output trees are the same.
#[must_use]
pub fn first_difference(_record: &ActionResult, _rerun: &ActionResult) -> Option<String> {
    None
}
