//! Archives written by hand, byte by byte, so that a test can say what no archive tool would:
//! absolute paths, `..`, NUL, backslashes, links that escape, device files, lying headers.

use std::io::Write;

use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder};

/// One entry of a tar archive.
#[derive(Clone)]
pub struct T {
    pub name: Vec<u8>,
    pub flag: u8,
    pub mode: u32,
    pub data: Vec<u8>,
    pub link: Vec<u8>,
    /// Write the size field in the GNU base-256 form instead of octal text.
    pub binary_size: bool,
    /// Write the old GNU magic (`ustar  `) instead of the POSIX one.
    pub gnu: bool,
}

impl T {
    pub fn file(name: &str, data: &[u8]) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            flag: b'0',
            mode: 0o644,
            data: data.to_vec(),
            link: Vec::new(),
            binary_size: false,
            gnu: false,
        }
    }

    pub fn dir(name: &str) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            flag: b'5',
            mode: 0o755,
            data: Vec::new(),
            link: Vec::new(),
            binary_size: false,
            gnu: false,
        }
    }

    pub fn symlink(name: &str, target: &str) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            flag: b'2',
            mode: 0o777,
            data: Vec::new(),
            link: target.as_bytes().to_vec(),
            binary_size: false,
            gnu: false,
        }
    }

    pub fn hard_link(name: &str, target: &str) -> Self {
        Self {
            flag: b'1',
            ..Self::symlink(name, target)
        }
    }

    /// An entry of another type: `3` character device, `4` block device, `6` FIFO.
    pub fn special(name: &str, flag: u8) -> Self {
        Self {
            flag,
            ..Self::file(name, b"")
        }
    }

    pub fn raw_name(name: &[u8], data: &[u8]) -> Self {
        Self {
            name: name.to_vec(),
            ..Self::file("", data)
        }
    }

    pub fn mode(mut self, mode: u32) -> Self {
        self.mode = mode;
        self
    }

    pub fn binary(mut self) -> Self {
        self.binary_size = true;
        self
    }

    pub fn gnu(mut self) -> Self {
        self.gnu = true;
        self
    }
}

fn octal(value: u64, width: usize) -> Vec<u8> {
    let mut text = format!("{value:0width$o}", width = width - 1).into_bytes();
    text.push(0);
    text
}

fn put(block: &mut [u8; 512], at: usize, bytes: &[u8]) {
    for (offset, byte) in bytes.iter().enumerate() {
        if let Some(slot) = block.get_mut(at + offset) {
            *slot = *byte;
        }
    }
}

/// The size field of a header in the GNU base-256 form.
pub fn base256(size: u64) -> Vec<u8> {
    let mut field = vec![0_u8; 4];
    field.extend_from_slice(&size.to_be_bytes());
    if let Some(first) = field.first_mut() {
        *first = 0x80;
    }
    field
}

fn header(name: &[u8], flag: u8, mode: u32, size: u64, link: &[u8]) -> [u8; 512] {
    header_with_field(name, flag, mode, &octal(size, 12), link)
}

fn header_with_field(
    name: &[u8],
    flag: u8,
    mode: u32,
    size_field: &[u8],
    link: &[u8],
) -> [u8; 512] {
    let mut block = [0_u8; 512];
    put(
        &mut block,
        0,
        name.get(..name.len().min(99)).unwrap_or_default(),
    );
    put(&mut block, 100, &octal(u64::from(mode), 8));
    put(&mut block, 108, &octal(0, 8));
    put(&mut block, 116, &octal(0, 8));
    put(&mut block, 124, size_field);
    put(&mut block, 136, &octal(0, 12));
    put(&mut block, 148, b"        ");
    put(&mut block, 156, &[flag]);
    put(
        &mut block,
        157,
        link.get(..link.len().min(99)).unwrap_or_default(),
    );
    put(&mut block, 257, b"ustar\0");
    put(&mut block, 263, b"00");
    seal(&mut block);
    block
}

