//! Milestone J2 acceptance check (MIS-0019): the checks over the lock, the manifests and the
//! contract say what is wrong, with the exact diagnostics (code, key path naming the tool and
//! the platform, line), and `frozen` says what `codebase install --frozen` lacks.
//!
//! The lock is `tests/expect/tools/lock-two-tools.toml` (lines are those of that file); the
//! manifest of `acme-scan` is `tests/fixtures/tools/valid/acme-scan.toml`, and the URLs of the
//! lock are the ones that manifest gives for 1.4.2.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_tools::{
    DEFAULT_PLATFORMS, Diagnostic, LockedTool, Manifest, ManifestRef, Platform, check_contract,
    check_lock, check_manifests, codes, frozen, manifest_digest, parse, parse_lock, tofu_entries,
};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_text(path: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join(path))?.replace("\r\n", "\n"))
}

const PLACEHOLDER: &str = "sha256:6666666666666666666666666666666666666666666666666666666666666666";

fn manifest_text() -> Result<String, Box<dyn Error>> {
    read_text("tests/fixtures/tools/valid/acme-scan.toml")
}

/// The lock fixture, with the manifest hash of `acme-scan` made the one of its manifest.
fn lock_text() -> Result<String, Box<dyn Error>> {
    let digest = manifest_digest(manifest_text()?.as_bytes());
    Ok(read_text("tests/expect/tools/lock-two-tools.toml")?.replace(PLACEHOLDER, &digest))
}

fn read(text: &str) -> Result<Vec<LockedTool>, Box<dyn Error>> {
    parse_lock(text).map_err(|d| format!("{d:?}").into())
}

fn tools_of(text: &str) -> Result<Vec<LockedTool>, Box<dyn Error>> {
    read(text)
}

/// A change of one line of the lock that keeps the line numbers.
fn changed(from: &str, to: &str) -> Result<Vec<LockedTool>, Box<dyn Error>> {
    let text = lock_text()?;
    if !text.contains(from) {
        return Err(format!("the fixture has no `{from}`").into());
    }
    tools_of(&text.replacen(from, to, 1))
}

/// What a diagnostic says: code, key path, line, what.
type Fact = (&'static str, String, Option<u32>, String);

fn facts(diagnostics: &[Diagnostic]) -> Vec<Fact> {
    diagnostics
        .iter()
        .map(|d| (d.code, d.key.clone(), d.line, d.what.clone()))
        .collect()
}

fn fact(code: &'static str, key: &str, line: Option<u32>, what: &str) -> Fact {
    (code, key.to_owned(), line, what.to_owned())
}

fn contract(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(name, version)| ((*name).to_owned(), (*version).to_owned()))
        .collect()
}

#[test]
fn the_lock_of_the_fixture_has_no_problem_of_its_own() -> Test {
    assert_eq!(check_lock(&tools_of(&lock_text()?)?), []);
    Ok(())
}

// The checks of the entries themselves.

#[test]
fn a_platform_id_that_is_not_one_is_reported() -> Test {
    let tools = changed(
        "[tool.platform.darwin-arm64]",
        "[tool.platform.darwin-riscv]",
    )?;
    assert_eq!(
        facts(&check_lock(&tools)),
        [fact(
            codes::LOCK_UNKNOWN_PLATFORM,
            "tool[acme-fmt].platform.darwin-riscv",
            Some(16),
            "`darwin-riscv` of `acme-fmt` is not a platform id"
        )]
    );
    Ok(())
}

#[test]
fn a_sha256_that_is_not_64_lowercase_hex_digits_is_reported() -> Test {
    let sha = "2".repeat(64);
    for bad in [
        "2".repeat(63),
        "2".repeat(65),
        "A".repeat(64),
        format!("sha256:{sha}"),
    ] {
        let tools = changed(&sha, &bad)?;
        assert_eq!(
            facts(&check_lock(&tools)),
            [fact(
                codes::LOCK_BAD_HASH,
                "tool[acme-fmt].platform.darwin-arm64.sha256",
                Some(18),
                &format!(
                    "the sha256 of `acme-fmt` on `darwin-arm64` is `{bad}`, not 64 lowercase hex digits"
                )
            )],
            "{bad}"
        );
    }
    Ok(())
}

