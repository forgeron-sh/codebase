//! The brief of an agent: `.codebase/update/GUIDE.md` (design/04 section 5.6, MIS-0016).

use crate::state::State;

/// The first line of every guide.
pub const GUIDE_HEADER: &str = "<!-- codebase-update-guide/1 -->";

/// The text of `GUIDE.md` for a pending update: a pure function of the state.
#[must_use]
pub fn guide(_state: &State) -> String {
    String::new()
}