/// Writes the checksum of a header into it.
fn seal(block: &mut [u8; 512]) {
    put(block, 148, b"        ");
    let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
    put(block, 148, format!("{sum:06o}\0 ").as_bytes());
}

fn padded(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(data);
    let rest = data.len() % 512;
    if rest != 0 {
        out.extend(std::iter::repeat_n(0_u8, 512 - rest));
    }
}

/// A tar archive of these entries. A name of 100 bytes or more, or with a NUL in it, is written
/// as a GNU long name, which a reader must hand back byte for byte; a link target of 100 bytes or
/// more as a GNU long link.
pub fn tar(entries: &[T]) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        out.extend_from_slice(&tar_entry(entry));
    }
    out.extend(std::iter::repeat_n(0_u8, 1024));
    out
}

/// One entry of a tar, with its long-name and long-link records, without the end blocks.
pub fn tar_entry(entry: &T) -> Vec<u8> {
    let mut out = Vec::new();
    for (flag, long, needed) in [
        (
            b'L',
            &entry.name,
            entry.name.len() > 99 || entry.name.contains(&0),
        ),
        (b'K', &entry.link, entry.link.len() > 99),
    ] {
        if needed {
            let mut long = long.clone();
            long.push(0);
            out.extend_from_slice(&header(
                b"././@LongLink",
                flag,
                0,
                u64::try_from(long.len()).unwrap_or(0),
                b"",
            ));
            padded(&mut out, &long);
        }
    }
    let size = u64::try_from(entry.data.len()).unwrap_or(0);
    let field = if entry.binary_size {
        base256(size)
    } else {
        octal(size, 12)
    };
    let mut block = header_with_field(&entry.name, entry.flag, entry.mode, &field, &entry.link);
    if entry.gnu {
        put(&mut block, 257, b"ustar  \0");
        seal(&mut block);
    }
    out.extend_from_slice(&block);
    padded(&mut out, &entry.data);
    out
}

/// Writes these entries as a tar.gz file, one at a time, so that a test can make an archive of
/// many entries without holding its tar.
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only the Linux-only memory tests use it")
)]
pub fn write_tar_gz(
    path: &std::path::Path,
    entries: &mut dyn Iterator<Item = T>,
) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut encoder = GzEncoder::new(std::io::BufWriter::new(file), Compression::default());
    for entry in entries {
        encoder.write_all(&tar_entry(&entry))?;
    }
    encoder.write_all(&[0_u8; 1024])?;
    encoder.finish()?.flush()
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    // Writing to a `Vec` does not fail.
    drop(encoder.write_all(bytes));
    encoder.finish().unwrap_or_default()
}

/// Replaces the `ISIZE` trailer of a gzip stream, the size it claims to unpack to.
pub fn claim_gzip_size(gz: &mut [u8], claimed: u32) {
    let end = gz.len();
    for (offset, byte) in claimed.to_le_bytes().iter().enumerate() {
        if let Some(slot) = gz.get_mut(end - 4 + offset) {
            *slot = *byte;
        }
    }
}

/// One entry of a zip archive.
#[derive(Clone)]
pub struct Z {
    pub name: Vec<u8>,
    pub data: Vec<u8>,
    /// The Unix `st_mode`, in the external attributes; `None` for an archive made on another
    /// system.
    pub mode: Option<u32>,
    pub deflate: bool,
    /// The uncompressed size the headers claim, when it is not the real one.
    pub claimed: Option<u32>,
    /// The extra field of the central directory header.
    pub central_extra: Vec<u8>,
}

