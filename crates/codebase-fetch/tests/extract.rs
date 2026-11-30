//! Milestone J4 acceptance check: good archives extract byte for byte, every hostile archive is
//! refused with its own code and path and leaves nothing behind. The archives are written by
//! the tests (`tests/common/archives.rs`); nothing is downloaded.

#[path = "common/archives.rs"]
mod archives;
#[path = "common/temp.rs"]
mod temp;

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_fetch::{FetchError, Limits, codes, extract};
use codebase_tools::Archive;

use archives::{T, Z, claim_gzip_size, gzip, tar, zip};
use temp::Temp;

type Test = Result<(), Box<dyn Error>>;

const BIN: &str = "acme-1.0/bin/acme";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    TarGz,
    Zip,
}

impl Format {
    const ALL: [Format; 2] = [Format::TarGz, Format::Zip];

    fn kind(self) -> Archive {
        match self {
            Self::TarGz => Archive::TarGz,
            Self::Zip => Archive::Zip,
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Self::TarGz => "acme-1.0.tar.gz",
            Self::Zip => "acme-1.0.zip",
        }
    }
}

// ---------------------------------------------------------------------------------------
// The good tree, from `tests/expect/fetch/modes.txt` and `tests/fixtures/fetch/good/`.

struct Node {
    path: String,
    kind: String,
    mode: Option<u32>,
    target: Option<String>,
}

fn nodes() -> Result<Vec<Node>, Box<dyn Error>> {
    let text = fs::read_to_string(repo().join("tests/expect/fetch/modes.txt"))?;
    let mut out = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut parts = line.split(' ');
        let path = parts.next().ok_or("no path")?.to_owned();
        let kind = parts.next().ok_or("no kind")?.to_owned();
        let mode = match parts.next().ok_or("no mode")? {
            "-" => None,
            octal => Some(u32::from_str_radix(octal, 8)?),
        };
        out.push(Node {
            path,
            kind,
            mode,
            target: parts.next().map(str::to_owned),
        });
    }
    Ok(out)
}

fn content(path: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        repo().join("tests/fixtures/fetch/good").join(path),
    )?)
}

/// The good archive as tar entries. The directories are written with the mode 700, which the
/// extraction must not keep.
fn good_tar(links: bool) -> Result<Vec<T>, Box<dyn Error>> {
    let mut out = Vec::new();
    for node in nodes()? {
        match node.kind.as_str() {
            "dir" => out.push(T::dir(&format!("{}/", node.path)).mode(0o700)),
            "file" => out
                .push(T::file(&node.path, &content(&node.path)?).mode(node.mode.unwrap_or(0o644))),
            "link" if links => out.push(T::symlink(
                &node.path,
                node.target.as_deref().ok_or("a link without target")?,
            )),
            _ => {}
        }
    }
    Ok(out)
}

/// The good archive as zip entries: two directories are explicit, the others are implied.
fn good_zip(links: bool) -> Result<Vec<Z>, Box<dyn Error>> {
    let mut out = Vec::new();
    for node in nodes()? {
        match node.kind.as_str() {
            "dir" if node.path == "acme-1.0" || node.path == "acme-1.0/bin" => {
                out.push(Z::dir(&format!("{}/", node.path)));
            }
            "file" => out.push(
                Z::file(&node.path, &content(&node.path)?)
                    .perm(node.mode.unwrap_or(0o644))
                    .deflated(),
            ),
            "link" if links => out.push(Z::symlink(
                &node.path,
                node.target.as_deref().ok_or("a link without target")?,
            )),
            _ => {}
        }
    }
    Ok(out)
}

fn pack_tar(format: Format, entries: &[T], cut_tar: bool) -> Vec<u8> {
    let mut raw = tar(entries);
    if cut_tar {
        raw.truncate(raw.len() * 6 / 10);
    }
    match format {
        Format::TarGz => gzip(&raw),
        Format::Zip => Vec::new(),
    }
}

fn good_bytes(format: Format) -> Result<Vec<u8>, Box<dyn Error>> {
    let links = cfg!(unix);
    Ok(match format {
        Format::Zip => zip(&good_zip(links)?),
        Format::TarGz => pack_tar(format, &good_tar(links)?, false),
    })
}

// ---------------------------------------------------------------------------------------
// Running an extraction.

struct Run {
    root: Temp,
    dest: PathBuf,
    file_name: String,
}

impl Run {
    fn new(
        label: &str,
        file_name: &str,
        bytes: &[u8],
        precreate: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let root = Temp::new(label)?;
        fs::write(root.path().join(file_name), bytes)?;
        let dest = root.path().join("dest");
        if precreate {
            fs::create_dir(&dest)?;
        }
        Ok(Self {
            root,
            dest,
            file_name: file_name.to_owned(),
        })
    }

    fn extract(&self, kind: Archive, bin: &str, limits: &Limits) -> Result<(), FetchError> {
        extract(
            &self.root.path().join(&self.file_name),
            kind,
            bin,
            &self.dest,
            limits,
        )
    }

    /// Nothing but the archive, and the destination empty if it was there before.
    fn assert_nothing_left(&self, precreated: bool, what: &str) -> Test {
        let mut want = vec![self.file_name.clone()];
        if precreated {
            want.push("dest/".to_owned());
        }
        want.sort();
        assert_eq!(self.root.listing()?, want, "{what}");
        Ok(())
    }
}

fn code_and_key(error: &FetchError) -> (&'static str, String) {
    (error.code(), error.key().to_owned())
}

// ---------------------------------------------------------------------------------------
// Good archives.

#[test]
fn good_archives_extract_byte_for_byte_with_the_modes_of_the_expectation() -> Test {
    let nodes = nodes()?;
    for format in Format::ALL {
        let run = Run::new("good", format.file_name(), &good_bytes(format)?, false)?;
        run.extract(format.kind(), BIN, &Limits::default())
            .map_err(|e| format!("{format:?}: {}", e.render()))?;
        let mut tree: BTreeSet<String> = BTreeSet::new();
        for node in &nodes {
            if node.kind == "link" && !cfg!(unix) {
                continue;
            }
            let on_disk = run.dest.join(&node.path);
            let meta = fs::symlink_metadata(&on_disk)
                .map_err(|e| format!("{format:?}: {}: {e}", node.path))?;
            match node.kind.as_str() {
                "dir" => {
                    assert!(meta.is_dir(), "{format:?}: {}", node.path);
                    tree.insert(format!("dest/{}/", node.path));
                }
                "file" => {
                    assert!(meta.is_file(), "{format:?}: {}", node.path);
                    assert_eq!(
                        fs::read(&on_disk)?,
                        content(&node.path)?,
                        "{format:?}: {}",
                        node.path
                    );
                    tree.insert(format!("dest/{}", node.path));
                }
                "link" => {
                    assert!(meta.file_type().is_symlink(), "{format:?}: {}", node.path);
                    assert_eq!(
                        fs::read_link(&on_disk)?.to_string_lossy(),
                        node.target.clone().unwrap_or_default(),
                        "{format:?}: {}",
                        node.path
                    );
                    // The link works: it reads the file it points at.
                    assert_eq!(
                        fs::read(&on_disk)?,
                        content("acme-1.0/share/doc/README.txt")?
                    );
                    tree.insert(format!("dest/{}", node.path));
                }
                other => return Err(format!("unknown kind {other}").into()),
            }
            #[cfg(unix)]
            if let Some(mode) = node.mode {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    meta.permissions().mode() & 0o7777,
                    mode,
                    "{format:?}: mode of {}",
                    node.path
                );
            }
        }
        // Exactly the expected tree: nothing more, and nothing beside the destination.
        let mut want: Vec<String> = tree.into_iter().collect();
        want.push("dest/".to_owned());
        want.push(format.file_name().to_owned());
        want.sort();
        assert_eq!(run.root.listing()?, want, "{format:?}");
    }
    Ok(())
}

