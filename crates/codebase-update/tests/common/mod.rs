//! Helpers shared by the checks of `codebase-update`: the three versions of the fixture policy
//! under `tests/fixtures/update/policy/`, and a repository "made" the way `codebase new` and
//! `codebase add` make one (the same calls as `crates/codebase/src/scaffold.rs`).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use codebase_template::{
    Answers, AnswersFile, Layer, Lock, LockedLayer, ProjectRecord, read_directory, render_kind,
    render_with, sha256_hex,
};

pub type Test = Result<(), Box<dyn Error>>;

pub fn fixture_dir(version: &str, layer: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/update/policy")
        .join(version)
        .join("layers")
        .join(layer)
}

pub fn layer(version: &str, name: &str) -> Result<Layer, Box<dyn Error>> {
    Ok(Layer::load(&read_directory(&fixture_dir(version, name))?)?)
}

/// `base` and `kit` of a version of the policy.
pub fn layers(version: &str) -> Result<Vec<Layer>, Box<dyn Error>> {
    Ok(vec![layer(version, "base")?, layer(version, "kit")?])
}

pub fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

pub fn source_of(name: &str, tag: &str) -> String {
    format!("git:/policy//layers/{name}@{tag}")
}

/// A repository as it is right after `new` (base and kit of v1.0.0) and one `add tool lint`.
pub struct Repo {
    pub layers: Vec<Layer>,
    pub lock: Lock,
    pub record: AnswersFile,
    /// The working tree: every generated file with the content that was written.
    pub files: BTreeMap<String, Vec<u8>>,
}

pub fn made_from_v1() -> Result<Repo, Box<dyn Error>> {
    let layers = layers("v1.0.0")?;
    let answers = Answers::resolve(&layers, &BTreeMap::new(), &BTreeMap::new())?;
    let sources: Vec<String> = layers
        .iter()
        .map(|l| source_of(l.name(), "v1.0.0"))
        .collect();
    let lists = BTreeMap::from([("extends".to_owned(), sources.clone())]);
    let rendered = render_with(&layers, &answers, &lists)?;
    let locked = layers
        .iter()
        .zip(&sources)
        .map(|(l, source)| LockedLayer {
            name: l.name().to_owned(),
            version: l.version().to_owned(),
            source: source.clone(),
            tag: Some("v1.0.0".to_owned()),
            commit: Some("c1".to_owned()),
            tree: format!("tree-{}", l.name()),
        })
        .collect();
    let lock = Lock::from_render(locked, &rendered);
    let mut record = AnswersFile {
        answers: answers.values().clone(),
        files: rendered
            .files
            .iter()
            .map(|(path, file)| (path.clone(), sha(&file.content)))
            .collect(),
        projects: BTreeMap::new(),
        kept: BTreeMap::new(),
    };
    let mut files: BTreeMap<String, Vec<u8>> = rendered
        .files
        .iter()
        .map(|(path, file)| (path.clone(), file.content.clone()))
        .collect();
    let kit = layers.get(1).ok_or("kit")?;
    let output = render_kind(kit, "tool", "lint", &answers, &BTreeMap::new())?;
    record.projects.insert(
        output.dir.clone(),
        ProjectRecord {
            kind: "tool".to_owned(),
            layer: "kit".to_owned(),
            answers: output.answers.clone(),
            files: output
                .files
                .iter()
                .map(|(path, file)| (path.clone(), sha(&file.content)))
                .collect(),
        },
    );
    for (path, file) in &output.files {
        files.insert(path.clone(), file.content.clone());
    }
    Ok(Repo {
        layers,
        lock,
        record,
        files,
    })
}

pub fn text(files: &BTreeMap<String, Vec<u8>>, path: &str) -> Result<String, Box<dyn Error>> {
    let bytes = files.get(path).ok_or_else(|| format!("no file {path}"))?;
    Ok(String::from_utf8(bytes.clone())?)
}