impl Z {
    pub fn file(name: &str, data: &[u8]) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            data: data.to_vec(),
            mode: Some(0o100_644),
            deflate: false,
            claimed: None,
            central_extra: Vec::new(),
        }
    }

    pub fn dir(name: &str) -> Self {
        Self {
            mode: Some(0o040_755),
            ..Self::file(name, b"")
        }
    }

    pub fn symlink(name: &str, target: &str) -> Self {
        Self {
            mode: Some(0o120_777),
            ..Self::file(name, target.as_bytes())
        }
    }

    pub fn raw_name(name: &[u8], data: &[u8]) -> Self {
        Self {
            name: name.to_vec(),
            ..Self::file("", data)
        }
    }

    /// An entry whose type bits are those of a device, FIFO or socket: `0o020_000`,
    /// `0o060_000`, `0o010_000` or `0o140_000`.
    pub fn special(name: &str, type_bits: u32) -> Self {
        Self {
            mode: Some(type_bits | 0o644),
            ..Self::file(name, b"")
        }
    }

    pub fn perm(mut self, perm: u32) -> Self {
        self.mode = self.mode.map(|mode| (mode & 0o170_000) | perm);
        self
    }

    pub fn no_unix_mode(mut self) -> Self {
        self.mode = None;
        self
    }

    pub fn deflated(mut self) -> Self {
        self.deflate = true;
        self
    }

    pub fn claiming(mut self, size: u32) -> Self {
        self.claimed = Some(size);
        self
    }

    /// An extra field of `len` bytes in the central directory header, of an id no reader knows.
    #[cfg_attr(
        not(target_os = "linux"),
        expect(dead_code, reason = "only the Linux-only memory tests use it")
    )]
    pub fn central_extra(mut self, len: u16) -> Self {
        let body = len.saturating_sub(4);
        let mut extra = vec![0x66, 0x66];
        extra.extend_from_slice(&body.to_le_bytes());
        extra.extend(std::iter::repeat_n(b'e', usize::from(body)));
        self.central_extra = extra;
        self
    }
}

