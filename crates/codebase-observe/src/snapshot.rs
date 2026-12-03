//! A snapshot of the listed paths of a repository: the metadata of each, never its content.
//!
//! Each path is looked at with `symlink_metadata` only: a link is recorded as a link (its target
//! text read with `read_link`, never followed), a FIFO, a socket or a device as `other`, and no
//! file is opened. Each directory component of a path is looked at once per snapshot: a path
//! below a component that is a link or not a directory is `under_link`, and nothing beneath that
//! component is looked at, so a link out of the repository is one entry.
//!
//! The entries are sorted by the bytes of their path and kept in chunks, so that
//! [`Snapshot::advance`] frees the snapshot before a task chunk by chunk as it takes the one
//! after: observe holds one full snapshot, the listing being read, and the changes.

use std::collections::VecDeque;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};

use crate::listing::{Listing, slice};
use crate::report::{Change, Kind};

/// How often, in listed paths, a snapshot asks whether the run was interrupted.
pub const INTERRUPT_EVERY: usize = 1_000;

/// The bytes one listed path takes in a snapshot, beside its text.
pub const ENTRY_BYTES: usize = std::mem::size_of::<Entry>();

/// The entries of one chunk.
const CHUNK: usize = 4_096;

/// A snapshot was stopped by an interrupt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interrupted;

/// What `symlink_metadata` tells of an entry: on Unix its inode, mode, size, and modification
/// and change times with their nanoseconds; on Windows its attributes (`mode`), size, last
/// write time (`mtime`) and creation time (`ctime`), in 100 ns units: `std` gives no change
/// time there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Fingerprint {
    inode: u64,
    size: u64,
    mtime: i64,
    ctime: i64,
    mode: u32,
    mtime_ns: u32,
    ctime_ns: u32,
}

#[cfg(unix)]
fn fingerprint(meta: &Metadata) -> Fingerprint {
    use std::os::unix::fs::MetadataExt;
    Fingerprint {
        inode: meta.ino(),
        size: meta.size(),
        mtime: meta.mtime(),
        ctime: meta.ctime(),
        mode: meta.mode(),
        mtime_ns: u32::try_from(meta.mtime_nsec()).unwrap_or(0),
        ctime_ns: u32::try_from(meta.ctime_nsec()).unwrap_or(0),
    }
}

#[cfg(windows)]
fn fingerprint(meta: &Metadata) -> Fingerprint {
    use std::os::windows::fs::MetadataExt;
    Fingerprint {
        inode: 0,
        size: meta.file_size(),
        mtime: i64::try_from(meta.last_write_time()).unwrap_or(i64::MAX),
        ctime: i64::try_from(meta.creation_time()).unwrap_or(i64::MAX),
        mode: meta.file_attributes(),
        mtime_ns: 0,
        ctime_ns: 0,
    }
}

#[cfg(not(any(unix, windows)))]
fn fingerprint(meta: &Metadata) -> Fingerprint {
    Fingerprint {
        size: meta.len(),
        ..Fingerprint::default()
    }
}

/// A span of a text of the snapshot: start and length.
type Span = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Listed, and not on the disk.
    Absent,
    UnderLink,
    File(Fingerprint),
    /// The target text is a span of the snapshot's targets.
    Link(Fingerprint, Span),
    Other(Fingerprint),
}

impl State {
    /// The kind of a present entry; `None` for an absent one or one below a link.
    fn present(self) -> Option<Kind> {
        match self {
            Self::File(_) => Some(Kind::File),
            Self::Link(..) => Some(Kind::Link),
            Self::Other(_) => Some(Kind::Other),
            Self::Absent | Self::UnderLink => None,
        }
    }

