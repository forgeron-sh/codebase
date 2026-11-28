//! A reader that sits between the decompressor and the `tar` crate and measures the records
//! that the crate would hold whole in memory.
//!
//! The `tar` crate reads a GNU long name (`L`), a GNU long link (`K`) and a pax record (`x`, `g`)
//! into a `Vec` as big as the record says, and the only other bound on a stream is the cap of the
//! decompressed bytes, which is gigabytes. So the 512-byte headers are walked here, with the same
//! rules as the crate for where an entry ends (the size field in octal or base 256, the data
//! rounded up to 512), and a record over the record limit is refused before the crate sees its
//! header. Every byte is passed on unchanged.
//!
//! The framing has to be the crate's, or a record could hide where this reader sees data and the
//! crate sees a header. Two things move it or make the crate read more than it frames, and are
//! therefore refused at the header, before the crate reads anything further: a pax `size`
//! record, which overrides the size of the next entry, and a GNU sparse entry (type `S`), or any
//! old GNU header whose `isextended` byte is set, which the crate follows with extension headers
//! that are not entries and keeps a record of every one of them in memory. After the first block
//! of zeros, which is where the crate stops, nothing is looked at.

use std::io::{self, Read};

use super::path::show;
use super::state::Failure;
use crate::error::{FetchError, codes};

const BLOCK: usize = 512;

/// The records one pax header may hold.
pub(super) const MAX_PAX_RECORDS: usize = 64;

enum State {
    /// The next 512 bytes are a header.
    Header,
    /// This many bytes of an entry's data (rounded up to 512) go by.
    Data(u64),
    /// Nothing more is looked at.
    Pass,
}

pub(super) struct Records<R> {
    inner: R,
    limit: u64,
    /// Bytes of pax records (`x` and `g`) allowed in the whole archive, and seen so far.
    pax_budget: u64,
    pax_seen: u64,
    state: State,
    /// Bytes read from `inner` and not yet handed on.
    out: Vec<u8>,
    at: usize,
    failure: Failure,
    archive: String,
}

impl<R: Read> Records<R> {
    pub fn new(inner: R, limit: u64, pax_budget: u64, failure: Failure, archive: &str) -> Self {
        Self {
            inner,
            limit,
            pax_budget,
            pax_seen: 0,
            state: State::Header,
            out: Vec::new(),
            at: 0,
            failure,
            archive: archive.to_owned(),
        }
    }

