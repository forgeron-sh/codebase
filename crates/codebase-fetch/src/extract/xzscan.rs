//! The structure of an xz stream, read before any of it is decoded.
//!
//! `lzma-rs` decodes a whole block into memory before it writes a byte, so the size of every block
//! has to be known, and bounded, before the decoder starts: a block of a few kilobytes can unpack
//! to gigabytes. The size is read from the stream itself, never from what the stream says about
//! itself: the headers of the blocks are read, and so are the headers of the LZMA2 chunks inside
//! them (each says how many bytes it unpacks to and how many bytes it takes), which are skipped
//! over without being decoded. The index is then read and must say what the blocks said.
//!
//! Refused, each with an explicit message: more than one filter in a block, a filter that is not
//! LZMA2 (a delta filter doubles its input and `lzma-rs` does not read one), a block over
//! `max_xz_block_bytes` or a stream over the cap of the decompressed stream, a header, an index
//! or a footer that is malformed, missing or inconsistent, a SHA-256 integrity check, and
//! anything after the one stream.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

use super::formats::stream_cap;
use crate::error::{FetchError, codes};
use crate::limits::Limits;

const HEADER_MAGIC: [u8; 6] = [0xfd, b'7', b'z', b'X', b'Z', 0x00];
const FOOTER_MAGIC: [u8; 2] = [b'Y', b'Z'];
const LZMA2: u64 = 0x21;

/// Reads the structure of the xz stream in `file`, from its start, and leaves the file position
/// at the start again.
///
/// # Errors
///
/// The stream is malformed, unsupported, or would unpack to more than the limits allow.
pub(super) fn scan(file: &File, limits: &Limits, archive: &str) -> Result<(), FetchError> {
    let len = file
        .metadata()
        .map_err(|e| unreadable(archive, &format!("cannot look at the file: {e}")))?
        .len();
    let mut walker = Walker {
        reader: BufReader::new(file),
        pos: 0,
        len,
        capture: None,
        archive,
    };
    let outcome = walker.stream(limits);
    // The decoder starts from the beginning.
    let mut file = file;
    let rewound = file.seek(SeekFrom::Start(0));
    outcome?;
    rewound
        .map(drop)
        .map_err(|e| unreadable(archive, &format!("cannot rewind the file: {e}")))
}

fn unreadable(archive: &str, detail: &str) -> FetchError {
    FetchError::new(
        codes::ARCHIVE_UNREADABLE,
        format!("cannot read {archive}: the xz stream {detail}"),
        "an xz stream is read from its structure before it is decoded, and one that is malformed, inconsistent or of a kind this crate does not read is not trusted",
        "download the file again; if it fails again the release is broken, or uses an xz feature this crate does not read",
        archive,
        "",
    )
}

struct Walker<'a> {
    reader: BufReader<&'a File>,
    pos: u64,
    len: u64,
    /// The bytes read since this was set, for the CRC32 of the index.
    capture: Option<Vec<u8>>,
    archive: &'a str,
}

