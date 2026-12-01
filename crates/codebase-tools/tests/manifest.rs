//! Milestone J1 acceptance check: a manifest is accepted, or refused with every problem
//! named (code, key path, line). The valid fixtures re-serialise to the same model; each
//! invalid fixture gives exactly the diagnostics of the same name in `tests/expect/tools/`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_tools::{Archive, Manifest, Provenance, Versions, codes, parse};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn names(dir: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root().join("tests/fixtures/tools").join(dir))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "toml")
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            names.push(stem.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn source(dir: &str, name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        root()
            .join("tests/fixtures/tools")
            .join(dir)
            .join(format!("{name}.toml")),
    )?)
}

/// What each invalid fixture must report, in the order of the text: code, key path, line.
/// A key that is missing has no line.
type Problem = (&'static str, &'static str, Option<u32>);

const INVALID: &[(&str, &[Problem])] = &[
    (
        "agpl-licence",
        &[(codes::LICENCE_REFUSED, "licence", Some(4))],
    ),
    (
        "duplicate-platform",
        &[(
            codes::DUPLICATE_PLATFORM,
            "artifact[1].platforms[0]",
            Some(19),
        )],
    ),
    (
        "file-url",
        &[(codes::INSECURE_URL, "versions.url", Some(9))],
    ),
    (
        "git-tag-no-version",
        &[(codes::INVALID_VALUE, "versions.tag", Some(10))],
    ),
    (
        "git-tag-two-versions",
        &[(codes::INVALID_VALUE, "versions.tag", Some(10))],
    ),
    (
        "http-url",
        &[(codes::INSECURE_URL, "verify.checksums.url", Some(19))],
    ),
    (
        "libc-on-windows",
        &[(codes::TEMPLATE, "artifact[0].url", Some(14))],
    ),
    ("no-licence", &[(codes::MISSING_KEY, "licence", None)]),
    (
        "path-dotdot",
        &[(codes::UNSAFE_PATH, "artifact[0].bin_path", Some(16))],
    ),
    (
        "ranged-version",
        &[(codes::RANGED_VERSION, "versions.tag", Some(10))],
    ),
    (
        "release-tag-two-versions",
        &[(codes::INVALID_VALUE, "versions.tag", Some(10))],
    ),
    (
        "schema-2",
        &[(codes::UNSUPPORTED_SCHEMA, "schema", Some(1))],
    ),
    ("syntax-error", &[(codes::SYNTAX, "", Some(7))]),
    (
        "three-problems",
        &[
            (codes::MISSING_KEY, "licence", None),
            (codes::INSECURE_URL, "artifact[0].url", Some(13)),
            (codes::UNSAFE_PATH, "artifact[0].bin_path", Some(15)),
        ],
    ),
    (
        "unclosed-placeholder",
        &[(codes::TEMPLATE, "artifact[0].url", Some(14))],
    ),
    (
        "unknown-key",
        &[
            (codes::UNKNOWN_KEY, "maintainer", Some(6)),
            (codes::UNKNOWN_KEY, "versions.branch", Some(12)),
        ],
    ),
    (
        "unknown-placeholder",
        &[(codes::TEMPLATE, "artifact[0].url", Some(14))],
    ),
    (
        "unknown-platform",
        &[(
            codes::UNKNOWN_PLATFORM,
            "artifact[0].platforms[0]",
            Some(13),
        )],
    ),
    (
        "windows-no-exe",
        &[(codes::EXE_MISSING, "artifact[0].bin_path", Some(16))],
    ),
];

#[test]
fn valid_manifests_parse_and_reserialise_to_the_same_model() -> Test {
    let valid = names("valid")?;
    assert!(
        valid.len() >= 3,
        "three valid manifests at least: {valid:?}"
    );
    for name in valid {
        let text = source("valid", &name)?;
        let manifest = parse(&format!("valid/{name}.toml"), &text)
            .map_err(|d| d.iter().map(|d| d.render()).collect::<String>())?;
        let json = serde_json::to_string(&manifest)?;
        let again: Manifest = serde_json::from_str(&json)?;
        assert_eq!(manifest, again, "{name}");
    }
    Ok(())
}

