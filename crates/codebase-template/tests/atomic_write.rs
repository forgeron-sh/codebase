//! Milestone J1 acceptance check (MIS-0024): a write of `codebase.lock` or `codebase.toml` is
//! whole or absent. `write_atomic` writes a temporary file next to the target, syncs it and
//! renames it onto the target; whatever fails, the target is as it was and no temporary file
//! is left.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_template::{stage, write_atomic};

type Test = Result<(), Box<dyn Error>>;

/// A directory of its own, removed at the end, short so that it fits every system.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "cbaw-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if path.exists() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The names in the directory, sorted.
    fn names(&self) -> Result<Vec<String>, Box<dyn Error>> {
        names(&self.0)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn names(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        out.push(entry?.file_name().to_string_lossy().into_owned());
    }
    out.sort();
    Ok(out)
}

#[test]
fn the_bytes_written_are_the_bytes_given() -> Test {
    let dir = Dir::new()?;
    let cases: [&[u8]; 5] = [
        b"version = 1\n",
        b"a = 1\r\nb = 2\r\n",
        b"no newline at the end",
        b"",
        b"\xff\xfe not utf-8 \x00\n\n",
    ];
    for (index, bytes) in cases.iter().enumerate() {
        let path = dir.join(&format!("f{index}.lock"));
        write_atomic(&path, bytes)?;
        assert_eq!(fs::read(&path)?, *bytes, "case {index}");
    }
    assert_eq!(dir.names()?.len(), cases.len());
    Ok(())
}

