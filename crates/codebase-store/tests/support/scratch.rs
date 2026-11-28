//! A scratch home for one test, removed when it goes out of scope, read-only trees included.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Scratch {
    root: PathBuf,
}

impl Scratch {
    /// A short path: the trees of a tool are nested a few levels under it.
    pub fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "st-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            remove_tree(&root)?;
        }
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Everything under `relative`, sorted, `/`-separated, directories with a trailing `/`.
    pub fn listing(&self, relative: &str) -> Result<Vec<String>, Box<dyn Error>> {
        let mut out = Vec::new();
        let dir = self.root.join(relative);
        if dir.exists() {
            walk(&dir, "", &mut out)?;
        }
        out.sort();
        Ok(out)
    }
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            out.push(format!("{name}/"));
            walk(&entry.path(), &format!("{name}/"), out)?;
        } else {
            out.push(name);
        }
    }
    Ok(())
}

/// Makes a tree writable again, then removes it: an installed tree is read-only, and Windows
/// refuses to remove a read-only file.
pub fn remove_tree(path: &Path) -> Result<(), Box<dyn Error>> {
    writable(path)?;
    fs::remove_dir_all(path)?;
    Ok(())
}

fn writable(path: &Path) -> Result<(), Box<dyn Error>> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let mut permissions = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(permissions.mode() | 0o700);
    }
    #[cfg(not(unix))]
    {
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "outside Unix this only clears the read-only attribute"
        )]
        permissions.set_readonly(false);
    }
    fs::set_permissions(path, permissions)?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            writable(&entry?.path())?;
        }
    }
    Ok(())
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A scratch home that cannot be removed is replaced by the next run of the same name.
        drop(remove_tree(&self.root));
    }
}