pub fn crc32(data: &[u8]) -> u32 {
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

fn le16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn le32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub fn zip(entries: &[Z]) -> Vec<u8> {
    zip_with_end(entries, &End::Plain)
}

/// How a zip made by [`zip_with_end`] ends.
pub enum End {
    /// One end-of-central-directory record, at the very end of the file.
    Plain,
    /// The record, then these bytes that belong to no record.
    Trailing(Vec<u8>),
    /// The record twice.
    Twice,
    /// The record and a central directory size one byte larger than the directory: the
    /// directory does not end where the record starts.
    Gap,
    /// A ZIP64 end record and its locator before the plain one, which says to look there. The
    /// count and the directory size of the ZIP64 record are the real ones unless given.
    Zip64 {
        count: Option<u64>,
        size: Option<u64>,
    },
}

/// The local headers and data, then the central directory: (bytes, directory offset, directory
/// size, entries).
fn zip_body(entries: &[Z]) -> (Vec<u8>, u64, u64, u64) {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for entry in entries {
        let (method, stored): (u16, Vec<u8>) = if entry.deflate {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            drop(encoder.write_all(&entry.data));
            (8, encoder.finish().unwrap_or_default())
        } else {
            (0, entry.data.clone())
        };
        let crc = crc32(&entry.data);
        let compressed = u32::try_from(stored.len()).unwrap_or(0);
        let size = entry
            .claimed
            .unwrap_or_else(|| u32::try_from(entry.data.len()).unwrap_or(0));
        let name_len = u16::try_from(entry.name.len()).unwrap_or(u16::MAX);
        let offset = u32::try_from(out.len()).unwrap_or(0);

        le32(&mut out, 0x0403_4b50);
        le16(&mut out, 20);
        le16(&mut out, 0);
        le16(&mut out, method);
        le16(&mut out, 0);
        le16(&mut out, 0x21);
        le32(&mut out, crc);
        le32(&mut out, compressed);
        le32(&mut out, size);
        le16(&mut out, name_len);
        le16(&mut out, 0);
        out.extend_from_slice(&entry.name);
        out.extend_from_slice(&stored);

        le32(&mut central, 0x0201_4b50);
        // Made by Unix when there are Unix attributes, by FAT when there are none.
        le16(
            &mut central,
            if entry.mode.is_some() {
                3 << 8 | 20
            } else {
                20
            },
        );
        le16(&mut central, 20);
        le16(&mut central, 0);
        le16(&mut central, method);
        le16(&mut central, 0);
        le16(&mut central, 0x21);
        le32(&mut central, crc);
        le32(&mut central, compressed);
        le32(&mut central, size);
        le16(&mut central, name_len);
        le16(
            &mut central,
            u16::try_from(entry.central_extra.len()).unwrap_or(u16::MAX),
        );
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le32(&mut central, entry.mode.map_or(0, |mode| mode << 16));
        le32(&mut central, offset);
        central.extend_from_slice(&entry.name);
        central.extend_from_slice(&entry.central_extra);
    }
    let central_offset = u64::try_from(out.len()).unwrap_or(0);
    let central_size = u64::try_from(central.len()).unwrap_or(0);
    out.extend_from_slice(&central);
    (
        out,
        central_offset,
        central_size,
        u64::try_from(entries.len()).unwrap_or(0),
    )
}

/// The end-of-central-directory record.
pub fn end_record(count: u16, size: u32, offset: u32) -> Vec<u8> {
    let mut out = Vec::new();
    le32(&mut out, 0x0605_4b50);
    le16(&mut out, 0);
    le16(&mut out, 0);
    le16(&mut out, count);
    le16(&mut out, count);
    le32(&mut out, size);
    le32(&mut out, offset);
    le16(&mut out, 0);
    out
}

/// The ZIP64 end record at `at`, its locator and a plain end record that points to it.
pub fn zip64_end(at: u64, count: u64, size: u64, offset: u64) -> Vec<u8> {
    let mut out = Vec::new();
    le32(&mut out, 0x0606_4b50);
    out.extend_from_slice(&44_u64.to_le_bytes());
    le16(&mut out, 45);
    le16(&mut out, 45);
    le32(&mut out, 0);
    le32(&mut out, 0);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    le32(&mut out, 0x0706_4b50);
    le32(&mut out, 0);
    out.extend_from_slice(&at.to_le_bytes());
    le32(&mut out, 1);
    out.extend_from_slice(&end_record(u16::MAX, u32::MAX, u32::MAX));
    out
}

pub fn zip_with_end(entries: &[Z], end: &End) -> Vec<u8> {
    let (mut out, offset, size, count) = zip_body(entries);
    let plain = end_record(
        u16::try_from(count).unwrap_or(u16::MAX),
        u32::try_from(size).unwrap_or(u32::MAX),
        u32::try_from(offset).unwrap_or(u32::MAX),
    );
    match end {
        End::Plain => out.extend_from_slice(&plain),
        End::Trailing(bytes) => {
            out.extend_from_slice(&plain);
            out.extend_from_slice(bytes);
        }
        End::Twice => {
            out.extend_from_slice(&plain);
            out.extend_from_slice(&plain);
        }
        End::Gap => out.extend_from_slice(&end_record(
            u16::try_from(count).unwrap_or(u16::MAX),
            u32::try_from(size + 1).unwrap_or(u32::MAX),
            u32::try_from(offset).unwrap_or(u32::MAX),
        )),
        End::Zip64 {
            count: claimed_count,
            size: claimed_size,
        } => {
            let at = u64::try_from(out.len()).unwrap_or(0);
            out.extend_from_slice(&zip64_end(
                at,
                claimed_count.unwrap_or(count),
                claimed_size.unwrap_or(size),
                offset,
            ));
        }
    }
    out
}

/// Writes a zip whose central directory claims `count` entries and a directory of `count` times
/// 46 bytes, with a ZIP64 end record, and nothing else: the file is sparse, about `count` times
/// 47 bytes long, so that a reader that believes the count before it reads anything allocates
/// for all of them (the `zip` crate trusts a count no larger than the directory's offset, or
/// its size over 46).
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only the Linux-only memory tests use it")
)]
pub fn write_claiming_zip64(path: &std::path::Path, count: u64) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom};
    let size = count * 46;
    let at = count + 4096 + size;
    let mut file = std::fs::File::create(path)?;
    file.set_len(at)?;
    file.seek(SeekFrom::Start(at))?;
    file.write_all(&zip64_end(at, count, size, at - size))?;
    file.flush()
}

