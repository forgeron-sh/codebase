//! Sizes as `docs/resources.md` writes memory: digits and a unit (`B`, `KB`, `MB`, `GB`, `TB`,
//! `KiB`, `MiB`, `GiB`, `TiB`), for `cache gc --max` and what `cache stats` prints.

/// The bytes of a size written as `10GiB`, `512MB` or `0`: digits with no leading zero, then a
/// unit; a bare `0` is allowed (`--max 0` empties the store). `None` for anything else, and for
/// a size that does not fit in 64 bits.
#[must_use]
pub fn parse(_text: &str) -> Option<u64> {
    None
}

/// A size for a person: `0 B`, `1.5 KiB`, `10.0 GiB`, with one decimal and binary units.
#[must_use]
pub fn human(_bytes: u64) -> String {
    String::new()
}
