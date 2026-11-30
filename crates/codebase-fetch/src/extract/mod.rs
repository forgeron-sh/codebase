//! Extract an archive, refusing every hostile one (design/07 section 6).
//!
//! The archive libraries only read: each entry is looked at, checked and written here, never by
//! a library's own unpack. Regular files are written as they are met; links are created after
//! all of them, and only once every one is known to stay inside the root.

mod formats;
mod path;
mod records;
mod state;
mod zipdir;

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use codebase_tools::Archive;

use crate::error::{FetchError, codes, io_error};
use crate::limits::Limits;
use state::{Extractor, Failure};

/// The kinds of download [`extract`] reads: the one list of them, which `codebase tool add`
/// also reads so that it never locks an artifact `codebase setup` cannot install. `tar.xz` is
/// not in it (NB-0022): supporting it adds it here.
pub const EXTRACTABLE: [Archive; 3] = [Archive::TarGz, Archive::Zip, Archive::None];

/// Whether [`extract`] reads a download of this kind.
#[must_use]
pub fn can_extract(kind: Archive) -> bool {
    EXTRACTABLE.contains(&kind)
}

/// Extracts `archive_file` of `kind` into `destination`, which must be an empty directory or
/// absent, and checks that `bin_path` is a regular file there, which is made executable on Unix.
/// For `Archive::None` the file is copied to `bin_path`. A leading top folder is not stripped:
/// `bin_path` says where the binary is.
///
/// Files keep their mode bits on Unix (setuid and setgid are refused), directories are made
/// `755`, and nothing is written outside `destination`.
///
/// # Errors
///
/// The archive breaks a rule of `design/07` section 6, goes over a limit, cannot be read, or has
/// no regular file at `bin_path`; each with its own code and the path of the entry. On any error
/// what was written is removed: `destination` is empty or absent again.
pub fn extract(
    archive_file: &Path,
    kind: Archive,
    bin_path: &str,
    destination: &Path,
    limits: &Limits,
) -> Result<(), FetchError> {
    let name = archive_file.file_name().map_or_else(
        || archive_file.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    // Before anything is looked at, opened or created.
    if !can_extract(kind) {
        return Err(unsupported(&name, kind));
    }
    // `bin_path` comes from a manifest that was checked, and is checked again: it is joined to
    // a directory that holds files of an attacker.
    let bin = bin_components(bin_path, limits)?;
    let existed = prepare(destination, &name)?;
    let outcome = unpack(archive_file, kind, &bin, destination, limits, &name)
        .and_then(|()| make_executable(destination, &bin, bin_path));
    if outcome.is_err() {
        clean(destination, existed);
    }
    outcome
}

/// A kind that is not [`EXTRACTABLE`]. Today `tar.xz` only: the xz decoder available holds a
/// whole block in memory, and a block of a few kilobytes can unpack to gigabytes, so no limit of
/// this crate can bound it. A streaming decoder with a limit on its output is needed first.
fn unsupported(archive: &str, kind: Archive) -> FetchError {
    FetchError::new(
        codes::NOT_EXTRACTABLE,
        format!(
            "cannot extract {archive}: {} is not supported yet",
            kind.id()
        ),
        "reading an xz stream needs a streaming xz decoder with a limit on its output, and the one available holds a whole block in memory, which a hostile archive can make gigabytes",
        "use the tar.gz or zip artifact of the tool, if the vendor publishes one for this platform",
        archive,
        "",
    )
}

fn bin_components(bin_path: &str, limits: &Limits) -> Result<Vec<String>, FetchError> {
    let refused = |detail: String| {
        FetchError::new(
            codes::BIN_MISSING,
            format!("`bin_path` `{bin_path}` is not a path inside the archive: {detail}"),
            "the binary is found at `bin_path` inside the extracted files, a relative `/`-separated path",
            "fix `bin_path` in the tool manifest",
            bin_path,
            "bin_path",
        )
    };
    match path::parse(bin_path.as_bytes(), false, limits, bin_path) {
        Ok(Some(parsed)) => Ok(parsed.comps),
        Ok(None) => Err(refused("it is empty".to_owned())),
        Err(error) => Err(refused(error.diagnostic().what.clone())),
    }
}

/// The destination must be an empty directory or not exist. Returns whether it existed.
fn prepare(destination: &Path, archive: &str) -> Result<bool, FetchError> {
    let shown = destination.display().to_string();
    let refuse = |what: &str| {
        FetchError::new(
            codes::DESTINATION,
            format!("cannot extract {archive} into `{shown}`: {what}"),
            "an extraction writes into a fresh directory, so that it can remove everything it wrote when it fails",
            "pass a path that does not exist, or an empty directory",
            shown.as_str(),
            "destination",
        )
    };
    match fs::symlink_metadata(destination) {
        Ok(meta) if meta.is_dir() => {
            let mut children =
                fs::read_dir(destination).map_err(|e| io_error("read", &shown, &e))?;
            if children.next().is_some() {
                return Err(refuse("it is not empty"));
            }
            Ok(true)
        }
        Ok(_) => Err(refuse(
            "it exists and is not a directory (a symlink is not followed)",
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(destination).map_err(|e| io_error("create", &shown, &e))?;
            Ok(false)
        }
        Err(error) => Err(io_error("look at", &shown, &error)),
    }
}

/// Removes what an extraction wrote: the directory when it made it, its content when it was
/// there before. A failure to remove is not reported over the error that caused it.
fn clean(destination: &Path, existed: bool) {
    if !existed {
        drop(fs::remove_dir_all(destination));
        return;
    }
    let Ok(children) = fs::read_dir(destination) else {
        return;
    };
    for child in children.flatten() {
        let path = child.path();
        // A symlink is removed, never followed.
        let is_dir = child.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir {
            drop(fs::remove_dir_all(&path));
        } else {
            drop(fs::remove_file(&path));
        }
    }
}

fn unpack(
    archive_file: &Path,
    kind: Archive,
    bin: &[String],
    destination: &Path,
    limits: &Limits,
    name: &str,
) -> Result<(), FetchError> {
    let shown = archive_file.display().to_string();
    let open = || File::open(archive_file).map_err(|e| io_error("open", &shown, &e));
    let failure = Failure::default();
    let extractor = || Extractor::new(destination, limits, name, failure.clone());
    match kind {
        Archive::None => copy_single(archive_file, bin, destination, limits, name),
        Archive::TarGz => formats::tar_gz(open()?, limits, name, extractor(), &failure),
        Archive::TarXz => Err(unsupported(name, kind)),
        Archive::Zip => formats::zip(open()?, limits, name, extractor()),
    }
}

/// `Archive::None`: the download is the executable.
fn copy_single(
    archive_file: &Path,
    bin: &[String],
    destination: &Path,
    limits: &Limits,
    name: &str,
) -> Result<(), FetchError> {
    let shown = archive_file.display().to_string();
    let mut source = File::open(archive_file).map_err(|e| io_error("open", &shown, &e))?;
    let mut target = destination.to_path_buf();
    for comp in bin {
        target.push(comp);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| io_error("create", &parent.display().to_string(), &e))?;
    }
    let target_shown = target.display().to_string();
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| io_error("create", &target_shown, &e))?;
    // The bytes are counted as they are copied, as for an archive.
    let mut limited = io::Read::take(&mut source, limits.max_extracted_bytes.saturating_add(1));
    let copied = io::copy(&mut limited, &mut out).map_err(|e| io_error("copy", &shown, &e))?;
    out.flush()
        .map_err(|e| io_error("write", &target_shown, &e))?;
    if copied > limits.max_extracted_bytes {
        return Err(FetchError::new(
            codes::LIMIT_EXTRACTED,
            format!(
                "{name} is over {} bytes (limit `max_extracted_bytes`)",
                limits.max_extracted_bytes
            ),
            "a file has a size limit so that a hostile download cannot fill the disk",
            "raise `Limits::max_extracted_bytes` if the file is trusted",
            name,
            "max_extracted_bytes",
        ));
    }
    Ok(())
}