/// Writes a zip of one local header named `x` whose data is `stream_bytes` of empty stored
/// deflate blocks (they unpack to nothing), and a central directory of `names` entries with
/// distinct names that all point to that one header.
pub fn write_shared_header_zip(
    path: &std::path::Path,
    names: usize,
    stream_bytes: u64,
) -> std::io::Result<()> {
    let blocks = stream_bytes / 5;
    let compressed = u32::try_from(blocks * 5).unwrap_or(u32::MAX);
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut local = Vec::new();
    le32(&mut local, 0x0403_4b50);
    le16(&mut local, 20);
    le16(&mut local, 0);
    le16(&mut local, 8);
    le16(&mut local, 0);
    le16(&mut local, 0x21);
    le32(&mut local, 0);
    le32(&mut local, compressed);
    le32(&mut local, 0);
    le16(&mut local, 1);
    le16(&mut local, 0);
    local.push(b'x');
    out.write_all(&local)?;
    let chunk: Vec<u8> = std::iter::repeat_n([0_u8, 0, 0, 0xff, 0xff], 65_536)
        .flatten()
        .collect();
    let mut left = blocks.saturating_sub(1);
    while left > 0 {
        let step = left.min(65_536);
        out.write_all(
            chunk
                .get(..usize::try_from(step * 5).unwrap_or(0))
                .unwrap_or_default(),
        )?;
        left -= step;
    }
    out.write_all(&[1, 0, 0, 0xff, 0xff])?;
    let central_offset = u32::try_from(local.len()).unwrap_or(0) + compressed;
    let mut central = Vec::new();
    for index in 0..names {
        let name = format!("n{index:05}");
        le32(&mut central, 0x0201_4b50);
        le16(&mut central, 3 << 8 | 20);
        le16(&mut central, 20);
        le16(&mut central, 0);
        le16(&mut central, 8);
        le16(&mut central, 0);
        le16(&mut central, 0x21);
        le32(&mut central, 0);
        le32(&mut central, compressed);
        le32(&mut central, 0);
        le16(&mut central, u16::try_from(name.len()).unwrap_or(0));
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le32(&mut central, 0o100_644 << 16);
        le32(&mut central, 0);
        central.extend_from_slice(name.as_bytes());
    }
    out.write_all(&central)?;
    out.write_all(&end_record(
        u16::try_from(names).unwrap_or(u16::MAX),
        u32::try_from(central.len()).unwrap_or(u32::MAX),
        central_offset,
    ))?;
    out.flush()
}

/// Writes a tar of one entry of this type, name and mode whose data is `size` bytes of zeros,
/// a megabyte at a time, so that a test can make an archive of gigabytes without holding it.
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only the Linux-only memory tests use it")
)]
pub fn write_big(
    out: &mut dyn Write,
    name: &str,
    flag: u8,
    mode: u32,
    size: u64,
) -> std::io::Result<()> {
    out.write_all(&header(name.as_bytes(), flag, mode, size, b""))?;
    let block = vec![0_u8; 1024 * 1024];
    let mut left = size;
    while left > 0 {
        let step = left.min(1024 * 1024);
        out.write_all(
            block
                .get(..usize::try_from(step).unwrap_or(0))
                .unwrap_or_default(),
        )?;
        left -= step;
    }
    let rest = usize::try_from(size % 512).unwrap_or(0);
    if rest != 0 {
        out.write_all(&vec![0_u8; 512 - rest])?;
    }
    out.write_all(&[0_u8; 1024])
}