#[test]
fn a_good_archive_extracts_into_an_empty_directory_and_into_a_deep_new_path() -> Test {
    let format = Format::TarGz;
    let run = Run::new("good-empty", format.file_name(), &good_bytes(format)?, true)?;
    run.extract(format.kind(), BIN, &Limits::default())
        .map_err(|e| e.render())?;
    assert!(run.dest.join(BIN).is_file());

    let run = Run::new("good-deep", format.file_name(), &good_bytes(format)?, false)?;
    let deep = run.root.path().join("a/b/c");
    extract(
        &run.root.path().join(format.file_name()),
        format.kind(),
        BIN,
        &deep,
        &Limits::default(),
    )
    .map_err(|e| e.render())?;
    assert!(deep.join(BIN).is_file());
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_binary_is_made_executable_and_a_zip_without_unix_attributes_gets_plain_modes() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let entries = [
        Z::file("acme-1.0/bin/acme", b"binary").no_unix_mode(),
        Z::file("acme-1.0/notes.txt", b"notes").no_unix_mode(),
    ];
    let run = Run::new("zip-plain", "acme.zip", &zip(&entries), false)?;
    run.extract(Archive::Zip, BIN, &Limits::default())
        .map_err(|e| e.render())?;
    let mode = |run: &Run, path: &str| -> Result<u32, Box<dyn Error>> {
        Ok(fs::metadata(run.dest.join(path))?.permissions().mode() & 0o7777)
    };
    assert_eq!(mode(&run, "acme-1.0/bin/acme")? & 0o111, 0o111);
    assert_eq!(mode(&run, "acme-1.0/notes.txt")? & 0o111, 0);

    // A tar whose binary is mode 644 is made executable too, and nothing else is.
    let entries = [
        T::file("acme-1.0/bin/acme", b"binary").mode(0o644),
        T::file("acme-1.0/notes.txt", b"notes").mode(0o600),
    ];
    let run = Run::new("tar-plain", "acme.tar.gz", &gzip(&tar(&entries)), false)?;
    run.extract(Archive::TarGz, BIN, &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(mode(&run, "acme-1.0/bin/acme")? & 0o111, 0o111);
    assert_eq!(mode(&run, "acme-1.0/notes.txt")?, 0o600);
    Ok(())
}

#[test]
fn a_top_folder_is_not_stripped_and_a_duplicate_with_the_same_content_is_extracted_once() -> Test {
    let entries = [
        T::dir("acme-1.0/"),
        T::dir("acme-1.0/"),
        T::file("acme-1.0/bin/acme", b"same"),
        T::file("acme-1.0/bin/acme", b"same"),
    ];
    let run = Run::new("dup-same", "a.tar.gz", &gzip(&tar(&entries)), false)?;
    run.extract(Archive::TarGz, BIN, &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(fs::read(run.dest.join(BIN))?, b"same");
    assert!(
        !run.dest.join("bin").exists(),
        "the top folder was stripped"
    );

    let entries = [
        Z::file("acme-1.0/bin/acme", b"same"),
        Z::file("acme-1.0/bin/acme", b"same"),
    ];
    let run = Run::new("dup-same-zip", "a.zip", &zip(&entries), false)?;
    // The zip reader keeps one entry per name and hides the others, so a repeated name cannot
    // be compared with the earlier entry: a zip that repeats one is refused, whatever it holds.
    let error = run
        .extract(Archive::Zip, BIN, &Limits::default())
        .err()
        .ok_or("a zip that repeats a name was extracted")?;
    assert_eq!(error.code(), codes::DUPLICATE_ENTRY, "{error}");
    run.assert_nothing_left(false, "zip with a repeated name")?;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Hostile archives.

struct Case {
    name: &'static str,
    tar: Option<Vec<T>>,
    zip: Option<Vec<Z>>,
    limits: Limits,
    /// The `ISIZE` a gzip trailer claims.
    gz_claim: Option<u32>,
    /// Cut the finished archive at 60 %.
    cut: bool,
    /// Cut the tar at 60 % before it is compressed: the compression is whole, the tar is not.
    cut_tar: bool,
}

fn case(name: &'static str, tar: Option<Vec<T>>, zip: Option<Vec<Z>>) -> Case {
    Case {
        name,
        tar,
        zip,
        limits: Limits::default(),
        gz_claim: None,
        cut: false,
        cut_tar: false,
    }
}

/// The same entry in both formats: one file of this name, content `x`.
fn both(name: &'static str, path: &str) -> Case {
    case(
        name,
        Some(vec![T::file(path, b"x")]),
        Some(vec![Z::file(path, b"x")]),
    )
}

const MIB: usize = 1024 * 1024;

fn cases() -> Result<Vec<Case>, Box<dyn Error>> {
    let mib = Limits {
        max_extracted_bytes: u64::try_from(MIB)?,
        ..Limits::default()
    };
    let zeros = vec![0_u8; 5 * MIB];
    let mut out = vec![
        both("absolute-path", "/etc/cron.d/evil"),
        both("dotdot", "../evil"),
        both("dotdot-nested", "a/../../b"),
        both("dotdot-inside", "a/b/../c"),
        both("drive-letter", "C:/evil"),
        both("drive-relative", "C:evil"),
        both("colon-stream", "evil:stream"),
        both("backslash", "dir\\evil"),
        both("backslash-traversal", "..\\..\\evil"),
        case(
            "nul",
            Some(vec![T::raw_name(b"evil\0name", b"x")]),
            Some(vec![Z::raw_name(b"evil\0name", b"x")]),
        ),
        case(
            "empty-name",
            Some(vec![T::raw_name(b"", b"x")]),
            Some(vec![Z::raw_name(b"", b"x")]),
        ),
        case(
            "not-utf8",
            Some(vec![T::raw_name(&[b'o', b'k', 0xff, 0xfe], b"x")]),
            None,
        ),
        case(
            "case-fold-file",
            Some(vec![T::file("A", b"1"), T::file("a", b"2")]),
            Some(vec![Z::file("A", b"1"), Z::file("a", b"2")]),
        ),
        case(
            "case-fold-directory",
            Some(vec![T::file("Dir/x", b"1"), T::file("dir/y", b"2")]),
            Some(vec![Z::file("Dir/x", b"1"), Z::file("dir/y", b"2")]),
        ),
        case(
            "case-fold-unicode",
            Some(vec![T::file("stra\u{df}e", b"1"), T::file("STRASSE", b"2")]),
            Some(vec![Z::file("stra\u{df}e", b"1"), Z::file("STRASSE", b"2")]),
        ),
        case(
            "symlink-outside",
            Some(vec![T::symlink("evil", "../../etc")]),
            Some(vec![Z::symlink("evil", "../../etc")]),
        ),
        case(
            "symlink-absolute",
            Some(vec![T::symlink("evil", "/etc/passwd")]),
            Some(vec![Z::symlink("evil", "/etc/passwd")]),
        ),
        case(
            "symlink-backslash",
            Some(vec![T::symlink("evil", "..\\..\\etc")]),
            Some(vec![Z::symlink("evil", "..\\..\\etc")]),
        ),
        case(
            "symlink-chain-escape",
            Some(vec![
                T::dir("p/"),
                T::symlink("p/q", ".."),
                T::symlink("r", "p/q/.."),
            ]),
            Some(vec![
                Z::dir("p/"),
                Z::symlink("p/q", ".."),
                Z::symlink("r", "p/q/.."),
            ]),
        ),
        case(
            "symlink-then-file",
            Some(vec![
                T::dir("sub/"),
                T::symlink("link", "sub"),
                T::file("link/payload", b"x"),
            ]),
            Some(vec![
                Z::dir("sub/"),
                Z::symlink("link", "sub"),
                Z::file("link/payload", b"x"),
            ]),
        ),
        case(
            "symlink-to-dot-then-file",
            Some(vec![T::symlink("a", "."), T::file("a/b", b"x")]),
            Some(vec![Z::symlink("a", "."), Z::file("a/b", b"x")]),
        ),
        // macOS normalises Unicode: `é` written as one code point (NFC) and as `e` and a
        // combining accent (NFD) name the same file there, and two different ones here.
        case(
            "symlink-unicode-normalisation",
            Some(vec![
                T::dir("d"),
                T::symlink("d/\u{e9}", ".."),
                T::symlink("d/x", "e\u{301}/.."),
                T::symlink("d/y", "e\u{301}/../.."),
            ]),
            Some(vec![
                Z::dir("d"),
                Z::symlink("d/\u{e9}", ".."),
                Z::symlink("d/x", "e\u{301}/.."),
                Z::symlink("d/y", "e\u{301}/../.."),
            ]),
        ),
        // Windows drops a trailing dot or space: `a.` and `a ` are `a` there.
        case(
            "symlink-trailing-dot",
            Some(vec![
                T::dir("d"),
                T::symlink("d/a", ".."),
                T::symlink("d/y", "a./../.."),
            ]),
            Some(vec![
                Z::dir("d"),
                Z::symlink("d/a", ".."),
                Z::symlink("d/y", "a./../.."),
            ]),
        ),
        case(
            "symlink-trailing-space",
            Some(vec![
                T::dir("d"),
                T::symlink("d/a", ".."),
                T::symlink("d/y", "a /../.."),
            ]),
            Some(vec![
                Z::dir("d"),
                Z::symlink("d/a", ".."),
                Z::symlink("d/y", "a /../.."),
            ]),
        ),
        case(
            "symlink-name-trailing-dot",
            Some(vec![T::dir("d"), T::symlink("d/a.", "..")]),
            Some(vec![Z::dir("d"), Z::symlink("d/a.", "..")]),
        ),
        case(
            "hard-link",
            Some(vec![
                T::file("target", b"x"),
                T::hard_link("hard", "target"),
            ]),
            None,
        ),
        case(
            "device-char",
            Some(vec![T::special("dev/char", b'3')]),
            Some(vec![Z::special("dev/char", 0o020_000)]),
        ),
        case(
            "device-block",
            Some(vec![T::special("dev/block", b'4')]),
            None,
        ),
        case(
            "fifo",
            Some(vec![T::special("dev/fifo", b'6')]),
            Some(vec![Z::special("dev/fifo", 0o010_000)]),
        ),
        case(
            "socket",
            None,
            Some(vec![Z::special("dev/socket", 0o140_000)]),
        ),
        case("unknown-type", Some(vec![T::special("odd", b'Z')]), None),
        case(
            "setuid",
            Some(vec![T::file("suid", b"x").mode(0o4755)]),
            Some(vec![Z::file("suid", b"x").perm(0o4755)]),
        ),
        case(
            "setgid",
            Some(vec![T::file("sgid", b"x").mode(0o2755)]),
            Some(vec![Z::file("sgid", b"x").perm(0o2755)]),
        ),
    ];
    let mut count = case(
        "entry-count",
        Some((0..=100).map(|i| T::file(&format!("f{i}"), b"")).collect()),
        Some((0..=100).map(|i| Z::file(&format!("f{i}"), b"")).collect()),
    );
    count.limits.max_entries = 100;
    out.push(count);

    let mut declared = case(
        "declared-size-bomb",
        Some(vec![T::file("big.bin", &zeros)]),
        None,
    );
    declared.limits = mib.clone();
    declared.gz_claim = Some(100);
    out.push(declared);

    let mut bomb = case(
        "size-bomb",
        Some(vec![T::file("big.bin", &zeros)]),
        Some(vec![Z::file("big.bin", &zeros).deflated()]),
    );
    bomb.limits = mib.clone();
    out.push(bomb);

    let chunk = vec![7_u8; 100 * 1024];
    let mut total = case(
        "many-files-total",
        Some(
            (0..20)
                .map(|i| T::file(&format!("chunk{i}"), &chunk))
                .collect(),
        ),
        Some(
            (0..20)
                .map(|i| Z::file(&format!("chunk{i}"), &chunk))
                .collect(),
        ),
    );
    total.limits = mib.clone();
    out.push(total);

    let mut lying = case(
        "zip-lying-size",
        None,
        Some(vec![Z::file("big.bin", &zeros).deflated().claiming(10)]),
    );
    lying.limits = mib;
    out.push(lying);

    let long_path = ("x".repeat(100) + "/").repeat(41) + "f";
    out.push(both("path-too-long", &long_path));
    out.push(both("depth-65", &vec!["d"; 65].join("/")));
    out.push(case(
        "duplicate-other-content",
        Some(vec![T::file("f", b"one"), T::file("f", b"two")]),
        Some(vec![Z::file("f", b"one"), Z::file("f", b"two")]),
    ));
    out.push(case(
        "file-then-directory",
        Some(vec![T::file("x", b"1"), T::file("x/y", b"2")]),
        Some(vec![Z::file("x", b"1"), Z::file("x/y", b"2")]),
    ));
    let mut early = case(
        "symlink-outside-before-bomb",
        Some(vec![
            T::symlink("evil", "../../etc"),
            T::file("big.bin", &zeros),
        ]),
        Some(vec![
            Z::symlink("evil", "../../etc"),
            Z::file("big.bin", &zeros).deflated(),
        ]),
    );
    early.limits = Limits {
        max_extracted_bytes: u64::try_from(MIB)?,
        ..Limits::default()
    };
    out.push(early);
    let mut cut_tar = case("cut-tar-whole-gzip", Some(good_tar(cfg!(unix))?), None);
    cut_tar.cut_tar = true;
    out.push(cut_tar);
    let mut truncated = case(
        "truncated",
        Some(good_tar(cfg!(unix))?),
        Some(good_zip(cfg!(unix))?),
    );
    truncated.cut = true;
    out.push(truncated);
    Ok(out)
}

/// The bytes of a case in a format, if the case has one.
fn case_bytes(case: &Case, format: Format) -> Option<Vec<u8>> {
    let mut bytes = match format {
        Format::Zip => zip(case.zip.as_deref()?),
        Format::TarGz => pack_tar(format, case.tar.as_deref()?, case.cut_tar),
    };
    if format == Format::TarGz
        && let Some(claim) = case.gz_claim
    {
        claim_gzip_size(&mut bytes, claim);
    }
    if case.cut {
        bytes.truncate(bytes.len() * 6 / 10);
    }
    Some(bytes)
}

struct Expected {
    code: String,
    path: String,
}

fn expectations() -> Result<Vec<(String, Expected)>, Box<dyn Error>> {
    let text = fs::read_to_string(repo().join("tests/expect/fetch/hostile.txt"))?;
    let mut out = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut parts = line.splitn(3, ' ');
        let name = parts.next().ok_or("no case")?.to_owned();
        let code = parts.next().ok_or("no code")?.to_owned();
        let path = parts.next().ok_or("no path")?.to_owned();
        out.push((name, Expected { code, path }));
    }
    Ok(out)
}

fn path_matches(want: &str, got: &str) -> bool {
    if want == "*" {
        true
    } else if let Some(prefix) = want.strip_suffix("...") {
        got.starts_with(prefix)
    } else {
        want == got
    }
}

#[test]
fn every_hostile_archive_is_refused_with_its_code_and_path_and_leaves_nothing() -> Test {
    let expected = expectations()?;
    let mut problems = Vec::new();
    let mut runs = 0;
    for case in cases()? {
        for format in Format::ALL {
            let Some(bytes) = case_bytes(&case, format) else {
                continue;
            };
            // A line `name@zip` overrides the line of `name` for the zip.
            let tag = match format {
                Format::Zip => "zip",
                Format::TarGz => "gz",
            };
            let specific = format!("{}@{tag}", case.name);
            let want = &expected
                .iter()
                .find(|(name, _)| *name == specific)
                .or_else(|| expected.iter().find(|(name, _)| name == case.name))
                .ok_or_else(|| format!("no expectation for {}", case.name))?
                .1;
            for precreate in [false, true] {
                runs += 1;
                let label = format!(
                    "{} as {format:?}, destination {}",
                    case.name,
                    if precreate { "empty" } else { "absent" }
                );
                let run = Run::new("hostile", format.file_name(), &bytes, precreate)?;
                match run.extract(format.kind(), BIN, &case.limits) {
                    Ok(()) => problems.push(format!("{label}: the archive was extracted")),
                    Err(error) => {
                        let (code, key) = code_and_key(&error);
                        if code != want.code || !path_matches(&want.path, &key) {
                            problems.push(format!(
                                "{label}: got {code} for {key:?}, wanted {} for {:?}\n{error}",
                                want.code, want.path
                            ));
                        }
                        if error.diagnostic().manifest != format.file_name() {
                            problems.push(format!(
                                "{label}: the error names {:?}, not the archive",
                                error.diagnostic().manifest
                            ));
                        }
                    }
                }
                let mut left = vec![format.file_name().to_owned()];
                if precreate {
                    left.push("dest/".to_owned());
                }
                left.sort();
                let found = run.root.listing()?;
                if found != left {
                    problems.push(format!("{label}: left {found:?}"));
                }
            }
        }
    }
    assert!(runs > 100, "only {runs} runs");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[test]
fn the_cases_file_the_builders_and_the_expectations_name_the_same_archives() -> Test {
    let listed: BTreeSet<String> =
        fs::read_to_string(repo().join("tests/fixtures/fetch/hostile/cases.txt"))?
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|l| l.split(" | ").next().unwrap_or_default().to_owned())
            .collect();
    let built: BTreeSet<String> = cases()?.iter().map(|c| c.name.to_owned()).collect();
    let expected: BTreeSet<String> = expectations()?
        .into_iter()
        .map(|(name, _)| name.split('@').next().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(listed, built);
    assert_eq!(built, expected);
    // Every dangerous shape of the contract is there.
    for name in [
        "absolute-path",
        "dotdot",
        "dotdot-nested",
        "drive-letter",
        "backslash",
        "nul",
        "case-fold-file",
        "symlink-outside",
        "symlink-then-file",
        "hard-link",
        "device-char",
        "fifo",
        "setuid",
        "entry-count",
        "declared-size-bomb",
        "path-too-long",
        "depth-65",
        "duplicate-other-content",
        "truncated",
    ] {
        assert!(built.contains(name), "{name} is missing");
    }
    Ok(())
}

#[test]
fn every_code_of_an_extraction_is_reached_by_a_case_or_a_test_below() -> Test {
    let reached: BTreeSet<String> = expectations()?
        .into_iter()
        .map(|(_, expected)| expected.code)
        .collect();
    for code in [
        codes::PATH_ABSOLUTE,
        codes::PATH_PARENT,
        codes::PATH_DRIVE,
        codes::PATH_BACKSLASH,
        codes::PATH_NUL,
        codes::PATH_INVALID,
        codes::CASE_COLLISION,
        codes::LINK_OUTSIDE,
        codes::HARD_LINK,
        codes::SPECIAL_FILE,
        codes::SETID,
        codes::THROUGH_LINK,
        codes::DUPLICATE_ENTRY,
        codes::LIMIT_ENTRIES,
        codes::LIMIT_EXTRACTED,
        codes::LIMIT_PATH,
        codes::LIMIT_DEPTH,
        codes::ARCHIVE_UNREADABLE,
    ] {
        assert!(reached.contains(code), "no hostile case ends in {code}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The destination, `bin_path` and the limits at their edge.

#[test]
fn a_destination_that_is_not_empty_or_absent_is_refused_and_left_alone() -> Test {
    let format = Format::TarGz;
    let bytes = good_bytes(format)?;
    for what in ["file", "full-directory", "symlink"] {
        let run = Run::new("dest", format.file_name(), &bytes, false)?;
        match what {
            "file" => fs::write(&run.dest, b"mine")?,
            "full-directory" => {
                fs::create_dir(&run.dest)?;
                fs::write(run.dest.join("keep.txt"), b"mine")?;
            }
            _ => {
                let other = run.root.path().join("other");
                fs::create_dir(&other)?;
                #[cfg(unix)]
                std::os::unix::fs::symlink(&other, &run.dest)?;
                #[cfg(not(unix))]
                continue;
            }
        }
        let before = run.root.listing()?;
        let error = run
            .extract(format.kind(), BIN, &Limits::default())
            .err()
            .ok_or_else(|| format!("{what}: accepted"))?;
        assert_eq!(error.code(), codes::DESTINATION, "{what}: {error}");
        assert_eq!(run.root.listing()?, before, "{what}");
    }
    Ok(())
}

#[test]
fn a_missing_or_irregular_bin_path_is_refused_and_nothing_stays() -> Test {
    let mut entries = vec![
        T::file("acme-1.0/bin/acme", b"binary"),
        T::dir("acme-1.0/dir/"),
    ];
    if cfg!(unix) {
        entries.push(T::symlink("acme-1.0/bin/link", "acme"));
    }
    let tar_bytes = gzip(&tar(&entries));
    let mut bins = vec![
        "acme-1.0/bin/absent",
        "acme-1.0/dir",
        "acme-1.0/bin",
        "../acme-1.0/bin/acme",
        "/acme-1.0/bin/acme",
        "acme-1.0\\bin\\acme",
    ];
    if cfg!(unix) {
        bins.push("acme-1.0/bin/link");
    }
    for bin in bins {
        for precreate in [false, true] {
            let run = Run::new("bin", "a.tar.gz", &tar_bytes, precreate)?;
            let error = run
                .extract(Archive::TarGz, bin, &Limits::default())
                .err()
                .ok_or_else(|| format!("{bin}: accepted"))?;
            assert_eq!(error.code(), codes::BIN_MISSING, "{bin}: {error}");
            assert!(error.to_string().contains(bin), "{bin}: {error}");
            run.assert_nothing_left(precreate, bin)?;
        }
    }
    Ok(())
}

#[test]
fn a_bare_executable_is_copied_to_bin_path() -> Test {
    let run = Run::new("none", "acme-single", b"#!/bin/sh\necho one\n", false)?;
    run.extract(Archive::None, "bin/acme", &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(
        fs::read(run.dest.join("bin/acme"))?,
        b"#!/bin/sh\necho one\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(run.dest.join("bin/acme"))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
    }
    // The archive file is not touched.
    assert_eq!(
        fs::read(run.root.path().join("acme-single"))?,
        b"#!/bin/sh\necho one\n"
    );

    let full = Run::new("none-full", "acme-single", b"x", true)?;
    fs::write(full.dest.join("old"), b"x")?;
    let error = full
        .extract(Archive::None, "acme", &Limits::default())
        .err()
        .ok_or("a full destination was accepted")?;
    assert_eq!(error.code(), codes::DESTINATION);

    let over = Run::new("none-over", "acme-single", &[0_u8; 100], false)?;
    let limits = Limits {
        max_extracted_bytes: 99,
        ..Limits::default()
    };
    let error = over
        .extract(Archive::None, "acme", &limits)
        .err()
        .ok_or("a file over the limit was accepted")?;
    assert_eq!(error.code(), codes::LIMIT_EXTRACTED);
    over.assert_nothing_left(false, "none over the limit")?;

    for bin in ["../acme", "/acme", "a/../../acme"] {
        let bad = Run::new("none-bin", "acme-single", b"x", false)?;
        let error = bad
            .extract(Archive::None, bin, &Limits::default())
            .err()
            .ok_or_else(|| format!("{bin} was accepted"))?;
        assert_eq!(error.code(), codes::BIN_MISSING, "{bin}: {error}");
        bad.assert_nothing_left(false, bin)?;
    }
    Ok(())
}

#[test]
fn a_limit_is_exact_and_names_itself_when_it_is_hit() -> Test {
    let format = Format::TarGz;
    // Entries: 3 allowed, a 4th refused.
    let limits = Limits {
        max_entries: 3,
        ..Limits::default()
    };
    let bin_entries = [
        T::file("f0", b"x"),
        T::file("f1", b"x"),
        T::file("f2", b"x"),
    ];
    let run = Run::new("edge-entries", "a.tar.gz", &gzip(&tar(&bin_entries)), false)?;
    run.extract(format.kind(), "f0", &limits)
        .map_err(|e| e.render())?;
    let four = [
        T::file("f0", b"x"),
        T::file("f1", b"x"),
        T::file("f2", b"x"),
        T::file("f3", b"x"),
    ];
    let run = Run::new("edge-entries-over", "a.tar.gz", &gzip(&tar(&four)), false)?;
    let error = run
        .extract(format.kind(), "f0", &limits)
        .err()
        .ok_or("a 4th entry was accepted")?;
    assert_eq!(error.code(), codes::LIMIT_ENTRIES);
    for part in ["max_entries", "3"] {
        assert!(error.to_string().contains(part), "{error}");
    }

    // Bytes: exactly the limit passes, one more does not.
    let limits = Limits {
        max_extracted_bytes: 10,
        ..Limits::default()
    };
    let ten = [T::file("f", &[1; 10])];
    let run = Run::new("edge-bytes", "a.tar.gz", &gzip(&tar(&ten)), false)?;
    run.extract(format.kind(), "f", &limits)
        .map_err(|e| e.render())?;
    let eleven = [T::file("f", &[1; 11])];
    let run = Run::new("edge-bytes-over", "a.tar.gz", &gzip(&tar(&eleven)), false)?;
    let error = run
        .extract(format.kind(), "f", &limits)
        .err()
        .ok_or("11 bytes were accepted")?;
    assert_eq!(error.code(), codes::LIMIT_EXTRACTED);
    for part in ["max_extracted_bytes", "10"] {
        assert!(error.to_string().contains(part), "{error}");
    }

    // Path bytes and depth.
    let limits = Limits {
        max_path_bytes: 20,
        max_depth: 3,
        ..Limits::default()
    };
    let at_edge = [
        T::file("a/b/c", b"x"),
        T::file("twenty-bytes-name-ok", b"x"),
    ];
    let run = Run::new("edge-path", "a.tar.gz", &gzip(&tar(&at_edge)), false)?;
    run.extract(format.kind(), "a/b/c", &limits)
        .map_err(|e| e.render())?;
    for (entry, code, name) in [
        (T::file("a/b/c/d", b"x"), codes::LIMIT_DEPTH, "max_depth"),
        (
            T::file("twenty-one-bytes-name", b"x"),
            codes::LIMIT_PATH,
            "max_path_bytes",
        ),
    ] {
        let run = Run::new("edge-path-over", "a.tar.gz", &gzip(&tar(&[entry])), false)?;
        let error = run
            .extract(format.kind(), "x", &limits)
            .err()
            .ok_or("an entry over the limit was accepted")?;
        assert_eq!(error.code(), code, "{error}");
        assert!(error.to_string().contains(name), "{error}");
    }
    Ok(())
}

#[test]
fn an_archive_with_the_same_hostile_entry_after_good_ones_leaves_the_good_ones_out_too() -> Test {
    let mut entries = good_tar(false)?;
    entries.push(T::file("../evil", b"x"));
    let run = Run::new("late", "a.tar.gz", &gzip(&tar(&entries)), false)?;
    let error = run
        .extract(Archive::TarGz, BIN, &Limits::default())
        .err()
        .ok_or("accepted")?;
    assert_eq!(error.code(), codes::PATH_PARENT);
    run.assert_nothing_left(false, "late hostile entry")?;
    assert!(
        !run.root
            .path()
            .parent()
            .is_some_and(|p| p.join("evil").exists())
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// What the extraction must not do.

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            source_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn the_extraction_reads_entries_itself_and_runs_no_process() -> Test {
    let mut sources = Vec::new();
    source_files(&repo().join("crates/codebase-fetch/src"), &mut sources)?;
    assert!(
        sources.len() >= 11,
        "only {} sources were scanned",
        sources.len()
    );
    for path in sources {
        let text = fs::read_to_string(&path)?;
        for forbidden in [
            ".unpack(",
            ".unpack_in(",
            "unpack_in_raw",
            ".extract(",
            "extract_unwrapped_root_dir",
            "std::process",
            "Command::new",
            "unsafe",
        ] {
            assert!(
                !text.contains(forbidden),
                "{} uses `{forbidden}`",
                path.display()
            );
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Fix round 1, B2: the `tar` crate holds a GNU long-name, long-link or pax record whole in
// memory, so the records are measured before it sees them. The framing of the guard is exact, and a record over the limit is refused.

fn tar_gz_of(entries: &[T], extra: &[u8]) -> Vec<u8> {
    let mut raw = tar(entries);
    raw.extend_from_slice(extra);
    gzip(&raw)
}

fn long_link_entries(target_len: usize) -> Vec<T> {
    vec![
        T {
            name: b"././@LongLink".to_vec(),
            flag: b'K',
            data: [vec![b't'; target_len], vec![0]].concat(),
            ..T::file("", b"")
        },
        T::symlink("link", "short"),
        T::file("f", b"x"),
    ]
}

/// One pax record, `<length> <key>=<value>\n`, with the length of the whole record in it.
fn pax_record(key: &str, value: &str) -> String {
    let body = format!(" {key}={value}\n");
    let mut digits = 1;
    loop {
        let total = body.len() + digits;
        if total.to_string().len() == digits {
            return format!("{total}{body}");
        }
        digits += 1;
    }
}

/// A pax record of `flag` that is about `payload` bytes long, and a file after it.
fn pax_entries(flag: u8, payload: usize) -> Vec<T> {
    let record = pax_record("comment", &"v".repeat(payload.saturating_sub(16)));
    vec![
        T {
            name: b"pax".to_vec(),
            flag,
            data: record.into_bytes(),
            ..T::file("", b"")
        },
        T::file("f", b"x"),
    ]
}

#[test]
fn a_record_over_the_limit_is_refused_and_one_at_the_limit_is_read() -> Test {
    let limits = Limits {
        max_record_bytes: 121,
        ..Limits::default()
    };
    // A long name: the record is the name and a NUL.
    {
        let (kind, label) = (Archive::TarGz, "gz");
        let pack = |bytes: Vec<u8>| gzip(&bytes);
        let name = |len: usize| "n".repeat(len);
        let at = Run::new(
            "record-at",
            "a.tar",
            &pack(tar(&[T::file(&name(120), b"x")])),
            false,
        )?;
        at.extract(kind, &name(120), &limits)
            .map_err(|e| format!("{label}: {}", e.render()))?;
        let over = Run::new(
            "record-over",
            "a.tar",
            &pack(tar(&[T::file(&name(121), b"x")])),
            false,
        )?;
        let error = over
            .extract(kind, &name(121), &limits)
            .err()
            .ok_or_else(|| format!("{label}: 122 bytes of record were read"))?;
        assert_eq!(error.code(), codes::LIMIT_RECORD, "{label}: {error}");
        assert!(error.to_string().contains("max_record_bytes"), "{error}");
        over.assert_nothing_left(false, "long name over")?;

        // The other three kinds of record are measured the same way.
        for (what, entries) in [
            ("long link", long_link_entries(300)),
            ("pax local", pax_entries(b'x', 300)),
            ("pax global", pax_entries(b'g', 300)),
        ] {
            let run = Run::new("record-kinds", "a.tar", &pack(tar(&entries)), false)?;
            let error = run
                .extract(kind, "f", &limits)
                .err()
                .ok_or_else(|| format!("{label} {what}: accepted"))?;
            assert_eq!(error.code(), codes::LIMIT_RECORD, "{label} {what}: {error}");
            run.assert_nothing_left(false, what)?;
        }
        for (what, entries) in [
            ("long link", long_link_entries(20)),
            ("pax local", pax_entries(b'x', 60)),
            ("pax global", pax_entries(b'g', 60)),
        ] {
            let run = Run::new("record-small", "a.tar", &pack(tar(&entries)), false)?;
            run.extract(kind, "f", &limits)
                .map_err(|e| format!("{label} {what}: {}", e.render()))?;
        }
    }
    Ok(())
}

#[test]
fn the_framing_stays_exact_through_every_padding_and_both_size_forms() -> Test {
    let mut entries = Vec::new();
    for (index, size) in [0_usize, 1, 511, 512, 513, 1025, 4096]
        .into_iter()
        .enumerate()
    {
        let entry = T::file(
            &format!("f{index}"),
            &vec![b'a' + u8::try_from(index)?; size],
        );
        entries.push(if index % 2 == 0 {
            entry.binary()
        } else {
            entry
        });
    }
    let run = Run::new("frame-ok", "a.tar.gz", &tar_gz_of(&entries, b""), false)?;
    run.extract(Archive::TarGz, "f1", &Limits::default())
        .map_err(|e| e.render())?;
    for (index, size) in [0_usize, 1, 511, 512, 513, 1025, 4096]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            fs::metadata(run.dest.join(format!("f{index}")))?.len(),
            u64::try_from(size)?
        );
    }
    // After all of them, a record over the limit is still found: nothing was misread as data.
    let limits = Limits {
        max_record_bytes: 150,
        ..Limits::default()
    };
    let mut hidden = entries.clone();
    hidden.push(T::file(&"n".repeat(200), b"x"));
    let run = Run::new("frame-hidden", "a.tar.gz", &tar_gz_of(&hidden, b""), false)?;
    let error = run
        .extract(Archive::TarGz, "f1", &limits)
        .err()
        .ok_or("the oversized record after the padded entries was read")?;
    assert_eq!(error.code(), codes::LIMIT_RECORD, "{error}");
    // The same behind an entry whose size is written in base 256.
    let hidden = [
        T::file("a", &[7; 700]).binary(),
        T::file(&"n".repeat(200), b"x"),
    ];
    let run = Run::new("frame-binary", "a.tar.gz", &tar_gz_of(&hidden, b""), false)?;
    let error = run
        .extract(Archive::TarGz, "a", &limits)
        .err()
        .ok_or("the oversized record after a base-256 entry was read")?;
    assert_eq!(error.code(), codes::LIMIT_RECORD, "{error}");
    Ok(())
}

#[test]
fn what_follows_the_end_of_the_archive_is_not_looked_at() -> Test {
    // Blocking factor padding, and bytes that would be a record header if anyone read them.
    let mut tail = vec![0_u8; 10240];
    tail.extend_from_slice(&tar(&[T::file(&"n".repeat(200), b"x")]));
    let limits = Limits {
        max_record_bytes: 150,
        ..Limits::default()
    };
    let run = Run::new(
        "after-end",
        "a.tar.gz",
        &tar_gz_of(&[T::file("f", b"x")], &tail),
        false,
    )?;
    run.extract(Archive::TarGz, "f", &limits)
        .map_err(|e| e.render())?;
    Ok(())
}

#[test]
fn a_pax_size_override_is_refused_because_it_moves_the_framing() -> Test {
    // `size=0` makes the `tar` crate skip no data for the next entry, whatever its header says:
    // what the header calls data is then read as headers, where a record can hide.
    let record = b"9 size=0\n".to_vec();
    let entries = [
        T {
            name: b"pax".to_vec(),
            flag: b'x',
            data: record,
            ..T::file("", b"")
        },
        T::file("f", &[0; 1024]),
    ];
    let run = Run::new("pax-size", "a.tar", &gzip(&tar(&entries)), false)?;
    let error = run
        .extract(Archive::TarGz, "f", &Limits::default())
        .err()
        .ok_or("a pax size override was accepted")?;
    assert_eq!(error.code(), codes::ARCHIVE_UNREADABLE, "{error}");
    assert!(error.to_string().contains("size"), "{error}");
    run.assert_nothing_left(false, "pax size")?;
    // Other pax keys are fine.
    let ok = [
        T {
            name: b"pax".to_vec(),
            flag: b'x',
            data: b"13 mtime=1.5\n".to_vec(),
            ..T::file("", b"")
        },
        T::file("f", b"x"),
    ];
    let run = Run::new("pax-mtime", "a.tar.gz", &gzip(&tar(&ok)), false)?;
    run.extract(Archive::TarGz, "f", &Limits::default())
        .map_err(|e| e.render())?;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Fix round 2. B3: the `tar` crate keeps a record of every extension header of a GNU sparse
// entry, so a sparse entry is refused at its header. B1-bis: tar.xz is not supported yet.

#[test]
fn a_gnu_sparse_entry_is_refused_as_a_special_file() -> Test {
    for blocks in [0_u64, 1, 5] {
        let run = Run::new(
            "sparse",
            "a.tar.gz",
            &gzip(&archives::sparse_tar(blocks)),
            false,
        )?;
        let error = run
            .extract(Archive::TarGz, "f", &Limits::default())
            .err()
            .ok_or("a sparse entry was accepted")?;
        assert_eq!(
            error.code(),
            codes::SPECIAL_FILE,
            "{blocks} blocks: {error}"
        );
        run.assert_nothing_left(false, "sparse entry")?;
    }
    Ok(())
}

#[test]
fn a_gnu_header_that_says_more_headers_follow_is_refused_whatever_its_type() -> Test {
    // A regular file, with the old GNU magic and the `isextended` byte set.
    let bytes = gzip(&archives::gnu_file_with_isextended("f", b"data"));
    let run = Run::new("isextended", "a.tar.gz", &bytes, false)?;
    let error = run
        .extract(Archive::TarGz, "f", &Limits::default())
        .err()
        .ok_or("a header with isextended set was accepted")?;
    assert_eq!(error.code(), codes::SPECIAL_FILE, "{error}");
    run.assert_nothing_left(false, "isextended")?;
    Ok(())
}

#[test]
fn headers_that_look_a_little_like_sparse_ones_but_are_not_still_extract() -> Test {
    // A POSIX header with a long prefix: its byte 482 is a letter of the path, not a flag.
    let prefix = "p".repeat(150);
    let bytes = gzip(&archives::ustar_with_long_prefix(&prefix, "file", b"data"));
    let run = Run::new("long-prefix", "a.tar.gz", &bytes, false)?;
    let path = format!("{prefix}/file");
    run.extract(Archive::TarGz, &path, &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(fs::read(run.dest.join(&path))?, b"data");
    // An old GNU header, as GNU tar writes it, with nothing sparse in it.
    let entries = [
        T::dir("d/").gnu(),
        T::file("d/f", b"hello").gnu().mode(0o755),
        T::file("d/g", &[7; 1000]).gnu().binary(),
    ];
    let run = Run::new("old-gnu", "a.tar.gz", &gzip(&tar(&entries)), false)?;
    run.extract(Archive::TarGz, "d/f", &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(fs::read(run.dest.join("d/f"))?, b"hello");
    assert_eq!(fs::metadata(run.dest.join("d/g"))?.len(), 1000);
    Ok(())
}

#[test]
fn the_other_entry_types_of_old_tar_are_refused_without_being_read() -> Test {
    // `X` (Solaris extended header), `V` (volume), `M` (multi-volume), `N` (old long name), `D`
    // (GNU directory dump), `7` (contiguous): the `tar` crate skips their data and the extraction
    // refuses them as special files.
    for flag in [b'X', b'V', b'M', b'N', b'D', b'7'] {
        let entries = [T::special("odd", flag), T::file("f", b"x")];
        let run = Run::new("old-types", "a.tar.gz", &gzip(&tar(&entries)), false)?;
        let error = run
            .extract(Archive::TarGz, "f", &Limits::default())
            .err()
            .ok_or_else(|| format!("type {} was accepted", char::from(flag)))?;
        assert_eq!(
            error.code(),
            codes::SPECIAL_FILE,
            "{}: {error}",
            char::from(flag)
        );
        run.assert_nothing_left(false, "old type")?;
    }
    Ok(())
}

#[test]
fn pax_keys_for_sparse_files_do_not_make_the_tar_crate_read_anything_more() -> Test {
    // The crate looks at `size`, `uid` and `gid` of a pax record and nothing else: a sparse key
    // leaves the entry an ordinary file.
    let record = pax_record("GNU.sparse.realsize", "1099511627776");
    let entries = [
        T {
            name: b"pax".to_vec(),
            flag: b'x',
            data: record.into_bytes(),
            ..T::file("", b"")
        },
        T::file("f", b"data"),
    ];
    let run = Run::new("pax-sparse", "a.tar.gz", &gzip(&tar(&entries)), false)?;
    run.extract(Archive::TarGz, "f", &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(fs::read(run.dest.join("f"))?, b"data");
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Round 4: what an extraction keeps in memory and the time it spends, accounted.

/// The error of an extraction that must fail.
fn refused(run: &Run, kind: Archive, bin: &str, limits: &Limits) -> Result<FetchError, String> {
    run.extract(kind, bin, limits)
        .err()
        .ok_or_else(|| "the archive was extracted".to_owned())
}

#[test]
fn directories_implied_by_a_path_count_against_max_entries() -> Test {
    // `a/b/c/f` makes four nodes: `a`, `a/b`, `a/b/c` and the file.
    let tar_bytes = gzip(&tar(&[T::file("a/b/c/f", b"x")]));
    let zip_bytes = zip(&[Z::file("a/b/c/f", b"x")]);
    for (format, bytes) in [(Format::TarGz, &tar_bytes), (Format::Zip, &zip_bytes)] {
        let at_limit = Limits {
            max_entries: 4,
            ..Limits::default()
        };
        let run = Run::new("implied", format.file_name(), bytes, false)?;
        run.extract(format.kind(), "a/b/c/f", &at_limit)
            .map_err(|e| e.render())?;
        let over = Limits {
            max_entries: 3,
            ..Limits::default()
        };
        let run = Run::new("implied-over", format.file_name(), bytes, false)?;
        let error = refused(&run, format.kind(), "a/b/c/f", &over)?;
        assert_eq!(
            code_and_key(&error),
            (codes::LIMIT_ENTRIES, "a/b/c/f".to_owned()),
            "{error}"
        );
        assert!(error.to_string().contains("max_entries"), "{error}");
        run.assert_nothing_left(false, "implied directories")?;
    }
    Ok(())
}

#[test]
fn pax_global_records_count_against_max_entries() -> Test {
    let global = T {
        name: b"pax".to_vec(),
        flag: b'g',
        data: pax_record("comment", "x").into_bytes(),
        ..T::file("", b"")
    };
    let entries = [global.clone(), global.clone(), global, T::file("f", b"x")];
    let bytes = gzip(&tar(&entries));
    let run = Run::new("global", "a.tar.gz", &bytes, false)?;
    run.extract(
        Archive::TarGz,
        "f",
        &Limits {
            max_entries: 4,
            ..Limits::default()
        },
    )
    .map_err(|e| e.render())?;
    let run = Run::new("global-over", "a.tar.gz", &bytes, false)?;
    let error = refused(
        &run,
        Archive::TarGz,
        "f",
        &Limits {
            max_entries: 3,
            ..Limits::default()
        },
    )?;
    assert_eq!(error.code(), codes::LIMIT_ENTRIES, "{error}");
    run.assert_nothing_left(false, "pax global records")?;
    Ok(())
}

#[test]
fn the_names_kept_in_memory_have_an_exact_limit() -> Test {
    // `ab/cde`: the directory `ab` keeps 2 + 2 bytes, the file `cde` 3 + 3; the link `l` keeps
    // 1 + 1 and its target `ab/cde` 6. Total 18.
    let tar_bytes = gzip(&tar(&[T::file("ab/cde", b"x"), T::symlink("l", "ab/cde")]));
    let zip_bytes = zip(&[Z::file("ab/cde", b"x"), Z::symlink("l", "ab/cde")]);
    for (format, bytes) in [(Format::TarGz, &tar_bytes), (Format::Zip, &zip_bytes)] {
        let run = Run::new("names", format.file_name(), bytes, false)?;
        run.extract(
            format.kind(),
            "ab/cde",
            &Limits {
                max_names_bytes: 18,
                ..Limits::default()
            },
        )
        .map_err(|e| e.render())?;
        let run = Run::new("names-over", format.file_name(), bytes, false)?;
        let error = refused(
            &run,
            format.kind(),
            "ab/cde",
            &Limits {
                max_names_bytes: 17,
                ..Limits::default()
            },
        )?;
        assert_eq!(
            code_and_key(&error),
            (codes::LIMIT_INDEX, "l".to_owned()),
            "{error}"
        );
        for part in ["max_names_bytes", "17"] {
            assert!(error.to_string().contains(part), "{error}");
        }
        run.assert_nothing_left(false, "names")?;
    }
    Ok(())
}

#[test]
fn links_through_links_are_still_followed_once_each() -> Test {
    // A regression guard, not a check of a fix: it passes on the code before round 4 too. It
    // holds the rules the walk of round 4 must keep: a chain of 40 links is followed, 41 is a
    // loop, a link that leaves the root through a chain is refused.
    for (count, ok) in [(40_usize, true), (41, false)] {
        let mut entries = vec![T::file("f", b"x")];
        entries.push(T::symlink("l0", "f"));
        for index in 1..count {
            entries.push(T::symlink(&format!("l{index}"), &format!("l{}", index - 1)));
        }
        entries.push(T::symlink("top", &format!("l{}", count - 1)));
        let run = Run::new("chain", "a.tar.gz", &gzip(&tar(&entries)), false)?;
        let outcome = run.extract(Archive::TarGz, "f", &Limits::default());
        if ok {
            outcome.map_err(|e| e.render())?;
        } else {
            let error = outcome.err().ok_or("41 hops were accepted")?;
            assert_eq!(error.code(), codes::LINK_OUTSIDE, "{error}");
            assert!(error.to_string().contains("loop"), "{error}");
        }
    }
    let entries = [
        T::file("f", b"x"),
        T::dir("p/q"),
        T::symlink("p/q/up", ".."),
        T::symlink("p/up2", "q/up/.."),
        T::symlink("r", "p/up2/.."),
    ];
    let run = Run::new("chain-out", "a.tar.gz", &gzip(&tar(&entries)), false)?;
    let error = refused(&run, Archive::TarGz, "f", &Limits::default())?;
    assert_eq!(code_and_key(&error), (codes::LINK_OUTSIDE, "r".to_owned()));
    Ok(())
}

#[test]
fn a_zip_end_record_over_the_limits_is_refused_before_the_directory_is_read() -> Test {
    let entries: Vec<Z> = (0..5).map(|i| Z::file(&format!("f{i}"), b"x")).collect();
    let bytes = zip(&entries);
    let run = Run::new("eocd-count", "a.zip", &bytes, false)?;
    let error = refused(
        &run,
        Archive::Zip,
        "f0",
        &Limits {
            max_entries: 4,
            ..Limits::default()
        },
    )?;
    assert_eq!(error.code(), codes::LIMIT_ENTRIES, "{error}");
    // Each header is 46 bytes and a name of 2: the directory is 240 bytes.
    let run = Run::new("eocd-size", "a.zip", &bytes, false)?;
    run.extract(
        Archive::Zip,
        "f0",
        &Limits {
            max_central_directory_bytes: 240,
            ..Limits::default()
        },
    )
    .map_err(|e| e.render())?;
    let run = Run::new("eocd-size-over", "a.zip", &bytes, false)?;
    let error = refused(
        &run,
        Archive::Zip,
        "f0",
        &Limits {
            max_central_directory_bytes: 239,
            ..Limits::default()
        },
    )?;
    assert_eq!(error.code(), codes::LIMIT_INDEX, "{error}");
    for part in ["max_central_directory_bytes", "239"] {
        assert!(error.to_string().contains(part), "{error}");
    }
    run.assert_nothing_left(false, "central directory")?;

    // A ZIP64 end record is read the same way: the real one extracts, one that claims more
    // entries than the limit does not.
    let run = Run::new(
        "eocd64",
        "a.zip",
        &archives::zip_with_end(
            &entries,
            &archives::End::Zip64 {
                count: None,
                size: None,
            },
        ),
        false,
    )?;
    run.extract(Archive::Zip, "f0", &Limits::default())
        .map_err(|e| e.render())?;
    let run = Run::new(
        "eocd64-count",
        "a.zip",
        &archives::zip_with_end(
            &entries,
            &archives::End::Zip64 {
                count: Some(1 << 40),
                size: None,
            },
        ),
        false,
    )?;
    let error = refused(&run, Archive::Zip, "f0", &Limits::default())?;
    assert_eq!(error.code(), codes::LIMIT_ENTRIES, "{error}");
    Ok(())
}

#[test]
fn a_zip_whose_end_is_ambiguous_is_refused() -> Test {
    // The zip reader picks among end records by rules of its own; the check before it reads
    // only one layout, so anything else is refused rather than read two ways.
    let entries = [Z::file("f", b"x")];
    for (label, end) in [
        ("twice", archives::End::Twice),
        ("trailing", archives::End::Trailing(b"junk".to_vec())),
        ("gap", archives::End::Gap),
    ] {
        let run = Run::new(
            label,
            "a.zip",
            &archives::zip_with_end(&entries, &end),
            false,
        )?;
        let error = refused(&run, Archive::Zip, "f", &Limits::default())?;
        assert_eq!(error.code(), codes::ARCHIVE_UNREADABLE, "{label}: {error}");
        run.assert_nothing_left(false, label)?;
    }
    Ok(())
}

#[test]
fn zip_entries_that_share_their_bytes_are_refused() -> Test {
    // Two names, one local header and one stream: each byte of the file may be read for one
    // entry only, so that the bytes read stay bounded by the file.
    let work = Temp::new("shared")?;
    let path = work.path().join("a.zip");
    archives::write_shared_header_zip(&path, 2, 50)?;
    let error = extract(
        &path,
        Archive::Zip,
        "n00000",
        &work.path().join("dest"),
        &Limits::default(),
    )
    .err()
    .ok_or("two entries sharing one header were extracted")?;
    assert_eq!(error.code(), codes::ARCHIVE_UNREADABLE, "{error}");
    assert!(error.to_string().contains("overlap"), "{error}");
    assert!(!work.path().join("dest").exists());
    // One name over the same bytes is an ordinary entry.
    let path = work.path().join("b.zip");
    archives::write_shared_header_zip(&path, 1, 50)?;
    extract(
        &path,
        Archive::Zip,
        "n00000",
        &work.path().join("dest-b"),
        &Limits::default(),
    )
    .map_err(|e| e.render())?;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Round 5: pax records counted, links named in ASCII, nested zips, gzip members.

/// A pax header of `records` records `5 a=\n`, then an empty file `f`.
fn pax_unit(records: usize) -> Vec<T> {
    vec![
        T {
            name: b"pax".to_vec(),
            flag: b'x',
            data: "5 a=\n".repeat(records).into_bytes(),
            ..T::file("", b"")
        },
        T::file("f", b""),
    ]
}

#[test]
fn a_pax_header_has_at_most_64_records() -> Test {
    let run = Run::new("pax-64", "a.tar.gz", &gzip(&tar(&pax_unit(64))), false)?;
    run.extract(Archive::TarGz, "f", &Limits::default())
        .map_err(|e| e.render())?;
    let run = Run::new("pax-65", "a.tar.gz", &gzip(&tar(&pax_unit(65))), false)?;
    let error = refused(&run, Archive::TarGz, "f", &Limits::default())?;
    assert_eq!(error.code(), codes::LIMIT_RECORD, "{error}");
    assert!(error.to_string().contains("64 records"), "{error}");
    run.assert_nothing_left(false, "pax records")?;
    Ok(())
}

#[test]
fn pax_record_bytes_count_against_max_names_bytes() -> Test {
    // Two pax headers of 320 bytes each, before two files `f` with the same content. The
    // names (`f`, 2 bytes) are counted on their own.
    let mut entries = pax_unit(64);
    entries.extend(pax_unit(64));
    let bytes = gzip(&tar(&entries));
    let run = Run::new("pax-bytes", "a.tar.gz", &bytes, false)?;
    run.extract(
        Archive::TarGz,
        "f",
        &Limits {
            max_names_bytes: 640,
            ..Limits::default()
        },
    )
    .map_err(|e| e.render())?;
    let run = Run::new("pax-bytes-over", "a.tar.gz", &bytes, false)?;
    let error = refused(
        &run,
        Archive::TarGz,
        "f",
        &Limits {
            max_names_bytes: 639,
            ..Limits::default()
        },
    )?;
    assert_eq!(error.code(), codes::LIMIT_INDEX, "{error}");
    for part in ["pax", "max_names_bytes", "639"] {
        assert!(error.to_string().contains(part), "{error}");
    }
    run.assert_nothing_left(false, "pax bytes")?;
    Ok(())
}

#[test]
fn link_names_and_targets_are_plain_ascii_without_a_trailing_dot_or_space() -> Test {
    for (name, target, key) in [
        ("l\u{e9}", "f", "l\u{e9}"),
        ("l", "\u{e9}", "l"),
        ("l.", "f", "l."),
        ("l ", "f", "l "),
        ("d./l", "f", "d./l"),
        ("l", "f.", "l"),
        ("l", "d /f", "l"),
        ("l", "...", "l"),
    ] {
        for format in Format::ALL {
            let bytes = match format {
                Format::TarGz => gzip(&tar(&[T::file("f", b"x"), T::symlink(name, target)])),
                Format::Zip => zip(&[Z::file("f", b"x"), Z::symlink(name, target)]),
            };
            let run = Run::new("ascii-link", format.file_name(), &bytes, false)?;
            let error = refused(&run, format.kind(), "f", &Limits::default())?;
            assert_eq!(
                code_and_key(&error),
                (codes::LINK_OUTSIDE, key.to_owned()),
                "{name} -> {target}: {error}"
            );
        }
    }
    // A file or a directory may still have such a name: only links are looked up through.
    let bytes = gzip(&tar(&[
        T::file("\u{e9}t\u{e9}/f.", b"x"),
        T::symlink("l", "./f/../f"),
    ]));
    let run = Run::new("ascii-file", "a.tar.gz", &bytes, false)?;
    run.extract(Archive::TarGz, "\u{e9}t\u{e9}/f.", &Limits::default())
        .map_err(|e| e.render())?;
    Ok(())
}

#[test]
fn a_zip_whose_last_entry_is_a_stored_zip_extracts() -> Test {
    // The end record of the inner zip is in the last 64 KiB of the outer one.
    let inner = zip(&[Z::file("x", b"y")]);
    let bytes = zip(&[Z::file("f", b"x"), Z::file("inner.zip", &inner)]);
    let run = Run::new("nested", "a.zip", &bytes, false)?;
    run.extract(Archive::Zip, "f", &Limits::default())
        .map_err(|e| e.render())?;
    assert_eq!(fs::read(run.dest.join("inner.zip"))?, inner);
    // An end record hidden in the comment of the real one is still refused: the zip reader
    // would look at it first.
    let mut comment = b"PK\x05\x06".to_vec();
    comment.extend_from_slice(&[0; 18]);
    let mut bytes = zip(&[Z::file("f", b"x")]);
    let len = bytes.len();
    if let Some(field) = bytes.get_mut(len - 2..) {
        field.copy_from_slice(&u16::try_from(comment.len())?.to_le_bytes());
    }
    bytes.extend_from_slice(&comment);
    let run = Run::new("comment-end", "a.zip", &bytes, false)?;
    let error = refused(&run, Archive::Zip, "f", &Limits::default())?;
    assert_eq!(error.code(), codes::ARCHIVE_UNREADABLE, "{error}");
    Ok(())
}

#[test]
fn a_zip_made_by_info_zip_with_a_stored_zip_last_extracts() -> Test {
    let work = Temp::new("info-zip")?;
    let tree = work.path().join("tree");
    fs::create_dir_all(tree.join("bin"))?;
    fs::write(tree.join("bin/acme"), b"#!/bin/sh\necho acme\n")?;
    let inner = zip(&[Z::file("x", b"y")]);
    fs::write(tree.join("last.zip"), &inner)?;
    let out = work.path().join("out.zip");
    for args in [
        vec!["-q", "-r", "-y", "-n", ".zip"],
        vec!["-q", "-y", "-n", ".zip"],
    ] {
        let what = if args.contains(&"-r") {
            "bin"
        } else {
            "last.zip"
        };
        let status = match std::process::Command::new("zip")
            .args(&args)
            .arg(&out)
            .arg(what)
            .current_dir(&tree)
            .status()
        {
            Ok(status) => status,
            // The Windows runners have no Info-ZIP; Linux and macOS ones do.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("skipped: no `zip` program on this machine");
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        assert!(status.success(), "`zip` failed: {status}");
    }
    let dest = work.path().join("dest");
    extract(&out, Archive::Zip, "bin/acme", &dest, &Limits::default()).map_err(|e| e.render())?;
    assert_eq!(fs::read(dest.join("last.zip"))?, inner);
    Ok(())
}

#[test]
fn a_second_gzip_member_is_refused() -> Test {
    // The decoder reads the first member only: a second one would be bytes nobody checks.
    let mut bytes = gzip(&tar(&[T::file("f", b"x")]));
    bytes.extend_from_slice(&gzip(&tar(&[T::file("g", b"y")])));
    let run = Run::new("members", "a.tar.gz", &bytes, false)?;
    let error = refused(&run, Archive::TarGz, "f", &Limits::default())?;
    assert_eq!(error.code(), codes::ARCHIVE_UNREADABLE, "{error}");
    assert!(error.to_string().contains("gzip member"), "{error}");
    run.assert_nothing_left(false, "gzip members")?;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// B1 and B2 measured: the extraction runs in a child process that reports its peak memory.

#[cfg(target_os = "linux")]
mod memory {
    use super::*;
    use std::io::Write;
    use std::process::Command;

    const MB: u64 = 1024 * 1024;

    fn hwm_kb() -> Result<u64, Box<dyn Error>> {
        let status = fs::read_to_string("/proc/self/status")?;
        let line = status
            .lines()
            .find(|l| l.starts_with("VmHWM:"))
            .ok_or("no VmHWM")?;
        Ok(line.split_whitespace().nth(1).ok_or("no value")?.parse()?)
    }

    /// Runs one extraction and prints its outcome and the peak resident memory of the process.
    #[test]
    #[ignore = "run by the tests below, in a process of its own"]
    fn child() -> Test {
        let archive = PathBuf::from(std::env::var("CODEBASE_FETCH_CHILD_ARCHIVE")?);
        let kind = match std::env::var("CODEBASE_FETCH_CHILD_KIND")?.as_str() {
            "gz" => Archive::TarGz,
            "zip" => Archive::Zip,
            other => return Err(format!("unknown kind {other}").into()),
        };
        let bin = std::env::var("CODEBASE_FETCH_CHILD_BIN")?;
        let mut limits = Limits::default();
        for (name, field) in [
            (
                "CODEBASE_FETCH_CHILD_EXTRACTED",
                &mut limits.max_extracted_bytes,
            ),
            ("CODEBASE_FETCH_CHILD_RECORD", &mut limits.max_record_bytes),
            ("CODEBASE_FETCH_CHILD_NAMES", &mut limits.max_names_bytes),
            (
                "CODEBASE_FETCH_CHILD_CD",
                &mut limits.max_central_directory_bytes,
            ),
        ] {
            if let Ok(value) = std::env::var(name) {
                *field = value.parse()?;
            }
        }
        if let Ok(value) = std::env::var("CODEBASE_FETCH_CHILD_ENTRIES") {
            limits.max_entries = value.parse()?;
        }
        let dest = archive.with_extension("out");
        let started = std::time::Instant::now();
        let extracted = extract(&archive, kind, &bin, &dest, &limits);
        let millis = started.elapsed().as_millis();
        let outcome = match extracted {
            Ok(()) => format!("OK {}", fs::metadata(dest.join(&bin))?.len()),
            Err(error) => error.code().to_owned() + " " + &error.to_string().replace('\n', " | "),
        };
        println!("RESULT {outcome}");
        println!("HWM {}", hwm_kb()?);
        println!("TIME {millis}");
        drop(fs::remove_dir_all(&dest));
        std::io::stdout().flush()?;
        Ok(())
    }

    /// The outcome line, the peak memory in kB and the time of the extraction in milliseconds.
    struct Measure {
        result: String,
        hwm: u64,
        millis: u64,
    }

    /// (the outcome line, peak memory in kB)
    fn measured(
        archive: &Path,
        kind: &str,
        bin: &str,
        env: &[(&str, u64)],
    ) -> Result<(String, u64), Box<dyn Error>> {
        measured_under(archive, kind, bin, env, None)
    }

    /// The same, in a process whose address space is limited to this many kB (`ulimit -v`): a
    /// process that goes over it is killed, and the test fails because it did not finish.
    fn measured_under(
        archive: &Path,
        kind: &str,
        bin: &str,
        env: &[(&str, u64)],
        address_space_kb: Option<u64>,
    ) -> Result<(String, u64), Box<dyn Error>> {
        let measure = measure_under(archive, kind, bin, env, address_space_kb)?;
        Ok((measure.result, measure.hwm))
    }

    fn measure_under(
        archive: &Path,
        kind: &str,
        bin: &str,
        env: &[(&str, u64)],
        address_space_kb: Option<u64>,
    ) -> Result<Measure, Box<dyn Error>> {
        let exe = std::env::current_exe()?;
        let mut command = match address_space_kb {
            Some(kb) => {
                let mut command = Command::new("sh");
                command
                    .arg("-c")
                    .arg(format!("ulimit -v {kb}; exec \"$0\" \"$@\""))
                    .arg(&exe);
                command
            }
            None => Command::new(&exe),
        };
        command
            .args([
                "--exact",
                "memory::child",
                "--include-ignored",
                "--nocapture",
            ])
            .env("CODEBASE_FETCH_CHILD_ARCHIVE", archive)
            .env("CODEBASE_FETCH_CHILD_KIND", kind)
            .env("CODEBASE_FETCH_CHILD_BIN", bin);
        for (name, value) in env {
            command.env(format!("CODEBASE_FETCH_CHILD_{name}"), value.to_string());
        }
        let output = command.output()?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let result = text
            .lines()
            .find_map(|l| l.strip_prefix("RESULT "))
            .ok_or_else(|| {
                format!(
                    "the child did not finish: {:?}\n{text}\n{}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                )
            })?
            .to_owned();
        let hwm = text
            .lines()
            .find_map(|l| l.strip_prefix("HWM "))
            .ok_or("no HWM")?
            .parse()?;
        let millis = text
            .lines()
            .find_map(|l| l.strip_prefix("TIME "))
            .ok_or("no TIME")?
            .parse()?;
        // Shown when a test fails, so that a bound can be read against the peak.
        eprintln!(
            "{} ({kind}): {result:.60} peak {hwm} kB in {millis} ms",
            archive.display()
        );
        Ok(Measure {
            result,
            hwm,
            millis,
        })
    }

    /// The peak a refused archive may reach: the process alone, a few buffers, no block.
    const SMALL_KB: u64 = 30_000;

    fn system_xz(plain: &Path, args: &[&str]) -> Result<PathBuf, Box<dyn Error>> {
        let status = Command::new("xz")
            .arg("-T1")
            .args(args)
            .arg("-f")
            .arg(plain)
            .status()?;
        assert!(
            status.success(),
            "the system `xz` must be installed to run this test"
        );
        Ok(PathBuf::from(format!("{}.xz", plain.display())))
    }

    #[test]
    fn a_sparse_header_chain_is_refused_with_a_small_peak_under_a_memory_limit() -> Test {
        let work = Temp::new("mem-sparse")?;
        for mib in [64_u64, 512] {
            let gz = work.path().join(format!("sparse-{mib}.tar.gz"));
            archives::write_sparse_gz(&gz, mib * MB / 512)?;
            // One gigabyte of address space: the process is killed if it keeps a record of the
            // chain, and the test then fails because the child never reports.
            let (result, hwm) = measured_under(&gz, "gz", "f", &[], Some(1_000_000))?;
            assert!(
                result.starts_with(codes::SPECIAL_FILE),
                "{mib} MiB: {result}"
            );
            assert!(hwm < SMALL_KB, "{mib} MiB: peak {hwm} kB");
            fs::remove_file(&gz)?;
        }
        Ok(())
    }

    #[test]
    fn a_tar_xz_is_refused_before_it_is_read() -> Test {
        let work = Temp::new("xz-refused")?;
        let plain = work.path().join("acme.tar");
        fs::write(&plain, tar(&good_tar(false)?))?;
        let xz = system_xz(&plain, &[])?;
        let dest = work.path().join("dest");
        let error = extract(&xz, Archive::TarXz, BIN, &dest, &Limits::default())
            .err()
            .ok_or("a tar.xz was extracted")?;
        assert_eq!(error.code(), codes::NOT_EXTRACTABLE, "{error}");
        let text = error.to_string();
        for part in ["tar.xz is not supported yet", "tar.gz", "zip"] {
            assert!(text.contains(part), "{part} is not in {text}");
        }
        assert!(!dest.exists(), "the destination was touched");
        // Refused before it is opened: a file that is not there gets the same answer.
        let error = extract(
            &work.path().join("absent.tar.xz"),
            Archive::TarXz,
            BIN,
            &dest,
            &Limits::default(),
        )
        .err()
        .ok_or("accepted")?;
        assert_eq!(error.code(), codes::NOT_EXTRACTABLE, "{error}");
        // And a destination that is in use is left alone.
        fs::create_dir(&dest)?;
        fs::write(dest.join("mine"), b"x")?;
        let error = extract(&xz, Archive::TarXz, BIN, &dest, &Limits::default())
            .err()
            .ok_or("accepted")?;
        assert_eq!(error.code(), codes::NOT_EXTRACTABLE, "{error}");
        assert_eq!(fs::read(dest.join("mine"))?, b"x");
        Ok(())
    }

    #[test]
    fn a_huge_record_is_refused_without_being_read_into_memory() -> Test {
        let work = Temp::new("mem-record")?;
        for (flag, name) in [
            (b'L', "././@LongLink"),
            (b'K', "././@LongLink"),
            (b'x', "pax"),
            (b'g', "pax"),
        ] {
            let gz = work.path().join(format!("{}.tar.gz", char::from(flag)));
            archives::write_big_gz(&gz, name, flag, 160 * MB)?;
            let (result, hwm) = measured(&gz, "gz", "f", &[])?;
            assert!(
                result.starts_with(codes::LIMIT_RECORD),
                "gz {}: {result}",
                char::from(flag)
            );
            assert!(result.contains("max_record_bytes"), "{result}");
            assert!(hwm < SMALL_KB, "gz {}: peak {hwm} kB", char::from(flag));
        }
        Ok(())
    }

    // Round 4. The bound of `docs/fetch.md` for what an extraction holds about an archive at
    // the default limits, whatever the archive: the peak of the whole test process, in kB.
    const INDEX_BOUND_KB: u64 = 150_000;

    /// A path of 64 components of 32 bytes (2 111 bytes), the first one distinct for each
    /// `index`: every entry implies 63 directories of its own. It stays well under the 4 096
    /// bytes the operating system accepts for the destination path plus this one, which the
    /// runner's long temporary directory exceeded with components of 62 bytes.
    fn deep_path(index: usize) -> String {
        let mut comps = vec![format!("{index:06}{}", "d".repeat(26))];
        comps.extend(std::iter::repeat_n("c".repeat(32), 63));
        comps.join("/")
    }

    #[test]
    fn deep_paths_stay_within_the_bound_of_the_path_table() -> Test {
        // Review round 3: 2 000 such entries peaked at 531 MiB and took 18 s, 6 000 aborted
        // the process under 1 GB.
        let work = Temp::new("deep")?;
        for entries in [2_000_usize, 6_000] {
            let gz = work.path().join(format!("deep-{entries}.tar.gz"));
            archives::write_tar_gz(
                &gz,
                &mut (0..entries).map(|index| T::file(&deep_path(index), b"x")),
            )?;
            let measure = measure_under(&gz, "gz", "f", &[], Some(1_000_000))?;
            assert!(
                measure.result.starts_with(codes::LIMIT_ENTRIES),
                "{entries}: {}",
                measure.result
            );
            assert!(
                measure.hwm < INDEX_BOUND_KB,
                "{entries}: peak {} kB",
                measure.hwm
            );
            // Almost all of it is the file system making and then removing 100 000 nested
            // directories: 16 s in a release build here, about as long in a debug build.
            assert!(measure.millis < 60_000, "{entries}: {} ms", measure.millis);
        }
        Ok(())
    }

    #[test]
    fn long_link_names_and_targets_stay_within_the_bound() -> Test {
        // Review round 3: 10 000 links with names and targets of 4 000 bytes peaked at 244 MB.
        let work = Temp::new("links")?;
        let gz = work.path().join("links.tar.gz");
        archives::write_tar_gz(
            &gz,
            &mut (0..10_000_usize).map(|index| {
                T::symlink(
                    &format!("{index:06}{}", "n".repeat(3_994)),
                    &"t".repeat(4_000),
                )
            }),
        )?;
        let measure = measure_under(&gz, "gz", "f", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::LIMIT_INDEX),
            "{}",
            measure.result
        );
        assert!(measure.hwm < INDEX_BOUND_KB, "peak {} kB", measure.hwm);
        Ok(())
    }

    #[test]
    fn the_most_nodes_with_the_most_names_stay_within_the_bound() -> Test {
        // A measured bound and a regression guard: the code before round 4 also stayed under it
        // on this shape. The worst shape for the table: as many nodes as `max_entries` allows,
        // each with as many name bytes as `max_names_bytes` leaves it (100 000 links of 335
        // bytes), then one entry too many. Links are written last, so nothing reaches the disk.
        let work = Temp::new("most")?;
        let gz = work.path().join("most.tar.gz");
        archives::write_tar_gz(
            &gz,
            &mut (0..100_001_usize).map(|index| {
                T::symlink(&format!("{index:06}{}", "n".repeat(94)), &"t".repeat(135))
            }),
        )?;
        let measure = measure_under(&gz, "gz", "f", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::LIMIT_ENTRIES),
            "{}",
            measure.result
        );
        assert!(measure.hwm < INDEX_BOUND_KB, "peak {} kB", measure.hwm);
        Ok(())
    }

    #[test]
    fn a_zip_that_claims_millions_of_entries_is_refused_before_anything_is_allocated() -> Test {
        // Review round 3: a 1.03 GB zip claiming 22 million entries made the zip reader try to
        // allocate 3.5 GB. The file here is sparse.
        let work = Temp::new("claim")?;
        let path = work.path().join("claim.zip");
        archives::write_claiming_zip64(&path, 22_000_000)?;
        let measure = measure_under(&path, "zip", "f", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::LIMIT_ENTRIES),
            "{}",
            measure.result
        );
        assert!(measure.hwm < SMALL_KB, "peak {} kB", measure.hwm);
        Ok(())
    }

    #[test]
    fn a_zip_central_directory_over_its_limit_is_not_read() -> Test {
        // Review round 3: 3 000 entries with extra fields of 60 000 bytes (197 MB) peaked at
        // 2.1 GB. 600 of them make 36 MB of directory, over the 32 MiB default.
        let work = Temp::new("extras")?;
        let path = work.path().join("extras.zip");
        let entries: Vec<Z> = (0..600)
            .map(|index| Z::file(&format!("f{index}"), b"x").central_extra(60_000))
            .collect();
        fs::write(&path, zip(&entries))?;
        let measure = measure_under(&path, "zip", "f0", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::LIMIT_INDEX),
            "{}",
            measure.result
        );
        assert!(measure.hwm < SMALL_KB, "peak {} kB", measure.hwm);
        Ok(())
    }

    #[test]
    fn a_zip_central_directory_at_its_limit_stays_within_the_bound() -> Test {
        // The most the zip reader is allowed to hold: just under 32 MiB of directory, as
        // entries with large extra fields and as many small entries.
        let work = Temp::new("extras-at")?;
        let path = work.path().join("extras-at.zip");
        let entries: Vec<Z> = (0..550)
            .map(|index| Z::file(&format!("f{index}"), b"x").central_extra(60_000))
            .collect();
        fs::write(&path, zip(&entries))?;
        let measure = measure_under(&path, "zip", "f0", &[], Some(1_000_000))?;
        assert!(measure.result.starts_with("OK"), "{}", measure.result);
        assert!(measure.hwm < INDEX_BOUND_KB, "peak {} kB", measure.hwm);
        Ok(())
    }

    #[test]
    fn a_zip_of_the_most_entries_and_extra_fields_stays_within_the_bound() -> Test {
        // The worst shapes for a zip, at the default limits. First the most the zip reader
        // holds: `max_entries` headers in a directory just under its limit, each with a long
        // name and the most extra fields allowed (the reader keeps each field as a value of its
        // own); the first entry is refused once the directory is loaded. Then the reader and
        // the table of names together: `max_entries` links whose names fill `max_names_bytes`,
        // the last entry refused before any link is made.
        let work = Temp::new("most-zip")?;
        let mut fields = Vec::new();
        for _ in 0..8 {
            fields.extend_from_slice(&[0x66, 0x66, 0, 0]);
        }
        let with_fields = |mut entry: Z| {
            entry.central_extra.clone_from(&fields);
            entry
        };
        let mut reader_only = vec![Z::file("../x", b"")];
        reader_only.extend(
            (1..100_000)
                .map(|index| with_fields(Z::file(&format!("{index:06}{}", "n".repeat(194)), b""))),
        );
        let target = "t".repeat(90);
        let mut table = Vec::new();
        table.extend((1..100_000).map(|index| {
            with_fields(Z::symlink(
                &format!("{index:06}{}", "n".repeat(114)),
                &target,
            ))
        }));
        table.push(Z::file("../x", b""));
        // More than 65 535 entries: the count is in a ZIP64 end record.
        let end = archives::End::Zip64 {
            count: None,
            size: None,
        };
        for (label, entries) in [("reader", reader_only), ("table", table)] {
            let path = work.path().join(format!("{label}.zip"));
            fs::write(&path, archives::zip_with_end(&entries, &end))?;
            let measure = measure_under(&path, "zip", "f", &[], Some(1_000_000))?;
            assert!(
                measure.result.starts_with(codes::PATH_PARENT),
                "{label}: {}",
                measure.result
            );
            assert!(
                measure.hwm < INDEX_BOUND_KB,
                "{label}: peak {} kB",
                measure.hwm
            );
            fs::remove_file(&path)?;
        }
        Ok(())
    }

    #[test]
    fn zip_entries_over_one_stream_take_no_longer_than_the_file() -> Test {
        // Review round 3: 500 names over one local header and 16.8 MB of empty deflate blocks
        // took 24.9 s and were accepted.
        let work = Temp::new("shared-time")?;
        let path = work.path().join("shared.zip");
        archives::write_shared_header_zip(&path, 500, 16_800_000)?;
        let measure = measure_under(&path, "zip", "n00000", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::ARCHIVE_UNREADABLE),
            "{}",
            measure.result
        );
        assert!(measure.millis < 2_000, "{} ms", measure.millis);
        // One entry over the same kind of stream is read once: its time is the time of the
        // file.
        let path = work.path().join("one.zip");
        archives::write_shared_header_zip(&path, 1, 256 * MB)?;
        let measure = measure_under(&path, "zip", "n00000", &[], Some(1_000_000))?;
        assert!(measure.result.starts_with("OK"), "{}", measure.result);
        // 0.6 s in a release build here, 5.4 s in a debug build.
        assert!(measure.millis < 30_000, "{} ms", measure.millis);
        Ok(())
    }

    #[test]
    fn pax_headers_full_of_tiny_records_are_refused_at_once() -> Test {
        // Review round 4: 67 000 units of a pax header of 65 535 bytes holding 13 107 records
        // `5 a=\n` and an empty file took 94.9 s of CPU. Here 2 000 such units.
        let work = Temp::new("pax-time")?;
        let gz = work.path().join("pax.tar.gz");
        archives::write_tar_gz(&gz, &mut (0..2_000).flat_map(|_| pax_unit(13_107)))?;
        let measure = measure_under(&gz, "gz", "f", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::LIMIT_RECORD),
            "{}",
            measure.result
        );
        assert!(measure.millis < 2_000, "{} ms", measure.millis);
        Ok(())
    }

    #[test]
    fn pax_headers_of_few_long_records_are_bounded_in_total() -> Test {
        // Each header at the record limit with 64 records of 1 023 bytes: 67 000 of them filled
        // the stream cap and took 26.6 s in a release build here once the count was limited.
        // 2 000 of them here.
        let work = Temp::new("pax-bytes-time")?;
        let gz = work.path().join("pax.tar.gz");
        let record = format!("1023 a={}\n", "v".repeat(1_015));
        archives::write_tar_gz(
            &gz,
            &mut (0..2_000).flat_map(|_| {
                [
                    T {
                        name: b"pax".to_vec(),
                        flag: b'x',
                        data: record.repeat(64).into_bytes(),
                        ..T::file("", b"")
                    },
                    T::file("f", b""),
                ]
            }),
        )?;
        let measure = measure_under(&gz, "gz", "f", &[], Some(1_000_000))?;
        assert!(
            measure.result.starts_with(codes::LIMIT_INDEX),
            "{}",
            measure.result
        );
        assert!(measure.millis < 5_000, "{} ms", measure.millis);
        Ok(())
    }
}
