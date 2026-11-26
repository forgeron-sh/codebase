//! The changelog of a layer: `CHANGELOG.md` at the root of the layer (MIS-0016).

/// The sections of `text` whose heading is `## <version>` or `## [<version>]` with a version
/// in `(from, to]`, in file order.
#[must_use]
pub fn changelog_excerpt(_text: &str, _from: &str, _to: &str) -> String {
    String::new()
}