/// A tar whose first entry is a record of `flag` that is `size` bytes long, as a gzip file.
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only the Linux-only memory tests use it")
)]
pub fn write_big_gz(
    path: &std::path::Path,
    name: &str,
    flag: u8,
    size: u64,
) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut encoder = GzEncoder::new(file, Compression::fast());
    write_big(&mut encoder, name, flag, 0o644, size)?;
    encoder.finish().map(drop)
}

/// The header of a GNU sparse entry that says more sparse headers follow (`isextended`, at byte
/// 482 of the old GNU header).
fn sparse_header() -> [u8; 512] {
    let mut block = header_with_field(b"sparse", b'S', 0o644, &octal(0, 12), b"");
    put(&mut block, 257, b"ustar  \0");
    put(&mut block, 482, &[1]);
    put(&mut block, 483, &octal(0, 12));
    seal(&mut block);
    block
}

/// A block of 21 sparse entries, each with an offset and a length of eleven `0` characters (a
/// length that is text, not an empty field), and the flag that another block follows.
fn sparse_block(extended: bool) -> [u8; 512] {
    let mut block = [0_u8; 512];
    for entry in 0..21 {
        put(&mut block, entry * 24, b"00000000000\0");
        put(&mut block, entry * 24 + 12, b"00000000000\0");
    }
    put(&mut block, 504, &[u8::from(extended)]);
    block
}

/// A gzip file of a GNU sparse entry followed by `blocks` extension headers (the shape that makes
/// the `tar` crate keep a record of every one of them), about `blocks` times 512 bytes unpacked.
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only the Linux-only memory tests use it")
)]
pub fn write_sparse_gz(path: &std::path::Path, blocks: u64) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut encoder = GzEncoder::new(file, Compression::fast());
    encoder.write_all(&sparse_header())?;
    for index in 0..blocks {
        encoder.write_all(&sparse_block(index + 1 < blocks))?;
    }
    encoder.write_all(&[0_u8; 1024])?;
    encoder.finish().map(drop)
}

/// A tar of a GNU sparse entry followed by `blocks` extension headers, in memory.
pub fn sparse_tar(blocks: u64) -> Vec<u8> {
    let mut out = sparse_header().to_vec();
    for index in 0..blocks {
        out.extend_from_slice(&sparse_block(index + 1 < blocks));
    }
    out.extend_from_slice(&[0_u8; 1024]);
    out
}

/// A tar of one regular file with an old GNU header whose `isextended` byte is set.
pub fn gnu_file_with_isextended(name: &str, data: &[u8]) -> Vec<u8> {
    let mut block = header(
        name.as_bytes(),
        b'0',
        0o644,
        u64::try_from(data.len()).unwrap_or(0),
        b"",
    );
    put(&mut block, 257, b"ustar  \0");
    put(&mut block, 482, &[1]);
    seal(&mut block);
    let mut out = block.to_vec();
    padded(&mut out, data);
    out.extend_from_slice(&[0_u8; 1024]);
    out
}

/// A tar of one regular file with a POSIX header whose prefix is 150 bytes long, so that the
/// byte at 482 is a letter of the prefix, which an old GNU header would call `isextended`. The
/// path is the prefix, a `/` and the name.
pub fn ustar_with_long_prefix(prefix: &str, name: &str, data: &[u8]) -> Vec<u8> {
    let mut block = header(
        name.as_bytes(),
        b'0',
        0o644,
        u64::try_from(data.len()).unwrap_or(0),
        b"",
    );
    put(&mut block, 345, prefix.as_bytes());
    seal(&mut block);
    let mut out = block.to_vec();
    padded(&mut out, data);
    out.extend_from_slice(&[0_u8; 1024]);
    out
}