impl Walker<'_> {
    fn bad(&self, detail: &str) -> FetchError {
        unreadable(self.archive, detail)
    }

    fn bytes(&mut self, count: usize) -> Result<Vec<u8>, FetchError> {
        let mut buffer = vec![0_u8; count];
        self.reader
            .read_exact(&mut buffer)
            .map_err(|_| self.bad("ends early"))?;
        self.pos += u64::try_from(count).unwrap_or(u64::MAX);
        if let Some(capture) = self.capture.as_mut() {
            capture.extend_from_slice(&buffer);
        }
        Ok(buffer)
    }

    fn byte(&mut self) -> Result<u8, FetchError> {
        Ok(self.bytes(1)?.first().copied().unwrap_or_default())
    }

    fn skip(&mut self, count: u64) -> Result<(), FetchError> {
        let end = self
            .pos
            .checked_add(count)
            .ok_or_else(|| self.bad("is too long"))?;
        if end > self.len {
            return Err(self.bad("ends early"));
        }
        let step = i64::try_from(count).map_err(|_| self.bad("is too long"))?;
        self.reader
            .seek_relative(step)
            .map_err(|e| self.bad(&format!("cannot be skipped over: {e}")))?;
        self.pos = end;
        Ok(())
    }

    fn varint(&mut self) -> Result<u64, FetchError> {
        let mut value = 0_u64;
        for shift in 0..9 {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << (7 * shift);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(self.bad("has a number that is too long"))
    }

    fn stream(&mut self, limits: &Limits) -> Result<(), FetchError> {
        let header = self.bytes(12)?;
        let (magic, rest) = header.split_at(6);
        let (flags, crc) = rest.split_at(2);
        if magic != HEADER_MAGIC {
            return Err(self.bad("does not start with the xz magic"));
        }
        if crc != crc32(flags).to_le_bytes() {
            return Err(self.bad("has a stream header that fails its CRC32"));
        }
        let check = match flags {
            [0x00, 0x00] => 0,
            [0x00, 0x01] => 4,
            [0x00, 0x04] => 8,
            [0x00, 0x0a] => {
                return Err(
                    self.bad("uses a SHA-256 integrity check, which this reader does not support")
                );
            }
            _ => return Err(self.bad("has stream flags that are not supported")),
        };
        let block_limit = limits.max_xz_block_bytes.min(limits.max_extracted_bytes);
        let cap = stream_cap(limits);
        let mut records: Vec<(u64, u64)> = Vec::new();
        let mut total = 0_u64;
        loop {
            let first = self.byte()?;
            if first == 0 {
                break;
            }
            let (unpadded, unpacked) =
                self.block(first, check, block_limit, cap - total.min(cap), limits)?;
            total += unpacked;
            records.push((unpadded, unpacked));
        }
        self.index(&records, flags)
    }

    /// One block: its header, then the headers of its LZMA2 chunks. Returns the unpadded size
    /// (as the index lists it) and the size it unpacks to.
    fn block(
        &mut self,
        first: u8,
        check: u64,
        block_limit: u64,
        room: u64,
        limits: &Limits,
    ) -> Result<(u64, u64), FetchError> {
        let header_len = (usize::from(first) + 1) * 4;
        let mut header = vec![first];
        header.extend(self.bytes(header_len - 1)?);
        let (body, crc) = header.split_at(header_len - 4);
        if crc != crc32(body).to_le_bytes() {
            return Err(self.bad("has a block header that fails its CRC32"));
        }
        let flags = body.get(1).copied().unwrap_or_default();
        if flags & 0x3c != 0 {
            return Err(self.bad("has a block header with reserved bits set"));
        }
        let filters = (flags & 0x03) + 1;
        if filters != 1 {
            return Err(self.bad(&format!(
                "has a block with {filters} filters: only one LZMA2 filter is read, because a chain can unpack to far more than the block says"
            )));
        }
        let mut fields = Fields {
            bytes: body.get(2..).unwrap_or_default(),
            at: 0,
        };
        let claimed_packed = if flags & 0x40 != 0 {
            Some(fields.varint(self)?)
        } else {
            None
        };
        let claimed_unpacked = if flags & 0x80 != 0 {
            Some(fields.varint(self)?)
        } else {
            None
        };
        let filter = fields.varint(self)?;
        if filter != LZMA2 {
            return Err(self.bad(&format!(
                "has a block with the filter {filter:#x}: only the LZMA2 filter is read (a delta filter, for one, doubles what it is given)"
            )));
        }
        if fields.varint(self)? != 1 {
            return Err(self.bad("has an LZMA2 filter with properties of the wrong size"));
        }
        let data_start = self.pos;
        let mut unpacked = 0_u64;
        loop {
            let control = self.byte()?;
            let chunk = match control {
                0x00 => break,
                0x01 | 0x02 => {
                    let size = self.bytes(2)?;
                    let size = u64::from(u16::from_be_bytes([
                        size.first().copied().unwrap_or_default(),
                        size.get(1).copied().unwrap_or_default(),
                    ])) + 1;
                    self.skip(size)?;
                    size
                }
                0x03..=0x7f => return Err(self.bad("has an LZMA2 chunk of an invalid kind")),
                0x80..=0xff => {
                    let sizes = self.bytes(4)?;
                    let at = |i: usize| u64::from(sizes.get(i).copied().unwrap_or_default());
                    let size = ((u64::from(control & 0x1f) << 16) | (at(0) << 8) | at(1)) + 1;
                    let packed = ((at(2) << 8) | at(3)) + 1;
                    // A chunk that sets new properties carries them in one more byte.
                    if (control >> 5) & 3 >= 2 {
                        self.byte()?;
                    }
                    self.skip(packed)?;
                    size
                }
            };
            unpacked += chunk;
            if unpacked > block_limit {
                return Err(self.block_too_big(block_limit, limits));
            }
            if unpacked > room {
                return Err(self.stream_too_big(limits));
            }
        }
        let packed = self.pos - data_start;
        if claimed_packed.is_some_and(|claimed| claimed != packed) {
            return Err(self.bad(
                "has a block header that disagrees with the block about its compressed size",
            ));
        }
        if claimed_unpacked.is_some_and(|claimed| claimed != unpacked) {
            return Err(self.bad("has a block header that disagrees with the block about its size"));
        }
        // Padding to a multiple of four, then the integrity check.
        let used = u64::try_from(header_len).unwrap_or(0) + packed;
        let padding = (4 - used % 4) % 4;
        for byte in self.bytes(usize::try_from(padding).unwrap_or(0))? {
            if byte != 0 {
                return Err(self.bad("has a block with padding that is not zeros"));
            }
        }
        self.skip(check)?;
        Ok((used + check, unpacked))
    }

    fn block_too_big(&self, block_limit: u64, limits: &Limits) -> FetchError {
        FetchError::new(
            codes::XZ_UNSUPPORTED,
            format!(
                "{}: an xz block would unpack to more than {block_limit} bytes (limit `max_xz_block_bytes`, {} by default, never above `max_extracted_bytes`)",
                self.archive, limits.max_xz_block_bytes
            ),
            "the xz decoder holds a whole block in memory, so the size of every block is read from the stream, and bounded, before any block is decoded",
            "raise `Limits::max_xz_block_bytes` (it stays under `max_extracted_bytes`) if the archive is trusted, or ask for an archive made with smaller blocks (`xz --block-size`)",
            self.archive,
            "max_xz_block_bytes",
        )
    }

    fn stream_too_big(&self, limits: &Limits) -> FetchError {
        FetchError::new(
            codes::XZ_UNSUPPORTED,
            format!(
                "{}: the xz stream would unpack to more than {} bytes (limit `max_extracted_bytes`, with room for tar headers)",
                self.archive,
                stream_cap(limits)
            ),
            "an archive has a size limit, counted on what its blocks say they unpack to, so that a bomb is refused before it is decoded",
            "raise `Limits::max_extracted_bytes` if the archive is trusted",
            self.archive,
            "max_extracted_bytes",
        )
    }

    fn index(&mut self, records: &[(u64, u64)], flags: &[u8]) -> Result<(), FetchError> {
        // The indicator byte is behind us: the index is captured from it on.
        self.capture = Some(vec![0]);
        let start = self.pos - 1;
        let count = self.varint()?;
        if count != u64::try_from(records.len()).unwrap_or(u64::MAX) {
            return Err(self.bad(&format!(
                "has an index of {count} records for {} blocks",
                records.len()
            )));
        }
        for (number, (unpadded, unpacked)) in records.iter().enumerate() {
            let listed_unpadded = self.varint()?;
            let listed_unpacked = self.varint()?;
            if listed_unpadded != *unpadded || listed_unpacked != *unpacked {
                return Err(self.bad(&format!(
                    "has an index that disagrees with block {number}: it lists {listed_unpadded} bytes that unpack to {listed_unpacked}, the block has {unpadded} that unpack to {unpacked}"
                )));
            }
        }
        let padding = (4 - (self.pos - start) % 4) % 4;
        for byte in self.bytes(usize::try_from(padding).unwrap_or(0))? {
            if byte != 0 {
                return Err(self.bad("has an index with padding that is not zeros"));
            }
        }
        let covered = self.capture.take().unwrap_or_default();
        let crc = self.bytes(4)?;
        if crc != crc32(&covered).to_le_bytes() {
            return Err(self.bad("has an index that fails its CRC32"));
        }
        let size = self.pos - start;
        let footer = self.bytes(12)?;
        let (footer_crc, rest) = footer.split_at(4);
        let (stored, tail) = rest.split_at(6);
        if footer_crc != crc32(stored).to_le_bytes() {
            return Err(self.bad("has a footer that fails its CRC32"));
        }
        let (backward, footer_flags) = stored.split_at(4);
        let backward = u64::from(u32::from_le_bytes([
            backward.first().copied().unwrap_or_default(),
            backward.get(1).copied().unwrap_or_default(),
            backward.get(2).copied().unwrap_or_default(),
            backward.get(3).copied().unwrap_or_default(),
        ]));
        if (backward + 1) * 4 != size {
            return Err(self.bad("has a footer that disagrees with the index about its size"));
        }
        if footer_flags != flags {
            return Err(self.bad("has a footer whose flags are not those of the header"));
        }
        if tail != FOOTER_MAGIC {
            return Err(self.bad("does not end with the xz footer magic"));
        }
        if self.pos != self.len {
            return Err(self.bad(
                "is followed by more data (padding, or another stream): only one stream is read",
            ));
        }
        Ok(())
    }
}

/// The variable-length numbers of a block header.
struct Fields<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Fields<'_> {
    fn varint(&mut self, walker: &Walker<'_>) -> Result<u64, FetchError> {
        let mut value = 0_u64;
        for shift in 0..9 {
            let byte = self
                .bytes
                .get(self.at)
                .copied()
                .ok_or_else(|| walker.bad("has a block header that ends inside a number"))?;
            self.at += 1;
            value |= u64::from(byte & 0x7f) << (7 * shift);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(walker.bad("has a block header with a number that is too long"))
    }
}

/// CRC32 as xz uses it (IEEE 802.3, reflected).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
