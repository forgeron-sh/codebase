//! What an extraction knows about the archive it is reading: the paths seen, the links to
//! create at the end, the counts. Every entry goes through here, whatever the archive format.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sha2::{Digest, Sha256};

use super::path::{Parsed, fold};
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
    File([u8; 32]),
    Link(String),
}

/// An index into [`Extractor::nodes`].
type Id = usize;

/// The root of the archive, the first node.
const ROOT: Id = 0;

/// A file, directory or link of the archive. A node keeps its own component and the index of
/// its parent, never its whole path, so that the memory a path costs grows with its length and
/// not with the square of its depth.
struct Node {
    parent: Id,
    /// The component as the archive spelled it, to tell `A` from `a`.
    name: String,
    kind: Kind,
}

/// Where a walk through the links of the archive stands: a node, and how many components below
/// it the walk has gone through paths the archive does not have (no link can be there).
#[derive(Clone, Copy)]
struct Position {
    node: Id,
    below: u64,
}

/// Why a link cannot be created.
enum Escape {
    Outside,
    Loop,
}

/// What is known of a link while the links are checked.
#[derive(Clone, Copy)]
enum Resolution {
    Walking,
    /// Where its target lands, and how many links were followed to get there.
    Done(Position, u32),
}

/// The entries of one archive, checked one by one.
pub(super) struct Extractor<'a> {
    destination: &'a Path,
    limits: &'a Limits,
    archive: &'a str,
    failure: Failure,
    nodes: Vec<Node>,
    /// The child of a node by its folded component.
    children: HashMap<(Id, String), Id>,
    /// The links, in the order of the archive.
    links: Vec<Id>,
    /// Entries read and directories created for them.
    entries: u64,
    /// Bytes of names and link targets kept, counted against `max_names_bytes`.
    kept: u64,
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
            nodes: vec![Node {
                parent: ROOT,
                name: String::new(),
                kind: Kind::Dir,
            }],
            children: HashMap::new(),
            links: Vec::new(),
            entries: 0,
            kept: 0,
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

    /// Counts an entry, or a directory an entry implies, against `max_entries`.
    pub fn count(&mut self, shown: &str) -> Result<(), FetchError> {
        self.entries += 1;
        if self.entries > self.limits.max_entries {
            return Err(self.refuse(
                codes::LIMIT_ENTRIES,
                shown,
                &format!(
                    "the archive has more than {} entries, the directories its paths imply included (limit `max_entries`)",
                    self.limits.max_entries
                ),
                "an archive has an entry limit so that a hostile one cannot exhaust the file system or the memory of the extraction",
                "raise `Limits::max_entries` if the archive is trusted",
            ));
        }
        Ok(())
    }

    /// Counts bytes of names or link targets kept in memory against `max_names_bytes`.
    fn keep(&mut self, bytes: usize, shown: &str) -> Result<(), FetchError> {
        self.kept = self
            .kept
            .saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
        if self.kept > self.limits.max_names_bytes {
            return Err(self.refuse(
                codes::LIMIT_INDEX,
                shown,
                &format!(
                    "the names and link targets of the archive are more than {} bytes (limit `max_names_bytes`)",
                    self.limits.max_names_bytes
                ),
                "the extraction keeps every name to compare entries and check links, so their total has a limit that bounds its memory",
                "raise `Limits::max_names_bytes` if the archive is trusted",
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

    fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.get(id)
    }

    /// The path of a node as the archive spelled it.
    fn spelling(&self, id: Id) -> String {
        let mut names = Vec::new();
        let mut at = id;
        while at != ROOT {
            let Some(node) = self.node(at) else { break };
            names.push(node.name.as_str());
            at = node.parent;
        }
        names.reverse();
        names.join("/")
    }

    /// The child of `parent` whose folded name is `folded`.
    fn child(&self, parent: Id, folded: String) -> Option<Id> {
        self.children.get(&(parent, folded)).copied()
    }

    /// Adds a node under `parent`, its names counted against `max_names_bytes` first.
    fn insert(
        &mut self,
        parent: Id,
        name: &str,
        folded: String,
        kind: Kind,
        shown: &str,
    ) -> Result<Id, FetchError> {
        let target = match &kind {
            Kind::Link(target) => target.len(),
            Kind::Dir | Kind::File(_) => 0,
        };
        self.keep(
            name.len()
                .saturating_add(folded.len())
                .saturating_add(target),
            shown,
        )?;
        let id = self.nodes.len();
        self.nodes.push(Node {
            parent,
            name: name.to_owned(),
            kind,
        });
        self.children.insert((parent, folded), id);
        Ok(id)
    }

    /// The directories above `comps`, created as they are met; returns the node of the last
    /// one. A directory created here counts as an entry.
    fn parents(&mut self, comps: &[String], shown: &str) -> Result<Id, FetchError> {
        let mut at = ROOT;
        let above = comps.len().saturating_sub(1);
        for (index, name) in comps.iter().take(above).enumerate() {
            let folded = fold(name);
            match self.child(at, folded.clone()) {
                Some(id) => {
                    let (spelled, kind) = match self.node(id) {
                        Some(node) => (node.name == *name, &node.kind),
                        None => return Err(self.unreadable("a node of the archive is missing")),
                    };
                    if !spelled {
                        return Err(self.case_collision(shown, &self.spelling(id)));
                    }
                    match kind {
                        Kind::Dir => {}
                        Kind::Link(_) => {
                            return Err(self.refuse(
                                codes::THROUGH_LINK,
                                shown,
                                &format!(
                                    "it is written through the link `{}` that the archive created",
                                    self.spelling(id)
                                ),
                                "a file written through a link of the same archive can land anywhere the link points (design/07 section 6)",
                                "do not install this archive",
                            ));
                        }
                        Kind::File(_) => {
                            return Err(self.duplicate(
                                shown,
                                &format!("`{}` is a file, and a directory here", self.spelling(id)),
                            ));
                        }
                    }
                    at = id;
                }
                None => {
                    self.count(shown)?;
                    let id = self.insert(at, name, folded, Kind::Dir, shown)?;
                    self.make_dir(comps.get(..=index).unwrap_or_default())?;
                    at = id;
                }
            }
        }
        Ok(at)
    }

    /// The parent of an entry, its last component folded, and the node already there.
    fn place(&mut self, path: &Parsed) -> Result<(Id, String, String, Option<Id>), FetchError> {
        let parent = self.parents(&path.comps, &path.shown)?;
        let name = path.comps.last().cloned().unwrap_or_default();
        let folded = fold(&name);
        let existing = self.child(parent, folded.clone());
        if let Some(id) = existing {
            let earlier = self.node(id).map(|node| node.name != name);
            if earlier != Some(false) {
                return Err(self.case_collision(&path.shown, &self.spelling(id)));
            }
        }
        Ok((parent, name, folded, existing))
    }

    fn make_dir(&self, comps: &[String]) -> Result<(), FetchError> {
        let path = self.on_disk(comps);
        fs::create_dir(&path).map_err(|e| io_error("create", &path.display().to_string(), &e))
    }

    fn on_disk<S: AsRef<str>>(&self, comps: &[S]) -> PathBuf {
        let mut path = self.destination.to_path_buf();
        for comp in comps {
            path.push(comp.as_ref());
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
        let (parent, name, folded, existing) = self.place(path)?;
        match existing.and_then(|id| self.node(id)).map(|node| &node.kind) {
            Some(Kind::Dir) => Ok(()),
            Some(Kind::File(_) | Kind::Link(_)) => {
                Err(self.duplicate(&path.shown, "it is a directory here, and not earlier"))
            }
            None => {
                self.insert(parent, &name, folded, Kind::Dir, &path.shown)?;
                self.make_dir(&path.comps)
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
        let (parent, name, folded, existing) = self.place(path)?;
        let earlier = match existing.and_then(|id| self.node(id)).map(|node| &node.kind) {
            Some(Kind::File(earlier)) => Some(*earlier),
            Some(Kind::Dir | Kind::Link(_)) => {
                return Err(self.duplicate(&path.shown, "it is a file here, and not earlier"));
            }
            None => None,
        };
        if let Some(earlier) = earlier {
            let hash = self.copy(content, None, &path.shown)?;
            return if hash == earlier {
                Ok(())
            } else {
                Err(self.duplicate(&path.shown, "the content differs from the earlier entry"))
            };
        }
        // The node is made before the file, so that the names it keeps are counted before
        // anything is written; its hash is filled in once the content is read.
        let id = self.insert(parent, &name, folded, Kind::File([0; 32]), &path.shown)?;
        let target = self.on_disk(&path.comps);
        let shown_path = target.display().to_string();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| io_error("create", &shown_path, &e))?;
        let hash = self.copy(content, Some(&mut file), &path.shown)?;
        file.flush()
            .map_err(|e| io_error("write", &shown_path, &e))?;
        drop(file);
        set_mode(&target, mode.unwrap_or(0o644) & 0o1777)
            .map_err(|e| io_error("set the mode of", &shown_path, &e))?;
        if let Some(node) = self.nodes.get_mut(id) {
            node.kind = Kind::File(hash);
        }
        Ok(())
    }

    /// Reads `content` to its end, writes it to `sink` when there is one, hashes it and counts
    /// it against `max_extracted_bytes`.
    fn copy(
        &mut self,
        content: &mut dyn Read,
        mut sink: Option<&mut File>,
        shown: &str,
    ) -> Result<[u8; 32], FetchError> {
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; BUFFER];
        loop {
            let read = match content.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(self.read_error(&error)),
            };
            let chunk = buffer.get(..read).unwrap_or_default();
            let step = u64::try_from(read).unwrap_or(u64::MAX);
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
        Ok(hasher.finalize().into())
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
        self.check_plain(path, &target)?;
        let (parent, name, folded, existing) = self.place(path)?;
        match existing.and_then(|id| self.node(id)).map(|node| &node.kind) {
            Some(Kind::Link(earlier)) if *earlier == target => Ok(()),
            Some(_) => Err(self.duplicate(
                &path.shown,
                "it is a link here, and not earlier, or points elsewhere",
            )),
            None => {
                let id = self.insert(parent, &name, folded, Kind::Link(target), &path.shown)?;
                self.links.push(id);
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

    /// The name and the target of a link are plain ASCII, and none of their components ends in
    /// a dot or a space. The links are checked by comparing names; a file system that treats two
    /// different names as one would follow a link elsewhere: macOS normalises Unicode (`é` as one
    /// code point and as `e` and an accent are one name there), Windows drops a trailing dot or
    /// space. With plain names there is nothing for it to treat as equal but the case, which the
    /// check already folds.
    fn check_plain(&self, path: &Parsed, target: &str) -> Result<(), FetchError> {
        let odd = |comp: &str| {
            !comp.is_ascii()
                || (comp != "." && comp != ".." && (comp.ends_with('.') || comp.ends_with(' ')))
        };
        let what = if path.comps.iter().any(|comp| odd(comp)) {
            "the name of the link"
        } else if target.split('/').any(odd) {
            "the target of the link"
        } else {
            return Ok(());
        };
        Err(self.refuse(
            codes::LINK_OUTSIDE,
            &path.shown,
            &format!("{what} has a character that is not plain ASCII, or a component that ends in a dot or a space"),
            "links are checked by comparing names, and macOS (Unicode normalisation) and Windows (trailing dots and spaces) take some different names for one, so such a link could lead outside the destination there",
            "do not install this archive: a tool archive names its links in plain ASCII",
        ))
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

    /// Where the target of the link `id` lands once the links on the way are followed, the way
    /// the file system will. Each link is walked once: what a link resolves to is kept, so the
    /// work is the length of the targets, whatever the links point to.
    fn resolve(
        &self,
        id: Id,
        known: &mut HashMap<Id, Resolution>,
        depth: u32,
    ) -> Result<(Position, u32), Escape> {
        match known.get(&id) {
            Some(Resolution::Done(position, hops)) => return Ok((*position, *hops)),
            Some(Resolution::Walking) => return Err(Escape::Loop),
            None => {}
        }
        if depth > MAX_HOPS {
            return Err(Escape::Loop);
        }
        let Some(Node {
            parent,
            kind: Kind::Link(target),
            ..
        }) = self.node(id)
        else {
            return Err(Escape::Outside);
        };
        known.insert(id, Resolution::Walking);
        let mut at = Position {
            node: *parent,
            below: 0,
        };
        let mut hops = 0_u32;
        for comp in target.split('/') {
            match comp {
                "" | "." => {}
                ".." => {
                    if at.below > 0 {
                        at.below -= 1;
                    } else if at.node == ROOT {
                        return Err(Escape::Outside);
                    } else {
                        at.node = self.node(at.node).map_or(ROOT, |node| node.parent);
                    }
                }
                name => {
                    if at.below > 0 {
                        at.below += 1;
                        continue;
                    }
                    match self.child(at.node, fold(name)) {
                        None => at.below = 1,
                        Some(next) => match self.node(next).map(|node| &node.kind) {
                            Some(Kind::Link(_)) => {
                                let (landed, more) = self.resolve(next, known, depth + 1)?;
                                hops = hops.saturating_add(1).saturating_add(more);
                                if hops > MAX_HOPS {
                                    return Err(Escape::Loop);
                                }
                                at = landed;
                            }
                            Some(Kind::Dir | Kind::File(_)) | None => at.node = next,
                        },
                    }
                }
            }
        }
        known.insert(id, Resolution::Done(at, hops));
        Ok((at, hops))
    }

    /// Follows every link through the other links of the archive, and refuses one that ends
    /// outside the root or never ends.
    fn check_chains(&self) -> Result<(), FetchError> {
        let mut known = HashMap::new();
        for &id in &self.links {
            if let Err(escape) = self.resolve(id, &mut known, 0) {
                let shown = self.spelling(id);
                let target = match self.node(id).map(|node| &node.kind) {
                    Some(Kind::Link(target)) => target.as_str(),
                    Some(Kind::Dir | Kind::File(_)) | None => "",
                };
                return Err(self.outside(
                    &shown,
                    &match escape {
                        Escape::Outside => format!(
                            "the target `{target}` leaves the destination once the links on the way are followed"
                        ),
                        Escape::Loop => {
                            format!("the target `{target}` goes through links in a loop")
                        }
                    },
                ));
            }
        }
        Ok(())
    }

    /// The components of a node, from the root.
    fn comps(&self, id: Id) -> Vec<&str> {
        let mut names = Vec::new();
        let mut at = id;
        while at != ROOT {
            let Some(node) = self.node(at) else { break };
            names.push(node.name.as_str());
            at = node.parent;
        }
        names.reverse();
        names
    }

    /// Creates the links, after every regular file, once their targets are known to stay
    /// inside the root.
    pub fn finish(self) -> Result<(), FetchError> {
        self.check_chains()?;
        for &id in &self.links {
            let Some(Node {
                kind: Kind::Link(target),
                ..
            }) = self.node(id)
            else {
                continue;
            };
            let at = self.on_disk(&self.comps(id));
            make_link(target, &at)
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