    fn kind(self) -> Option<Kind> {
        match self {
            Self::UnderLink => Some(Kind::UnderLink),
            Self::Absent | Self::File(_) | Self::Link(..) | Self::Other(_) => self.present(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    path: Span,
    state: State,
}

/// A path that changed between two snapshots, before the outputs are matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Repository-relative, `/`-separated bytes.
    pub path: Vec<u8>,
    pub change: Change,
    pub kind: Kind,
}

/// The state of every listed path at one moment.
#[derive(Debug, Default)]
pub struct Snapshot {
    /// The listing's text: the paths, separated by NUL bytes.
    paths: Vec<u8>,
    /// The target texts of the links.
    targets: Vec<u8>,
    /// The entries, sorted by path, in chunks of [`CHUNK`].
    chunks: VecDeque<Vec<Entry>>,
    entries: usize,
    looked_at: u64,
}

/// The repository path of `rel` under `root`.
#[cfg(unix)]
fn on_disk(root: &Path, rel: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    root.join(std::ffi::OsStr::from_bytes(rel))
}

/// The repository path of `rel` under `root`: git writes its paths in UTF-8 here.
#[cfg(not(unix))]
fn on_disk(root: &Path, rel: &[u8]) -> PathBuf {
    root.join(String::from_utf8_lossy(rel).as_ref())
}

#[cfg(unix)]
fn target_bytes(target: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    target.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn target_bytes(target: &Path) -> Vec<u8> {
    target.to_string_lossy().into_owned().into_bytes()
}

/// What a directory component is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Directory,
    /// A link, or not a directory: what is below it is `under_link`.
    Blocked,
    /// Not on the disk (or not readable): what is below it is absent.
    Missing,
}

/// The directory components of the last path looked at, each looked at once: the paths come
/// sorted, so the components they share are next to each other.
#[derive(Default)]
struct Dirs {
    /// The deepest component looked at.
    prefix: Vec<u8>,
    /// For each depth, where its component ends in `prefix`, and what it is.
    stack: Vec<(usize, Dir)>,
}

impl Dirs {
    /// What the components of `rel` say: the first that is not a directory, or `Directory`.
    fn check(&mut self, root: &Path, rel: &[u8], looked_at: &mut u64) -> Dir {
        let slashes = rel.iter().enumerate().filter(|(_, byte)| **byte == b'/');
        for (depth, (end, _)) in slashes.enumerate() {
            let component = rel.get(..end).unwrap_or_default();
            let known = self
                .stack
                .get(depth)
                .filter(|(known_end, _)| {
                    *known_end == end && self.prefix.get(..end) == Some(component)
                })
                .map(|(_, dir)| *dir);
            let dir = if let Some(dir) = known {
                dir
            } else {
                self.stack.truncate(depth);
                self.prefix.clear();
                self.prefix.extend_from_slice(component);
                *looked_at = looked_at.saturating_add(1);
                let dir = match fs::symlink_metadata(on_disk(root, component)) {
                    Ok(meta) if meta.file_type().is_dir() => Dir::Directory,
                    Ok(_) => Dir::Blocked,
                    Err(_) => Dir::Missing,
                };
                self.stack.push((end, dir));
                dir
            };
            if dir != Dir::Directory {
                return dir;
            }
        }
        Dir::Directory
    }
}

/// Takes the snapshot of a listing, entry by entry, for [`Snapshot::take`] and
/// [`Snapshot::advance`].
struct Taker<'a> {
    root: &'a Path,
    dirs: Dirs,
    snapshot: Snapshot,
    current: Vec<Entry>,
}

impl<'a> Taker<'a> {
    fn new(root: &'a Path, entries: usize) -> Self {
        Self {
            root,
            dirs: Dirs::default(),
            snapshot: Snapshot {
                entries,
                ..Snapshot::default()
            },
            current: Vec::with_capacity(CHUNK.min(entries)),
        }
    }