#[test]
fn the_valid_manifests_say_what_the_fixtures_say() -> Test {
    let scan = parse("scan", &source("valid", "acme-scan")?).map_err(|d| format!("{d:?}"))?;
    assert_eq!(scan.name, "acme-scan");
    assert!(
        matches!(&scan.versions, Versions::GithubReleases { repo, tag }
        if repo == "acme/acme-scan" && tag == "v{version}")
    );
    assert_eq!(scan.artifact.len(), 2);
    let verify = scan.verify.as_ref().ok_or("no [verify]")?;
    assert!(verify.checksums.is_some());
    assert!(
        matches!(&verify.provenance, Some(Provenance::GithubAttestation { repo, .. })
        if repo == "acme/acme-scan")
    );

    let runtime =
        parse("runtime", &source("valid", "acme-runtime")?).map_err(|d| format!("{d:?}"))?;
    assert!(matches!(runtime.versions, Versions::JsonIndex { .. }));
    assert!(runtime.artifact.iter().all(|a| a.archive == Archive::TarXz));

    let single = parse("single", &source("valid", "acme-single")?).map_err(|d| format!("{d:?}"))?;
    assert!(single.artifact.iter().all(|a| a.archive == Archive::None));
    assert!(matches!(single.versions, Versions::GitTags { .. }));
    // MIS-0032: without `tag`, a `git-tags` source has none (its tags are taken whole). The
    // model is read through JSON so that the check compiles before the key exists.
    let versions = serde_json::to_value(&single.versions)?;
    assert_eq!(versions.get("tag"), None, "{versions}");

    // MIS-0032: a `git-tags` source names its tag template.
    let tagged = parse("tagged", &source("valid", "acme-tagged")?).map_err(|d| format!("{d:?}"))?;
    let versions = serde_json::to_value(&tagged.versions)?;
    assert_eq!(
        versions,
        serde_json::json!({
            "source": "git-tags",
            "url": "https://git.acme.example/acme/acme-tagged.git",
            "tag": "acme-v{version}",
        })
    );
    Ok(())
}

/// MIS-0032: the tag template of a `git-tags` source is checked as the one of
/// `github-releases` is (placeholders, ranges), and has exactly one `{version}`.
#[test]
fn the_tag_of_git_tags_is_checked() {
    let text = |tag: &str| {
        format!(
            "schema = 1\nname = \"acme-t\"\nhomepage = \"https://acme-t.example/\"\nlicence = \"MIT\"\nbins = [\"acme-t\"]\n\n[versions]\nsource = \"git-tags\"\nurl = \"https://git.acme.example/t.git\"\ntag = \"{tag}\"\n\n[[artifact]]\nplatforms = [\"linux-x64\"]\nurl = \"https://downloads.acme.example/t-{{version}}\"\narchive = \"none\"\nbin_path = \"acme-t\"\n"
        )
    };
    let problems = |tag: &str| -> Vec<(&'static str, String)> {
        match parse("t", &text(tag)) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics
                .iter()
                .map(|d| (d.code, d.key.clone()))
                .collect(),
        }
    };
    for ok in [
        "v{version}",
        "bun-v{version}",
        "{version}",
        "release-{version}-final",
    ] {
        assert_eq!(problems(ok), Vec::new(), "{ok}");
    }
    for (bad, code) in [
        ("bun-v", codes::INVALID_VALUE),
        ("{version}.{version}", codes::INVALID_VALUE),
        ("v{os}-{version}", codes::TEMPLATE),
        ("v{nope}", codes::TEMPLATE),
        ("v^{version}", codes::RANGED_VERSION),
        (">={version}", codes::RANGED_VERSION),
    ] {
        assert_eq!(
            problems(bad),
            vec![(code, "versions.tag".to_owned())],
            "{bad}"
        );
    }
}

/// MIS-0036 L5 (NB-0050): the tag template of a `github-releases` source has exactly one
/// `{version}`, as the one of `git-tags` does: the version of a release is read back from its
/// tag through the template, and a tag with two never matched.
#[test]
fn the_tag_of_github_releases_has_one_version() {
    let text = |tag: &str| {
        format!(
            "schema = 1\nname = \"acme-r\"\nhomepage = \"https://acme-r.example/\"\nlicence = \"MIT\"\nbins = [\"acme-r\"]\n\n[versions]\nsource = \"github-releases\"\nrepo = \"acme/acme-r\"\ntag = \"{tag}\"\n\n[[artifact]]\nplatforms = [\"linux-x64\"]\nurl = \"https://downloads.acme.example/r-{{version}}\"\narchive = \"none\"\nbin_path = \"acme-r\"\n"
        )
    };
    let problems = |tag: &str| -> Vec<(&'static str, String)> {
        match parse("r", &text(tag)) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics
                .iter()
                .map(|d| (d.code, d.key.clone()))
                .collect(),
        }
    };
    for ok in [
        "v{version}",
        "bun-v{version}",
        "{version}",
        "release-{version}-final",
    ] {
        assert_eq!(problems(ok), Vec::new(), "{ok}");
    }
    for (bad, code) in [
        ("v{version}-{version}", codes::INVALID_VALUE),
        ("{version}.{version}", codes::INVALID_VALUE),
        ("bun-v", codes::INVALID_VALUE),
        ("v{os}-{version}", codes::TEMPLATE),
        ("v^{version}", codes::RANGED_VERSION),
    ] {
        assert_eq!(
            problems(bad),
            vec![(code, "versions.tag".to_owned())],
            "{bad}"
        );
    }
}

#[test]
fn every_invalid_fixture_has_an_expectation_and_a_table_row() -> Test {
    let fixtures = names("invalid")?;
    let rows: Vec<&str> = INVALID.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        fixtures.iter().map(String::as_str).collect::<Vec<_>>(),
        rows
    );
    for name in &fixtures {
        let expect = root()
            .join("tests/expect/tools")
            .join(format!("{name}.txt"));
        assert!(expect.is_file(), "missing {}", expect.display());
    }
    let mut expected = 0;
    for entry in fs::read_dir(root().join("tests/expect/tools"))? {
        let path = entry?.path();
        // `check-*.txt` is what `codebase check` says about the tool lock (MIS-0019).
        let of_the_lock = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("check-"));
        if path.extension().is_some_and(|e| e == "txt") && !of_the_lock {
            expected += 1;
        }
    }
    assert_eq!(expected, fixtures.len(), "an expectation without a fixture");
    Ok(())
}