#[test]
fn a_manifest_hash_that_is_not_sha256_and_hex_is_reported() -> Test {
    let good = format!("sha256:{}", "1".repeat(64));
    let bad = "1".repeat(64);
    let tools = changed(&good, &bad)?;
    assert_eq!(
        facts(&check_lock(&tools)),
        [fact(
            codes::LOCK_BAD_HASH,
            "tool[acme-fmt].manifest",
            Some(14),
            &format!(
                "the manifest hash of `acme-fmt` is `{bad}`, not `sha256:` and 64 lowercase hex digits"
            )
        )]
    );
    Ok(())
}

#[test]
fn a_url_that_is_not_https_is_reported() -> Test {
    let url = "https://downloads.acme.example/fmt/v2.0.1/acme-fmt-darwin-arm64.tar.gz";
    for bad in [
        "http://downloads.acme.example/fmt/v2.0.1/acme-fmt-darwin-arm64.tar.gz",
        "file:///tmp/acme-fmt.tar.gz",
        "https://",
    ] {
        let tools = changed(url, bad)?;
        assert_eq!(
            facts(&check_lock(&tools)),
            [fact(
                codes::LOCK_INSECURE_URL,
                "tool[acme-fmt].platform.darwin-arm64.url",
                Some(17),
                &format!("the URL of `acme-fmt` on `darwin-arm64` is `{bad}`, not an https URL")
            )],
            "{bad}"
        );
    }
    Ok(())
}

#[test]
fn a_tool_listed_twice_is_reported_at_the_second_entry() -> Test {
    let tools = changed("name = \"acme-scan\"", "name = \"acme-fmt\"")?;
    assert_eq!(
        facts(&check_lock(&tools)),
        [fact(
            codes::LOCK_DUPLICATE_TOOL,
            "tool[acme-fmt]",
            Some(37),
            "`acme-fmt` is listed twice in the lock"
        )]
    );
    Ok(())
}

#[test]
fn a_version_that_is_not_exact_is_reported() -> Test {
    for bad in [
        "^2.0.1", "~2.0", ">=2", "2.x", "2.*", "latest", "lts", "v2.0.1", "",
    ] {
        let tools = changed("version = \"2.0.1\"", &format!("version = \"{bad}\""))?;
        assert_eq!(
            facts(&check_lock(&tools)),
            [fact(
                codes::LOCK_VERSION,
                "tool[acme-fmt].version",
                Some(13),
                &format!("the version of `acme-fmt` is `{bad}`, which is not an exact version")
            )],
            "{bad}"
        );
    }
    for good in [
        "2.0.1",
        "0.2.105",
        "1.0.0-rc.1",
        "2024.11.01",
        "1.2.3+build.5",
    ] {
        let tools = changed("version = \"2.0.1\"", &format!("version = \"{good}\""))?;
        assert_eq!(check_lock(&tools), [], "{good}");
    }
    Ok(())
}

#[test]
fn an_empty_verified_is_reported() -> Test {
    let tools = changed(
        "verified = [\"checksums:pgp:acme-release-keys\"]",
        "verified = []",
    )?;
    assert_eq!(
        facts(&check_lock(&tools)),
        [fact(
            codes::LOCK_VERIFIED_EMPTY,
            "tool[acme-fmt].platform.darwin-arm64.verified",
            Some(19),
            "`verified` of `acme-fmt` on `darwin-arm64` is empty"
        )]
    );
    Ok(())
}

