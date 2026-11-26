//! The three archive formats, read entry by entry and handed to the [`Extractor`]. No library
//! unpacks anything: each entry is looked at, checked and written by this crate.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use flate2::read::GzDecoder;

use super::path::{Parsed, parse};
use super::records::Records;
use super::state::{Extractor, Failure};
use crate::error::{FetchError, codes};
use crate::limits::Limits;

/// A reader that stops, and says why, when the decompressed stream goes over a cap. It guards
/// what no entry accounts for: the headers, long names and padding of a bomb.
struct Capped<R> {
    inner: R,
    read: u64,
    cap: u64,
    failure: Failure,
    archive: String,
}

impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read = self
            .read
            .saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        if self.read > self.cap {
            self.failure.record(FetchError::new(
                codes::LIMIT_EXTRACTED,
                format!(
                    "{} unpacks to more than {} bytes (limit `max_extracted_bytes`)",
                    self.archive, self.cap
                ),
                "an archive has a size limit, counted on the bytes it really produces, so that a bomb cannot fill the disk",
                "raise `Limits::max_extracted_bytes` if the archive is trusted",
                self.archive.as_str(),
                "max_extracted_bytes",
            ));
            return Err(io::Error::other("the unpacked size is over the limit"));
        }
        Ok(n)
    }
}

/// The most a tar stream may unpack to: the bytes of its files, and the headers and padding
/// that go with them.
pub(super) fn stream_cap(limits: &Limits) -> u64 {
    limits
        .max_extracted_bytes
        .saturating_add(limits.max_entries.saturating_mul(1536))
        .saturating_add(1024 * 1024)
}

pub(super) fn tar_gz(
    file: File,
    limits: &Limits,
    archive: &str,
    extractor: Extractor<'_>,
    failure: &Failure,
) -> Result<(), FetchError> {
    let reader = Capped {
        inner: GzDecoder::new(BufReader::new(file)),
        read: 0,
        cap: stream_cap(limits),
        failure: failure.clone(),
        archive: archive.to_owned(),
    };
    tar_entries(reader, limits, archive, extractor, failure)
}

pub(super) fn tar_xz(
    file: File,
    limits: &Limits,
    archive: &str,
    extractor: Extractor<'_>,
    failure: &Failure,
) -> Result<(), FetchError> {
    // The structure of the stream is read first: `lzma-rs` holds a whole block in memory before it
    // writes a byte, so no block is decoded that the stream does not show to be within the limits
    // (`max_xz_block_bytes`, and the cap of the decompressed stream).
    super::xzscan::scan(&file, limits, archive)?;
    // `lzma-rs` decodes into a writer: a thread feeds the reader that `tar` pulls from, through a
    // channel that holds a few 64 KiB parts, so nothing is spooled to disk. The decoder runs ahead
    // of the entries by at most the block it is decoding, which the scan has bounded; when the
    // reader is dropped the thread stops at its next part.
    thread::scope(|scope| {
        let (sender, receiver) = sync_channel::<Message>(4);
        scope.spawn(move || decode_xz(file, &sender));
        let reader = Capped {
            inner: Channel {
                receiver,
                block: Vec::new(),
                at: 0,
                done: false,
                failure: failure.clone(),
                archive: archive.to_owned(),
            },
            read: 0,
            cap: stream_cap(limits),
            failure: failure.clone(),
            archive: archive.to_owned(),
        };
        tar_entries(reader, limits, archive, extractor, failure)
    })
}

enum Message {
    Block(Vec<u8>),
    Done(Result<(), String>),
}

struct ChannelWriter<'a> {
    sender: &'a SyncSender<Message>,
    block: Vec<u8>,
}

impl ChannelWriter<'_> {
    fn send_block(&mut self) -> io::Result<()> {
        if self.block.is_empty() {
            return Ok(());
        }
        let block = std::mem::take(&mut self.block);
        self.sender
            .send(Message::Block(block))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the reader went away"))
    }
}

impl io::Write for ChannelWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // A whole block arrives in one call: it goes on in parts, not as one more copy of it.
        for part in buf.chunks(64 * 1024) {
            self.block.extend_from_slice(part);
            if self.block.len() >= 64 * 1024 {
                self.send_block()?;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.send_block()
    }
}

fn decode_xz(file: File, sender: &SyncSender<Message>) {
    let mut input = BufReader::new(file);
    let mut output = ChannelWriter {
        sender,
        block: Vec::new(),
    };
    // A decoder that panics on hostile input is an unreadable archive, not a crash.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        lzma_rs::xz_decompress(&mut input, &mut output).map_err(|e| e.to_string())
    }));
    let outcome = match outcome {
        Ok(Ok(())) => io::Write::flush(&mut output).map_err(|e| e.to_string()),
        Ok(Err(error)) => Err(error),
        Err(_) => Err("the xz decoder failed on this stream".to_owned()),
    };
    // When the reader is gone nobody is waiting for the end.
    drop(sender.send(Message::Done(outcome)));
}

struct Channel {
    receiver: Receiver<Message>,
    block: Vec<u8>,
    at: usize,
    done: bool,
    failure: Failure,
    archive: String,
}