#[test]
fn each_invalid_fixture_reports_exactly_its_problems() -> Test {
    for (name, problems) in INVALID {
        let text = source("invalid", name)?;
        let Err(diagnostics) = parse(&format!("invalid/{name}.toml"), &text) else {
            return Err(format!("{name}: accepted").into());
        };
        let got: Vec<(&str, &str, Option<u32>)> = diagnostics
            .iter()
            .map(|d| (d.code, d.key.as_str(), d.line))
            .collect();
        assert_eq!(got, *problems, "{name}");
    }
    Ok(())
}

#[test]
fn the_rendered_diagnostics_are_the_committed_ones() -> Test {
    for (name, _) in INVALID {
        let text = source("invalid", name)?;
        let Err(diagnostics) = parse(&format!("invalid/{name}.toml"), &text) else {
            return Err(format!("{name}: accepted").into());
        };
        let rendered: String = diagnostics.iter().map(|d| d.render()).collect();
        let committed = fs::read_to_string(
            root()
                .join("tests/expect/tools")
                .join(format!("{name}.txt")),
        )?
        .replace("\r\n", "\n");
        assert_eq!(rendered, committed, "{name}");
    }
    Ok(())
}

#[test]
fn every_diagnostic_follows_the_error_standard() -> Test {
    for (name, _) in INVALID {
        let text = source("invalid", name)?;
        let Err(diagnostics) = parse(&format!("invalid/{name}.toml"), &text) else {
            return Err(format!("{name}: accepted").into());
        };
        for d in diagnostics {
            assert!(codes::ALL.contains(&d.code), "{name}: {}", d.code);
            assert!(!d.what.is_empty() && !d.why.is_empty() && !d.fix.is_empty());
            assert!(d.docs.ends_with(d.code), "{name}: {}", d.docs);
            assert_eq!(d.manifest, format!("invalid/{name}.toml"));
        }
    }
    Ok(())
}

#[test]
fn the_licence_rule_reads_spdx_expressions() {
    let text = |licence: &str| {
        format!(
            "schema = 1\nname = \"acme-l\"\nhomepage = \"https://acme-l.example/\"\nlicence = \"{licence}\"\nbins = [\"acme-l\"]\n\n[versions]\nsource = \"git-tags\"\nurl = \"https://git.acme.example/l.git\"\n\n[[artifact]]\nplatforms = [\"linux-x64\"]\nurl = \"https://downloads.acme.example/l-{{version}}\"\narchive = \"none\"\nbin_path = \"acme-l\"\n"
        )
    };
    let refused = |licence: &str| {
        parse("l", &text(licence))
            .err()
            .is_some_and(|d| d.iter().any(|d| d.code == codes::LICENCE_REFUSED))
    };
    for ok in [
        "MIT",
        "Apache-2.0 WITH LLVM-exception",
        "MIT OR GPL-3.0-only",
        "(MIT AND ISC) OR LGPL-2.1-only",
        "BSD-3-Clause",
    ] {
        assert!(parse("l", &text(ok)).is_ok(), "{ok}");
    }
    for bad in [
        "GPL-3.0-only",
        "GPL-2.0-or-later",
        "AGPL-3.0-or-later",
        "LGPL-2.1-only",
        "GPL-3.0+",
        "MIT AND GPL-3.0-only",
        "gpl-3.0-only",
    ] {
        assert!(refused(bad), "{bad}");
    }
}

#[test]
fn a_bin_path_is_relative_slash_separated_and_inside_the_download() {
    let text = |bin_path: &str| {
        format!(
            "schema = 1\nname = \"acme-p\"\nhomepage = \"https://acme-p.example/\"\nlicence = \"MIT\"\nbins = [\"acme-p\"]\n\n[versions]\nsource = \"git-tags\"\nurl = \"https://git.acme.example/p.git\"\n\n[[artifact]]\nplatforms = [\"linux-x64\"]\nurl = \"https://downloads.acme.example/p-{{version}}.tar.gz\"\narchive = \"tar.gz\"\nbin_path = '{bin_path}'\n"
        )
    };
    for ok in ["acme-p", "bin/acme-p", "p-{version}/bin/acme-p"] {
        assert!(parse("p", &text(ok)).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "/usr/bin/acme-p",
        "C:/acme-p",
        "C:acme-p",
        "bin\\acme-p",
        "a/../b",
        "a//b",
        "bin/",
    ] {
        let found = parse("p", &text(bad)).err().unwrap_or_default();
        assert!(
            found.iter().any(|d| d.code == codes::UNSAFE_PATH),
            "{bad:?}: {found:?}"
        );
    }
}
