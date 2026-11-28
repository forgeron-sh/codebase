//! The end of a zip and its central directory, read before the zip reader is given the file.
//!
//! The `zip` crate believes the count and the size of the end record: it allocates for every
//! entry claimed and holds the whole central directory in memory, with each extra field parsed
//! into a value many times its size. So the end record is read here first, in one layout only:
//! the last end-record signature of the file, which is the one the zip reader tries first, must
//! be a record ending the file, an optional ZIP64 record right before its locator, and a central directory
//! that ends where the end record (or the ZIP64 record) starts. The entry count, the size of the
//! directory and the extra fields of each header are checked against the limits, and the headers
//! are walked with the reader's own framing, before the reader allocates anything.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};

use crate::error::{FetchError, codes};
use crate::limits::Limits;

const END: [u8; 4] = *b"PK\x05\x06";
const LOCATOR: [u8; 4] = *b"PK\x06\x07";
const END64: [u8; 4] = *b"PK\x06\x06";
const HEADER: [u8; 4] = *b"PK\x01\x02";

/// How far back from the end the zip reader looks for an end record: the record and the longest
/// comment, and a few bytes more.
const WINDOW: u64 = 22 + 65_535 + 8;

/// The fixed part of a central directory header.
const HEADER_LEN: u64 = 46;

/// The extra fields of one header that are accepted. A tool archive has a few (times, owner,
/// ZIP64 sizes, a Unicode name); the zip reader keeps each one as a value of about fifty bytes,
/// whatever its size, so a header made of thousands of empty fields would cost twelve times its
/// bytes.
pub(super) const MAX_EXTRA_FIELDS: usize = 8;

struct Refusal<'a> {
    archive: &'a str,
}

impl Refusal<'_> {
    fn unreadable(&self, detail: &str) -> FetchError {
        FetchError::new(
            codes::ARCHIVE_UNREADABLE,
            format!("cannot read {}: {detail}", self.archive),
            "a zip is read only when its end record and central directory have one meaning, which every zip reader agrees on",
            "download the file again; if it fails again the release is broken or hostile",
            self.archive,
            "",
        )
    }

    fn io(&self, error: &io::Error) -> FetchError {
        self.unreadable(&format!("its central directory cannot be read: {error}"))
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(2)?)?;
    let mut raw = [0_u8; 2];
    raw.copy_from_slice(field);
    Some(u64::from(u16::from_le_bytes(raw)))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(4)?)?;
    let mut raw = [0_u8; 4];
    raw.copy_from_slice(field);
    Some(u64::from(u32::from_le_bytes(raw)))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(8)?)?;
    let mut raw = [0_u8; 8];
    raw.copy_from_slice(field);
    Some(u64::from_le_bytes(raw))
}

fn read_at(file: &mut File, at: u64, len: usize) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = vec![0_u8; len];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// What the end record says.
struct End {
    entries: u64,
    size: u64,
    offset: u64,
    /// Where the central directory must end: the end record, or the ZIP64 record.
    directory_end: u64,
}

/// Checks the end of the zip and walks its central directory, against `limits`.
pub(super) fn check(file: &mut File, limits: &Limits, archive: &str) -> Result<(), FetchError> {
    let refusal = Refusal { archive };
    let end = end_record(file, &refusal)?;
    if end.entries > limits.max_entries {
        return Err(FetchError::new(
            codes::LIMIT_ENTRIES,
            format!(
                "{archive} claims {} entries, more than {} (limit `max_entries`)",
                end.entries, limits.max_entries
            ),
            "an archive has an entry limit so that a hostile one cannot exhaust the file system or the memory of the extraction; the count of a zip is checked before its directory is read",
            "raise `Limits::max_entries` if the archive is trusted",
            archive,
            "max_entries",
        ));
    }
    if end.size > limits.max_central_directory_bytes {
        return Err(FetchError::new(
            codes::LIMIT_INDEX,
            format!(
                "the central directory of {archive} is {} bytes, more than {} (limit `max_central_directory_bytes`)",
                end.size, limits.max_central_directory_bytes
            ),
            "the zip reader holds the whole central directory in memory, so its size has a limit, checked before it is read",
            "raise `Limits::max_central_directory_bytes` if the archive is trusted",
            archive,
            "max_central_directory_bytes",
        ));
    }
    if end.entries.saturating_mul(HEADER_LEN) > end.size {
        return Err(refusal.unreadable(&format!(
            "the end record claims {} entries in a central directory of {} bytes",
            end.entries, end.size
        )));
    }
    walk(file, &end, &refusal)
}