    /// Appends to `out` until it holds `total` bytes or the stream ends. Returns the length.
    fn fill(&mut self, total: usize) -> io::Result<usize> {
        let mut chunk = [0_u8; 4096];
        while self.out.len() < total {
            let want = (total - self.out.len()).min(chunk.len());
            let buffer = chunk
                .get_mut(..want)
                .ok_or_else(|| io::Error::other("short buffer"))?;
            match self.inner.read(buffer) {
                Ok(0) => break,
                Ok(read) => self
                    .out
                    .extend_from_slice(chunk.get(..read).unwrap_or_default()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(self.out.len())
    }

    fn refuse(&self, error: FetchError) -> io::Error {
        self.failure.record(error);
        io::Error::other("a tar record was refused")
    }

    /// Looks at the header in `out` and says what follows it.
    fn header(&mut self) -> io::Result<()> {
        let head = self.out.get(..BLOCK).unwrap_or_default();
        if head.iter().all(|byte| *byte == 0) {
            self.state = State::Pass;
            return Ok(());
        }
        let flag = head.get(156).copied().unwrap_or_default();
        // An old GNU header has the magic `ustar  ` and a NUL; its byte 482 is `isextended`. In a
        // POSIX header the same byte is a letter of a long prefix, and means nothing of the kind.
        let gnu = head.get(257..265) == Some(b"ustar  \0".as_slice());
        if flag == b'S' || (gnu && head.get(482).is_some_and(|byte| *byte != 0)) {
            let name = head
                .get(..100)
                .unwrap_or_default()
                .split(|byte| *byte == 0)
                .next()
                .unwrap_or_default();
            return Err(self.refuse(self.sparse(&show(name))));
        }
        let Some(size) = head.get(124..136).and_then(size_of) else {
            // The `tar` crate fails on this header itself.
            self.state = State::Pass;
            return Ok(());
        };
        let Some(padded) = size
            .checked_add(BLOCK as u64 - 1)
            .map(|n| n & !(BLOCK as u64 - 1))
        else {
            self.state = State::Pass;
            return Ok(());
        };
        match flag {
            b'L' | b'K' | b'x' | b'g' => {
                if size > self.limit {
                    return Err(self.refuse(self.too_big(flag, size)));
                }
                if flag == b'x' || flag == b'g' {
                    // The `tar` crate goes through pax records at about 170 MB/s: their total is
                    // bounded, not only the size of each, or a stream of them up to its cap
                    // takes half a minute.
                    self.pax_seen = self.pax_seen.saturating_add(size);
                    if self.pax_seen > self.pax_budget {
                        return Err(self.refuse(self.pax_over()));
                    }
                }
                if flag == b'x' {
                    self.pax(size, padded)?;
                } else {
                    self.state = State::Data(padded);
                }
            }
            _ => self.state = State::Data(padded),
        }
        Ok(())
    }

    /// A pax record is small: it is read here, whole, to see whether it moves the framing.
    fn pax(&mut self, size: u64, padded: u64) -> io::Result<()> {
        let padded = usize::try_from(padded).map_err(|_| io::Error::other("a record too long"))?;
        let have = self.fill(BLOCK + padded)?;
        if have < BLOCK + padded {
            // Cut short: the crate reports it.
            self.state = State::Pass;
            return Ok(());
        }
        // The records, without the padding after them: the `tar` crate reads `size` bytes.
        let end = usize::try_from(size).map_or(0, |size| BLOCK.saturating_add(size));
        let data = self.out.get(BLOCK..end).unwrap_or_default();
        // The `tar` crate goes through every record of a pax header several times for the entry
        // that follows it: a header of thousands of tiny records costs that much time for each
        // entry, with no byte to show for it. A tool archive has a handful.
        let mut records = 0_usize;
        let mut overrides = false;
        for extension in tar::PaxExtensions::new(data) {
            records += 1;
            if records > MAX_PAX_RECORDS {
                return Err(self.refuse(FetchError::new(
                    codes::LIMIT_RECORD,
                    format!(
                        "cannot read {}: a pax header has more than {MAX_PAX_RECORDS} records",
                        self.archive
                    ),
                    "the `tar` crate reads every record of a pax header again and again for the entry that follows it, so their number is bounded to bound the time",
                    "do not install this archive: a tool archive has a few pax records per entry",
                    self.archive.as_str(),
                    "pax",
                )));
            }
            if extension.is_ok_and(|extension| extension.key_bytes() == b"size") {
                overrides = true;
            }
        }
        if overrides {
            return Err(self.refuse(FetchError::new(
                codes::ARCHIVE_UNREADABLE,
                format!(
                    "cannot read {}: a pax record sets `size`, which is not read",
                    self.archive
                ),
                "a pax `size` moves where the next entry starts, and the entries of a tool archive are read where their headers say they are",
                "do not install this archive: a tool archive does not need it",
                self.archive.as_str(),
                "",
            )));
        }
        self.state = State::Header;
        Ok(())
    }

    fn pax_over(&self) -> FetchError {
        FetchError::new(
            codes::LIMIT_INDEX,
            format!(
                "{}: its pax records are more than {} bytes in all (limit `max_names_bytes`)",
                self.archive, self.pax_budget
            ),
            "the `tar` crate parses every pax record, so their total has the limit of the names an extraction keeps, which bounds the time they take",
            "raise `Limits::max_names_bytes` if the archive is trusted",
            self.archive.as_str(),
            "max_names_bytes",
        )
    }

    fn sparse(&self, name: &str) -> FetchError {
        FetchError::new(
            codes::SPECIAL_FILE,
            format!(
                "the entry `{name}` of {}: it is a GNU sparse entry, or its header says that more sparse headers follow",
                self.archive
            ),
            "the `tar` crate keeps a record of every extension header of a sparse entry in memory, and a tool archive has no sparse file (design/07 section 6)",
            "do not install this archive",
            self.archive.as_str(),
            name,
        )
    }

    fn too_big(&self, flag: u8, size: u64) -> FetchError {
        let kind = match flag {
            b'L' => "GNU long name",
            b'K' => "GNU long link",
            b'x' => "pax",
            _ => "pax global",
        };
        FetchError::new(
            codes::LIMIT_RECORD,
            format!(
                "{}: a {kind} record of {size} bytes is over the limit of {} (limit `max_record_bytes`)",
                self.archive, self.limit
            ),
            "the `tar` crate holds a record whole in memory, and a path or a pax record is never that long",
            "raise `Limits::max_record_bytes` if the archive is trusted",
            self.archive.as_str(),
            "max_record_bytes",
        )
    }
}

/// The size field of a header, as the `tar` crate reads it: base 256 when the high bit of the
/// first byte is set (the last eight bytes), else octal text ended by a NUL.
fn size_of(field: &[u8]) -> Option<u64> {
    if field.first()? & 0x80 != 0 {
        let tail = field.get(field.len().checked_sub(8)?..)?;
        return Some(
            tail.iter()
                .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte)),
        );
    }
    let end = field
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(field.len());
    let text = std::str::from_utf8(field.get(..end)?).ok()?;
    u64::from_str_radix(text.trim(), 8).ok()
}

impl<R: Read> Read for Records<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(rest) = self.out.get(self.at..)
                && !rest.is_empty()
            {
                let n = rest.len().min(buf.len());
                buf.get_mut(..n)
                    .ok_or_else(|| io::Error::other("short buffer"))?
                    .copy_from_slice(rest.get(..n).unwrap_or_default());
                self.at += n;
                return Ok(n);
            }
            self.out.clear();
            self.at = 0;
            match self.state {
                State::Pass => return self.inner.read(buf),
                State::Data(0) => self.state = State::Header,
                State::Data(left) => {
                    let n = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
                    let target = buf
                        .get_mut(..n)
                        .ok_or_else(|| io::Error::other("short buffer"))?;
                    let read = self.inner.read(target)?;
                    self.state = State::Data(left - u64::try_from(read).unwrap_or(0));
                    return Ok(read);
                }
                State::Header => {
                    let have = self.fill(BLOCK)?;
                    if have == 0 {
                        return Ok(0);
                    }
                    if have < BLOCK {
                        // A header cut short: the crate reports it.
                        self.state = State::Pass;
                    } else {
                        self.header()?;
                    }
                }
            }
        }
    }
}