    /// Looks at `rel` (whose text is at `span`), records it and returns its state.
    fn look(&mut self, rel: &[u8], span: Span) -> State {
        let looked_at = &mut self.snapshot.looked_at;
        let state = match self.dirs.check(self.root, rel, looked_at) {
            Dir::Blocked => State::UnderLink,
            Dir::Missing => State::Absent,
            Dir::Directory => {
                let path = on_disk(self.root, rel);
                *looked_at = looked_at.saturating_add(1);
                match fs::symlink_metadata(&path) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::Absent,
                    // There, but not readable: recorded as such, with no fingerprint.
                    Err(_) => State::Other(Fingerprint::default()),
                    Ok(meta) => {
                        let print = fingerprint(&meta);
                        let kind = meta.file_type();
                        if kind.is_symlink() {
                            *looked_at = looked_at.saturating_add(1);
                            let target = fs::read_link(&path)
                                .map(|target| target_bytes(&target))
                                .unwrap_or_default();
                            let targets = &mut self.snapshot.targets;
                            let start = u32::try_from(targets.len()).unwrap_or(u32::MAX);
                            let len = u32::try_from(target.len()).unwrap_or(0);
                            targets.extend_from_slice(&target);
                            State::Link(print, (start, len))
                        } else if kind.is_file() {
                            State::File(print)
                        } else {
                            State::Other(print)
                        }
                    }
                }
            }
        };
        self.current.push(Entry { path: span, state });
        if self.current.len() >= CHUNK {
            let full = std::mem::replace(&mut self.current, Vec::with_capacity(CHUNK));
            self.snapshot.chunks.push_back(full);
        }
        state
    }

    fn finish(mut self) -> Snapshot {
        if !self.current.is_empty() {
            self.current.shrink_to_fit();
            self.snapshot.chunks.push_back(self.current);
        }
        self.snapshot.targets.shrink_to_fit();
        self.snapshot.chunks.shrink_to_fit();
        self.snapshot
    }
}

/// The entries of a snapshot in their order, as the diff reads them: consumed chunk by chunk,
/// or borrowed.
trait Entries {
    fn peek(&mut self) -> Option<Entry>;
    fn bump(&mut self);
}

/// Consumes the chunks of a snapshot: each one is freed once read.
struct Draining<'s> {
    chunks: &'s mut VecDeque<Vec<Entry>>,
    index: usize,
}

impl Entries for Draining<'_> {
    fn peek(&mut self) -> Option<Entry> {
        loop {
            let chunk = self.chunks.front()?;
            if let Some(entry) = chunk.get(self.index) {
                return Some(*entry);
            }
            self.chunks.pop_front();
            self.index = 0;
        }
    }

    fn bump(&mut self) {
        self.index += 1;
    }
}

/// Reads the chunks of a snapshot without changing them.
struct Borrowed<'s> {
    chunks: &'s VecDeque<Vec<Entry>>,
    chunk: usize,
    index: usize,
}

impl Entries for Borrowed<'_> {
    fn peek(&mut self) -> Option<Entry> {
        loop {
            let chunk = self.chunks.get(self.chunk)?;
            if let Some(entry) = chunk.get(self.index) {
                return Some(*entry);
            }
            self.chunk += 1;
            self.index = 0;
        }
    }

    fn bump(&mut self) {
        self.index += 1;
    }
}

/// One side of a comparison: the texts an entry's spans point into.
#[derive(Clone, Copy)]
struct Texts<'t> {
    paths: &'t [u8],
    targets: &'t [u8],
}

/// What changed for one path, from `before` to `after` (`None`: not listed).
fn compare(
    before: Option<(State, &[u8])>,
    after: Option<(State, &[u8])>,
) -> Option<(Change, Kind)> {
    let (b, b_target) = before.unwrap_or((State::Absent, &[]));
    let (a, a_target) = after.unwrap_or((State::Absent, &[]));
    match (b.present(), a.present()) {
        (None, None) => None,
        (None, Some(kind)) => Some((Change::Created, kind)),
        (Some(kind), None) => Some((
            Change::Removed,
            if a == State::UnderLink {
                Kind::UnderLink
            } else {
                kind
            },
        )),
        (Some(was), Some(kind)) if was != kind => Some((Change::TypeChanged, kind)),
        (Some(_), Some(kind)) => {
            let same = match (b, a) {
                (State::Link(x, _), State::Link(y, _)) => x == y && b_target == a_target,
                (State::File(x), State::File(y)) | (State::Other(x), State::Other(y)) => x == y,
                (
                    State::Absent
                    | State::UnderLink
                    | State::File(_)
                    | State::Link(..)
                    | State::Other(_),
                    _,
                ) => false,
            };
            (!same).then_some((Change::Modified, kind))
        }
    }
}

