//! What an extraction knows about the archive it is reading: the paths seen, the links to
//! create at the end, the counts. Every entry goes through here, whatever the archive format.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sha2::{Digest, Sha256};

use super::path::{Parsed, key};
use crate::error::{FetchError, codes, io_error};
use crate::limits::Limits;

/// A failure that happened inside a reader (a size limit, a decoder), kept so that the caller
/// returns it and not the generic I/O error the archive library wraps it in.
#[derive(Clone, Default)]
pub(super) struct Failure(Rc<RefCell<Option<FetchError>>>);

impl Failure {
    pub fn record(&self, error: FetchError) {
        let mut slot = self.0.borrow_mut();
        if slot.is_none() {
            *slot = Some(error);
        }
    }

    pub fn take(&self) -> Option<FetchError> {
        self.0.borrow_mut().take()
    }
}

enum Kind {
    Dir,
    /// The SHA-256 of the content, to tell a repeated entry from a different one.
    File(String),
    Link(String),
}

struct Node {
    /// The path as the archive spelled it, to tell `A` from `a`.
    spelling: String,
    kind: Kind,
}

struct PendingLink {
    comps: Vec<String>,
    target: String,
    shown: String,
}

/// The entries of one archive, checked one by one.
pub(super) struct Extractor<'a> {
    destination: &'a Path,
    limits: &'a Limits,
    archive: &'a str,
    failure: Failure,
    seen: HashMap<String, Node>,
    links: Vec<PendingLink>,
    entries: u64,
    bytes: u64,
}

const BUFFER: usize = 64 * 1024;

/// How many links a path may go through before it is taken for a loop.
const MAX_HOPS: u32 = 40;

impl<'a> Extractor<'a> {
    pub fn new(
        destination: &'a Path,
        limits: &'a Limits,
        archive: &'a str,
        failure: Failure,
    ) -> Self {
        Self {
            destination,
            limits,
            archive,
            failure,
            seen: HashMap::new(),
            links: Vec::new(),
            entries: 0,
            bytes: 0,
        }
    }

    /// The error for a read that failed: the failure a reader recorded, or an unreadable
    /// archive.
    pub fn read_error(&self, error: &io::Error) -> FetchError {
        self.failure
            .take()
            .unwrap_or_else(|| self.unreadable(&error.to_string()))
    }

    pub fn unreadable(&self, detail: &str) -> FetchError {
        FetchError::new(
            codes::ARCHIVE_UNREADABLE,
            format!("cannot read {}: {detail}", self.archive),
            "an archive is extracted only when all of it is read: a truncated or corrupt one is not trusted",
            "download the file again; if it fails again the release is broken",
            self.archive,
            "",
        )
    }

    fn refuse(
        &self,
        code: &'static str,
        shown: &str,
        what: &str,
        why: &str,
        fix: &str,
    ) -> FetchError {
        FetchError::new(
            code,
            format!("the entry `{shown}` of {}: {what}", self.archive),
            why,
            fix,
            self.archive,
            shown,
        )
    }

    /// Counts an entry against `max_entries`.
    pub fn count(&mut self, shown: &str) -> Result<(), FetchError> {
        self.entries += 1;
        if self.entries > self.limits.max_entries {
            return Err(self.refuse(
                codes::LIMIT_ENTRIES,
                shown,
                &format!(
                    "the archive has more than {} entries (limit `max_entries`)",
                    self.limits.max_entries
                ),
                "an archive has an entry limit so that a hostile one cannot exhaust the file system",
                "raise `Limits::max_entries` if the archive is trusted",
            ));
        }
        Ok(())
    }

    /// An entry that is a hard link, a device, a FIFO, a socket or a type this crate does not
    /// know.
    pub fn special(&self, shown: &str, what: &str, hard_link: bool) -> FetchError {
        self.refuse(
            if hard_link {
                codes::HARD_LINK
            } else {
                codes::SPECIAL_FILE
            },
            shown,
            what,
            "an archive of a tool holds files, directories and symlinks that stay inside it: hard links and device files are refused (design/07 section 6)",
            "do not install this archive",
        )
    }

