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

use archives::{T, Z, claim_gzip_size, gzip, tar, xz, zip};
use temp::Temp;

type Test = Result<(), Box<dyn Error>>;

const BIN: &str = "acme-1.0/bin/acme";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    TarGz,
    TarXz,
    Zip,
}

impl Format {
    const ALL: [Format; 3] = [Format::TarGz, Format::TarXz, Format::Zip];

    fn kind(self) -> Archive {
        match self {
            Self::TarGz => Archive::TarGz,
            Self::TarXz => Archive::TarXz,
            Self::Zip => Archive::Zip,
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Self::TarGz => "acme-1.0.tar.gz",
            Self::TarXz => "acme-1.0.tar.xz",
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
        Format::TarXz => xz(&raw),
        Format::Zip => Vec::new(),
    }
}

fn good_bytes(format: Format) -> Result<Vec<u8>, Box<dyn Error>> {
    let links = cfg!(unix);
    Ok(match format {
        Format::Zip => zip(&good_zip(links)?),
        Format::TarGz | Format::TarXz => pack_tar(format, &good_tar(links)?, false),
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
        Format::TarGz | Format::TarXz => pack_tar(format, case.tar.as_deref()?, case.cut_tar),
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
            let specific = format!("{}@zip", case.name);
            let want = &expected
                .iter()
                .find(|(name, _)| format == Format::Zip && *name == specific)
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
// xz, and what the extraction must not do.

#[cfg(target_os = "linux")]
#[test]
fn the_xz_decoder_reads_twenty_megabytes_made_by_the_system_xz_within_thirty_seconds() -> Test {
    use std::process::Command;
    let work = Temp::new("xz")?;
    let mut tree = vec![
        T::file(BIN, b"#!/bin/sh\n").mode(0o755),
        T::file("acme-1.0/random.bin", &pseudo_random(7 * MIB)),
        T::file("acme-1.0/zeros.bin", &vec![0; 6 * MIB]),
    ];
    let text: Vec<u8> = (0..200_000)
        .flat_map(|i| {
            format!("line {i} of mixed text content for the archive spike\n").into_bytes()
        })
        .collect();
    tree.push(T::file("acme-1.0/text.txt", &text));
    let raw = tar(&tree);
    assert!(raw.len() > 20 * MIB, "{}", raw.len());
    let plain = work.path().join("acme.tar");
    fs::write(&plain, &raw)?;
    let status = Command::new("xz").arg("-k").arg(&plain).status()?;
    assert!(
        status.success(),
        "the system `xz` failed: it must be installed to run this test"
    );
    fs::remove_file(&plain)?;
    let archive = work.path().join("acme.tar.xz");
    assert!(archive.is_file());

    let dest = work.path().join("out");
    let started = std::time::Instant::now();
    extract(&archive, Archive::TarXz, BIN, &dest, &Limits::default()).map_err(|e| e.render())?;
    let took = started.elapsed();
    assert!(took.as_secs() < 30, "took {took:?}");
    assert_eq!(fs::read(dest.join("acme-1.0/text.txt"))?, text);
    assert_eq!(
        fs::metadata(dest.join("acme-1.0/zeros.bin"))?.len(),
        u64::try_from(6 * MIB)?
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn an_xz_stream_with_a_sha256_check_is_refused_by_name_not_misread() -> Test {
    use std::process::Command;
    let work = Temp::new("xz-sha")?;
    let plain = work.path().join("acme.tar");
    fs::write(&plain, tar(&[T::file(BIN, b"x")]))?;
    let status = Command::new("xz")
        .args(["-k", "-C", "sha256"])
        .arg(&plain)
        .status()?;
    assert!(status.success());
    let dest = work.path().join("out");
    let error = extract(
        &work.path().join("acme.tar.xz"),
        Archive::TarXz,
        BIN,
        &dest,
        &Limits::default(),
    )
    .err()
    .ok_or("a stream with a SHA-256 check was read")?;
    assert_eq!(error.code(), codes::ARCHIVE_UNREADABLE);
    assert!(error.to_string().contains("SHA-256"), "{error}");
    assert!(!dest.exists());
    Ok(())
}

#[cfg(target_os = "linux")]
fn pseudo_random(len: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes().first().copied().unwrap_or_default()
        })
        .collect()
}

#[test]
fn the_extraction_reads_entries_itself_and_runs_no_process() -> Test {
    let src = repo().join("crates/codebase-fetch/src");
    for entry in fs::read_dir(src)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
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
