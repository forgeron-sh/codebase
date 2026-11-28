//! The three archive formats, read entry by entry and handed to the [`Extractor`]. No library
//! unpacks anything: each entry is looked at, checked and written by this crate.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};

use flate2::bufread::GzDecoder;

use super::path::{Parsed, parse, show};
use super::records::Records;
use super::state::{Extractor, Failure};
use super::zipdir;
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
    let mut reader = Capped {
        inner: GzDecoder::new(BufReader::new(file)),
        read: 0,
        cap: stream_cap(limits),
        failure: failure.clone(),
        archive: archive.to_owned(),
    };
    let extractor = tar_entries(&mut reader, limits, archive, extractor, failure)?;
    // The decoder reads one gzip member, and the `tar` crate stops at the end blocks. What is
    // left of the member is read through the cap; another member after it is bytes nobody
    // would check, which other readers (`tar xzf`) extract.
    io::copy(&mut reader, &mut io::sink()).map_err(|e| extractor.read_error(&e))?;
    let rest = reader
        .inner
        .get_mut()
        .fill_buf()
        .map_err(|e| extractor.read_error(&e))?;
    if rest.starts_with(&[0x1f, 0x8b]) {
        return Err(extractor.unreadable(
            "a second gzip member follows the first: only one is read, and other readers would extract the rest",
        ));
    }
    extractor.finish()
}

/// Reads the entries of a tar and writes them; the links are left to [`Extractor::finish`].
fn tar_entries<'e, R: Read>(
    reader: R,
    limits: &Limits,
    archive: &str,
    mut extractor: Extractor<'e>,
    failure: &Failure,
) -> Result<Extractor<'e>, FetchError> {
    // The `tar` crate holds a long name, a long link or a pax record whole in memory: they are
    // measured before it sees them. A legitimate one is a path or a few keys; the limit follows
    // the path limit, and is never above sixteen times it (64 KiB at least).
    let ceiling =
        u64::try_from(limits.max_path_bytes.saturating_mul(16).max(64 * 1024)).unwrap_or(u64::MAX);
    let record_limit = limits.max_record_bytes.min(ceiling);
    let reader = Records::new(
        reader,
        record_limit,
        limits.max_names_bytes,
        failure.clone(),
        archive,
    );
    let mut tar = tar::Archive::new(reader);
    let entries = tar.entries().map_err(|e| extractor.read_error(&e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| extractor.read_error(&e))?;
        let kind = entry.header().entry_type();
        let raw = entry.path_bytes().into_owned();
        // A pax global record, or the root of the archive, writes nothing, and costs a header
        // all the same: it counts as an entry.
        if kind.is_pax_global_extensions() {
            extractor.count(&show(&raw))?;
            continue;
        }
        let Some(path) = parse(&raw, kind.is_dir(), limits, archive)? else {
            extractor.count(&show(&raw))?;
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
    Ok(extractor)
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
    mut file: File,
    limits: &Limits,
    archive: &str,
    mut extractor: Extractor<'_>,
) -> Result<(), FetchError> {
    // Before the reader allocates for the entries the end record claims and loads the central
    // directory.
    zipdir::check(&mut file, limits, archive)?;
    // The layout `zipdir` accepted has no prefix: the reader is told so, and looks nowhere else.
    let config = zip::read::Config {
        archive_offset: zip::read::ArchiveOffset::Known(0),
    };
    let mut zip = zip::ZipArchive::with_config(config, file)
        .map_err(|e| extractor.unreadable(&e.to_string()))?;
    // The reader keeps one entry per name and hides the others: a repeated name cannot be
    // compared with the earlier entry, so it is refused.
    if zip.has_duplicate_names() {
        return Err(extractor.duplicate_names());
    }
    // Entries that share bytes (one local header for many names, one stream read again and
    // again) would make the bytes read, and the time, grow with the entries and not with the
    // file: each byte of the file belongs to one entry at most.
    match zip.has_overlapping_entries() {
        Ok(false) => {}
        Ok(true) => {
            return Err(extractor.unreadable(
                "its entries overlap: two of them share a local header or data, or one runs into the central directory",
            ));
        }
        Err(error) => return Err(extractor.unreadable(&error.to_string())),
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
            extractor.count(&show(&raw))?;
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
