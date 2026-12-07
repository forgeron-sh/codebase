//! Milestone J1 of MIS-0056 (DEC-0060 4): two keys are compared component by component from the
//! preimages alone.
//!
//! - the preimage decodes back to its components, for every set of the golden corpus, and bytes
//!   that are no preimage (truncated, extended, a count that lies, not sorted) decode to nothing;
//! - for a change of each kind of component, `first_difference` names that component, and the
//!   path for a file, with the two digests abbreviated to four digits;
//! - when two components differ, the first one in the order of the preimage is the one named;
//! - a `hashed` value is never in the sentence: only the digest of it.

use std::fs;
use std::path::{Path, PathBuf};

use codebase_cache::key::why::first_difference;
use codebase_cache::key::{
    Command, Components, EnvHashed, InputFile, Link, Named, Options, Segment, Sum, decode, preimage,
};
use serde::Deserialize;

type Test = Result<(), Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Golden {
    components: Components,
}

fn corpus() -> Result<Vec<(String, Components)>, Box<dyn std::error::Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cache/key-schema-1");
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path: PathBuf = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let golden: Golden = serde_json::from_str(&fs::read_to_string(&path)?)?;
            out.push((path.display().to_string(), golden.components));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn sum(byte: u8) -> Sum {
    Sum([byte; 32])
}

fn named(name: &str, byte: u8) -> Named {
    Named {
        name: name.to_owned(),
        digest: sum(byte),
    }
}

fn base() -> Components {
    Components {
        platform: "linux-x64-gnu".to_owned(),
        project: "packages/a".to_owned(),
        task: "build".to_owned(),
        matrix: vec![("node".to_owned(), "20".to_owned())],
        command: Command::Run {
            segments: vec![Segment {
                env: Vec::new(),
                argv: vec!["tool".to_owned(), "--go".to_owned()],
            }],
        },
        cwd: "packages/a".to_owned(),
        toolchain: sum(0x10),
        env_hashed: vec![EnvHashed {
            name: "MODE".to_owned(),
            value: Some(sum(0x20)),
        }],
        env_pass_names: vec!["TOKEN".to_owned()],
        env_files: vec![named("ci.env", 0x30), named("local.env", 0x31)],
        inputs: vec![
            InputFile {
                path: "packages/a/src/a.ts".to_owned(),
                executable: false,
                digest: sum(0x40),
            },
            InputFile {
                path: "packages/a/src/b.ts".to_owned(),
                executable: false,
                digest: sum(0x41),
            },
        ],
        input_symlinks: vec![Link {
            path: "packages/a/src/link".to_owned(),
            target: "a.ts".to_owned(),
        }],
        dep_keys: vec![named("packages/a#prep", 0x50)],
        dep_projects: vec![named("packages/b", 0x60)],
        manifests: vec![named("packages/a/package.json", 0x70)],
        lockfiles: vec![named("package-lock.json", 0x80)],
        global: vec![named("codebase.lock", 0x90)],
        outputs_decl: vec!["out/**".to_owned()],
        options: Options {
            network: Some("none".to_owned()),
            protected: Vec::new(),
        },
        engine: None,
    }
}

/// `base()` changed by `change`, compared with `base()`.
fn said(change: impl FnOnce(&mut Components)) -> Option<String> {
    let old = base();
    let mut new = base();
    change(&mut new);
    first_difference(&old, &new)
}

#[test]
fn a_preimage_decodes_to_the_components_it_was_made_from() -> Test {
    let sets = corpus()?;
    assert!(sets.len() >= 20);
    for (name, components) in sets.iter().map(|(n, c)| (n.as_str(), c)) {
        let bytes = preimage(components);
        let decoded = decode(&bytes).ok_or_else(|| format!("{name} does not decode"))?;
        assert_eq!(decoded.normalised(), components.normalised(), "{name}");
        assert_eq!(preimage(&decoded), bytes, "{name}");
    }
    let bytes = preimage(&base());
    assert_eq!(decode(&bytes).map(|c| preimage(&c)), Some(bytes));
    Ok(())
}

