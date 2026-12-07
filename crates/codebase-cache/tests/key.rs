//! Milestone J2 of MIS-0054: the encoding of the task key is injective and frozen.
//!
//! - The golden corpus of `tests/fixtures/cache/key-schema-1/` (at least 20 sets of components,
//!   each with its preimage in hex and its key, written by an encoder in Python, apart from the
//!   Rust one) is equal byte for byte. A change of the encoder's output fails this test: it needs
//!   `key_schema = 2` and a new decision (C13).
//! - A property test over thousands of pairs of component sets from fixed seeds: two sets give
//!   the same preimage exactly when they are the same set (C12), among them the `a`,`bc` and
//!   `ab`,`c` shapes, empty and absent values, unset and empty variables, reordered lists.
//! - The encoder broken in five ways makes the golden test fail.

use std::fs;
use std::path::{Path, PathBuf};

use codebase_cache::key::{
    Command, Components, EngineKey, EnvHashed, InputFile, Link, Mutation, Named, Options, Segment,
    Sum, preimage, preimage_with,
};
use serde::Deserialize;

type Test = Result<(), Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Golden {
    components: Components,
    preimage: String,
    key: String,
}

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cache/key-schema-1")
}

fn corpus() -> Result<Vec<(String, Golden)>, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(corpus_dir())? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let golden: Golden = serde_json::from_str(&fs::read_to_string(&path)?)?;
            out.push((name, golden));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The names of the golden sets whose preimage or key differs, with the encoder broken as
/// `mutation` says.
fn mismatches(mutation: Option<Mutation>) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    for (name, golden) in corpus()? {
        let bytes = preimage_with(&golden.components, mutation);
        let key = Sum::of(&bytes).hex();
        if hex(&bytes) != golden.preimage || key != golden.key {
            out.push(name);
        }
    }
    Ok(out)
}

#[test]
fn the_golden_corpus_has_at_least_twenty_sets() -> Test {
    assert!(corpus()?.len() >= 20, "{} sets", corpus()?.len());
    Ok(())
}

