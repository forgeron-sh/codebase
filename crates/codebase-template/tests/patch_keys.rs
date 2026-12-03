//! MIS-0043: a patched file of `layer.toml` may name several key paths
//! (`patch = { toml_paths = [...] }` or `json_paths`). Each key is patched in the order written,
//! each is recorded (`<layer>:<key>` in the lock), and the single `toml_path` and `json_path`
//! keep working. The texts below were written by hand.

use std::collections::BTreeMap;
use std::error::Error;

use codebase_model::MemorySource;
use codebase_template::{Answers, Layer, Lock, LockedLayer, render};

type Test = Result<(), Box<dyn Error>>;

fn layer(name: &str, manifest: &str, files: &[(&str, &str)]) -> Result<Layer, Box<dyn Error>> {
    let mut source = MemorySource::new().with(
        "layer.toml",
        format!("name = \"{name}\"\nversion = \"1.0.0\"\nschema = 1\n{manifest}\n"),
    );
    for (path, content) in files {
        source.insert(format!("files/{path}"), *content);
    }
    Ok(Layer::load(&source)?)
}

fn render_all(layers: &[Layer]) -> Result<codebase_template::Rendered, Box<dyn Error>> {
    let answers = Answers::resolve(layers, &BTreeMap::new(), &BTreeMap::new())?;
    Ok(render(layers, &answers)?)
}

fn text(rendered: &codebase_template::Rendered, path: &str) -> Result<String, Box<dyn Error>> {
    let file = rendered
        .files
        .get(path)
        .ok_or("the file was not generated")?;
    Ok(String::from_utf8(file.content.clone())?)
}

const CONTRACT_BASE: &str = "schema = 1\nname = \"demo\"\n\n[kinds.repository]\npaths = [\".\"]\n";

const CONTRACT_PATCH: &str = concat!(
    "name = \"not owned\"\n\n",
    "[kinds.crate]\npaths = [\"crates/*\"]\n\n",
    "[ecosystems.cargo]\nprojects = \"members\"\n\n",
    "[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt --check\"\n",
);

fn several_keys() -> Result<codebase_template::Rendered, Box<dyn Error>> {
    let base = layer("base", "", &[("codebase.toml", CONTRACT_BASE)])?;
    let rust = layer(
        "rust",
        "[files.\"codebase.toml\"]\nownership = \"patch\"\npatch = { toml_paths = [\"kinds\", \"ecosystems\", \"tasks\"], merge = \"deep\" }\n",
        &[("codebase.toml.j2", CONTRACT_PATCH)],
    )?;
    render_all(&[base, rust])
}

#[test]
fn a_toml_patch_with_several_keys_patches_each_and_only_those() -> Test {
    let rendered = several_keys()?;
    assert_eq!(
        text(&rendered, "codebase.toml")?,
        concat!(
            "schema = 1\nname = \"demo\"\n\n[kinds.repository]\npaths = [\".\"]\n\n",
            "[kinds.crate]\npaths = [\"crates/*\"]\n\n",
            "[ecosystems.cargo]\nprojects = \"members\"\n\n",
            "[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt --check\"\n",
        )
    );
    Ok(())
}

#[test]
fn each_key_of_the_patch_is_recorded_in_the_render_and_in_the_lock() -> Test {
    let rendered = several_keys()?;
    let file = rendered.files.get("codebase.toml").ok_or("codebase.toml")?;
    let keys: Vec<(&str, &str)> = file
        .patches
        .iter()
        .map(|p| (p.layer.as_str(), p.key.as_str()))
        .collect();
    assert_eq!(
        keys,
        [("rust", "kinds"), ("rust", "ecosystems"), ("rust", "tasks")]
    );
    let lock = Lock::from_render(Vec::<LockedLayer>::new(), &rendered);
    let locked = lock.files.get("codebase.toml").ok_or("codebase.toml")?;
    assert_eq!(
        locked.patches,
        ["rust:kinds", "rust:ecosystems", "rust:tasks"]
    );
    let again = Lock::parse(&lock.to_toml())?;
    assert_eq!(
        again
            .files
            .get("codebase.toml")
            .map(|file| file.patches.clone()),
        Some(vec![
            "rust:kinds".to_owned(),
            "rust:ecosystems".to_owned(),
            "rust:tasks".to_owned()
        ])
    );
    Ok(())
}

