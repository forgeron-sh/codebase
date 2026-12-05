//! How many columns of a terminal a character takes (MIS-0065, NB-0102 N1): the live block is cut
//! by columns, not by characters, so that a wide character in a workflow name or a task id never
//! makes a line wrap, which would leave stale lines when the block is redrawn.
//!
//! A small table, not a dependency: the live block only needs to be right for what a terminal
//! draws in two columns or none. It is a conservative reading of the East Asian Width property
//! (Unicode 15.1) and of the general categories of the marks. A character not in the table takes
//! one column; a wrong guess costs a short or a long line, never more than that.
//!
//! | Columns | Characters |
//! | --- | --- |
//! | 0 | combining marks (U+0300-036F, U+1AB0-1AFF, U+1DC0-1DFF, U+20D0-20FF, U+FE20-FE2F), zero width characters and joiners (U+200B-200F, U+2060-2064, U+FEFF), variation selectors (U+FE00-FE0F, U+E0100-E01EF) |
//! | 2 | Hangul Jamo (U+1100-115F), CJK radicals, symbols, kana, CJK ideographs and their extensions (U+2E80-A4CF), Hangul syllables (U+AC00-D7A3), CJK compatibility ideographs and forms (U+F900-FAFF, U+FE30-FE6F), full-width forms (U+FF00-FF60, U+FFE0-FFE6), emoji and pictographs (U+1F300-1F64F, U+1F680-1F6FF, U+1F900-1F9FF, U+1FA70-1FAFF), the supplementary ideographic planes (U+20000-3FFFD) |

/// The columns a character takes: 0, 1 or 2.
#[must_use]
pub fn columns(c: char) -> usize {
    let code = u32::from(c);
    const ZERO: &[(u32, u32)] = &[
        (0x0300, 0x036F),
        (0x1AB0, 0x1AFF),
        (0x1DC0, 0x1DFF),
        (0x200B, 0x200F),
        (0x20D0, 0x20FF),
        (0x2060, 0x2064),
        (0xFE00, 0xFE0F),
        (0xFE20, 0xFE2F),
        (0xFEFF, 0xFEFF),
        (0xE0100, 0xE01EF),
    ];
    const WIDE: &[(u32, u32)] = &[
        (0x1100, 0x115F),
        (0x2E80, 0xA4CF),
        (0xAC00, 0xD7A3),
        (0xF900, 0xFAFF),
        (0xFE30, 0xFE6F),
        (0xFF00, 0xFF60),
        (0xFFE0, 0xFFE6),
        (0x1F300, 0x1F64F),
        (0x1F680, 0x1F6FF),
        (0x1F900, 0x1F9FF),
        (0x1FA70, 0x1FAFF),
        (0x20000, 0x3FFFD),
    ];
    let within =
        |table: &[(u32, u32)]| table.iter().any(|(from, to)| (*from..=*to).contains(&code));
    if within(ZERO) {
        0
    } else if within(WIDE) {
        2
    } else {
        1
    }
}

/// The longest start of `chars` that takes at most `limit` columns, with the columns it takes:
/// the characters after the last that fits are dropped, and a wide character that would pass the
/// limit with one column left is dropped, never split.
pub fn cut(chars: impl Iterator<Item = char>, limit: usize) -> (String, usize) {
    let mut out = String::new();
    let mut used = 0;
    for c in chars {
        let width = columns(c);
        if used + width > limit {
            break;
        }
        used += width;
        out.push(c);
    }
    (out, used)
}
