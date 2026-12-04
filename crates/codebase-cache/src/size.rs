//! Sizes as `docs/resources.md` writes memory: digits and a unit (`B`, `KB`, `MB`, `GB`, `TB`,
//! `KiB`, `MiB`, `GiB`, `TiB`), for `cache gc --max` and what `cache stats` prints.

const UNITS: [(&str, u64); 9] = [
    ("B", 1),
    ("KB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
    ("TB", 1_000_000_000_000),
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("TiB", 1 << 40),
];

/// The bytes of a size written as `10GiB`, `512MB` or `0`: digits with no leading zero, then a
/// unit; a bare `0` is allowed (`--max 0` empties the store). `None` for anything else, and for
/// a size that does not fit in 64 bits.
#[must_use]
pub fn parse(text: &str) -> Option<u64> {
    if text == "0" {
        return Some(0);
    }
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, unit) = text.split_at_checked(digits)?;
    if number.is_empty() || (number.starts_with('0') && number.len() > 1) {
        return None;
    }
    let (_, factor) = UNITS.iter().find(|(name, _)| *name == unit)?;
    number.parse::<u64>().ok()?.checked_mul(*factor)
}

/// A size for a person: `0 B`, `1.5 KiB`, `10.0 GiB`, with one decimal and binary units.
#[must_use]
pub fn human(bytes: u64) -> String {
    const NAMES: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes;
    let mut name = "B";
    let mut rest = 0_u64;
    for next in NAMES {
        rest = value % 1024;
        value /= 1024;
        name = next;
        if value < 1024 {
            break;
        }
    }
    // One decimal, rounded down: 1.5 KiB for 1536.
    let tenth = rest * 10 / 1024;
    format!("{value}.{tenth} {name}")
}
