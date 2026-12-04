//! Milestone J1 of MIS-0054, spike S7 (DEC-0054): the cache record is a REAPI `ActionResult`
//! encoded by `prost`, and the REAPI action digest is a pure function of the task key.
//!
//! 1. The messages round-trip byte for byte: a record with output files, an output directory
//!    as a `Tree` digest, an output symlink, an exit code, the digests of stdout and stderr and
//!    `ExecutedActionMetadata` with durations.
//! 2. One record is encoded by hand from the protobuf wire format (tags, varints, lengths) in
//!    this file and compared with `prost`'s bytes.
//! 3. The action digest of a key is the same every time (pure) and differs between two keys
//!    (sensitive); the golden below is the same on every system.

use codebase_cache::key::Sum;
use codebase_cache::record::{
    ActionResult, Digest, Directory, DirectoryNode, Duration, ExecutedActionMetadata, FileNode,
    OutputDirectory, OutputFile, OutputSymlink, Timestamp, Tree, action_for_key, digest_of,
};
use prost::Message;

type Test = Result<(), Box<dyn std::error::Error>>;

fn digest(text: &str) -> Digest {
    Digest::of(text.as_bytes())
}

/// A record that uses every kind of output and the metadata.
fn record() -> ActionResult {
    let tree = Tree {
        root: Some(Directory {
            files: vec![FileNode {
                name: "index.js".to_owned(),
                digest: Some(digest("console.log(1)\n")),
                is_executable: false,
                node_properties: None,
            }],
            directories: vec![DirectoryNode {
                name: "assets".to_owned(),
                digest: Some(digest("assets")),
            }],
            ..Directory::default()
        }),
        children: vec![Directory {
            files: vec![FileNode {
                name: "logo.svg".to_owned(),
                digest: Some(digest("<svg/>")),
                is_executable: true,
                node_properties: None,
            }],
            ..Directory::default()
        }],
    };
    ActionResult {
        output_files: vec![
            OutputFile {
                path: "dist/main.js".to_owned(),
                digest: Some(digest("main")),
                is_executable: false,
                contents: Vec::new(),
                node_properties: None,
            },
            OutputFile {
                path: "dist/run.sh".to_owned(),
                digest: Some(digest("run")),
                is_executable: true,
                contents: Vec::new(),
                node_properties: None,
            },
        ],
        output_symlinks: vec![OutputSymlink {
            path: "dist/latest".to_owned(),
            target: "main.js".to_owned(),
            node_properties: None,
        }],
        output_directories: vec![OutputDirectory {
            path: "dist/assets".to_owned(),
            tree_digest: Some(digest_of(&tree)),
            is_topologically_sorted: false,
            root_directory_digest: None,
        }],
        exit_code: 0,
        stdout_raw: Vec::new(),
        stdout_digest: Some(digest("out\n")),
        stderr_raw: Vec::new(),
        stderr_digest: Some(digest("")),
        execution_metadata: Some(ExecutedActionMetadata {
            worker: "codebase".to_owned(),
            execution_start_timestamp: Some(Timestamp {
                seconds: 1_800_000_000,
                nanos: 500,
            }),
            execution_completed_timestamp: Some(Timestamp {
                seconds: 1_800_000_003,
                nanos: 250_000_000,
            }),
            virtual_execution_duration: Some(Duration {
                seconds: 3,
                nanos: 249_999_500,
            }),
            ..ExecutedActionMetadata::default()
        }),
    }
}

#[test]
fn the_record_round_trips_byte_for_byte() -> Test {
    let first = record();
    let bytes = first.encode_to_vec();
    let decoded = ActionResult::decode(bytes.as_slice())?;
    assert_eq!(decoded, first);
    assert_eq!(decoded.encode_to_vec(), bytes);
    // A negative exit code and a record with raw output are records too.
    let other = ActionResult {
        exit_code: -9,
        stdout_raw: b"raw".to_vec(),
        ..ActionResult::default()
    };
    let bytes = other.encode_to_vec();
    assert_eq!(
        ActionResult::decode(bytes.as_slice())?.encode_to_vec(),
        bytes
    );
    // A Tree round-trips as well: its digest is what the record holds.
    let tree = Tree {
        root: Some(Directory::default()),
        children: vec![Directory::default()],
    };
    let bytes = tree.encode_to_vec();
    assert_eq!(Tree::decode(bytes.as_slice())?.encode_to_vec(), bytes);
    Ok(())
}

/// The wire format of a varint.
fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = u8::try_from(value & 0x7f).unwrap_or_default();
        value >>= 7;
        if value == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

/// A length-delimited field: `(tag << 3 | 2)`, the length, the bytes.
fn field(tag: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = varint(tag << 3 | 2);
    out.extend(varint(payload.len() as u64));
    out.extend(payload);
    out
}

/// A varint field: `(tag << 3 | 0)`, the value.
fn number(tag: u64, value: u64) -> Vec<u8> {
    let mut out = varint(tag << 3);
    out.extend(varint(value));
    out
}

