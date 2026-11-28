//! Whole-or-absent writes of `codebase.lock` and `codebase.toml` (MIS-0024).
//!
//! The bytes go to `<name>.tmp-<pid>-<n>` in the directory of the target, are synced, and the
//! file is renamed onto the target. A rename within one directory replaces the target in one
//! step on Unix; on Windows `std::fs::rename` replaces an existing file too (`docs/store.md`
//! says what was measured). Whatever fails, the temporary file is removed and the target is as
//! it was. A temporary file left by a crash is never read; it can be deleted by hand.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A write prepared under a temporary name next to its target, not yet renamed onto it. The
/// temporary file is removed when the value is dropped without [`Staged::commit`].
#[derive(Debug)]
pub struct Staged {
    temporary: PathBuf,
    target: PathBuf,
    renamed: bool,
}

impl Staged {
    /// The temporary file.
    #[must_use]
    pub fn temporary(&self) -> &Path {
        &self.temporary
    }

    /// The file the write replaces.
    #[must_use]
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Renames the temporary file onto the target.
    ///
    /// # Errors
    ///
    /// The rename failed: the target is as it was and the temporary file is removed.
    pub fn commit(mut self) -> io::Result<()> {
        fs::rename(&self.temporary, &self.target)?;
        self.renamed = true;
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.renamed {
            drop(fs::remove_file(&self.temporary));
        }
    }
}

/// Writes `bytes` under a temporary name next to `path` and puts it on disk, with the
/// permissions of `path` when it exists. A read-only target is refused, as `fs::write` refuses
/// it, rather than replaced by the rename.
///
/// # Errors
///
/// `path` names no file, is read-only, or the temporary file could not be created, written or
/// synced; nothing is left behind.
pub fn stage(path: &Path, bytes: &[u8]) -> io::Result<Staged> {
    let Some(name) = path.file_name() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("`{}` does not name a file", path.display()),
        ));
    };
    let permissions = match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.permissions().readonly() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("`{}` is read-only", path.display()),
            ));
        }
        Ok(metadata) if metadata.is_file() => Some(metadata.permissions()),
        // A directory is refused by the rename; a missing file gets the default mode.
        Ok(_) | Err(_) => None,
    };
    let (temporary, mut file) = create_temporary(path, name, permissions.as_ref())?;
    // From here the file exists and is ours: dropping `staged` on an error removes it.
    let staged = Staged {
        temporary,
        target: path.to_path_buf(),
        renamed: false,
    };
    let written = write_and_sync(&mut file, bytes, permissions);
    // Closed before `staged` may remove it: Windows does not remove an open file.
    drop(file);
    written.map(|()| staged)
}

/// How many names `<name>.tmp-<pid>-<n>` are tried: a name already taken is a leftover of a
/// crashed run with the same pid (a container runs `codebase` as pid 1 every time).
const TRIES: u32 = 1000;

/// Creates a new temporary file next to `path`, with at most the permissions of the target
/// from the start. A file already there is never opened, removed or overwritten.
fn create_temporary(
    path: &Path,
    name: &OsStr,
    #[cfg_attr(
        not(unix),
        expect(unused_variables, reason = "only Unix sets the mode at creation")
    )]
    permissions: Option<&fs::Permissions>,
) -> io::Result<(PathBuf, fs::File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if let Some(permissions) = permissions {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(permissions.mode());
    }
    let mut last = PathBuf::new();
    for _ in 0..TRIES {
        let mut temporary_name = name.to_os_string();
        temporary_name.push(format!(
            ".tmp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let temporary = path.with_file_name(temporary_name);
        match options.open(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = temporary,
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("cannot create `{}`: {error}", temporary.display()),
                ));
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "{TRIES} temporary names are taken, the last `{}`: remove the leftovers of crashed writes",
            last.display()
        ),
    ))
}

fn write_and_sync(
    file: &mut fs::File,
    bytes: &[u8],
    permissions: Option<fs::Permissions>,
) -> io::Result<()> {
    // The mode is the target's before any byte is written (the umask may have narrowed it).
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    file.write_all(bytes)?;
    file.sync_all()
}

/// Writes `bytes` to `path` whole, or leaves `path` as it was: exactly the bytes given, with
/// no change of line endings and no newline added.
///
/// # Errors
///
/// The temporary file could not be written, or the rename failed; the target is as it was and
/// no temporary file is left.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    stage(path, bytes)?.commit()
}
