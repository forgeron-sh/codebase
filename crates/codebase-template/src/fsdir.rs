//! Reading a layer directory from the disk: the one place this crate touches the file system.

use std::fs;
use std::path::Path;

use codebase_model::{MemorySource, SourceError};

/// Reads every regular file under `dir` (but the `.git` directory) into a source. Paths use
/// `/` on every operating system. Symbolic links are not followed.
///
/// # Errors
///
/// The directory or a file cannot be read.
pub fn read_directory(dir: &Path) -> Result<MemorySource, SourceError> {
    fn walk(base: &Path, dir: &Path, out: &mut MemorySource) -> Result<(), SourceError> {
        let io = |error: std::io::Error, path: &Path| {
            SourceError::new(format!("cannot read `{}`: {error}", path.display()))
        };
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|error| io(error, dir))?
            .collect::<Result<_, _>>()
            .map_err(|error| io(error, dir))?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let kind = entry.file_type().map_err(|error| io(error, &path))?;
            if kind.is_symlink() || path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if kind.is_dir() {
                walk(base, &path, out)?;
            } else if kind.is_file() {
                let relative = path
                    .strip_prefix(base)
                    .map_err(|_| SourceError::new("a file is outside its directory"))?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).map_err(|error| io(error, &path))?);
            }
        }
        Ok(())
    }
    let mut source = MemorySource::new();
    walk(dir, dir, &mut source)?;
    Ok(source)
}