#[test]
fn a_verified_of_the_wrong_shape_is_reported() -> Test {
    for bad in [
        "magic:acme",
        "checksums",
        "checksums:",
        "tofu:x",
        "pgp:two words",
        "TOFU",
    ] {
        let tools = changed(
            "verified = [\"checksums:pgp:acme-release-keys\"]",
            &format!("verified = [\"checksums:ok\", \"{bad}\"]"),
        )?;
        assert_eq!(
            facts(&check_lock(&tools)),
            [fact(
                codes::LOCK_VERIFIED_SHAPE,
                "tool[acme-fmt].platform.darwin-arm64.verified[1]",
                Some(19),
                &format!(
                    "`{bad}` of `acme-fmt` on `darwin-arm64` is not `tofu` or `<kind>:<detail>`"
                )
            )],
            "{bad}"
        );
    }
    for good in [
        "tofu",
        "checksums:pgp:acme-release-keys",
        "attestation:github:acme/acme-scan",
        "sigstore:bundle",
        "minisign:key-1",
        "pgp:acme",
    ] {
        let tools = changed(
            "verified = [\"checksums:pgp:acme-release-keys\"]",
            &format!("verified = [\"{good}\"]"),
        )?;
        assert_eq!(check_lock(&tools), [], "{good}");
    }
    Ok(())
}

// The checks that need the manifest.

fn with_manifest<T>(
    run: impl FnOnce(&BTreeMap<String, ManifestRef<'_>>) -> Result<T, Box<dyn Error>>,
) -> Result<T, Box<dyn Error>> {
    let text = manifest_text()?;
    let manifest: Manifest = parse("acme-scan", &text).map_err(|d| format!("{d:?}"))?;
    let digest = manifest_digest(text.as_bytes());
    let map = BTreeMap::from([(
        "acme-scan".to_owned(),
        ManifestRef {
            manifest: &manifest,
            digest: &digest,
        },
    )]);
    run(&map)
}

fn scan_only(tools: Vec<LockedTool>) -> Result<Vec<LockedTool>, Box<dyn Error>> {
    let scan = tools
        .into_iter()
        .find(|tool| tool.name == "acme-scan")
        .ok_or("no acme-scan")?;
    Ok(vec![scan])
}

#[test]
fn a_lock_that_agrees_with_its_manifest_has_no_problem() -> Test {
    with_manifest(|manifests| {
        let tools = scan_only(tools_of(&lock_text()?)?)?;
        // Every platform the lock holds, and the ones the manifest lists beyond are not asked.
        let platforms = [
            Platform::DarwinArm64,
            Platform::DarwinX64,
            Platform::LinuxX64Gnu,
            Platform::WindowsX64,
        ];
        assert_eq!(check_manifests(&tools, manifests, &platforms), []);
        Ok(())
    })
}

#[test]
fn a_changed_manifest_is_reported_at_the_hash() -> Test {
    with_manifest(|manifests| {
        let text = read_text("tests/expect/tools/lock-two-tools.toml")?;
        let tools = scan_only(tools_of(&text)?)?;
        assert_eq!(
            facts(&check_manifests(&tools, manifests, &[])),
            [fact(
                codes::LOCK_MANIFEST_CHANGED,
                "tool[acme-scan].manifest",
                Some(39),
                "the manifest of `acme-scan` is not the one its lock entry was made from"
            )]
        );
        Ok(())
    })
}

#[test]
fn a_platform_the_manifest_lists_and_the_lock_lacks_is_reported() -> Test {
    with_manifest(|manifests| {
        let tools = scan_only(tools_of(&lock_text()?)?)?;
        // The manifest lists `linux-arm64` (either libc), which serves `linux-arm64-gnu`.
        assert_eq!(
            facts(&check_manifests(&tools, manifests, &DEFAULT_PLATFORMS)),
            [fact(
                codes::LOCK_PLATFORM_MISSING,
                "tool[acme-scan].platform.linux-arm64-gnu",
                Some(36),
                "the lock has no entry of `acme-scan` for `linux-arm64-gnu`, which the manifest lists and the contract names"
            )]
        );
        // A platform the contract does not name is not asked for, and neither is one the
        // manifest does not list.
        let wanted = [Platform::DarwinArm64, Platform::WindowsArm64];
        assert_eq!(check_manifests(&tools, manifests, &wanted), []);
        Ok(())
    })
}

#[test]
fn a_locked_url_that_is_not_the_manifests_is_reported() -> Test {
    with_manifest(|manifests| {
        let tools = scan_only(changed(
            "acme-scan_1.4.2_macos_x86_64",
            "acme-scan_1.4.2_macos_amd64",
        )?)?;
        assert_eq!(
            facts(&check_manifests(&tools, manifests, &[])),
            [fact(
                codes::LOCK_URL_MISMATCH,
                "tool[acme-scan].platform.darwin-x64.url",
                Some(47),
                "the locked URL of `acme-scan` on `darwin-x64` is `https://downloads.acme.example/scan/v1.4.2/acme-scan_1.4.2_macos_amd64.tar.gz`, the manifest gives `https://downloads.acme.example/scan/v1.4.2/acme-scan_1.4.2_macos_x86_64.tar.gz`"
            )]
        );
        Ok(())
    })
}

#[test]
fn a_version_changed_by_hand_makes_every_locked_url_stale() -> Test {
    with_manifest(|manifests| {
        let tools = scan_only(changed("version = \"1.4.2\"", "version = \"1.4.3\"")?)?;
        let found = check_manifests(&tools, manifests, &[]);
        assert_eq!(found.len(), 4);
        assert!(found.iter().all(|d| d.code == codes::LOCK_URL_MISMATCH));
        Ok(())
    })
}

#[test]
fn a_locked_platform_the_manifest_has_no_artifact_for_is_reported() -> Test {
    with_manifest(|manifests| {
        let tools = scan_only(changed(
            "[tool.platform.windows-x64]",
            "[tool.platform.windows-arm64]",
        )?)?;
        assert_eq!(
            facts(&check_manifests(&tools, manifests, &[])),
            [fact(
                codes::LOCK_URL_MISMATCH,
                "tool[acme-scan].platform.windows-arm64.url",
                Some(57),
                "the lock has `windows-arm64` for `acme-scan`, and the manifest has no artifact for it"
            )]
        );
        Ok(())
    })
}

#[test]
fn a_tool_without_a_manifest_is_not_compared() -> Test {
    let tools = tools_of(&lock_text()?)?;
    assert_eq!(
        check_manifests(&tools, &BTreeMap::new(), &DEFAULT_PLATFORMS),
        []
    );
    Ok(())
}

// The checks between the lock and the contract.

#[test]
fn a_tool_of_the_contract_without_an_entry_is_reported() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[
        ("acme-fmt", "2.0.1"),
        ("acme-lint", "3.1.0"),
        ("acme-scan", "1.4.2"),
    ]);
    assert_eq!(
        facts(&check_contract(&tools, &wanted)),
        [fact(
            codes::LOCK_TOOL_MISSING,
            "tool[acme-lint]",
            None,
            "the contract lists `acme-lint` at `3.1.0` and the lock has no entry for it"
        )]
    );
    Ok(())
}