/// Finds the one end record, and the ZIP64 record it points to.
fn end_record(file: &mut File, refusal: &Refusal<'_>) -> Result<End, FetchError> {
    let len = file
        .seek(SeekFrom::End(0))
        .map_err(|error| refusal.io(&error))?;
    let start = len.saturating_sub(WINDOW);
    let tail = read_at(
        file,
        start,
        usize::try_from(len - start).unwrap_or(usize::MAX),
    )
    .map_err(|error| refusal.io(&error))?;
    // The zip reader looks from the end backwards and takes the first record that holds: the
    // last one in the file. That one must end the file and describe a directory that ends where
    // it starts; an earlier signature (a stored zip, the last entry of this one) is not read by
    // anyone. A signature in the comment of the real record is the last one, does not hold, and
    // the zip is refused.
    let Some(index) = tail.windows(END.len()).rposition(|window| window == END) else {
        return Err(refusal.unreadable("it has no end-of-central-directory record"));
    };
    let record = tail.get(index..).unwrap_or_default();
    let field =
        |value: Option<u64>| value.ok_or_else(|| refusal.unreadable("its end record is cut"));
    let disk = field(u16_at(record, 4))?;
    let directory_disk = field(u16_at(record, 6))?;
    let on_disk = field(u16_at(record, 8))?;
    let entries = field(u16_at(record, 10))?;
    let size = field(u32_at(record, 12))?;
    let offset = field(u32_at(record, 16))?;
    let comment = field(u16_at(record, 20))?;
    let at = start + u64::try_from(index).unwrap_or(u64::MAX);
    if at.saturating_add(22).saturating_add(comment) != len {
        return Err(refusal.unreadable("bytes follow its end record and comment"));
    }
    if disk != 0 || directory_disk != 0 || on_disk != entries {
        return Err(refusal.unreadable("it spans several disks"));
    }
    let zip64 = entries == 0xffff || size == 0xffff_ffff || offset == 0xffff_ffff;
    if zip64 && at >= 20 {
        let locator = read_at(file, at - 20, 20).map_err(|error| refusal.io(&error))?;
        if locator.get(..4) == Some(&LOCATOR[..]) {
            return zip64_end(file, &locator, at - 20, refusal);
        }
    }
    Ok(End {
        entries,
        size,
        offset,
        directory_end: at,
    })
}

/// The ZIP64 end record named by the locator at `locator_at`, which must sit right before it
/// and have no extensible data.
fn zip64_end(
    file: &mut File,
    locator: &[u8],
    locator_at: u64,
    refusal: &Refusal<'_>,
) -> Result<End, FetchError> {
    let field =
        |value: Option<u64>| value.ok_or_else(|| refusal.unreadable("its ZIP64 end record is cut"));
    let record_at = field(u64_at(locator, 8))?;
    let disks = field(u32_at(locator, 16))?;
    if disks > 1 || record_at.checked_add(56) != Some(locator_at) {
        return Err(refusal.unreadable(
            "its ZIP64 end record is not right before its locator, or has extensible data",
        ));
    }
    let record = read_at(file, record_at, 56).map_err(|error| refusal.io(&error))?;
    if record.get(..4) != Some(&END64[..]) || field(u64_at(&record, 4))? != 44 {
        return Err(refusal.unreadable("its ZIP64 end record is not where its locator says"));
    }
    let disk = field(u32_at(&record, 16))?;
    let directory_disk = field(u32_at(&record, 20))?;
    let on_disk = field(u64_at(&record, 24))?;
    let entries = field(u64_at(&record, 32))?;
    if disk != 0 || directory_disk != 0 || on_disk != entries {
        return Err(refusal.unreadable("it spans several disks"));
    }
    Ok(End {
        entries,
        size: field(u64_at(&record, 40))?,
        offset: field(u64_at(&record, 48))?,
        directory_end: record_at,
    })
}

/// Walks the headers of the central directory the way the zip reader does (each one is 46
/// bytes, its name, its extra field and its comment) and checks that they end where the
/// directory does, and that no header has more extra fields than [`MAX_EXTRA_FIELDS`].
fn walk(file: &mut File, end: &End, refusal: &Refusal<'_>) -> Result<(), FetchError> {
    if end.offset.checked_add(end.size) != Some(end.directory_end) {
        return Err(
            refusal.unreadable("its central directory does not end where its end record starts")
        );
    }
    file.seek(SeekFrom::Start(end.offset))
        .map_err(|error| refusal.io(&error))?;
    let mut reader = BufReader::new(&mut *file);
    let mut at = end.offset;
    let mut header = [0_u8; 46];
    let mut extra = Vec::new();
    for _ in 0..end.entries {
        reader
            .read_exact(&mut header)
            .map_err(|error| refusal.io(&error))?;
        let cut = || refusal.unreadable("a central directory header is cut");
        if header.get(..4) != Some(&HEADER[..]) {
            return Err(refusal.unreadable(
                "its central directory has something else than a header where one is due",
            ));
        }
        let name = u16_at(&header, 28).ok_or_else(cut)?;
        let extra_len = u16_at(&header, 30).ok_or_else(cut)?;
        let comment = u16_at(&header, 32).ok_or_else(cut)?;
        reader
            .seek_relative(i64::try_from(name).unwrap_or(i64::MAX))
            .map_err(|error| refusal.io(&error))?;
        extra.resize(usize::try_from(extra_len).unwrap_or(0), 0);
        reader
            .read_exact(&mut extra)
            .map_err(|error| refusal.io(&error))?;
        if extra_fields(&extra) > MAX_EXTRA_FIELDS {
            return Err(refusal.unreadable(&format!(
                "a central directory header has more than {MAX_EXTRA_FIELDS} extra fields"
            )));
        }
        reader
            .seek_relative(i64::try_from(comment).unwrap_or(i64::MAX))
            .map_err(|error| refusal.io(&error))?;
        at = at
            .saturating_add(HEADER_LEN)
            .saturating_add(name)
            .saturating_add(extra_len)
            .saturating_add(comment);
        if at > end.directory_end {
            return Err(refusal.unreadable("its central directory runs past its end record"));
        }
    }
    if at != end.directory_end {
        return Err(refusal.unreadable("its central directory has bytes that belong to no header"));
    }
    Ok(())
}

/// The number of fields in an extra field block, each a 2-byte id, a 2-byte length and its
/// data; a field cut short counts as one.
fn extra_fields(block: &[u8]) -> usize {
    let mut count = 0;
    let mut at = 0_usize;
    while at < block.len() {
        count += 1;
        let len = u16_at(block, at + 2).map_or(block.len(), |len| {
            usize::try_from(len).unwrap_or(usize::MAX)
        });
        at = at.saturating_add(4).saturating_add(len);
    }
    count
}