#[test]
fn the_encoder_output_equals_the_golden_corpus_byte_for_byte() -> Test {
    let failed = mismatches(None)?;
    assert!(
        failed.is_empty(),
        "the encoder's output changed for {failed:?}: a change of the key encoding needs \
         `key_schema = 2` and a new decision, never an edit of these files (design/06 C13)"
    );
    // The public functions are the unmutated encoder.
    for (name, golden) in corpus()? {
        assert_eq!(
            hex(&preimage(&golden.components)),
            golden.preimage,
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn an_encoder_broken_in_any_of_five_ways_fails_the_golden_corpus() -> Test {
    for (name, mutation) in [
        ("a length prefix dropped", Mutation::DropLengthPrefix),
        ("a list unsorted", Mutation::DontSort),
        ("a presence byte dropped", Mutation::DropPresenceByte),
        ("a component skipped", Mutation::SkipComponent),
        ("the schema number changed", Mutation::ChangeSchema),
    ] {
        let failed = mismatches(Some(mutation))?;
        assert!(!failed.is_empty(), "{name}: the golden corpus still passes");
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The property test.
// ---------------------------------------------------------------------------------------------

/// xorshift64*: a fixed-seed generator, the same on every system.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n.max(1) as u64)).unwrap_or(0)
    }

    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
}

/// A small alphabet, so that the shapes of C12 and exact collisions are frequent.
const WORDS: [&str; 9] = ["", "a", "b", "c", "ab", "bc", "abc", "a/b", "\0"];

fn word(rng: &mut Rng) -> String {
    WORDS
        .get(rng.below(WORDS.len()))
        .copied()
        .unwrap_or("")
        .to_owned()
}

fn sum(rng: &mut Rng) -> Sum {
    Sum([u8::try_from(rng.below(3)).unwrap_or(0); 32])
}

fn many<T>(rng: &mut Rng, mut make: impl FnMut(&mut Rng) -> T) -> Vec<T> {
    let count = rng.below(4);
    (0..count).map(|_| make(rng)).collect()
}

fn named(rng: &mut Rng) -> Named {
    Named {
        name: word(rng),
        digest: sum(rng),
    }
}

fn segment(rng: &mut Rng) -> Segment {
    Segment {
        env: many(rng, |r| (word(r), word(r))),
        argv: many(rng, word),
    }
}

fn command(rng: &mut Rng) -> Command {
    if rng.chance(3) {
        Command::Script {
            shell: word(rng),
            text: word(rng),
        }
    } else {
        Command::Run {
            segments: many(rng, segment),
        }
    }
}

fn random(rng: &mut Rng) -> Components {
    Components {
        platform: word(rng),
        project: word(rng),
        task: word(rng),
        matrix: many(rng, |r| (word(r), word(r))),
        command: command(rng),
        cwd: word(rng),
        toolchain: sum(rng),
        env_hashed: many(rng, |r| EnvHashed {
            name: word(r),
            value: if r.chance(2) { None } else { Some(sum(r)) },
        }),
        env_pass_names: many(rng, word),
        env_files: many(rng, named),
        inputs: many(rng, |r| InputFile {
            path: word(r),
            executable: r.chance(2),
            digest: sum(r),
        }),
        input_symlinks: many(rng, |r| Link {
            path: word(r),
            target: word(r),
        }),
        dep_keys: many(rng, named),
        dep_projects: many(rng, named),
        manifests: many(rng, named),
        lockfiles: many(rng, named),
        global: many(rng, named),
        outputs_decl: many(rng, word),
        options: Options {
            network: if rng.chance(2) { None } else { Some(word(rng)) },
            protected: many(rng, word),
        },
        engine: None,
    }
}

fn shuffle<T>(rng: &mut Rng, items: &mut [T]) {
    for i in (1..items.len()).rev() {
        items.swap(i, rng.below(i + 1));
    }
}

/// The same set written in another order: every list but `env_files` (whose order is the order
/// of application) is shuffled.
fn reordered(rng: &mut Rng, c: &Components) -> Components {
    let mut c = c.clone();
    shuffle(rng, &mut c.matrix);
    shuffle(rng, &mut c.env_hashed);
    shuffle(rng, &mut c.env_pass_names);
    shuffle(rng, &mut c.inputs);
    shuffle(rng, &mut c.input_symlinks);
    shuffle(rng, &mut c.dep_keys);
    shuffle(rng, &mut c.dep_projects);
    shuffle(rng, &mut c.manifests);
    shuffle(rng, &mut c.lockfiles);
    shuffle(rng, &mut c.global);
    shuffle(rng, &mut c.outputs_decl);
    shuffle(rng, &mut c.options.protected);
    c
}

/// Moves the boundary between two neighbouring strings of a list: `a`,`bc` becomes `ab`,`c`.
fn shift(list: &mut [String]) -> bool {
    for i in 0..list.len().saturating_sub(1) {
        let second = list.get(i + 1).cloned().unwrap_or_default();
        let mut chars = second.chars();
        if let Some(first) = chars.next() {
            let rest: String = chars.collect();
            if let Some(slot) = list.get_mut(i) {
                slot.push(first);
            }
            if let Some(slot) = list.get_mut(i + 1) {
                *slot = rest;
            }
            return true;
        }
    }
    false
}

/// A set one step from `c`: another value in one place.
fn neighbour(rng: &mut Rng, c: &Components) -> Components {
    let mut other = c.clone();
    let fresh = random(rng);
    match rng.below(24) {
        0 => other.platform = fresh.platform,
        1 => other.project = fresh.project,
        2 => other.task = fresh.task,
        3 => other.matrix = fresh.matrix,
        4 => other.command = fresh.command,
        5 => other.cwd = fresh.cwd,
        6 => other.toolchain = fresh.toolchain,
        7 => other.env_hashed = fresh.env_hashed,
        8 => other.env_pass_names = fresh.env_pass_names,
        9 => other.env_files = fresh.env_files,
        10 => other.inputs = fresh.inputs,
        11 => other.input_symlinks = fresh.input_symlinks,
        12 => other.dep_keys = fresh.dep_keys,
        13 => other.dep_projects = fresh.dep_projects,
        14 => other.manifests = fresh.manifests,
        15 => other.lockfiles = fresh.lockfiles,
        16 => other.global = fresh.global,
        17 => other.outputs_decl = fresh.outputs_decl,
        18 => other.options = fresh.options,
        19 => {
            // The boundary of two words moves.
            if let Command::Run { segments } = &mut other.command
                && let Some(first) = segments.first_mut()
            {
                shift(&mut first.argv);
            }
        }
        20 => {
            shift(&mut other.env_pass_names);
            shift(&mut other.outputs_decl);
        }
        21 => {
            // An entry of one list moves to another list of the same shape.
            if let Some(moved) = other.manifests.pop() {
                other.lockfiles.push(moved);
            } else if let Some(moved) = other.global.pop() {
                other.dep_projects.push(moved);
            }
        }
        22 => {
            // Unset against empty, absent against empty.
            if let Some(var) = other.env_hashed.first_mut() {
                var.value = match var.value {
                    None => Some(Sum::of(b"")),
                    Some(_) => None,
                };
            }
            other.options.network = match other.options.network {
                None => Some(String::new()),
                Some(_) => None,
            };
        }
        _ => {
            // The same entries, in the field next to it.
            std::mem::swap(&mut other.dep_keys, &mut other.dep_projects);
        }
    }
    other
}

#[test]
fn two_component_sets_give_one_preimage_exactly_when_they_are_one_set() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut same, mut distinct) = (0_u32, 0_u32);
    for round in 0..9_000_u32 {
        let a = random(&mut rng);
        let b = match round % 5 {
            0 => a.clone(),
            1 => reordered(&mut rng, &a),
            2 | 3 => neighbour(&mut rng, &a),
            _ => random(&mut rng),
        };
        let same_set = a.normalised() == b.normalised();
        let (pa, pb) = (preimage(&a), preimage(&b));
        assert_eq!(
            pa == pb,
            same_set,
            "round {round}: the preimages are {} but the sets are {}\n{a:?}\n{b:?}",
            if pa == pb { "equal" } else { "different" },
            if same_set { "the same" } else { "different" },
        );
        if same_set {
            same += 1;
        } else {
            distinct += 1;
        }
    }
    // The generator really makes both kinds of pairs.
    assert!(same >= 1_000, "{same} equal pairs");
    assert!(distinct >= 5_000, "{distinct} distinct pairs");
}

#[test]
fn the_shapes_of_c12_give_distinct_preimages() {
    let base = random(&mut Rng(7));
    let lists = |make: &dyn Fn(&mut Components, Vec<String>)| {
        let mut first = base.clone();
        make(&mut first, vec!["a".to_owned(), "bc".to_owned()]);
        let mut second = base.clone();
        make(&mut second, vec!["ab".to_owned(), "c".to_owned()]);
        assert_ne!(preimage(&first), preimage(&second));
    };
    lists(&|c, words| c.env_pass_names = words);
    lists(&|c, words| c.outputs_decl = words);
    lists(&|c, words| c.options.protected = words);
    lists(&|c, words| {
        c.command = Command::Run {
            segments: vec![Segment {
                env: Vec::new(),
                argv: words,
            }],
        }
    });
    lists(&|c, words| {
        c.matrix = vec![(words.join("|"), String::new())];
        c.project = words.first().cloned().unwrap_or_default();
        c.task = words.get(1).cloned().unwrap_or_default();
    });
    // The words of one process against two processes.
    let mut one = base.clone();
    one.command = Command::Run {
        segments: vec![Segment {
            env: Vec::new(),
            argv: vec!["a".to_owned(), "b".to_owned()],
        }],
    };
    let mut two = base.clone();
    two.command = Command::Run {
        segments: vec![
            Segment {
                env: Vec::new(),
                argv: vec!["a".to_owned()],
            },
            Segment {
                env: Vec::new(),
                argv: vec!["b".to_owned()],
            },
        ],
    };
    assert_ne!(preimage(&one), preimage(&two));
    // A `NAME=value` word against an argument.
    let mut word = base.clone();
    word.command = Command::Run {
        segments: vec![Segment {
            env: vec![("A".to_owned(), "1".to_owned())],
            argv: vec!["x".to_owned()],
        }],
    };
    let mut arg = base.clone();
    arg.command = Command::Run {
        segments: vec![Segment {
            env: Vec::new(),
            argv: vec!["A=1".to_owned(), "x".to_owned()],
        }],
    };
    assert_ne!(preimage(&word), preimage(&arg));
}

#[test]
fn empty_absent_unset_and_reordered_are_told_apart_or_equal_as_they_should() {
    let base = random(&mut Rng(11));
    // Unset is not empty.
    let var = |value| {
        let mut c = base.clone();
        c.env_hashed = vec![EnvHashed {
            name: "X".to_owned(),
            value,
        }];
        c
    };
    assert_ne!(preimage(&var(None)), preimage(&var(Some(Sum::of(b"")))));
    // No network setting is not the empty one.
    let network = |value: Option<&str>| {
        let mut c = base.clone();
        c.options.network = value.map(str::to_owned);
        c
    };
    assert_ne!(preimage(&network(None)), preimage(&network(Some(""))));
    // A list order that does not matter does not change the key ...
    let mut forward = base.clone();
    forward.inputs = vec![
        InputFile {
            path: "a".to_owned(),
            executable: false,
            digest: Sum([1; 32]),
        },
        InputFile {
            path: "b".to_owned(),
            executable: true,
            digest: Sum([2; 32]),
        },
    ];
    let mut backward = forward.clone();
    backward.inputs.reverse();
    assert_eq!(preimage(&forward), preimage(&backward));
    // ... and the order the environment files are applied in does: the last one wins.
    let mut files = base.clone();
    files.env_files = vec![
        Named {
            name: "a.env".to_owned(),
            digest: Sum([1; 32]),
        },
        Named {
            name: "b.env".to_owned(),
            digest: Sum([2; 32]),
        },
    ];
    let mut swapped = files.clone();
    swapped.env_files.reverse();
    assert_ne!(preimage(&files), preimage(&swapped));
}

// ---- MIS-0098: the component `engine` ---------------------------------------------------------

fn engine_key(file: u8, settings: u8) -> EngineKey {
    EngineKey {
        capability: "format".to_owned(),
        engine: "rustfmt".to_owned(),
        mode: "check".to_owned(),
        file: Sum([file; 32]),
        settings: Sum([settings; 32]),
        config: None,
    }
}

#[test]
fn a_task_with_no_engine_has_the_preimage_it_had_and_one_with_an_engine_adds_to_it() {
    let mut rng = Rng(42);
    for _ in 0..200 {
        let plain = random(&mut rng);
        let mut with = plain.clone();
        with.engine = Some(engine_key(1, 2));
        let (p, w) = (preimage(&plain), preimage(&with));
        assert!(
            w.starts_with(&p),
            "the engine is written after every other component"
        );
        assert!(w.len() > p.len());
        assert_eq!(codebase_cache::key::decode(&p), Some(plain.normalised()));
        assert_eq!(codebase_cache::key::decode(&w), Some(with.normalised()));
        let parts = codebase_cache::key::parts(&plain);
        assert!(parts.iter().all(|part| part.name != "engine"));
        let parts = codebase_cache::key::parts(&with);
        assert_eq!(parts.last().map(|part| part.name), Some("engine"));
    }
}

#[test]
fn every_field_of_the_engine_changes_the_preimage() {
    let mut base = random(&mut Rng(9));
    base.engine = Some(engine_key(1, 2));
    let mut seen = vec![preimage(&base)];
    let mut change = |edit: &dyn Fn(&mut EngineKey)| {
        let mut other = base.clone();
        if let Some(engine) = other.engine.as_mut() {
            edit(engine);
        }
        let bytes = preimage(&other);
        assert!(!seen.contains(&bytes));
        seen.push(bytes);
    };
    change(&|e| e.capability = "lint".to_owned());
    change(&|e| e.engine = "clippy".to_owned());
    change(&|e| e.mode = "fix".to_owned());
    change(&|e| e.file = Sum([9; 32]));
    change(&|e| e.settings = Sum([9; 32]));
}

// ---- MIS-0100: the digest of the rendered config ----------------------------------------------

#[test]
fn the_rendered_config_digest_is_written_only_when_there_is_one() {
    let mut rng = Rng(77);
    for _ in 0..100 {
        let mut plain = random(&mut rng);
        plain.engine = Some(engine_key(1, 2));
        let mut with = plain.clone();
        if let Some(engine) = with.engine.as_mut() {
            engine.config = Some(Sum([3; 32]));
        }
        let (p, w) = (preimage(&plain), preimage(&with));
        assert!(
            w.starts_with(&p),
            "the digest is written after the settings"
        );
        assert_eq!(w.len(), p.len() + 8 + 32, "a length, then the digest");
        assert_eq!(codebase_cache::key::decode(&p), Some(plain.normalised()));
        assert_eq!(codebase_cache::key::decode(&w), Some(with.normalised()));
        let mut other = with.clone();
        if let Some(engine) = other.engine.as_mut() {
            engine.config = Some(Sum([4; 32]));
        }
        assert_ne!(preimage(&other), w);
    }
}