#[test]
fn a_tool_locked_at_another_version_than_the_contract_is_reported() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[("acme-fmt", "2.1.0"), ("acme-scan", "1.4.2")]);
    assert_eq!(
        facts(&check_contract(&tools, &wanted)),
        [fact(
            codes::LOCK_TOOL_MISSING,
            "tool[acme-fmt]",
            Some(11),
            "the contract lists `acme-fmt` at `2.1.0` and the lock has it at `2.0.1`"
        )]
    );
    Ok(())
}

#[test]
fn an_entry_of_a_tool_the_contract_no_longer_lists_is_reported() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[("acme-fmt", "2.0.1")]);
    assert_eq!(
        facts(&check_contract(&tools, &wanted)),
        [fact(
            codes::LOCK_TOOL_UNLISTED,
            "tool[acme-scan]",
            Some(36),
            "the lock has an entry for `acme-scan`, which the contract no longer lists"
        )]
    );
    Ok(())
}

#[test]
fn a_lock_and_a_contract_that_agree_have_no_problem() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[("acme-fmt", "2.0.1"), ("acme-scan", "1.4.2")]);
    assert_eq!(check_contract(&tools, &wanted), []);
    assert_eq!(check_contract(&[], &BTreeMap::new()), []);
    Ok(())
}

// Trust on first use.