/// The target text of a state, in `texts`.
fn target_of<'t>(state: State, texts: Texts<'t>) -> &'t [u8] {
    match state {
        State::Link(_, span) => slice(texts.targets, span),
        State::Absent | State::UnderLink | State::File(_) | State::Other(_) => &[],
    }
}

/// Walks the entries before in step with the paths after, which come one at a time, sorted.
struct Merge<'t, E: Entries> {
    before: E,
    texts: Texts<'t>,
    out: Vec<Written>,
}

impl<E: Entries> Merge<'_, E> {
    fn change(&mut self, path: &[u8], found: Option<(Change, Kind)>) {
        if let Some((change, kind)) = found {
            self.out.push(Written {
                path: path.to_vec(),
                change,
                kind,
            });
        }
    }

    /// The paths before `path` that are gone, then `path` against its entry before, if any.
    fn next(&mut self, path: &[u8], after: State, after_target: &[u8]) {
        while let Some(entry) = self.before.peek() {
            let old = slice(self.texts.paths, entry.path);
            match old.cmp(path) {
                std::cmp::Ordering::Less => {
                    let found = compare(
                        Some((entry.state, target_of(entry.state, self.texts))),
                        None,
                    );
                    self.change(old, found);
                    self.before.bump();
                }
                std::cmp::Ordering::Equal => {
                    let found = compare(
                        Some((entry.state, target_of(entry.state, self.texts))),
                        Some((after, after_target)),
                    );
                    self.change(path, found);
                    self.before.bump();
                    return;
                }
                std::cmp::Ordering::Greater => break,
            }
        }
        let found = compare(None, Some((after, after_target)));
        self.change(path, found);
    }

    /// The paths left before, all gone; then the type changes.
    fn finish(mut self) -> Vec<Written> {
        while let Some(entry) = self.before.peek() {
            let old = slice(self.texts.paths, entry.path);
            let found = compare(
                Some((entry.state, target_of(entry.state, self.texts))),
                None,
            );
            self.change(old, found);
            self.before.bump();
        }
        type_changes(&mut self.out);
        self.out
    }
}

/// A path created where there was a directory (one of its files removed), or removed where a
/// directory now is (one of its files created), changed its type: a directory replaced by a
/// link, a link by a directory. `changes` is sorted by path.
fn type_changes(changes: &mut [Written]) {
    let mut turned = Vec::new();
    for (index, written) in changes.iter().enumerate() {
        let opposite = match written.change {
            Change::Created => Change::Removed,
            Change::Removed if written.kind != Kind::UnderLink => Change::Created,
            Change::Removed | Change::Modified | Change::TypeChanged => continue,
        };
        let mut prefix = written.path.clone();
        prefix.push(b'/');
        let start = changes.partition_point(|c| c.path.as_slice() < prefix.as_slice());
        let below = changes
            .get(start..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| c.path.starts_with(&prefix))
            .any(|c| c.change == opposite);
        if below {
            turned.push(index);
        }
    }
    for index in turned {
        if let Some(written) = changes.get_mut(index) {
            written.change = Change::TypeChanged;
        }
    }
}

