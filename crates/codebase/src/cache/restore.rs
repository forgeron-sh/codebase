//! Restore: what a hit does to the working tree (DEC-0063 1).
//!
//! Done in two steps, so that a record that is refused changes nothing:
//!
//! 1. [`plan`] reads the record and checks all of it, touching no file of the repository: every
//!    path is relative, plain, and covered by the outputs of the task being restored (a record
//!    can write only where the contract says the task writes); no path is inside another that
//!    is a file or a link; every link points inside the project; every blob a log or a file
//!    names can be read.
//! 2. [`apply`] deletes the paths the outputs cover (never following a link: a link is removed,
//!    not what it points to), then writes the recorded directories, files and links. Each parent
//!    directory is looked at with `symlink_metadata` before anything is made in it, and a link or
//!    a file where a directory must be refuses the restore: nothing is ever written through a
//!    link. A file is made with `create_new` and copied from the store, verified while copied.
//!
//! A path the repository's own directories hold in a way that a check and a write cannot see (a
//! process that swaps a directory for a link between the two) is out of reach of `std`; see the
//! limits in `docs/cache.md`.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_cache::record::{ActionResult, Digest};
use codebase_cache::store::{BlobError, Store, is_hex_digest};

use super::outputs::{Entry, Kind, LEFTOVER, Limits, TaskOutputs, WalkError, valid_path};

/// The most bytes of one log a record may hold, as the capture bounds them.
pub(crate) const LOG_LIMIT: u64 = 64 * 1024 * 1024;

/// Why a record was not restored.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// The record names what it must not: it is not used, and it is removed.
    Record(String),
    /// The working tree is in the way (a link or a file where a directory must be): the record
    /// may be good, it is kept.
    Tree(String),
    /// A blob is missing or does not match its digest: the digest that failed, and why.
    Blob(Digest, BlobError),
    /// The disk refused.
    Io(String),
}

impl Refusal {
    /// A blob that could not be read, or a file that could not be written: only a blob that is
    /// missing or does not match its digest is the store's fault.
    fn of_blob(digest: &Digest, error: BlobError) -> Self {
        match error {
            BlobError::Io(what) => Self::Io(format!("a blob cannot be read or written: {what}")),
            error @ (BlobError::Missing | BlobError::Corrupt(_)) => {
                Self::Blob(digest.clone(), error)
            }
        }
    }

    /// The words of the warning.
    pub(crate) fn what(&self) -> String {
        match self {
            Self::Record(what) | Self::Tree(what) | Self::Io(what) => what.clone(),
            Self::Blob(_, error) => error.to_string(),
        }
    }
}

/// What a restore did to the paths git may list (MIS-0067 C2): the files and links it deleted
/// and the ones it wrote. A directory is never listed by git, so none is named.
#[derive(Debug, Default)]
pub(crate) struct Effect {
    pub(crate) deleted: Vec<String>,
    pub(crate) written: Vec<String>,
}

/// A record that was checked: what to write, and the two logs.
pub(crate) struct Plan {
    files: Vec<(String, Digest, bool)>,
    links: Vec<(String, String)>,
    directories: Vec<String>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
}

fn hex_digest(digest: Option<&Digest>, what: &str) -> Result<Digest, Refusal> {
    let digest = digest.ok_or_else(|| Refusal::Record(format!("{what} has no digest")))?;
    if !is_hex_digest(&digest.hash) || digest.size_bytes < 0 {
        return Err(Refusal::Record(format!(
            "{what} has a digest that is not one"
        )));
    }
    Ok(digest.clone())
}