#[test]
fn every_entry_verified_by_tofu_alone_is_reported() -> Test {
    let tools = tools_of(&lock_text()?)?;
    assert_eq!(
        facts(&tofu_entries(&tools)),
        [
            fact(
                codes::LOCK_TOFU,
                "tool[acme-scan].platform.linux-x64-gnu.verified",
                Some(54),
                "`acme-scan` on `linux-x64-gnu` is verified by trust on first use only"
            ),
            fact(
                codes::LOCK_TOFU,
                "tool[acme-scan].platform.windows-x64.verified",
                Some(59),
                "`acme-scan` on `windows-x64` is verified by trust on first use only"
            ),
        ]
    );
    Ok(())
}

#[test]
fn tofu_next_to_another_method_is_not_trust_on_first_use_alone() -> Test {
    let tools = changed(
        "verified = [\"checksums:pgp:acme-release-keys\"]",
        "verified = [\"tofu\", \"checksums:sha256sum\"]",
    )?;
    assert_eq!(
        tofu_entries(&tools).len(),
        2,
        "only the two entries of acme-scan"
    );
    Ok(())
}

// `--frozen`.

#[test]
fn frozen_is_ok_for_a_complete_lock() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[("acme-fmt", "2.0.1"), ("acme-scan", "1.4.2")]);
    for platform in [
        Platform::DarwinArm64,
        Platform::DarwinX64,
        Platform::LinuxX64Gnu,
    ] {
        assert!(
            frozen(&tools, &wanted, platform).is_ok(),
            "{}",
            platform.id()
        );
    }
    assert!(frozen(&tools, &BTreeMap::new(), Platform::WindowsArm64).is_ok());
    Ok(())
}

#[test]
fn a_lock_made_on_macos_verifies_for_linux_when_the_platform_is_listed() -> Test {
    // The fixture was made for four platforms on a Mac, `linux-x64-gnu` among them.
    let wanted = contract(&[("acme-fmt", "2.0.1"), ("acme-scan", "1.4.2")]);
    let tools = tools_of(&lock_text()?)?;
    assert!(frozen(&tools, &wanted, Platform::LinuxX64Gnu).is_ok());
    // Without that platform it does not.
    let tools = changed(
        "[tool.platform.linux-x64-gnu]",
        "[tool.platform.linux-x64-musl]",
    )?;
    let Err(missing) = frozen(&tools, &wanted, Platform::LinuxX64Gnu) else {
        return Err("frozen accepted a lock without the platform".into());
    };
    assert_eq!(
        facts(&missing),
        [fact(
            codes::FROZEN,
            "tool[acme-fmt].platform.linux-x64-gnu",
            Some(11),
            "the lock has no entry of `acme-fmt` for `linux-x64-gnu`"
        )]
    );
    Ok(())
}

#[test]
fn frozen_lists_a_missing_platform_and_a_missing_tool_by_name() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[
        ("acme-fmt", "2.0.1"),
        ("acme-lint", "3.1.0"),
        ("acme-scan", "1.4.2"),
    ]);
    let Err(missing) = frozen(&tools, &wanted, Platform::LinuxArm64Gnu) else {
        return Err("frozen accepted an incomplete lock".into());
    };
    assert_eq!(
        facts(&missing),
        [
            fact(
                codes::FROZEN,
                "tool[acme-lint]",
                None,
                "the lock has no entry of `acme-lint` at `3.1.0`"
            ),
            fact(
                codes::FROZEN,
                "tool[acme-scan].platform.linux-arm64-gnu",
                Some(36),
                "the lock has no entry of `acme-scan` for `linux-arm64-gnu`"
            ),
        ]
    );
    Ok(())
}

#[test]
fn frozen_wants_the_version_of_the_contract() -> Test {
    let tools = tools_of(&lock_text()?)?;
    let wanted = contract(&[("acme-fmt", "2.0.1"), ("acme-scan", "1.4.3")]);
    let Err(missing) = frozen(&tools, &wanted, Platform::DarwinArm64) else {
        return Err("frozen accepted another version".into());
    };
    assert_eq!(
        facts(&missing),
        [fact(
            codes::FROZEN,
            "tool[acme-scan]",
            Some(36),
            "the lock has `acme-scan` at `1.4.2`, the contract wants `1.4.3`"
        )]
    );
    Ok(())
}