/// `bin_path` is a regular file inside `destination`, reached without a link, and executable.
fn make_executable(destination: &Path, bin: &[String], bin_path: &str) -> Result<(), FetchError> {
    let missing = |what: &str| {
        FetchError::new(
            codes::BIN_MISSING,
            format!("`bin_path` `{bin_path}` {what}"),
            "the manifest says where the binary is in the download, and it must be a regular file there",
            "check `bin_path` in the tool manifest against the archive; a top folder is not stripped",
            bin_path,
            "bin_path",
        )
    };
    let mut at = destination.to_path_buf();
    for (index, comp) in bin.iter().enumerate() {
        at.push(comp);
        let meta = match fs::symlink_metadata(&at) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(missing("is not in the archive"));
            }
            Err(error) => return Err(io_error("look at", &at.display().to_string(), &error)),
        };
        let last = index + 1 == bin.len();
        if last {
            if !meta.is_file() {
                return Err(missing(
                    "is not a regular file (a directory and a link are not)",
                ));
            }
        } else if !meta.is_dir() {
            return Err(missing(
                "goes through something that is not a directory (a link is not followed)",
            ));
        }
    }
    set_executable(&at).map_err(|e| io_error("make executable", &at.display().to_string(), &e))
}

#[cfg(unix)]
fn set_executable(path: &PathBuf) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path)?.permissions().mode();
    fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o111))
}

/// Windows decides what is executable by its extension, which `bin_path` carries.
#[cfg(not(unix))]
fn set_executable(_path: &PathBuf) -> io::Result<()> {
    Ok(())
}