#[test]
fn a_target_that_already_exists_is_replaced() -> Test {
    let dir = Dir::new()?;
    let path = dir.join("codebase.lock");
    fs::write(&path, "a longer text that was there before\n")?;
    write_atomic(&path, b"short\n")?;
    assert_eq!(fs::read(&path)?, b"short\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[test]
fn two_writes_in_a_row_leave_no_temporary_name() -> Test {
    let dir = Dir::new()?;
    let path = dir.join("codebase.toml");
    write_atomic(&path, b"first\n")?;
    write_atomic(&path, b"second\n")?;
    assert_eq!(fs::read(&path)?, b"second\n");
    assert_eq!(dir.names()?, ["codebase.toml"]);
    Ok(())
}

#[test]
fn a_name_with_several_dots_works() -> Test {
    let dir = Dir::new()?;
    let path = dir.join("a.b.c.lock");
    write_atomic(&path, b"one\n")?;
    write_atomic(&path, b"two\n")?;
    assert_eq!(fs::read(&path)?, b"two\n");
    assert_eq!(dir.names()?, ["a.b.c.lock"]);
    Ok(())
}

#[test]
fn a_relative_path_is_written_next_to_where_it_points() -> Test {
    // The binary writes `codebase.lock`, a bare name, in the current directory; the test
    // cannot change the directory of its process, so it checks a name whose parent is `.`.
    let dir = Dir::new()?;
    let path = dir.0.join(".").join("codebase.lock");
    write_atomic(&path, b"here\n")?;
    assert_eq!(fs::read(dir.join("codebase.lock"))?, b"here\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[test]
fn a_target_that_is_a_directory_is_left_as_it_was_and_no_temporary_file_remains() -> Test {
    // Works for every user, root included, on every system: the rename of a file onto a
    // directory fails.
    let dir = Dir::new()?;
    let path = dir.join("codebase.lock");
    fs::create_dir_all(&path)?;
    fs::write(path.join("inside"), "kept\n")?;
    assert!(write_atomic(&path, b"never\n").is_err());
    assert!(path.is_dir());
    assert_eq!(names(&path)?, ["inside"]);
    assert_eq!(fs::read(path.join("inside"))?, b"kept\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[test]
fn a_directory_that_does_not_exist_is_an_error_and_nothing_is_created() -> Test {
    let dir = Dir::new()?;
    let path = dir.join("missing").join("codebase.lock");
    assert!(write_atomic(&path, b"never\n").is_err());
    assert!(dir.names()?.is_empty());
    Ok(())
}

#[test]
fn a_read_only_target_is_refused_and_left_byte_for_byte() -> Test {
    // `fs::write` refuses a read-only file; a rename would replace it on Unix and fail on
    // Windows. The write refuses it on every system, for every user.
    let dir = Dir::new()?;
    let path = dir.join("codebase.lock");
    fs::write(&path, "protected\n")?;
    let mut permissions = fs::metadata(&path)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone())?;
    let result = write_atomic(&path, b"never\n");
    // Windows refuses to remove a read-only file: the attribute is cleared before any assert.
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the file is the test's own, made writable again so that it can be removed"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions)?;
    assert!(result.is_err());
    assert_eq!(fs::read(&path)?, b"protected\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_mode_of_the_target_is_kept() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new()?;
    let path = dir.join("codebase.toml");
    fs::write(&path, "before\n")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640))?;
    write_atomic(&path, b"after\n")?;
    assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o640);
    assert_eq!(fs::read(&path)?, b"after\n");
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_unwritable_directory_leaves_the_target_and_no_temporary_file() -> Test {
    use std::os::unix::fs::PermissionsExt;

    /// Gives the directory its write permission back, also when an assert fails.
    struct Writable<'a>(&'a Path);
    impl Drop for Writable<'_> {
        fn drop(&mut self) {
            drop(fs::set_permissions(
                self.0,
                fs::Permissions::from_mode(0o755),
            ));
        }
    }

    let dir = Dir::new()?;
    let path = dir.join("codebase.lock");
    fs::write(&path, "as it was\n")?;
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o555))?;
    let _writable = Writable(&dir.0);
    // Root writes in a read-only directory: the failure cannot be injected that way.
    let probe = dir.join("probe");
    if fs::write(&probe, "").is_ok() {
        drop(fs::remove_file(&probe));
        eprintln!("skipped: this user writes in a read-only directory (root)");
        return Ok(());
    }
    assert!(write_atomic(&path, b"never\n").is_err());
    assert_eq!(fs::read(&path)?, b"as it was\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[cfg(not(unix))]
#[test]
fn an_unwritable_directory_leaves_the_target_and_no_temporary_file() {
    eprintln!("skipped: a read-only directory is a Unix permission");
}

#[test]
fn a_staged_write_that_is_dropped_leaves_the_target_and_no_temporary_file() -> Test {
    let dir = Dir::new()?;
    let path = dir.join("codebase.lock");
    fs::write(&path, "as it was\n")?;
    let staged = stage(&path, b"never\n")?;
    assert!(staged.temporary().is_file());
    assert_eq!(staged.target(), path.as_path());
    drop(staged);
    assert_eq!(fs::read(&path)?, b"as it was\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[test]
fn the_temporary_name_is_the_name_of_the_target_then_tmp_pid_and_a_number() -> Test {
    let dir = Dir::new()?;
    let path = dir.join("a.b.lock");
    let first = stage(&path, b"1\n")?;
    let second = stage(&path, b"2\n")?;
    let prefix = format!("a.b.lock.tmp-{}-", std::process::id());
    for staged in [&first, &second] {
        let name = staged
            .temporary()
            .file_name()
            .ok_or("no name")?
            .to_string_lossy()
            .into_owned();
        let number = name.strip_prefix(&prefix).ok_or(name.clone())?;
        assert!(number.parse::<u64>().is_ok(), "{name}");
        assert_eq!(staged.temporary().parent(), path.parent());
    }
    assert_ne!(first.temporary(), second.temporary());
    second.commit()?;
    drop(first);
    assert_eq!(fs::read(&path)?, b"2\n");
    assert_eq!(dir.names()?, ["a.b.lock"]);
    Ok(())
}

#[test]
fn a_pair_is_untouched_when_the_second_write_cannot_be_prepared() -> Test {
    // `tool add` prepares the lock and the contract, then renames them: when the second
    // cannot be prepared, the first is dropped and neither file changes.
    let dir = Dir::new()?;
    let lock = dir.join("codebase.lock");
    let contract = dir.join("missing").join("codebase.toml");
    fs::write(&lock, "lock as it was\n")?;
    let staged_lock = stage(&lock, b"new lock\n")?;
    assert!(stage(&contract, b"new contract\n").is_err());
    drop(staged_lock);
    assert_eq!(fs::read(&lock)?, b"lock as it was\n");
    assert_eq!(dir.names()?, ["codebase.lock"]);
    Ok(())
}

#[test]
fn a_pair_is_written_whole_when_both_are_prepared() -> Test {
    let dir = Dir::new()?;
    let lock = dir.join("codebase.lock");
    let contract = dir.join("codebase.toml");
    fs::write(&contract, "contract as it was\n")?;
    let staged_lock = stage(&lock, b"new lock\n")?;
    let staged_contract = stage(&contract, b"new contract\n")?;
    staged_lock.commit()?;
    staged_contract.commit()?;
    assert_eq!(fs::read(&lock)?, b"new lock\n");
    assert_eq!(fs::read(&contract)?, b"new contract\n");
    assert_eq!(dir.names()?, ["codebase.lock", "codebase.toml"]);
    Ok(())
}

#[test]
fn a_leftover_of_a_crashed_write_with_the_same_pid_is_skipped_and_kept() -> Test {
    // A container runs `codebase` as pid 1 every time: a crash leaves `<name>.tmp-1-0`, which
    // the next run would name again. It is never removed or overwritten, and never blocks.
    let dir = Dir::new()?;
    let path = dir.join("codebase.lock");
    fs::write(&path, "as it was\n")?;
    let pid = std::process::id();
    let leftovers = [
        format!("codebase.lock.tmp-{pid}-0"),
        format!("codebase.lock.tmp-{pid}-1"),
    ];
    for name in &leftovers {
        fs::write(dir.join(name), format!("leftover {name}\n"))?;
    }
    write_atomic(&path, b"new\n")?;
    assert_eq!(fs::read(&path)?, b"new\n");
    for name in &leftovers {
        assert_eq!(
            fs::read_to_string(dir.join(name))?,
            format!("leftover {name}\n")
        );
    }
    let mut expected = vec!["codebase.lock".to_owned()];
    expected.extend(leftovers.iter().cloned());
    assert_eq!(dir.names()?, expected);
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_temporary_file_is_never_wider_than_the_target() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new()?;
    let path = dir.join("codebase.toml");
    fs::write(&path, "private\n")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let staged = stage(&path, b"still private\n")?;
    let mode = fs::metadata(staged.temporary())?.permissions().mode() & 0o777;
    assert_eq!(mode & !0o600, 0, "the temporary file is {mode:o}");
    staged.commit()?;
    assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
    Ok(())
}