impl Snapshot {
    /// The state of each path of `listing` under `root`. `interrupted` is asked before the
    /// first path and then every [`INTERRUPT_EVERY`] paths.
    ///
    /// # Errors
    ///
    /// `interrupted` said so.
    pub fn take(
        root: &Path,
        listing: Listing,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<Self, Interrupted> {
        let Listing { text, spans } = listing;
        let mut taker = Taker::new(root, spans.len());
        for (index, span) in spans.into_iter().enumerate() {
            if index % INTERRUPT_EVERY == 0 && interrupted() {
                return Err(Interrupted);
            }
            let rel = slice(&text, span);
            taker.look(rel, span);
        }
        let mut snapshot = taker.finish();
        snapshot.paths = text;
        Ok(snapshot)
    }

    /// The snapshot of `listing` that follows this one, and what changed between the two,
    /// sorted by path. This one is consumed, chunk by chunk, as the next is taken.
    ///
    /// # Errors
    ///
    /// `interrupted` said so.
    pub fn advance(
        mut self,
        root: &Path,
        listing: Listing,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<(Self, Vec<Written>), Interrupted> {
        let Listing { text, spans } = listing;
        let mut taker = Taker::new(root, spans.len());
        let mut merge = Merge {
            before: Draining {
                chunks: &mut self.chunks,
                index: 0,
            },
            texts: Texts {
                paths: &self.paths,
                targets: &self.targets,
            },
            out: Vec::new(),
        };
        for (index, span) in spans.into_iter().enumerate() {
            if index % INTERRUPT_EVERY == 0 && interrupted() {
                return Err(Interrupted);
            }
            let rel = slice(&text, span);
            let state = taker.look(rel, span);
            let target = target_of(
                state,
                Texts {
                    paths: &text,
                    targets: &taker.snapshot.targets,
                },
            );
            merge.next(rel, state, target);
        }
        let written = merge.finish();
        let mut next = taker.finish();
        next.paths = text;
        Ok((next, written))
    }

    /// The number of listed paths.
    #[must_use]
    pub fn entries(&self) -> usize {
        self.entries
    }

    /// The bytes of path text, the separators included.
    #[must_use]
    pub fn path_bytes(&self) -> usize {
        self.paths.len()
    }

    /// The number of `symlink_metadata` and `read_link` calls the snapshot made.
    #[must_use]
    pub fn looked_at(&self) -> u64 {
        self.looked_at
    }

    /// The bytes the snapshot holds, by capacity: its entries, its chunks, its path and target
    /// texts.
    #[must_use]
    pub fn approx_bytes(&self) -> usize {
        let entries: usize = self
            .chunks
            .iter()
            .map(|chunk| chunk.capacity().saturating_mul(ENTRY_BYTES))
            .sum();
        entries
            .saturating_add(
                self.chunks
                    .capacity()
                    .saturating_mul(std::mem::size_of::<Vec<Entry>>()),
            )
            .saturating_add(self.paths.capacity())
            .saturating_add(self.targets.capacity())
    }

    /// What the snapshot recorded of `path`: `None` when it is not listed or absent.
    #[must_use]
    pub fn kind(&self, path: &str) -> Option<Kind> {
        self.chunks
            .iter()
            .flatten()
            .find(|entry| slice(&self.paths, entry.path) == path.as_bytes())
            .and_then(|entry| entry.state.kind())
    }
}

/// What changed from `before` to `after`, sorted by path.
#[must_use]
pub fn diff(before: &Snapshot, after: &Snapshot) -> Vec<Written> {
    let mut merge = Merge {
        before: Borrowed {
            chunks: &before.chunks,
            chunk: 0,
            index: 0,
        },
        texts: Texts {
            paths: &before.paths,
            targets: &before.targets,
        },
        out: Vec::new(),
    };
    for entry in after.chunks.iter().flatten() {
        let path = slice(&after.paths, entry.path);
        let target = target_of(
            entry.state,
            Texts {
                paths: &after.paths,
                targets: &after.targets,
            },
        );
        merge.next(path, entry.state, target);
    }
    merge.finish()
}
