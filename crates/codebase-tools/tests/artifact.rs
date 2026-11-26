//! Milestone J2 acceptance check: the artifact of each platform is the right one. For the
//! three valid manifests and the ten platform ids, `artifact(platform, version)` gives the
//! URL, archive kind and `bin_path` of `tests/expect/tools/artifacts.json`; a platform with
//! no `[[artifact]]` gives none.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_tools::{Archive, Manifest, Platform, codes, parse};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(name: &str) -> Result<Manifest, Box<dyn Error>> {
    let text = fs::read_to_string(root().join(format!("tests/fixtures/tools/valid/{name}.toml")))?;
    parse(name, &text).map_err(|d| format!("{d:?}").into())
}

fn expected() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        root().join("tests/expect/tools/artifacts.json"),
    )?)?)
}

#[test]
fn every_platform_of_every_valid_manifest_resolves_as_expected() -> Test {
    let expected = expected()?;
    let tools = expected
        .as_object()
        .ok_or("artifacts.json is not an object")?;
    assert_eq!(tools.len(), 3);
    for (name, tool) in tools {
        let manifest = load(name)?;
        let version = tool
            .get("version")
            .and_then(Value::as_str)
            .ok_or("no version")?;
        let platforms = tool
            .get("platforms")
            .and_then(Value::as_object)
            .ok_or("no platforms")?;
        assert_eq!(platforms.len(), Platform::ALL.len(), "{name}");
        for platform in Platform::ALL {
            let want = platforms
                .get(platform.id())
                .ok_or_else(|| format!("{name}: no entry for {}", platform.id()))?;
            let got = manifest
                .artifact(platform, version)
                .map_err(|d| d.render())?;
            let got = match got {
                Some(artifact) => serde_json::to_value(artifact)?,
                None => Value::Null,
            };
            assert_eq!(&got, want, "{name} on {}", platform.id());
        }
    }
    Ok(())
}

#[test]
fn a_platform_nobody_lists_has_no_artifact_and_it_is_not_an_error() -> Test {
    let runtime = load("acme-runtime")?;
    assert_eq!(runtime.artifact(Platform::WindowsX64, "24.1.0"), Ok(None));
    assert_eq!(
        runtime.artifact(Platform::LinuxArm64Musl, "24.1.0"),
        Ok(None)
    );
    Ok(())
}

#[test]
fn either_libc_resolves_to_a_libc_artifact_and_back() -> Test {
    let runtime = load("acme-runtime")?;
    // `linux-x64` is asked, the manifest lists `-gnu` and `-musl`: gnu first.
    let asked = runtime
        .artifact(Platform::LinuxX64, "24.1.0")
        .map_err(|d| d.render())?
        .ok_or("none")?;
    assert!(asked.url.ends_with("linux-x64-gnu.tar.xz"), "{}", asked.url);

    let single = load("acme-single")?;
    // `linux-x64-musl` is asked, the manifest lists `linux-x64`: it serves both libcs.
    let asked = single
        .artifact(Platform::LinuxX64Musl, "0.9.2")
        .map_err(|d| d.render())?
        .ok_or("none")?;
    assert_eq!(asked.archive, Archive::None);
    assert!(
        asked.url.ends_with("acme-single-linux-x64"),
        "{}",
        asked.url
    );
    Ok(())
}

#[test]
fn an_exact_listing_wins_over_the_either_libc_one() -> Test {
    let text = "schema = 1\nname = \"acme-pick\"\nhomepage = \"https://acme-pick.example/\"\nlicence = \"MIT\"\nbins = [\"acme-pick\"]\n\n[versions]\nsource = \"git-tags\"\nurl = \"https://git.acme.example/pick.git\"\n\n[[artifact]]\nplatforms = [\"linux-x64\"]\nurl = \"https://downloads.acme.example/pick-{version}-static\"\narchive = \"none\"\nbin_path = \"acme-pick\"\n\n[[artifact]]\nplatforms = [\"linux-x64-gnu\"]\nurl = \"https://downloads.acme.example/pick-{version}-gnu\"\narchive = \"none\"\nbin_path = \"acme-pick\"\n";
    let manifest = parse("pick", text).map_err(|d| format!("{d:?}"))?;
    let url = |platform| -> Result<String, Box<dyn Error>> {
        Ok(manifest
            .artifact(platform, "1.0.0")
            .map_err(|d| d.render())?
            .ok_or("none")?
            .url)
    };
    assert!(url(Platform::LinuxX64Gnu)?.ends_with("-gnu"));
    assert!(url(Platform::LinuxX64Musl)?.ends_with("-static"));
    assert!(url(Platform::LinuxX64)?.ends_with("-static"));
    Ok(())
}

#[test]
fn a_version_is_a_plain_token_and_never_a_path() -> Test {
    let single = load("acme-single")?;
    for bad in ["", "..", "1/2", "1.0 0", "../x", "1.0.0\n", "{version}"] {
        let Err(error) = single.artifact(Platform::DarwinArm64, bad) else {
            return Err(format!("{bad:?}: accepted").into());
        };
        assert_eq!(error.code, codes::INVALID_VALUE, "{bad:?}");
        assert_eq!(error.key, "version");
    }
    for good in ["1.2.3", "24.0.0-rc.1", "2026.11.26", "1.0.0+build.5", "v8"] {
        assert!(
            single.artifact(Platform::DarwinArm64, good).is_ok(),
            "{good}"
        );
    }
    Ok(())
}

#[test]
fn a_manifest_built_in_code_resolves_without_being_checked() -> Test {
    // Tests that need a local server build the model in code: `http://` is not refused here.
    let mut manifest = load("acme-single")?;
    let artifact = manifest.artifact.first_mut().ok_or("no artifact")?;
    artifact.url = "http://127.0.0.1:8080/acme-single-{os}-{arch}".to_owned();
    let got = manifest
        .artifact(Platform::DarwinArm64, "0.9.2")
        .map_err(|d| d.render())?
        .ok_or("none")?;
    assert_eq!(got.url, "http://127.0.0.1:8080/acme-single-darwin-arm64");
    Ok(())
}

#[test]
fn an_unfillable_placeholder_in_an_unchecked_manifest_is_an_error_not_a_panic() -> Test {
    let mut manifest = load("acme-runtime")?;
    let artifact = manifest.artifact.get_mut(1).ok_or("no second artifact")?;
    artifact.platforms.push(Platform::WindowsX64);
    let Err(error) = manifest.artifact(Platform::WindowsX64, "24.1.0") else {
        return Err("accepted".into());
    };
    assert_eq!(error.code, codes::TEMPLATE);
    assert_eq!(error.key, "artifact[1].url");
    Ok(())
}
