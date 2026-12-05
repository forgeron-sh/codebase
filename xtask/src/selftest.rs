//! `cargo xtask lint-selftest`: proves that every lint and every ban fires on a failing
//! fixture, and that clean fixtures and the clean tree pass.
//!
//! Fixtures are written under `target/lint-selftest/` (inside the repository, so that the
//! pinned toolchain applies) and never join the workspace.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Outcome = Result<(), Box<dyn Error>>;

/// A lint the workspace denies, with a source that must trip it.
struct LintCase {
    lint: &'static str,
    source: &'static str,
}

const LINT_CASES: &[LintCase] = &[
    LintCase {
        lint: "unsafe_code",
        source: "pub fn f() -> u8 { let p = &1u8 as *const u8; unsafe { *p } }",
    },
    LintCase {
        lint: "unwrap_used",
        source: "pub fn f(x: Option<u8>) -> u8 { x.unwrap() }",
    },
    LintCase {
        lint: "expect_used",
        source: "pub fn f(x: Option<u8>) -> u8 { x.expect(\"r\") }",
    },
    LintCase {
        lint: "panic",
        source: "pub fn f() { panic!(\"no\") }",
    },
    LintCase {
        lint: "indexing_slicing",
        source: "pub fn f(x: &[u8]) -> u8 { x[0] }",
    },
    LintCase {
        lint: "let_underscore_must_use",
        source: "pub fn f() { let _ = \"1\".parse::<u8>(); }",
    },
    LintCase {
        lint: "allow_attributes",
        source: "#[allow(dead_code)]\nfn g() {}\n",
    },
    LintCase {
        lint: "wildcard_enum_match_arm",
        source: "pub fn f() -> u8 { match std::cmp::Ordering::Less { std::cmp::Ordering::Less => 1, _ => 2 } }",
    },
    LintCase {
        lint: "dbg_macro",
        source: "pub fn f() -> u8 { dbg!(1) }",
    },
    LintCase {
        lint: "todo",
        source: "pub fn f() { todo!() }",
    },
    LintCase {
        lint: "unimplemented",
        source: "pub fn f() { unimplemented!() }",
    },
];

const CLEAN_SOURCE: &str = "pub fn f(x: &[u8]) -> Option<u8> { x.first().copied() }";

/// A fixture crate: its name, the path crates it depends on, its licence, its source.
struct Krate {
    name: &'static str,
    deps: &'static [&'static str],
    license: &'static str,
}

/// A ban fixture: a root crate plus the crates it uses, and what `cargo deny` must say.
struct BanCase {
    name: &'static str,
    root: Krate,
    others: &'static [Krate],
    /// `None`: `cargo deny` must pass. `Some(text)`: it must fail and print `text`.
    expect_failure: Option<&'static str>,
}