#[test]
fn a_record_encoded_by_hand_from_the_wire_format_equals_prosts() -> Test {
    // Digest { hash = "ab", size_bytes = 300 }: fields 1 (string) and 2 (varint 300 = 0xac 0x02).
    let mut digest_bytes = field(1, b"ab");
    digest_bytes.extend(number(2, 300));
    assert_eq!(digest_bytes, [0x0a, 0x02, b'a', b'b', 0x10, 0xac, 0x02]);
    // OutputFile { path = "a/b", digest, is_executable = true }: fields 1, 2 and 4.
    let mut file = field(1, b"a/b");
    file.extend(field(2, &digest_bytes));
    file.extend(number(4, 1));
    // OutputSymlink { path = "l", target = "a/b" }: fields 1 and 2.
    let mut link = field(1, b"l");
    link.extend(field(2, b"a/b"));
    // ExecutedActionMetadata { worker = "w", virtual_execution_duration = { seconds = 2,
    // nanos = 5 } }: fields 1 and 12.
    let mut duration = number(1, 2);
    duration.extend(number(2, 5));
    let mut metadata = field(1, b"w");
    metadata.extend(field(12, &duration));
    // ActionResult: output_files (2), output_directories (3), exit_code (4), stdout_digest
    // (6), execution_metadata (9), output_symlinks (12), written in the order of the tags as
    // prost writes them.
    let mut directory = field(1, b"d");
    directory.extend(field(3, &digest_bytes));
    let mut hand = field(2, &file);
    hand.extend(field(3, &directory));
    hand.extend(number(4, 3));
    hand.extend(field(6, &digest_bytes));
    hand.extend(field(9, &metadata));
    hand.extend(field(12, &link));

    let message = ActionResult {
        output_files: vec![OutputFile {
            path: "a/b".to_owned(),
            digest: Some(Digest {
                hash: "ab".to_owned(),
                size_bytes: 300,
            }),
            is_executable: true,
            ..OutputFile::default()
        }],
        output_symlinks: vec![OutputSymlink {
            path: "l".to_owned(),
            target: "a/b".to_owned(),
            node_properties: None,
        }],
        output_directories: vec![OutputDirectory {
            path: "d".to_owned(),
            tree_digest: Some(Digest {
                hash: "ab".to_owned(),
                size_bytes: 300,
            }),
            ..OutputDirectory::default()
        }],
        exit_code: 3,
        stdout_digest: Some(Digest {
            hash: "ab".to_owned(),
            size_bytes: 300,
        }),
        execution_metadata: Some(ExecutedActionMetadata {
            worker: "w".to_owned(),
            virtual_execution_duration: Some(Duration {
                seconds: 2,
                nanos: 5,
            }),
            ..ExecutedActionMetadata::default()
        }),
        ..ActionResult::default()
    };
    assert_eq!(message.encode_to_vec(), hand);
    // And the other way: the hand-made bytes decode into the message.
    assert_eq!(ActionResult::decode(hand.as_slice())?, message);
    Ok(())
}

fn key(seed: u8) -> Sum {
    Sum([seed; 32])
}

#[test]
fn the_action_digest_is_a_pure_function_of_the_key() {
    let one = action_for_key(&key(7));
    let again = action_for_key(&key(7));
    assert_eq!(one, again);
    assert_eq!(one.action_digest, again.action_digest);
    // The input root holds `.codebase/key`, the key in hex.
    assert_eq!(one.key_blob, key(7).hex().into_bytes());
    assert_eq!(one.input_root.directories.len(), 1);
    assert_eq!(
        one.input_root.directories.first().map(|d| d.name.as_str()),
        Some(".codebase")
    );
    assert_eq!(
        one.key_directory.files.first().map(|f| f.name.as_str()),
        Some("key")
    );
    // The digests the action names are those of the messages.
    assert_eq!(one.action.command_digest, Some(digest_of(&one.command)));
    assert_eq!(
        one.action.input_root_digest,
        Some(digest_of(&one.input_root))
    );
    assert_eq!(one.action_digest, digest_of(&one.action));
}

#[test]
fn two_keys_give_two_action_digests() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..=255_u8 {
        let parts = action_for_key(&key(seed));
        assert!(
            seen.insert(parts.action_digest.hash.clone()),
            "the keys of seed {seed} and another gave one action digest"
        );
    }
    // One bit of the key is enough.
    let mut flipped = key(1);
    flipped.0[31] ^= 1;
    assert_ne!(
        action_for_key(&key(1)).action_digest,
        action_for_key(&flipped).action_digest
    );
}

/// The action digest of the key `00..00` is frozen: a message, a field number or the way the
/// action is built changing would change it, and that is a new `key_schema` (DEC-0054 3).
/// The text is the same on every system, the encoding has no platform in it. The value was
/// computed apart from the crate (a script that encodes the messages by hand and hashes them).
#[test]
fn the_action_digest_of_a_known_key_is_frozen() {
    let parts = action_for_key(&Sum([0; 32]));
    assert_eq!(
        parts.action_digest.hash,
        "d96e8cc337ad4b1bbf67653ce26f5a9cd811f2e207bb2d9cda142e0198064c56",
        "the REAPI action of a key changed: this needs `key_schema = 2` and a new decision"
    );
}