#[test]
fn a_json_patch_with_several_keys_patches_each_and_only_those() -> Test {
    let base = layer(
        "base",
        "",
        &[("package.json", "{\n  \"name\": \"demo\"\n}\n")],
    )?;
    let ts = layer(
        "ts",
        "[files.\"package.json\"]\nownership = \"patch\"\npatch = { json_paths = [\"scripts\", \"engines\"] }\n",
        &[(
            "package.json",
            "{ \"name\": \"no\", \"scripts\": { \"check\": \"codebase check\" }, \"engines\": { \"node\": \"22.12.0\" } }\n",
        )],
    )?;
    let rendered = render_all(&[base, ts])?;
    let content = text(&rendered, "package.json")?;
    for wanted in [
        "\"name\": \"demo\"",
        "\"check\": \"codebase check\"",
        "\"node\": \"22.12.0\"",
    ] {
        assert!(content.contains(wanted), "{wanted} in {content}");
    }
    assert!(
        !content.contains("\"no\""),
        "only the patched keys are taken: {content}"
    );
    let file = rendered.files.get("package.json").ok_or("package.json")?;
    let keys: Vec<&str> = file.patches.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["scripts", "engines"]);
    Ok(())
}

#[test]
fn a_single_toml_path_is_still_one_key() -> Test {
    let base = layer("base", "", &[("codebase.toml", CONTRACT_BASE)])?;
    let rust = layer(
        "rust",
        "[files.\"codebase.toml\"]\nownership = \"patch\"\npatch = { toml_path = \"kinds\" }\n",
        &[("codebase.toml.j2", CONTRACT_PATCH)],
    )?;
    let rendered = render_all(&[base, rust])?;
    assert_eq!(
        text(&rendered, "codebase.toml")?,
        "schema = 1\nname = \"demo\"\n\n[kinds.repository]\npaths = [\".\"]\n\n[kinds.crate]\npaths = [\"crates/*\"]\n"
    );
    let file = rendered.files.get("codebase.toml").ok_or("codebase.toml")?;
    let keys: Vec<&str> = file.patches.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["kinds"]);
    Ok(())
}

fn refused(patch: &str) -> Result<String, Box<dyn Error>> {
    let result = layer(
        "rust",
        &format!("[files.\"codebase.toml\"]\nownership = \"patch\"\npatch = {patch}\n"),
        &[("codebase.toml.j2", CONTRACT_PATCH)],
    );
    match result {
        Ok(_) => Err(format!("`{patch}` was accepted").into()),
        Err(error) => Ok(error.to_string()),
    }
}

#[test]
fn a_patch_that_names_its_keys_twice_or_in_two_formats_is_refused() -> Test {
    for patch in [
        "{ toml_path = \"kinds\", toml_paths = [\"tasks\"] }",
        "{ toml_paths = [\"kinds\"], json_paths = [\"tasks\"] }",
        "{ json_path = \"kinds\", toml_paths = [\"tasks\"] }",
    ] {
        let error = refused(patch)?;
        assert!(error.contains("exactly one of"), "{patch}: {error}");
    }
    Ok(())
}

#[test]
fn an_empty_list_of_keys_is_refused() -> Test {
    let error = refused("{ toml_paths = [] }")?;
    assert!(error.contains("no key"), "{error}");
    Ok(())
}

#[test]
fn a_key_written_twice_or_inside_another_key_is_refused() -> Test {
    let error = refused("{ toml_paths = [\"kinds\", \"tasks\", \"kinds\"] }")?;
    assert!(error.contains("`kinds` twice"), "{error}");
    let error = refused("{ toml_paths = [\"tasks\", \"tasks.fmt\"] }")?;
    assert!(
        error.contains("`tasks.fmt`") && error.contains("inside `tasks`"),
        "{error}"
    );
    let error = refused("{ toml_paths = [\"kinds\", \"\"] }")?;
    assert!(error.contains("empty"), "{error}");
    Ok(())
}