/// Checks `record` against `outputs` and reads its logs.
pub(crate) fn plan(
    store: &Store,
    outputs: &TaskOutputs,
    record: &ActionResult,
) -> Result<Plan, Refusal> {
    let covered = |path: &str| -> Result<(), Refusal> {
        if !valid_path(path) {
            return Err(Refusal::Record(format!(
                "`{}` is not a path a restore may write",
                codebase_store::escape_control(path)
            )));
        }
        if !outputs.covers(path) {
            return Err(Refusal::Record(format!(
                "`{path}` is not covered by the outputs of the task"
            )));
        }
        Ok(())
    };
    let mut files = Vec::new();
    let mut links = Vec::new();
    let mut directories = Vec::new();
    // Every path with whether it is a directory, to see what is inside what.
    let mut named: BTreeSet<(String, bool)> = BTreeSet::new();
    for file in &record.output_files {
        covered(&file.path)?;
        let digest = hex_digest(file.digest.as_ref(), &format!("the file `{}`", file.path))?;
        named.insert((file.path.clone(), false));
        files.push((file.path.clone(), digest, file.is_executable));
    }
    for link in &record.output_symlinks {
        covered(&link.path)?;
        if !outputs.link_stays_inside(&link.path, &link.target) {
            return Err(Refusal::Record(format!(
                "the link `{}` points outside the project",
                link.path
            )));
        }
        named.insert((link.path.clone(), false));
        links.push((link.path.clone(), link.target.clone()));
    }
    for directory in &record.output_directories {
        covered(&directory.path)?;
        let digest = hex_digest(
            directory.tree_digest.as_ref(),
            &format!("the directory `{}`", directory.path),
        )?;
        let tree = store
            .read_tree(&digest)
            .map_err(|error| Refusal::of_blob(&digest, error))?;
        let empty = tree.children.is_empty()
            && tree.root.as_ref().is_none_or(|root| {
                root.files.is_empty() && root.directories.is_empty() && root.symlinks.is_empty()
            });
        if !empty {
            return Err(Refusal::Record(format!(
                "the directory `{}` holds files: only empty directories are recorded",
                directory.path
            )));
        }
        named.insert((directory.path.clone(), true));
        directories.push(directory.path.clone());
    }
    // A path twice, or something inside a file or a link.
    let total = files.len() + links.len() + directories.len();
    if named.len() != total {
        return Err(Refusal::Record("a path is named twice".to_owned()));
    }
    for (path, _) in &named {
        let mut inside = String::new();
        for part in path
            .split('/')
            .take(path.split('/').count().saturating_sub(1))
        {
            if !inside.is_empty() {
                inside.push('/');
            }
            inside.push_str(part);
            if named.contains(&(inside.clone(), false)) {
                return Err(Refusal::Record(format!(
                    "`{path}` is inside `{inside}`, which is a file or a link"
                )));
            }
        }
    }
    // Every byte that will be written is checked now, before anything of the tree is touched.
    for (_, digest, _) in &files {
        store
            .verify_blob(digest)
            .map_err(|error| Refusal::of_blob(digest, error))?;
    }
    let log = |digest: Option<&Digest>, what: &str| -> Result<Vec<u8>, Refusal> {
        let digest = hex_digest(digest, what)?;
        store
            .read_bytes(&digest, LOG_LIMIT)
            .map_err(|error| Refusal::of_blob(&digest, error))
    };
    Ok(Plan {
        files,
        links,
        directories,
        stdout: log(record.stdout_digest.as_ref(), "the standard output")?,
        stderr: log(record.stderr_digest.as_ref(), "the standard error")?,
    })
}

/// What the paths the outputs cover hold now, deepest last.
fn stale(root: &Path, outputs: &TaskOutputs) -> Result<Vec<Entry>, Refusal> {
    outputs
        .walk(root, &Limits::none())
        .map_err(|error| match error {
            WalkError::Unsupported(what) => Refusal::Tree(what),
            WalkError::Limits(what) | WalkError::Io(what) => Refusal::Io(what),
        })
}

