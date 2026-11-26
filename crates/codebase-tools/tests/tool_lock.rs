//! Milestone J1 acceptance check (MIS-0019): the `[[tool]]` entries of `codebase.lock` are
//! read and written exactly. The fixture `tests/expect/tools/lock-two-tools.toml` is a whole
//! lock, two tools on four platforms; the layers and files around the tools are the business
//! of `codebase-template`, which reads and writes the same file byte for byte.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_tools::{
    Diagnostic, LockedTool, check_lock, codes, manifest_digest, parse_lock, write_lock,
};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The fixture, with LF line ends whatever the checkout did.
fn fixture() -> Result<String, Box<dyn Error>> {
    Ok(
        fs::read_to_string(root().join("tests/expect/tools/lock-two-tools.toml"))?
            .replace("\r\n", "\n"),
    )
}

fn read(text: &str) -> Result<Vec<LockedTool>, Box<dyn Error>> {
    parse_lock(text).map_err(|d| format!("{d:?}").into())
}

/// The `[[tool]]` part of the fixture: from the first `[[tool]]` to the `[files` table.
fn tool_part(text: &str) -> Result<&str, Box<dyn Error>> {
    let start = text.find("[[tool]]").ok_or("no tool")?;
    let end = text.find("\n[files.").ok_or("no files")?;
    Ok(text.get(start..=end).ok_or("bad slice")?)
}

#[test]
fn two_tools_on_four_platforms_are_read() -> Test {
    let tools = read(&fixture()?)?;
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["acme-fmt", "acme-scan"]);
    for tool in &tools {
        assert_eq!(tool.platforms.len(), 4, "{}", tool.name);
    }
    let fmt = tools.first().ok_or("fmt")?;
    assert_eq!(fmt.version, "2.0.1");
    assert_eq!(fmt.manifest, format!("sha256:{}", "1".repeat(64)));
    let ids: Vec<&str> = fmt.platforms.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "darwin-arm64",
            "darwin-x64",
            "linux-x64-gnu",
            "linux-arm64-gnu"
        ]
    );
    let first = fmt.platform("darwin-arm64").ok_or("darwin-arm64")?;
    assert_eq!(
        first.url,
        "https://downloads.acme.example/fmt/v2.0.1/acme-fmt-darwin-arm64.tar.gz"
    );
    assert_eq!(first.sha256, "2".repeat(64));
    assert_eq!(first.verified, ["checksums:pgp:acme-release-keys"]);
    let scan = tools.get(1).ok_or("scan")?;
    let windows = scan.platform("windows-x64").ok_or("windows-x64")?;
    assert_eq!(windows.verified, ["tofu"]);
    let two = scan.platform("darwin-arm64").ok_or("darwin-arm64")?;
    assert_eq!(
        two.verified,
        ["attestation:github:acme/acme-scan", "checksums:sha256sum"]
    );
    Ok(())
}

#[test]
fn the_places_of_the_entries_are_kept() -> Test {
    let tools = read(&fixture()?)?;
    let fmt = tools.first().ok_or("fmt")?;
    assert_eq!(fmt.at.table.0, Some(11));
    assert_eq!(fmt.at.name.0, Some(12));
    assert_eq!(fmt.at.version.0, Some(13));
    assert_eq!(fmt.at.manifest.0, Some(14));
    let first = fmt.platform("darwin-arm64").ok_or("darwin-arm64")?;
    assert_eq!(first.at.table.0, Some(16));
    assert_eq!(first.at.url.0, Some(17));
    assert_eq!(first.at.sha256.0, Some(18));
    assert_eq!(first.at.verified.0, Some(19));
    let scan = tools.get(1).ok_or("scan")?;
    assert_eq!(scan.at.table.0, Some(36));
    assert_eq!(scan.at.name.0, Some(37));
    Ok(())
}