impl Read for Channel {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(rest) = self.block.get(self.at..)
                && !rest.is_empty()
            {
                let n = rest.len().min(buf.len());
                let (head, _) = rest.split_at(n);
                buf.get_mut(..n)
                    .ok_or_else(|| io::Error::other("short buffer"))?
                    .copy_from_slice(head);
                self.at += n;
                return Ok(n);
            }
            if self.done {
                return Ok(0);
            }
            match self.receiver.recv() {
                Ok(Message::Block(block)) => {
                    self.block = block;
                    self.at = 0;
                }
                Ok(Message::Done(Ok(()))) => self.done = true,
                Ok(Message::Done(Err(detail))) => {
                    self.failure.record(FetchError::new(
                        codes::ARCHIVE_UNREADABLE,
                        format!("cannot read {}: {detail}", self.archive),
                        "an archive is extracted only when all of it is read: a truncated or corrupt one is not trusted",
                        "download the file again; if it fails again the release is broken, or uses an xz feature this crate does not read (a SHA-256 check)",
                        self.archive.as_str(),
                        "",
                    ));
                    return Err(io::Error::other(detail));
                }
                Err(_) => return Err(io::Error::other("the xz decoder stopped")),
            }
        }
    }
}

fn tar_entries<R: Read>(
    reader: R,
    limits: &Limits,
    archive: &str,
    mut extractor: Extractor<'_>,
    failure: &Failure,
) -> Result<(), FetchError> {
    // The `tar` crate holds a long name, a long link or a pax record whole in memory: they are
    // measured before it sees them. A legitimate one is a path or a few keys; the limit follows
    // the path limit, and is never above sixteen times it (64 KiB at least).
    let ceiling =
        u64::try_from(limits.max_path_bytes.saturating_mul(16).max(64 * 1024)).unwrap_or(u64::MAX);
    let record_limit = limits.max_record_bytes.min(ceiling);
    let reader = Records::new(reader, record_limit, failure.clone(), archive);
    let mut tar = tar::Archive::new(reader);
    let entries = tar.entries().map_err(|e| extractor.read_error(&e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| extractor.read_error(&e))?;
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() {
            continue;
        }
        let raw = entry.path_bytes().into_owned();
        let Some(path) = parse(&raw, kind.is_dir(), limits, archive)? else {
            continue;
        };
        extractor.count(&path.shown)?;
        if kind.is_dir() {
            extractor.dir(&path)?;
        } else if kind.is_file() {
            let mode = entry.header().mode().ok();
            let size = entry.size();
            let produced = produced_by(&mut extractor, &path, mode, &mut entry)?;
            if produced != size {
                return Err(extractor.unreadable(&format!(
                    "the entry `{}` ends after {produced} bytes, its header says {size}",
                    path.shown
                )));
            }
        } else if kind.is_symlink() {
            let target = entry
                .link_name_bytes()
                .map(std::borrow::Cow::into_owned)
                .ok_or_else(|| {
                    extractor.unreadable(&format!("the link `{}` has no target", path.shown))
                })?;
            extractor.link(&path, &target)?;
        } else if kind.is_hard_link() {
            return Err(extractor.special(&path.shown, "it is a hard link", true));
        } else {
            return Err(extractor.special(
                &path.shown,
                "it is a device, a FIFO or an entry of a type that is not a file, a directory or a symlink",
                false,
            ));
        }
    }
    extractor.finish()
}

/// Writes a file entry and says how many bytes it really had.
fn produced_by(
    extractor: &mut Extractor<'_>,
    path: &Parsed,
    mode: Option<u32>,
    entry: &mut dyn Read,
) -> Result<u64, FetchError> {
    let mut counted = Counting {
        inner: entry,
        read: 0,
    };
    extractor.file(path, mode, &mut counted)?;
    Ok(counted.read)
}

struct Counting<'a> {
    inner: &'a mut dyn Read,
    read: u64,
}

impl Read for Counting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += u64::try_from(n).unwrap_or(u64::MAX);
        Ok(n)
    }
}

pub(super) fn zip(
    file: File,
    limits: &Limits,
    archive: &str,
    mut extractor: Extractor<'_>,
) -> Result<(), FetchError> {
    let mut zip = zip::ZipArchive::new(file).map_err(|e| extractor.unreadable(&e.to_string()))?;
    // The reader keeps one entry per name and hides the others: a repeated name cannot be
    // compared with the earlier entry, so it is refused.
    if zip.has_duplicate_names() {
        return Err(extractor.duplicate_names());
    }
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|e| extractor.unreadable(&e.to_string()))?;
        let raw = entry.name_raw().to_vec();
        // `unix_mode` clears setuid and setgid: the raw attributes are what the archive says.
        let mode =
            if matches!(entry.system(), zip::System::Unix) && entry.external_attributes() != 0 {
                Some(entry.external_attributes() >> 16)
            } else {
                entry.unix_mode()
            };
        // The type bits of the Unix mode, when the archive was made on Unix.
        let type_bits = mode.map_or(0, |mode| mode & 0o170_000);
        let is_dir = entry.is_dir() || type_bits == 0o040_000;
        let Some(path) = parse(&raw, is_dir, limits, archive)? else {
            continue;
        };
        extractor.count(&path.shown)?;
        if is_dir {
            extractor.dir(&path)?;
        } else if type_bits == 0o120_000 {
            let mut target = Vec::new();
            let cap = u64::try_from(limits.max_path_bytes).unwrap_or(u64::MAX);
            entry
                .by_ref()
                .take(cap.saturating_add(1))
                .read_to_end(&mut target)
                .map_err(|e| extractor.read_error(&e))?;
            if u64::try_from(target.len()).unwrap_or(u64::MAX) > cap {
                return Err(extractor.unreadable(&format!(
                    "the link `{}` has a target over {cap} bytes",
                    path.shown
                )));
            }
            extractor.link(&path, &target)?;
        } else if type_bits == 0 || type_bits == 0o100_000 {
            extractor.file(&path, mode, &mut entry)?;
        } else {
            return Err(extractor.special(
                &path.shown,
                "it is a device, a FIFO or a socket",
                false,
            ));
        }
    }
    extractor.finish()
}