/// Deletes `entries`, deepest first: what is in a directory goes before it.
fn remove(root: &Path, entries: &[Entry], keep: &BTreeSet<String>) -> Result<(), Refusal> {
    for entry in entries.iter().rev() {
        let full = root.join(&entry.path);
        match entry.kind {
            Kind::File { .. } | Kind::Link { .. } => fs::remove_file(&full).map_err(|error| {
                Refusal::Io(format!("`{}` cannot be removed: {error}", entry.path))
            })?,
            // A directory that holds what the outputs do not cover (a `!` pattern) stays.
            Kind::Dir { .. } => {
                if !keep.contains(&entry.path) {
                    match fs::remove_dir(&full) {
                        Ok(()) => {}
                        // A directory that still holds what the outputs do not cover (a `!`
                        // pattern, a file of a nested repository) stays, and so does one that is
                        // gone already.
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::NotFound
                                    | std::io::ErrorKind::DirectoryNotEmpty
                            ) => {}
                        Err(error) => {
                            return Err(Refusal::Io(format!(
                                "`{}` cannot be removed: {error}",
                                entry.path
                            )));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Deletes what the outputs cover, and nothing else: a task that is going to run starts from
/// the tree a real run starts from, so that what is stored is what the task wrote.
pub(crate) fn clean(root: &Path, outputs: &TaskOutputs) -> Result<(), Refusal> {
    remove(root, &stale(root, outputs)?, &BTreeSet::new())
}

/// What a restore has done so far, to take back when it fails before it deletes anything.
#[derive(Default)]
struct Work {
    /// Directories made, in the order they were made.
    directories: Vec<PathBuf>,
    /// Files written under a temporary name, with the name they take.
    staged: Vec<(PathBuf, PathBuf)>,
}

impl Work {
    fn undo(&self) {
        for (temporary, _) in &self.staged {
            fs::remove_file(temporary).ok();
        }
        for directory in self.directories.iter().rev() {
            fs::remove_dir(directory).ok();
        }
    }
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Writes the plan into the tree.
///
/// In two steps. First everything is made beside its place: the directories, and each file under a
/// temporary name in its directory, copied from the store and verified while it is copied. A
/// failure there takes back what was made and changes nothing else. Then the paths the outputs
/// cover are deleted, the files are renamed to their names and the links are made. A failure in
/// that last step (a rename or a link the system refuses) cannot give the deleted files back;
/// the temporary names that are left are removed and the failure is returned.
pub(crate) fn apply(
    store: &Store,
    root: &Path,
    outputs: &TaskOutputs,
    plan: &Plan,
) -> Result<Effect, Refusal> {
    let named = plan
        .directories
        .iter()
        .chain(plan.files.iter().map(|(path, _, _)| path))
        .chain(plan.links.iter().map(|(path, _)| path));
    for path in named {
        if outputs.shielded(root, path) {
            return Err(Refusal::Record(format!(
                "`{path}` is in `.git`, in the store or in a nested repository: a restore never writes there"
            )));
        }
    }
    let entries = stale(root, outputs)?;
    // The files and links that will go: a directory a record needs may stand where one is.
    let going: BTreeSet<String> = entries
        .iter()
        .filter(|entry| !matches!(entry.kind, Kind::Dir { .. }))
        .map(|entry| entry.path.clone())
        .collect();
    // The directories the plan needs stay, empty or not: the recorded ones and the parents of
    // the files and links.
    let mut keep = BTreeSet::new();
    let parents = plan
        .files
        .iter()
        .map(|(path, _, _)| path)
        .chain(plan.links.iter().map(|(path, _)| path))
        .filter_map(|path| path.rsplit_once('/').map(|(parent, _)| parent));
    for path in plan.directories.iter().map(String::as_str).chain(parents) {
        let mut inside = String::new();
        for part in path.split('/') {
            if !inside.is_empty() {
                inside.push('/');
            }
            inside.push_str(part);
            keep.insert(inside.clone());
        }
    }
    let mut work = Work::default();
    if let Err(refusal) = stage(store, root, plan, &going, &mut work) {
        work.undo();
        return Err(refusal);
    }
    let finish = || -> Result<(), Refusal> {
        remove(root, &entries, &keep)?;
        for (temporary, name) in &work.staged {
            fs::rename(temporary, name).map_err(|error| {
                Refusal::Io(format!(
                    "`{}` cannot be put in place: {error}",
                    name.strip_prefix(root).unwrap_or(name).display()
                ))
            })?;
        }
        for (path, target) in &plan.links {
            if let Some((parent, _)) = path.rsplit_once('/') {
                make_directories(root, parent, &going, &mut Vec::new())?;
            }
            link(&root.join(path), path, target)?;
        }
        Ok(())
    };
    let done = finish();
    if done.is_err() {
        for (temporary, _) in &work.staged {
            fs::remove_file(temporary).ok();
        }
    }
    done.map(|()| Effect {
        deleted: going.into_iter().collect(),
        written: plan
            .files
            .iter()
            .map(|(path, _, _)| path.clone())
            .chain(plan.links.iter().map(|(path, _)| path.clone()))
            .collect(),
    })
}

/// The first step of [`apply`].
fn stage(
    store: &Store,
    root: &Path,
    plan: &Plan,
    going: &BTreeSet<String>,
    work: &mut Work,
) -> Result<(), Refusal> {
    for path in &plan.directories {
        make_directories(root, path, going, &mut work.directories)?;
    }
    let mut swept: BTreeSet<PathBuf> = BTreeSet::new();
    for (path, digest, executable) in &plan.files {
        let parent = match path.rsplit_once('/') {
            Some((parent, _)) => {
                make_directories(root, parent, going, &mut work.directories)?;
                root.join(parent)
            }
            None => root.to_path_buf(),
        };
        if swept.insert(parent.clone()) {
            sweep(&parent);
        }
        let temporary = parent.join(format!(
            "{LEFTOVER}{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // The mode the umask leaves of 0644: an owner-only file stays owner-only, and no
            // bit a umask of 0 would add to a group or others is ever set.
            options.mode(0o644);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|error| Refusal::Tree(format!("`{path}` cannot be made: {error}")))?;
        work.staged.push((temporary.clone(), root.join(path)));
        copy(store, digest, &mut file)?;
        drop(file);
        set_executable(&temporary, *executable)?;
    }
    Ok(())
}

/// Makes one directory: 0755 as the umask leaves it (Unix), never more.
fn make_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o755).create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(path)
    }
}

/// Copies the blob into `file`. Only a blob that is missing or does not match its digest is the
/// store's fault: a read or a write that fails (a full disk) says nothing against it.
fn copy(store: &Store, digest: &Digest, file: &mut std::fs::File) -> Result<(), Refusal> {
    #[cfg(debug_assertions)]
    hold_for_the_test();
    #[cfg(debug_assertions)]
    let result = if std::env::var("CODEBASE_TEST_RESTORE_FAIL").is_ok_and(|v| v == "write") {
        store.copy_to(digest, &mut FullDisk)
    } else {
        store.copy_to(digest, file)
    };
    #[cfg(not(debug_assertions))]
    let result = store.copy_to(digest, file);
    match result {
        Ok(()) => Ok(()),
        Err(error) => Err(Refusal::of_blob(digest, error)),
    }
}

/// For the tests of the collection: with `CODEBASE_TEST_RESTORE_HOLD=<file>` the first blob a
/// restore copies waits until `<file>.go` exists (up to a minute), after it made `<file>.reached`,
/// so that a test can start a collection in the middle of a restore. Debug builds only.
#[cfg(debug_assertions)]
fn hold_for_the_test() {
    use std::sync::atomic::AtomicBool;
    static HELD: AtomicBool = AtomicBool::new(false);
    let Ok(base) = std::env::var("CODEBASE_TEST_RESTORE_HOLD") else {
        return;
    };
    if HELD.swap(true, Ordering::SeqCst) {
        return;
    }
    fs::write(format!("{base}.reached"), "").ok();
    let go = PathBuf::from(format!("{base}.go"));
    let start = std::time::Instant::now();
    while !go.exists() && start.elapsed() < std::time::Duration::from_secs(60) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A destination that is full, for the test that a failed write keeps the record.
#[cfg(debug_assertions)]
struct FullDisk;

#[cfg(debug_assertions)]
impl std::io::Write for FullDisk {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("No space left on device"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// How old the temporary name of a restore is before it is taken for one a killed process left.
const LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(600);

/// Removes the temporary names a killed restore left in `dir`: older than [`LEFTOVER_AGE`], so
/// that the one of a restore that is running now stays. Best effort: a name that stays is
/// removed by the next clean, when the outputs cover it, and is never captured.
fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age > LEFTOVER_AGE);
        if old && name.to_str().is_some_and(|n| n.starts_with(LEFTOVER)) {
            fs::remove_file(entry.path()).ok();
        }
    }
}

/// Makes each directory of `path` (relative, checked) that is not there, and refuses a link or
/// a file where one must be, unless it is one of `going`, which is deleted anyway.
fn make_directories(
    root: &Path,
    path: &str,
    going: &BTreeSet<String>,
    created: &mut Vec<PathBuf>,
) -> Result<(), Refusal> {
    let mut so_far = String::new();
    for part in path.split('/') {
        if !so_far.is_empty() {
            so_far.push('/');
        }
        so_far.push_str(part);
        let full = root.join(&so_far);
        let make = |created: &mut Vec<PathBuf>| -> Result<(), Refusal> {
            make_dir(&full)
                .map_err(|error| Refusal::Tree(format!("`{so_far}` cannot be made: {error}")))?;
            created.push(full.clone());
            Ok(())
        };
        match fs::symlink_metadata(&full) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) if going.contains(&so_far) => {
                fs::remove_file(&full).map_err(|error| {
                    Refusal::Io(format!("`{so_far}` cannot be removed: {error}"))
                })?;
                make(created)?;
            }
            Ok(_) => {
                return Err(Refusal::Tree(format!(
                    "`{so_far}` is a link or a file where a directory is needed: nothing is written through it"
                )));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => make(created)?,
            Err(error) => {
                return Err(Refusal::Io(format!("`{so_far}`: {error}")));
            }
        }
    }
    Ok(())
}

/// Makes the file executable where it is readable, as the umask left it (Unix); the bit does not
/// exist elsewhere.
#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) -> Result<(), Refusal> {
    use std::os::unix::fs::PermissionsExt;
    if !executable {
        return Ok(());
    }
    let meta = fs::metadata(path)
        .map_err(|error| Refusal::Io(format!("`{}`: {error}", path.display())))?;
    let mode = meta.permissions().mode() & 0o755;
    let mode = mode | ((mode & 0o444) >> 2);
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|error| Refusal::Io(format!("`{}`: {error}", path.display())))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path, _executable: bool) -> Result<(), Refusal> {
    Ok(())
}

#[cfg(unix)]
fn link(full: &Path, path: &str, target: &str) -> Result<(), Refusal> {
    std::os::unix::fs::symlink(target, full)
        .map_err(|error| Refusal::Tree(format!("the link `{path}` cannot be made: {error}")))
}

#[cfg(not(unix))]
fn link(_full: &Path, path: &str, _target: &str) -> Result<(), Refusal> {
    Err(Refusal::Record(format!(
        "`{path}` is a link, and links are not restored on this system"
    )))
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use codebase_cache::key::Sum;
    use codebase_cache::record::OutputFile;
    use codebase_cache::store::Options;

    use super::*;

    type Test = Result<(), Box<dyn Error>>;

    /// A scratch directory with a repository (`repo/`) and a store home (`home/`).
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Result<Self, Box<dyn Error>> {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "cbrestore-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::remove_dir_all(&dir).ok();
            fs::create_dir_all(dir.join("repo/packages/a/out"))?;
            fs::create_dir_all(dir.join("home"))?;
            Ok(Self(dir))
        }

        fn repo(&self) -> PathBuf {
            self.0.join("repo")
        }

        fn store(&self) -> Result<Store, Box<dyn Error>> {
            Ok(Store::new(&self.0.join("home"), Options::default())?)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn outputs() -> TaskOutputs {
        TaskOutputs::new("packages/a", &["out/**".to_owned()])
    }

    fn file(path: &str, digest: Digest) -> OutputFile {
        OutputFile {
            path: path.to_owned(),
            digest: Some(digest),
            is_executable: false,
            contents: Vec::new(),
            node_properties: None,
        }
    }

    /// A record of two files, `one.txt` and `two.txt`, and the digest of the second.
    fn record(store: &Store) -> Result<(ActionResult, Digest), Box<dyn Error>> {
        let one = store.put_bytes(b"first\n")?;
        let two = store.put_bytes(b"second\n")?;
        let record = ActionResult {
            output_files: vec![
                file("packages/a/out/one.txt", one),
                file("packages/a/out/two.txt", two.clone()),
            ],
            stdout_digest: Some(store.put_bytes(b"")?),
            stderr_digest: Some(store.put_bytes(b"")?),
            ..ActionResult::default()
        };
        Ok((record, two))
    }

    fn flip(store: &Store, digest: &Digest) -> Test {
        let two = digest.hash.get(..2).ok_or("short digest")?;
        let path = store.root().join("cas/sha256").join(two).join(&digest.hash);
        let mut bytes = fs::read(&path)?;
        let first = bytes.first_mut().ok_or("empty blob")?;
        *first ^= 0x01;
        let mut permissions = fs::metadata(&path)?.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(0o644);
        }
        #[cfg(not(unix))]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions)?;
        fs::write(&path, bytes)?;
        Ok(())
    }

    #[test]
    fn plan_verifies_the_bytes_of_every_file_before_anything_is_touched() -> Test {
        let scratch = Scratch::new()?;
        let store = scratch.store()?;
        let (record, two) = record(&store)?;
        flip(&store, &two)?;
        let stale = scratch.repo().join("packages/a/out/stale.txt");
        fs::write(&stale, "stale\n")?;
        let refused = plan(&store, &outputs(), &record);
        assert!(
            matches!(refused, Err(Refusal::Blob { .. })),
            "{:?}",
            refused.err()
        );
        assert!(stale.exists());
        Ok(())
    }

    #[test]
    fn an_apply_that_fails_midway_leaves_the_tree_as_it_was() -> Test {
        let scratch = Scratch::new()?;
        let store = scratch.store()?;
        let (record, two) = record(&store)?;
        let checked = plan(&store, &outputs(), &record).map_err(|r| r.what())?;
        // The second blob is gone between the check and the writes.
        let two_hex = two.hash.get(..2).ok_or("short digest")?;
        let path = store
            .root()
            .join("cas/sha256")
            .join(two_hex)
            .join(&two.hash);
        store.discard(&Sum::of(b"nothing"), Some(&two));
        assert!(!path.exists());
        let stale = scratch.repo().join("packages/a/out/stale.txt");
        fs::write(&stale, "stale\n")?;
        let failed = apply(&store, &scratch.repo(), &outputs(), &checked);
        assert!(failed.is_err());
        assert!(
            stale.exists(),
            "a stale file was deleted by a restore that failed"
        );
        let names: Vec<String> = fs::read_dir(scratch.repo().join("packages/a/out"))?
            .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<Result<_, _>>()?;
        assert_eq!(
            names,
            ["stale.txt"],
            "a partial file or a temporary name is left"
        );
        Ok(())
    }

    #[test]
    fn a_record_that_names_a_path_in_a_git_directory_is_refused() -> Test {
        let scratch = Scratch::new()?;
        let store = scratch.store()?;
        let (mut record, _) = record(&store)?;
        let digest = record
            .output_files
            .first()
            .and_then(|file| file.digest.clone())
            .ok_or("no file")?;
        record
            .output_files
            .push(file("packages/a/out/deep/.git/hooks/pre-commit", digest));
        let refused = plan(&store, &outputs(), &record);
        assert!(
            matches!(refused, Err(Refusal::Record(_))),
            "{:?}",
            refused.err()
        );
        Ok(())
    }
}