const fn k(name: &'static str, deps: &'static [&'static str], license: &'static str) -> Krate {
    Krate {
        name,
        deps,
        license,
    }
}

const BAN_CASES: &[BanCase] = &[
    BanCase {
        name: "gix-outside-vcs",
        root: k("not-vcs", &["gix"], "MIT"),
        others: &[k("gix", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "gix-in-vcs",
        root: k("codebase-vcs", &["gix"], "MIT"),
        others: &[k("gix", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "minijinja-outside-template",
        root: k("codebase-rules", &["minijinja"], "MIT"),
        others: &[k("minijinja", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "minijinja-in-template",
        root: k("codebase-template", &["minijinja"], "MIT"),
        others: &[k("minijinja", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "toml-edit-outside-template",
        root: k("codebase-rules", &["toml_edit"], "MIT"),
        others: &[k("toml_edit", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "toml-edit-in-template",
        root: k("codebase-template", &["toml_edit"], "MIT"),
        others: &[k("toml_edit", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "jsonc-parser-outside-template",
        root: k("codebase-rules", &["jsonc-parser"], "MIT"),
        others: &[k("jsonc-parser", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "jsonc-parser-in-template",
        root: k("codebase-template", &["jsonc-parser"], "MIT"),
        others: &[k("jsonc-parser", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "imara-diff-outside-update",
        root: k("codebase-rules", &["imara-diff"], "MIT"),
        others: &[k("imara-diff", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "imara-diff-in-update",
        root: k("codebase-update", &["imara-diff"], "MIT"),
        others: &[k("imara-diff", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "contract-depends-on-model",
        root: k("codebase-contract", &["codebase-model"], "MIT"),
        others: &[k("codebase-model", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "ecosystems-depends-on-vcs",
        root: k("codebase-ecosystems", &["codebase-vcs"], "MIT"),
        others: &[k("codebase-vcs", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "model-depends-on-contract",
        root: k("codebase-model", &["codebase-contract"], "MIT"),
        others: &[k("codebase-contract", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "update-outside-binary",
        root: k("codebase-rules", &["codebase-update"], "MIT"),
        others: &[k("codebase-update", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "update-in-binary",
        root: k("codebase", &["codebase-update"], "MIT"),
        others: &[k("codebase-update", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "template-in-update",
        root: k("codebase-update", &["codebase-template"], "MIT"),
        others: &[k("codebase-template", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "vcs-in-update",
        root: k("codebase-update", &["codebase-vcs"], "MIT"),
        others: &[k("codebase-vcs", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "ureq-outside-fetch",
        root: k("codebase-rules", &["ureq"], "MIT"),
        others: &[k("ureq", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "ureq-in-fetch",
        root: k("codebase-fetch", &["ureq"], "MIT"),
        others: &[k("ureq", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "ureq-in-github",
        root: k("codebase-github", &["ureq"], "MIT"),
        others: &[k("ureq", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "github-outside-binary",
        root: k("codebase-report", &["codebase-github"], "MIT"),
        others: &[k("codebase-github", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "github-in-binary",
        root: k("codebase", &["codebase-github"], "MIT"),
        others: &[k("codebase-github", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "flate2-outside-fetch",
        root: k("codebase-rules", &["flate2"], "MIT"),
        others: &[k("flate2", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "flate2-in-fetch",
        root: k("codebase-fetch", &["flate2"], "MIT"),
        others: &[k("flate2", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "tar-outside-fetch",
        root: k("codebase-rules", &["tar"], "MIT"),
        others: &[k("tar", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "tar-in-fetch",
        root: k("codebase-fetch", &["tar"], "MIT"),
        others: &[k("tar", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "zip-outside-fetch",
        root: k("codebase-rules", &["zip"], "MIT"),
        others: &[k("zip", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "zip-in-fetch",
        root: k("codebase-fetch", &["zip"], "MIT"),
        others: &[k("zip", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "flate2-in-zip",
        root: k("zip", &["flate2"], "MIT"),
        others: &[k("flate2", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "fetch-outside-binary",
        root: k("codebase-rules", &["codebase-fetch"], "MIT"),
        others: &[k("codebase-fetch", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "fetch-in-binary",
        root: k("codebase", &["codebase-fetch"], "MIT"),
        others: &[k("codebase-fetch", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "fetch-in-store",
        root: k("codebase-store", &["codebase-fetch"], "MIT"),
        others: &[k("codebase-fetch", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "plan-outside-binary",
        root: k("codebase-rules", &["codebase-plan"], "MIT"),
        others: &[k("codebase-plan", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "plan-in-binary",
        root: k("codebase", &["codebase-plan"], "MIT"),
        others: &[k("codebase-plan", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "cache-outside-binary",
        root: k("codebase-rules", &["codebase-cache"], "MIT"),
        others: &[k("codebase-cache", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "cache-in-binary",
        root: k("codebase", &["codebase-cache"], "MIT"),
        others: &[k("codebase-cache", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "prost-outside-cache",
        root: k("codebase-plan", &["prost"], "MIT"),
        others: &[k("prost", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "prost-in-cache",
        root: k("codebase-cache", &["prost"], "MIT"),
        others: &[k("prost", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "tonic-outside-remote",
        root: k("codebase-cache", &["tonic"], "MIT"),
        others: &[k("tonic", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "tonic-in-remote",
        root: k("codebase-remote", &["tonic"], "MIT"),
        others: &[k("tonic", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "tokio-outside-remote",
        root: k("codebase-run", &["tokio"], "MIT"),
        others: &[k("tokio", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "tokio-in-remote",
        root: k("codebase-remote", &["tokio"], "MIT"),
        others: &[k("tokio", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "remote-outside-binary",
        root: k("codebase-run", &["codebase-remote"], "MIT"),
        others: &[k("codebase-remote", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "remote-in-binary",
        root: k("codebase", &["codebase-remote"], "MIT"),
        others: &[k("codebase-remote", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "run-outside-binary",
        root: k("codebase-plan", &["codebase-run"], "MIT"),
        others: &[k("codebase-run", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "run-in-binary",
        root: k("codebase", &["codebase-run"], "MIT"),
        others: &[k("codebase-run", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "broker-outside-binary",
        root: k("codebase-run", &["codebase-broker"], "MIT"),
        others: &[k("codebase-broker", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "broker-in-binary",
        root: k("codebase", &["codebase-broker"], "MIT"),
        others: &[k("codebase-broker", &[], "MIT")],
        expect_failure: None,
    },
    // The XML parser of the JUnit reports (MIS-0041) is reached from `codebase-junit` only,
    // which is reached from the scheduler crate and the binary only.
    BanCase {
        name: "roxmltree-outside-junit",
        root: k("codebase-run", &["roxmltree"], "MIT"),
        others: &[k("roxmltree", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "roxmltree-in-junit",
        root: k("codebase-junit", &["roxmltree"], "MIT"),
        others: &[k("roxmltree", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "junit-outside-run-and-binary",
        root: k("codebase-report", &["codebase-junit"], "MIT"),
        others: &[k("codebase-junit", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "junit-in-binary",
        root: k("codebase", &["codebase-junit"], "MIT"),
        others: &[k("codebase-junit", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "observe-outside-binary",
        root: k("codebase-run", &["codebase-observe"], "MIT"),
        others: &[k("codebase-observe", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "observe-in-binary",
        root: k("codebase", &["codebase-observe"], "MIT"),
        others: &[k("codebase-observe", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "rustix-outside-binary",
        root: k("codebase-rules", &["rustix"], "MIT"),
        others: &[k("rustix", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "rustix-in-binary",
        root: k("codebase", &["rustix"], "MIT"),
        others: &[k("rustix", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "rustix-in-tempfile",
        root: k("tempfile", &["rustix"], "MIT"),
        others: &[k("rustix", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "ctrlc-outside-binary",
        root: k("codebase-plan", &["ctrlc"], "MIT"),
        others: &[k("ctrlc", &[], "MIT")],
        expect_failure: Some("error[banned]"),
    },
    BanCase {
        name: "ctrlc-in-binary",
        root: k("codebase", &["ctrlc"], "MIT"),
        others: &[k("ctrlc", &[], "MIT")],
        expect_failure: None,
    },
    BanCase {
        name: "licence-gpl",
        root: k("uses-gpl", &["gpl-dep"], "MIT"),
        others: &[k("gpl-dep", &[], "GPL-3.0-only")],
        expect_failure: Some("error[rejected]"),
    },
    BanCase {
        name: "licence-agpl",
        root: k("uses-agpl", &["agpl-dep"], "MIT"),
        others: &[k("agpl-dep", &[], "AGPL-3.0-only")],
        expect_failure: Some("error[rejected]"),
    },
    BanCase {
        name: "licence-lgpl",
        root: k("uses-lgpl", &["lgpl-dep"], "MIT"),
        others: &[k("lgpl-dep", &[], "LGPL-3.0-only")],
        expect_failure: Some("error[rejected]"),
    },
    BanCase {
        name: "licence-permissive",
        root: k("uses-mit", &["mit-dep"], "MIT"),
        others: &[k("mit-dep", &[], "Apache-2.0")],
        expect_failure: None,
    },
];

fn repo_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent().unwrap_or(manifest_dir).to_path_buf()
}

fn write(path: &Path, content: &str) -> Outcome {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

/// The `[lints]` tables of the fixtures are the workspace's own, read from the root manifest.
fn workspace_lints(root: &Path) -> Result<String, Box<dyn Error>> {
    let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
    let (_, lints) = manifest
        .split_once("[workspace.lints.rust]")
        .ok_or("no [workspace.lints.rust] in the root Cargo.toml")?;
    Ok(format!(
        "[lints.rust]{}",
        lints.replace("[workspace.lints.", "[lints.")
    ))
}

fn lint_fixture(root: &Path, scratch: &Path, name: &str, source: &str) -> Outcome {
    let dir = scratch.join("lints").join(name);
    let manifest = format!(
        "[package]\nname = \"fixture-{}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n\n{}",
        name.replace('_', "-"),
        workspace_lints(root)?
    );
    write(&dir.join("Cargo.toml"), &manifest)?;
    write(&dir.join("src/lib.rs"), &format!("{source}\n"))?;
    Ok(())
}

fn clippy(scratch: &Path, name: &str) -> Result<(bool, String), Box<dyn Error>> {
    let output = Command::new("cargo")
        .args(["clippy", "--offline", "--quiet", "--manifest-path"])
        .arg(scratch.join("lints").join(name).join("Cargo.toml"))
        .args(["--", "-D", "warnings"])
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .output()?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

fn lint_selftest(root: &Path, scratch: &Path) -> Outcome {
    lint_fixture(root, scratch, "clean", CLEAN_SOURCE)?;
    let (ok, stderr) = clippy(scratch, "clean")?;
    if !ok {
        return Err(format!("clean lint fixture must pass:\n{stderr}").into());
    }
    println!("ok    lint clean fixture passes");
    for case in LINT_CASES {
        lint_fixture(root, scratch, case.lint, case.source)?;
        let (ok, stderr) = clippy(scratch, case.lint)?;
        if ok || !(stderr.contains(case.lint) || stderr.contains(&case.lint.replace('_', "-"))) {
            return Err(format!(
                "lint `{}` did not fire on its fixture:\n{stderr}",
                case.lint
            )
            .into());
        }
        println!("ok    lint {} fires", case.lint);
    }
    Ok(())
}

fn write_krate(dir: &Path, krate: &Krate, is_root: bool) -> Outcome {
    let mut manifest = format!(
        "[package]\nname = \"{}\"\nversion = \"0.0.0\"\nedition = \"2024\"\nlicense = \"{}\"\n",
        krate.name, krate.license
    );
    if is_root {
        manifest.push_str("publish = false\n");
    }
    if !krate.deps.is_empty() {
        manifest.push_str("\n[dependencies]\n");
        for dep in krate.deps {
            manifest.push_str(&format!("{dep} = {{ path = \"deps/{dep}\" }}\n"));
        }
    }
    if is_root {
        manifest.push_str("\n[workspace]\n");
    }
    write(&dir.join("Cargo.toml"), &manifest)?;
    write(&dir.join("src/lib.rs"), "")
}

fn ban_selftest(root: &Path, scratch: &Path) -> Outcome {
    for case in BAN_CASES {
        let dir = scratch.join("bans").join(case.name);
        write_krate(&dir, &case.root, true)?;
        for other in case.others {
            write_krate(&dir.join("deps").join(other.name), other, false)?;
        }
        let output = Command::new("cargo")
            .arg("deny")
            .arg("--manifest-path")
            .arg(dir.join("Cargo.toml"))
            .arg("--config")
            .arg(root.join("deny.toml"))
            .arg("check")
            .args(["bans", "licenses"])
            .output()?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        match case.expect_failure {
            None if output.status.success() => println!("ok    {} passes", case.name),
            None => return Err(format!("{} must pass:\n{stderr}", case.name).into()),
            Some(text) if !output.status.success() && stderr.contains(text) => {
                println!("ok    {} is refused", case.name);
            }
            Some(text) => {
                return Err(format!("{} must fail with `{text}`:\n{stderr}", case.name).into());
            }
        }
    }
    Ok(())
}

pub fn run() -> Outcome {
    let root = repo_root();
    let scratch = root.join("target").join("lint-selftest");
    for stale in ["lints", "bans"] {
        let path = scratch.join(stale);
        if path.exists() {
            fs::remove_dir_all(path)?;
        }
    }
    lint_selftest(&root, &scratch)?;
    ban_selftest(&root, &scratch)?;
    println!("lint-selftest passed");
    Ok(())
}