#[test]
fn the_entries_are_written_back_byte_for_byte() -> Test {
    let text = fixture()?;
    let written = write_lock(&read(&text)?);
    assert_eq!(written, tool_part(&text)?);
    // Written, read and written again: the same bytes.
    assert_eq!(
        write_lock(&read(&format!("version = 1\n\n{written}"))?),
        written
    );
    Ok(())
}

#[test]
fn the_order_of_the_names_and_of_the_platform_list_is_the_one_written() -> Test {
    let text = fixture()?;
    let mut tools = read(&text)?;
    tools.reverse();
    for tool in &mut tools {
        tool.platforms.reverse();
    }
    assert_eq!(write_lock(&tools), tool_part(&text)?);
    Ok(())
}

#[test]
fn no_tool_writes_nothing() {
    assert_eq!(write_lock(&[]), "");
}

#[test]
fn a_lock_with_no_tool_reads_as_no_tool() -> Test {
    assert!(read("version = 1\n\n[[layer]]\nname = \"base\"\n")?.is_empty());
    assert!(read("")?.is_empty());
    Ok(())
}

#[test]
fn a_digest_is_sha256_and_the_hex_of_the_bytes() {
    assert_eq!(
        manifest_digest(b"abc"),
        "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// What a diagnostic says, for a table: code, key path, line.
type Problem = (&'static str, String, Option<u32>);

fn summary(diagnostics: &[Diagnostic]) -> Vec<Problem> {
    diagnostics
        .iter()
        .map(|d| (d.code, d.key.clone(), d.line))
        .collect()
}

fn broken(from: &str, to: &str) -> Result<String, Box<dyn Error>> {
    let text = fixture()?;
    if !text.contains(from) {
        return Err(format!("the fixture has no `{from}`").into());
    }
    Ok(text.replacen(from, to, 1))
}

fn unreadable(text: &str) -> Result<Vec<Problem>, Box<dyn Error>> {
    match parse_lock(text) {
        Ok(_) => Err("the lock was accepted".into()),
        Err(diagnostics) => Ok(summary(&diagnostics)),
    }
}

fn problem(code: &'static str, key: &str, line: u32) -> Problem {
    (code, key.to_owned(), Some(line))
}

const FMT_SHA: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const FMT_VERIFIED: &str = "verified = [\"checksums:pgp:acme-release-keys\"]";

#[test]
fn an_unknown_key_under_a_tool_is_refused() -> Test {
    let text = broken(
        "version = \"2.0.1\"\n",
        "version = \"2.0.1\"\nchannel = \"stable\"\n",
    )?;
    assert_eq!(
        unreadable(&text)?,
        [problem(codes::LOCK_UNREADABLE, "tool[0].channel", 14)]
    );
    Ok(())
}

#[test]
fn an_unknown_key_under_a_platform_is_refused() -> Test {
    let text = broken(
        &format!("{FMT_VERIFIED}\n"),
        &format!("{FMT_VERIFIED}\nsize = 12\n"),
    )?;
    assert_eq!(
        unreadable(&text)?,
        [problem(
            codes::LOCK_UNREADABLE,
            "tool[0].platform.darwin-arm64.size",
            20
        )]
    );
    Ok(())
}

#[test]
fn a_missing_key_is_refused_at_its_table() -> Test {
    let text = broken("version = \"2.0.1\"\n", "")?;
    assert_eq!(
        unreadable(&text)?,
        [problem(codes::LOCK_UNREADABLE, "tool[0].version", 11)]
    );
    let text = broken(&format!("sha256 = \"{FMT_SHA}\"\n"), "")?;
    assert_eq!(
        unreadable(&text)?,
        [problem(
            codes::LOCK_UNREADABLE,
            "tool[0].platform.darwin-arm64.sha256",
            16
        )]
    );
    Ok(())
}

#[test]
fn a_value_of_the_wrong_type_is_refused() -> Test {
    let text = broken("version = \"2.0.1\"", "version = 2")?;
    assert_eq!(
        unreadable(&text)?,
        [problem(codes::LOCK_UNREADABLE, "tool[0].version", 13)]
    );
    let text = broken(FMT_VERIFIED, "verified = \"tofu\"")?;
    assert_eq!(
        unreadable(&text)?,
        [problem(
            codes::LOCK_UNREADABLE,
            "tool[0].platform.darwin-arm64.verified",
            19
        )]
    );
    let text = broken(FMT_VERIFIED, "verified = [1]")?;
    assert_eq!(
        unreadable(&text)?,
        [problem(
            codes::LOCK_UNREADABLE,
            "tool[0].platform.darwin-arm64.verified[0]",
            19
        )]
    );
    Ok(())
}

#[test]
fn a_lock_that_is_not_toml_is_refused_at_its_line() -> Test {
    let text = format!("{}tool = [\n", fixture()?);
    let found = unreadable(&text)?;
    assert_eq!(found.len(), 1);
    let (code, _, line) = found.first().ok_or("one")?;
    assert_eq!(*code, codes::LOCK_UNREADABLE);
    assert!(line.is_some());
    Ok(())
}

#[test]
fn every_invalid_shape_is_refused_with_its_code_and_line() -> Test {
    let upper = FMT_SHA.replace('2', "A");
    let short = FMT_SHA.get(1..).ok_or("short")?;
    let manifest = format!("sha256:{}", "1".repeat(64));
    let https = "\"https://downloads.acme.example/fmt/v2.0.1/acme-fmt-darwin-arm64";
    let http = "\"http://downloads.acme.example/fmt/v2.0.1/acme-fmt-darwin-arm64";
    let sha_key = "tool[acme-fmt].platform.darwin-arm64.sha256";
    let verified_key = "tool[acme-fmt].platform.darwin-arm64.verified";
    let cases: Vec<(String, Problem)> = vec![
        (
            broken(
                "[tool.platform.darwin-arm64]",
                "[tool.platform.darwin-riscv]",
            )?,
            problem(
                codes::LOCK_UNKNOWN_PLATFORM,
                "tool[acme-fmt].platform.darwin-riscv",
                16,
            ),
        ),
        (
            broken(FMT_SHA, &upper)?,
            problem(codes::LOCK_BAD_HASH, sha_key, 18),
        ),
        (
            broken(FMT_SHA, short)?,
            problem(codes::LOCK_BAD_HASH, sha_key, 18),
        ),
        (
            broken(&manifest, &"1".repeat(64))?,
            problem(codes::LOCK_BAD_HASH, "tool[acme-fmt].manifest", 14),
        ),
        (
            broken(https, http)?,
            problem(
                codes::LOCK_INSECURE_URL,
                "tool[acme-fmt].platform.darwin-arm64.url",
                17,
            ),
        ),
        (
            broken("name = \"acme-scan\"", "name = \"acme-fmt\"")?,
            problem(codes::LOCK_DUPLICATE_TOOL, "tool[acme-fmt]", 37),
        ),
        (
            broken("version = \"2.0.1\"", "version = \"latest\"")?,
            problem(codes::LOCK_VERSION, "tool[acme-fmt].version", 13),
        ),
        (
            broken("version = \"2.0.1\"", "version = \"^2.0.1\"")?,
            problem(codes::LOCK_VERSION, "tool[acme-fmt].version", 13),
        ),
        (
            broken(FMT_VERIFIED, "verified = []")?,
            problem(codes::LOCK_VERIFIED_EMPTY, verified_key, 19),
        ),
        (
            broken(FMT_VERIFIED, "verified = [\"magic:acme\"]")?,
            problem(
                codes::LOCK_VERIFIED_SHAPE,
                "tool[acme-fmt].platform.darwin-arm64.verified[0]",
                19,
            ),
        ),
    ];
    for (text, expected) in cases {
        let tools = read(&text)?;
        assert_eq!(
            summary(&check_lock(&tools)),
            std::slice::from_ref(&expected),
            "{expected:?}"
        );
    }
    Ok(())
}

#[test]
fn the_fixture_has_no_problem() -> Test {
    assert_eq!(check_lock(&read(&fixture()?)?), []);
    Ok(())
}