#[test]
fn bytes_that_are_no_preimage_decode_to_nothing() {
    let bytes = preimage(&base());
    assert_eq!(decode(&[]), None);
    assert_eq!(decode(b"codebase-task-key"), None);
    for cut in [1, 8, 40, bytes.len() / 2, bytes.len() - 1] {
        assert_eq!(decode(bytes.get(..cut).unwrap_or_default()), None, "{cut}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(decode(&longer), None);
    // A count that claims more items than the bytes hold stops at the end of them.
    let mut lying = bytes.clone();
    if let Some(window) = lying.get_mut(..8) {
        window.copy_from_slice(&u64::MAX.to_le_bytes());
    }
    assert_eq!(decode(&lying), None);
    // Every byte flipped alone gives no panic, and when it still decodes, the same bytes back.
    for at in 0..bytes.len() {
        let mut flipped = bytes.clone();
        if let Some(byte) = flipped.get_mut(at) {
            *byte ^= 0xff;
        }
        if let Some(components) = decode(&flipped) {
            assert_eq!(preimage(&components), flipped, "{at}");
        }
    }
}

#[test]
fn a_set_of_components_equal_to_itself_differs_in_nothing() {
    assert_eq!(said(|_| {}), None);
    // The order of a list the encoding sorts is not a difference.
    assert_eq!(
        said(|c| c.inputs.reverse()),
        None,
        "inputs are a set: the order is not part of them"
    );
}

#[test]
fn an_input_that_changed_is_named_with_its_path_and_the_two_digests() {
    assert_eq!(
        said(|c| c.inputs[1].digest = sum(0x99)).as_deref(),
        Some("input packages/a/src/b.ts changed (4141… → 9999…)")
    );
}

#[test]
fn the_executable_bit_an_added_and_a_removed_input_are_said_as_such() {
    assert_eq!(
        said(|c| c.inputs[0].executable = true).as_deref(),
        Some("input packages/a/src/a.ts executable bit changed (off → on)")
    );
    assert_eq!(
        said(|c| c.inputs.push(InputFile {
            path: "packages/a/src/c.ts".to_owned(),
            executable: false,
            digest: sum(1),
        }))
        .as_deref(),
        Some("input packages/a/src/c.ts was added")
    );
    assert_eq!(
        said(|c| {
            c.inputs.remove(0);
        })
        .as_deref(),
        Some("input packages/a/src/a.ts was removed")
    );
}

#[test]
fn a_symlink_target_a_hashed_variable_and_a_pass_name_are_named() {
    assert_eq!(
        said(|c| c.input_symlinks[0].target = "b.ts".to_owned()).as_deref(),
        Some("symlink packages/a/src/link target changed (a.ts → b.ts)")
    );
    assert_eq!(
        said(|c| c.env_hashed[0].value = Some(sum(0x21))).as_deref(),
        Some("hashed variable MODE changed (2020… → 2121…)")
    );
    assert_eq!(
        said(|c| c.env_hashed[0].value = None).as_deref(),
        Some("hashed variable MODE is now unset")
    );
    let unset = {
        let mut c = base();
        c.env_hashed[0].value = None;
        c
    };
    assert_eq!(
        first_difference(&unset, &base()).as_deref(),
        Some("hashed variable MODE is now set (2020…)")
    );
    assert_eq!(
        said(|c| c.env_hashed.push(EnvHashed {
            name: "OTHER".to_owned(),
            value: None,
        }))
        .as_deref(),
        Some("hashed variable OTHER was added to the contract")
    );
    assert_eq!(
        said(|c| c.env_pass_names.push("EXTRA".to_owned())).as_deref(),
        Some("pass name EXTRA was added")
    );
    assert_eq!(
        said(|c| c.env_pass_names.clear()).as_deref(),
        Some("pass name TOKEN was removed")
    );
}

#[test]
fn an_environment_file_is_named_and_so_is_a_change_of_their_order() {
    assert_eq!(
        said(|c| c.env_files[0].digest = sum(0x32)).as_deref(),
        Some("environment file ci.env changed (3030… → 3232…)")
    );
    assert_eq!(
        said(|c| c.env_files.reverse()).as_deref(),
        Some("the environment files are applied in another order")
    );
    assert_eq!(
        said(|c| c.env_files.push(named("more.env", 1))).as_deref(),
        Some("environment file more.env was added")
    );
}

#[test]
fn the_toolchain_the_platform_the_command_and_a_matrix_value_are_named() {
    assert_eq!(
        said(|c| c.toolchain = sum(0x11)).as_deref(),
        Some("toolchain changed (1010… → 1111…)")
    );
    assert_eq!(
        said(|c| c.platform = "macos-arm64".to_owned()).as_deref(),
        Some("platform changed (linux-x64-gnu → macos-arm64)")
    );
    assert_eq!(
        said(|c| c.matrix[0].1 = "22".to_owned()).as_deref(),
        Some("matrix value node changed (20 → 22)")
    );
    assert_eq!(
        said(|c| c.command = Command::Script {
            shell: "sh".to_owned(),
            text: "x".to_owned(),
        })
        .as_deref(),
        Some("command changed")
    );
    assert_eq!(
        said(|c| c.cwd = "packages/b".to_owned()).as_deref(),
        Some("working directory changed (packages/a → packages/b)")
    );
}

#[test]
fn a_needed_task_a_dependency_project_a_manifest_a_lockfile_and_the_lock_are_named() {
    assert_eq!(
        said(|c| c.dep_keys[0].digest = sum(0x51)).as_deref(),
        Some("needed task packages/a#prep changed its key (5050… → 5151…)")
    );
    assert_eq!(
        said(|c| c.dep_projects[0].digest = sum(0x61)).as_deref(),
        Some("dependency project packages/b changed (6060… → 6161…)")
    );
    assert_eq!(
        said(|c| c.manifests[0].digest = sum(0x71)).as_deref(),
        Some("manifest packages/a/package.json changed (7070… → 7171…)")
    );
    assert_eq!(
        said(|c| c.lockfiles[0].digest = sum(0x81)).as_deref(),
        Some("lockfile package-lock.json changed (8080… → 8181…)")
    );
    assert_eq!(
        said(|c| c.global[0].digest = sum(0x91)).as_deref(),
        Some("global file codebase.lock changed (9090… → 9191…)")
    );
}

#[test]
fn an_output_glob_and_the_network_option_are_named() {
    assert_eq!(
        said(|c| c.outputs_decl.push("types/**".to_owned())).as_deref(),
        Some("output glob types/** was added")
    );
    assert_eq!(
        said(|c| c.options.network = Some("any".to_owned())).as_deref(),
        Some("network changed (none → any)")
    );
    assert_eq!(
        said(|c| c.options.network = None).as_deref(),
        Some("network changed (none → not stated)")
    );
    assert_eq!(
        said(|c| c.options.protected.push("x".to_owned())).as_deref(),
        Some("protected paths changed")
    );
}

#[test]
fn when_two_components_differ_the_first_in_the_order_of_the_preimage_is_named() {
    assert_eq!(
        said(|c| {
            c.options.network = None;
            c.inputs[0].digest = sum(0x98);
            c.env_pass_names.clear();
        })
        .as_deref(),
        Some("pass name TOKEN was removed")
    );
    assert_eq!(
        said(|c| {
            c.options.network = None;
            c.platform = "windows-x64-msvc".to_owned();
        })
        .as_deref(),
        Some("platform changed (linux-x64-gnu → windows-x64-msvc)")
    );
    // Two inputs: the first path in order.
    assert_eq!(
        said(|c| {
            c.inputs[0].digest = sum(0x98);
            c.inputs[1].digest = sum(0x97);
        })
        .as_deref(),
        Some("input packages/a/src/a.ts changed (4040… → 9898…)")
    );
}

#[test]
fn a_hashed_value_is_never_in_the_sentence_only_its_digest() {
    // The value `secret-canary` is not in the components at all (the encoding holds only its
    // SHA-256): what the sentence says is the first four digits of two digests.
    let sentence = said(|c| c.env_hashed[0].value = Some(Sum::of(b"secret-canary")));
    let text = sentence.unwrap_or_default();
    assert!(text.starts_with("hashed variable MODE changed ("), "{text}");
    assert!(!text.contains("secret"), "{text}");
}

#[test]
fn an_engine_that_changed_is_said_in_one_sentence() {
    let engine = |file: u8, settings: u8| {
        Some(codebase_cache::key::EngineKey {
            capability: "format".to_owned(),
            engine: "rustfmt".to_owned(),
            mode: "check".to_owned(),
            file: sum(file),
            settings: sum(settings),
            config: None,
        })
    };
    let mut old = base();
    old.engine = engine(1, 2);
    assert_eq!(first_difference(&old, &old), None);
    let mut moved = base();
    moved.engine = engine(9, 2);
    let said = first_difference(&old, &moved).unwrap_or_default();
    assert!(said.contains("engine file of rustfmt changed"), "{said}");
    moved.engine = engine(1, 9);
    let said = first_difference(&old, &moved).unwrap_or_default();
    assert!(said.contains("settings of format changed"), "{said}");
    let said = first_difference(&base(), &old).unwrap_or_default();
    assert!(said.contains("is now run by the engine rustfmt"), "{said}");
}

#[test]
fn a_rendered_config_that_changed_is_said_in_one_sentence() {
    let engine = |config: Option<u8>| {
        Some(codebase_cache::key::EngineKey {
            capability: "format".to_owned(),
            engine: "rustfmt".to_owned(),
            mode: "check".to_owned(),
            file: sum(1),
            settings: sum(2),
            config: config.map(sum),
        })
    };
    let mut old = base();
    old.engine = engine(Some(5));
    let mut moved = base();
    moved.engine = engine(Some(6));
    let said = first_difference(&old, &moved).unwrap_or_default();
    assert!(said.contains("rendered config of format changed"), "{said}");
    moved.engine = engine(None);
    let said = first_difference(&old, &moved).unwrap_or_default();
    assert!(said.contains("rendered config of format changed"), "{said}");
}