    /// A file with a setuid or setgid bit.
    pub fn check_mode(&self, shown: &str, mode: Option<u32>) -> Result<(), FetchError> {
        if mode.is_some_and(|mode| mode & 0o6000 != 0) {
            return Err(self.refuse(
                codes::SETID,
                shown,
                "the file has a setuid or setgid bit",
                "a tool run by a developer must not become another user when it runs (design/07 section 6)",
                "do not install this archive",
            ));
        }
        Ok(())
    }

    /// The directories above `comps`, created as they are met.
    fn parents(&mut self, comps: &[String], shown: &str) -> Result<(), FetchError> {
        for end in 1..comps.len() {
            let prefix = comps.get(..end).unwrap_or_default();
            let folded = key(prefix);
            let spelling = prefix.join("/");
            match self.seen.get(&folded) {
                Some(node) => {
                    if node.spelling != spelling {
                        return Err(self.case_collision(shown, &node.spelling));
                    }
                    match node.kind {
                        Kind::Dir => {}
                        Kind::Link(_) => {
                            return Err(self.refuse(
                                codes::THROUGH_LINK,
                                shown,
                                &format!("it is written through the link `{spelling}` that the archive created"),
                                "a file written through a link of the same archive can land anywhere the link points (design/07 section 6)",
                                "do not install this archive",
                            ));
                        }
                        Kind::File(_) => {
                            return Err(self.duplicate(
                                shown,
                                &format!("`{spelling}` is a file, and a directory here"),
                            ));
                        }
                    }
                }
                None => {
                    self.make_dir(prefix)?;
                    self.seen.insert(
                        folded,
                        Node {
                            spelling,
                            kind: Kind::Dir,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn make_dir(&self, comps: &[String]) -> Result<(), FetchError> {
        let path = self.on_disk(comps);
        fs::create_dir(&path).map_err(|e| io_error("create", &path.display().to_string(), &e))
    }

    fn on_disk(&self, comps: &[String]) -> PathBuf {
        let mut path = self.destination.to_path_buf();
        for comp in comps {
            path.push(comp);
        }
        path
    }

    fn case_collision(&self, shown: &str, earlier: &str) -> FetchError {
        self.refuse(
            codes::CASE_COLLISION,
            shown,
            &format!("its path differs only by case from the earlier entry `{earlier}`"),
            "on a case-insensitive file system the two are one file, and the second would replace the first (design/07 section 6)",
            "do not install this archive",
        )
    }

    fn duplicate(&self, shown: &str, what: &str) -> FetchError {
        self.refuse(
            codes::DUPLICATE_ENTRY,
            shown,
            &format!("it is listed twice with different content: {what}"),
            "a path that means two things is how a hostile archive hides one from a reviewer",
            "do not install this archive",
        )
    }

    /// A zip whose central directory lists a name twice.
    pub fn duplicate_names(&self) -> FetchError {
        FetchError::new(
            codes::DUPLICATE_ENTRY,
            format!(
                "the central directory of {} lists a name more than once",
                self.archive
            ),
            "a path that means two things is how a hostile archive hides one from a reviewer, and the zip reader keeps only one of them",
            "do not install this archive",
            self.archive,
            "",
        )
    }

    pub fn dir(&mut self, path: &Parsed) -> Result<(), FetchError> {
        self.parents(&path.comps, &path.shown)?;
        let folded = key(&path.comps);
        let spelling = path.joined();
        match self.seen.get(&folded) {
            Some(node) if node.spelling != spelling => {
                Err(self.case_collision(&path.shown, &node.spelling))
            }
            Some(Node {
                kind: Kind::Dir, ..
            }) => Ok(()),
            Some(_) => Err(self.duplicate(&path.shown, "it is a directory here, and not earlier")),
            None => {
                self.make_dir(&path.comps)?;
                self.seen.insert(
                    folded,
                    Node {
                        spelling,
                        kind: Kind::Dir,
                    },
                );
                Ok(())
            }
        }
    }

    /// A regular file. Its bytes are counted as they are produced, whatever the archive says
    /// about their number.
    pub fn file(
        &mut self,
        path: &Parsed,
        mode: Option<u32>,
        content: &mut dyn Read,
    ) -> Result<(), FetchError> {
        self.check_mode(&path.shown, mode)?;
        self.parents(&path.comps, &path.shown)?;
        let folded = key(&path.comps);
        let spelling = path.joined();
        match self.seen.get(&folded) {
            Some(node) if node.spelling != spelling => {
                Err(self.case_collision(&path.shown, &node.spelling))
            }
            Some(Node {
                kind: Kind::File(earlier),
                ..
            }) => {
                let earlier = earlier.clone();
                let (hash, _) = self.copy(content, None, &path.shown)?;
                if hash == earlier {
                    Ok(())
                } else {
                    Err(self.duplicate(&path.shown, "the content differs from the earlier entry"))
                }
            }
            Some(_) => Err(self.duplicate(&path.shown, "it is a file here, and not earlier")),
            None => {
                let target = self.on_disk(&path.comps);
                let shown_path = target.display().to_string();
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .map_err(|e| io_error("create", &shown_path, &e))?;
                let (hash, _) = self.copy(content, Some(&mut file), &path.shown)?;
                file.flush()
                    .map_err(|e| io_error("write", &shown_path, &e))?;
                drop(file);
                set_mode(&target, mode.unwrap_or(0o644) & 0o1777)
                    .map_err(|e| io_error("set the mode of", &shown_path, &e))?;
                self.seen.insert(
                    folded,
                    Node {
                        spelling,
                        kind: Kind::File(hash),
                    },
                );
                Ok(())
            }
        }
    }

    /// Reads `content` to its end, writes it to `sink` when there is one, hashes it and counts
    /// it against `max_extracted_bytes`.
    fn copy(
        &mut self,
        content: &mut dyn Read,
        mut sink: Option<&mut File>,
        shown: &str,
    ) -> Result<(String, u64), FetchError> {
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; BUFFER];
        let mut produced = 0_u64;
        loop {
            let read = match content.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(self.read_error(&error)),
            };
            let chunk = buffer.get(..read).unwrap_or_default();
            let step = u64::try_from(read).unwrap_or(u64::MAX);
            produced += step;
            self.bytes = self.bytes.saturating_add(step);
            if self.bytes > self.limits.max_extracted_bytes {
                return Err(self.over_the_bytes(shown));
            }
            hasher.update(chunk);
            if let Some(file) = sink.as_deref_mut() {
                file.write_all(chunk)
                    .map_err(|e| io_error("write", shown, &e))?;
            }
        }
        let mut hash = String::with_capacity(64);
        for byte in hasher.finalize().iter() {
            hash.push_str(&format!("{byte:02x}"));
        }
        Ok((hash, produced))
    }

    fn over_the_bytes(&self, shown: &str) -> FetchError {
        self.refuse(
            codes::LIMIT_EXTRACTED,
            shown,
            &format!(
                "the archive produced more than {} bytes (limit `max_extracted_bytes`)",
                self.limits.max_extracted_bytes
            ),
            "an archive has a size limit, counted on the bytes it really produces, so that a bomb cannot fill the disk",
            "raise `Limits::max_extracted_bytes` if the archive is trusted",
        )
    }

    /// A symlink: checked now as far as its text goes, created when every file is written.
    pub fn link(&mut self, path: &Parsed, target: &[u8]) -> Result<(), FetchError> {
        let target = self.check_target(path, target)?;
        self.parents(&path.comps, &path.shown)?;
        let folded = key(&path.comps);
        let spelling = path.joined();
        match self.seen.get(&folded) {
            Some(node) if node.spelling != spelling => {
                Err(self.case_collision(&path.shown, &node.spelling))
            }
            Some(Node {
                kind: Kind::Link(earlier),
                ..
            }) if *earlier == target => Ok(()),
            Some(_) => Err(self.duplicate(
                &path.shown,
                "it is a link here, and not earlier, or points elsewhere",
            )),
            None => {
                self.seen.insert(
                    folded,
                    Node {
                        spelling,
                        kind: Kind::Link(target.clone()),
                    },
                );
                self.links.push(PendingLink {
                    comps: path.comps.clone(),
                    target,
                    shown: path.shown.clone(),
                });
                Ok(())
            }
        }
    }

    fn outside(&self, shown: &str, what: &str) -> FetchError {
        self.refuse(
            codes::LINK_OUTSIDE,
            shown,
            what,
            "a link that leaves the destination, or goes through links that do, lets a later read or write land anywhere (design/07 section 6)",
            "do not install this archive",
        )
    }

    /// The text of a target: not empty, no NUL, no backslash, not absolute, no drive letter,
    /// and its `..` never go above the root.
    fn check_target(&self, path: &Parsed, raw: &[u8]) -> Result<String, FetchError> {
        let shown = &path.shown;
        if raw.contains(&0) {
            return Err(self.refuse(
                codes::PATH_NUL,
                shown,
                "the target of the link has a NUL",
                "a NUL ends a path in C code, so the target means something else there",
                "do not install this archive",
            ));
        }
        let Ok(target) = std::str::from_utf8(raw) else {
            return Err(self.refuse(
                codes::PATH_INVALID,
                shown,
                "the target of the link is not valid UTF-8",
                "paths are compared and written as text",
                "do not install this archive",
            ));
        };
        if target.is_empty() {
            return Err(self.outside(shown, "the target of the link is empty"));
        }
        if target.contains('\\') {
            return Err(self.outside(shown, &format!("the target `{target}` has a backslash")));
        }
        let drive = target
            .split('/')
            .next()
            .is_some_and(|first| first.contains(':'));
        if target.starts_with('/') || drive {
            return Err(self.outside(shown, &format!("the target `{target}` is absolute")));
        }
        let mut depth = i64::try_from(path.comps.len().saturating_sub(1)).unwrap_or(i64::MAX);
        for comp in target.split('/') {
            match comp {
                "" | "." => {}
                ".." => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(self.outside(
                            shown,
                            &format!("the target `{target}` leaves the destination"),
                        ));
                    }
                }
                _ => depth += 1,
            }
        }
        Ok(target.to_owned())
    }

    /// Follows every link through the other links of the archive, the way the file system
    /// will, and refuses one that ends outside the root or never ends.
    fn check_chains(&self) -> Result<(), FetchError> {
        let table: HashMap<String, &str> = self
            .links
            .iter()
            .map(|link| (key(&link.comps), link.target.as_str()))
            .collect();
        for link in &self.links {
            let mut stack: Vec<String> = link
                .comps
                .get(..link.comps.len().saturating_sub(1))
                .unwrap_or_default()
                .to_vec();
            let mut work: VecDeque<String> = link.target.split('/').map(str::to_owned).collect();
            let mut hops = 0_u32;
            while let Some(comp) = work.pop_front() {
                match comp.as_str() {
                    "" | "." => {}
                    ".." => {
                        if stack.pop().is_none() {
                            return Err(self.outside(
                                &link.shown,
                                &format!(
                                    "the target `{}` leaves the destination once the links on the way are followed",
                                    link.target
                                ),
                            ));
                        }
                    }
                    _ => {
                        stack.push(comp);
                        if let Some(next) = table.get(&key(&stack)) {
                            hops += 1;
                            if hops > MAX_HOPS {
                                return Err(self.outside(
                                    &link.shown,
                                    &format!(
                                        "the target `{}` goes through links in a loop",
                                        link.target
                                    ),
                                ));
                            }
                            stack.pop();
                            for part in next.split('/').rev() {
                                work.push_front(part.to_owned());
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Creates the links, after every regular file, once their targets are known to stay
    /// inside the root.
    pub fn finish(self) -> Result<(), FetchError> {
        self.check_chains()?;
        for link in &self.links {
            let at = self.on_disk(&link.comps);
            make_link(&link.target, &at)
                .map_err(|e| io_error("create the link", &at.display().to_string(), &e))?;
        }
        Ok(())
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// Windows has no mode bits to keep.
#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn make_link(target: &str, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn make_link(target: &str, at: &Path) -> io::Result<()> {
    let resolved = at.parent().map(|parent| parent.join(target));
    if resolved.is_some_and(|path| path.is_dir()) {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    }
}

#[cfg(not(any(unix, windows)))]
fn make_link(_target: &str, _at: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "this system cannot create symlinks",
    ))
}
