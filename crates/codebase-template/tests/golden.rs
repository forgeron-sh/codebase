//! Milestone J2 acceptance check: rendering is deterministic and matches the golden corpus
//! (design/04 section 2, MIS-0006).
//!
//! The expected trees under `tests/golden/` were written by hand from the fixture layers of
//! `tests/fixtures/layers/` and the composition rules of design/04 sections 4 and 7, before
//! the renderer existed. They are checked in with LF line endings (`.gitattributes`), so that
//! comparing bytes here is also what proves that the three operating systems agree: CI runs
//! this test on Linux, macOS and Windows against the same files.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_model::MemorySource;
use codebase_template::{
    Answers, Layer, Rendered, Shape, apply_insert, read_directory, render, render_kind,
};

type Test = Result<(), Box<dyn Error>>;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn policy() -> PathBuf {
    repo_root().join("tests/fixtures/layers")
}

fn load(name: &str) -> Result<Layer, Box<dyn Error>> {
    let source = read_directory(&policy().join("layers").join(name))?;
    Ok(Layer::load(&source)?)
}

fn shape(name: &str) -> Result<Shape, Box<dyn Error>> {
    let text = fs::read_to_string(policy().join("shapes").join(format!("{name}.toml")))?;
    Ok(Shape::parse(&text)?)
}

fn builtins() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("dir_name".to_owned(), "demo".to_owned()),
        ("today".to_owned(), "2026-11-23".to_owned()),
    ])
}

fn given(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

/// What `codebase new` renders: the layers in order, then the skeleton of the shape.
fn render_shape(
    shape_name: &str,
    answers: &BTreeMap<String, String>,
) -> Result<(Vec<Layer>, Answers, Rendered), Box<dyn Error>> {
    let shape = shape(shape_name)?;
    let layers = shape
        .layers
        .iter()
        .map(|name| load(name))
        .collect::<Result<Vec<_>, _>>()?;
    let answers = Answers::resolve(&layers, answers, &builtins())?;
    let mut rendered = render(&layers, &answers)?;
    shape.apply_skeleton(&mut rendered);
    Ok((layers, answers, rendered))
}

/// Every file of a directory, by `/` path.
fn tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn Error>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Test {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(base, &path, out)?;
            } else {
                let relative = path
                    .strip_prefix(base)?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

fn contents(rendered: &Rendered) -> BTreeMap<String, Vec<u8>> {
    rendered
        .files
        .iter()
        .map(|(path, file)| (path.clone(), file.content.clone()))
        .collect()
}

fn assert_same_tree(actual: &BTreeMap<String, Vec<u8>>, golden: &str) -> Test {
    let expected = tree(&repo_root().join("tests/golden").join(golden))?;
    let actual_paths: Vec<&String> = actual.keys().collect();
    let expected_paths: Vec<&String> = expected.keys().collect();
    assert_eq!(actual_paths, expected_paths, "the files of `{golden}`");
    for (path, bytes) in &expected {
        let rendered = actual.get(path).ok_or("a rendered file is missing")?;
        assert_eq!(
            String::from_utf8_lossy(rendered),
            String::from_utf8_lossy(bytes),
            "the content of `{path}` in `{golden}`"
        );
        assert_eq!(rendered, bytes, "the bytes of `{path}` in `{golden}`");
    }
    Ok(())
}

#[test]
fn the_simple_shape_matches_the_golden_tree() -> Test {
    let (_, _, rendered) = render_shape("simple", &BTreeMap::new())?;
    assert_same_tree(&contents(&rendered), "simple")
}

#[test]
fn other_answers_and_three_layers_match_the_golden_tree() -> Test {
    let (_, _, rendered) = render_shape(
        "polyglot",
        &given(&[
            ("project_name", "my-shop"),
            ("licence", "MIT"),
            ("security_contact", "https://shop.invalid/security"),
            ("owner", "@shop/core"),
            ("ci_provider", "none"),
        ]),
    )?;
    assert_same_tree(&contents(&rendered), "polyglot")
}

/// One line per generated file: path, ownership, the layers that produced it, the keys a
/// layer patched. Written here, not by the library, so that the test does not trust it.
fn listing(rendered: &Rendered) -> String {
    let mut out = String::new();
    for (path, file) in &rendered.files {
        let patches: Vec<String> = file
            .patches
            .iter()
            .map(|patch| format!("patch:{}:{}", patch.layer, patch.key))
            .collect();
        out.push_str(&format!(
            "{path}  {}  {}",
            file.ownership.as_str(),
            file.layers.join(",")
        ));
        for patch in patches {
            out.push_str(&format!("  {patch}"));
        }
        out.push('\n');
    }
    out
}

#[test]
fn the_ownership_listing_of_the_simple_shape_is_snapshotted() -> Test {
    let (_, _, rendered) = render_shape("simple", &BTreeMap::new())?;
    insta::assert_snapshot!(listing(&rendered));
    Ok(())
}

#[test]
fn a_kind_template_renders_into_its_directory_and_inserts_its_line() -> Test {
    let (layers, answers, rendered) = render_shape("simple", &BTreeMap::new())?;
    let ts = layers.iter().find(|l| l.name() == "ts").ok_or("ts layer")?;
    let output = render_kind(ts, "package", "core", &answers, &BTreeMap::new())?;
    assert_eq!(output.dir, "packages/core");
    let mut files = contents(&rendered);
    for (path, file) in &output.files {
        assert!(!files.contains_key(path), "`{path}` already exists");
        files.insert(path.clone(), file.content.clone());
    }
    for insert in &output.inserts {
        let current = files.get(&insert.file).ok_or("the file to insert into")?;
        let updated = apply_insert(&String::from_utf8(current.clone())?, insert);
        files.insert(insert.file.clone(), updated.into_bytes());
    }
    assert_same_tree(&files, "add-package-core")
}

#[test]
fn rendering_twice_gives_the_same_bytes() -> Test {
    let (_, _, first) = render_shape("polyglot", &BTreeMap::new())?;
    let (_, _, second) = render_shape("polyglot", &BTreeMap::new())?;
    assert_eq!(first, second);
    assert_eq!(contents(&first), contents(&second));
    Ok(())
}

#[test]
fn the_output_does_not_depend_on_the_line_endings_of_the_layer() -> Test {
    let layer = |newline: &str| -> Result<Layer, Box<dyn Error>> {
        let manifest = ["name = \"crlf\"", "version = \"1.0.0\"", "schema = 1", ""].join(newline);
        let template = ["# {{ 1 + 1 }}", "{% if true %}", "yes", "{% endif %}", ""].join(newline);
        let source = MemorySource::new()
            .with("layer.toml", manifest)
            .with("files/out.txt.j2", template);
        Ok(Layer::load(&source)?)
    };
    let answers = Answers::resolve(&[], &BTreeMap::new(), &BTreeMap::new())?;
    let lf = render(&[layer("\n")?], &answers)?;
    let crlf = render(&[layer("\r\n")?], &answers)?;
    assert_eq!(lf, crlf);
    let out = lf.files.get("out.txt").ok_or("out.txt")?;
    assert_eq!(out.content, b"# 2\n\nyes\n\n");
    Ok(())
}
