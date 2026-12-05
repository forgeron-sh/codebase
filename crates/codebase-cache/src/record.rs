//! The cache record as REAPI v2 messages (DEC-0054, spike S7): an `ActionResult` encoded by
//! `prost`, and the `Action` whose digest is a pure function of the task key.
//!
//! The messages are written as Rust structs with `prost` derives, no `protoc` and no build
//! script. Field numbers are copied from `build/bazel/remote/execution/v2/remote_execution.proto`
//! of `https://github.com/bazelbuild/remote-apis` at the commit [`PROTO_COMMIT`] (the
//! well-known types `Timestamp`, `Duration`, `Any` and `UInt32Value` of `google/protobuf` have
//! the field numbers protobuf itself fixes). Only the messages the record and the action
//! digest need are here, and only the fields our messages set: a field of the proto that is
//! left out is wire-compatible (a reader skips what it does not know).
//!
//! `key_schema = 1` fixes this encoding together with the key's (DEC-0054 3, DEC-0060 3):
//! changing a message, or the way [`action_for_key`] builds the action, is a new schema.

use prost::Message;

use crate::key::Sum;

/// The commit of `remote-apis` the field numbers below are copied from.
pub const PROTO_COMMIT: &str = "e0c0554bfc8a37abf336c3e78070684367738e1d";

/// `build.bazel.remote.execution.v2.Digest`: the SHA-256 of a blob in lower-case hex, and its
/// size in bytes.
#[derive(Clone, PartialEq, Message)]
pub struct Digest {
    #[prost(string, tag = "1")]
    pub hash: String,
    #[prost(int64, tag = "2")]
    pub size_bytes: i64,
}

impl Digest {
    /// The digest of `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            hash: Sum::of(bytes).hex(),
            size_bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        }
    }
}

/// `google.protobuf.Timestamp`.
#[derive(Clone, PartialEq, Message)]
pub struct Timestamp {
    #[prost(int64, tag = "1")]
    pub seconds: i64,
    #[prost(int32, tag = "2")]
    pub nanos: i32,
}

/// `google.protobuf.Duration`.
#[derive(Clone, PartialEq, Message)]
pub struct Duration {
    #[prost(int64, tag = "1")]
    pub seconds: i64,
    #[prost(int32, tag = "2")]
    pub nanos: i32,
}

/// `google.protobuf.Any`.
#[derive(Clone, PartialEq, Message)]
pub struct Any {
    #[prost(string, tag = "1")]
    pub type_url: String,
    #[prost(bytes = "vec", tag = "2")]
    pub value: Vec<u8>,
}

/// `google.protobuf.UInt32Value`.
#[derive(Clone, PartialEq, Message)]
pub struct UInt32Value {
    #[prost(uint32, tag = "1")]
    pub value: u32,
}

/// `NodeProperty`.
#[derive(Clone, PartialEq, Message)]
pub struct NodeProperty {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

/// `NodeProperties`.
#[derive(Clone, PartialEq, Message)]
pub struct NodeProperties {
    #[prost(message, repeated, tag = "1")]
    pub properties: Vec<NodeProperty>,
    #[prost(message, optional, tag = "2")]
    pub mtime: Option<Timestamp>,
    #[prost(message, optional, tag = "3")]
    pub unix_mode: Option<UInt32Value>,
}

/// `OutputFile`: a file a task made. Fields 3 and 6 are reserved in the proto.
#[derive(Clone, PartialEq, Message)]
pub struct OutputFile {
    #[prost(string, tag = "1")]
    pub path: String,
    #[prost(message, optional, tag = "2")]
    pub digest: Option<Digest>,
    #[prost(bool, tag = "4")]
    pub is_executable: bool,
    #[prost(bytes = "vec", tag = "5")]
    pub contents: Vec<u8>,
    #[prost(message, optional, tag = "7")]
    pub node_properties: Option<NodeProperties>,
}

/// `OutputSymlink`: a symbolic link a task made, as its target string.
#[derive(Clone, PartialEq, Message)]
pub struct OutputSymlink {
    #[prost(string, tag = "1")]
    pub path: String,
    #[prost(string, tag = "2")]
    pub target: String,
    #[prost(message, optional, tag = "4")]
    pub node_properties: Option<NodeProperties>,
}

/// `OutputDirectory`: a directory a task made, as the digest of its `Tree`.
#[derive(Clone, PartialEq, Message)]
pub struct OutputDirectory {
    #[prost(string, tag = "1")]
    pub path: String,
    #[prost(message, optional, tag = "3")]
    pub tree_digest: Option<Digest>,
    #[prost(bool, tag = "4")]
    pub is_topologically_sorted: bool,
    #[prost(message, optional, tag = "5")]
    pub root_directory_digest: Option<Digest>,
}

/// `FileNode`.
#[derive(Clone, PartialEq, Message)]
pub struct FileNode {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(message, optional, tag = "2")]
    pub digest: Option<Digest>,
    #[prost(bool, tag = "4")]
    pub is_executable: bool,
    #[prost(message, optional, tag = "6")]
    pub node_properties: Option<NodeProperties>,
}

/// `DirectoryNode`.
#[derive(Clone, PartialEq, Message)]
pub struct DirectoryNode {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(message, optional, tag = "2")]
    pub digest: Option<Digest>,
}

/// `SymlinkNode`.
#[derive(Clone, PartialEq, Message)]
pub struct SymlinkNode {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub target: String,
    #[prost(message, optional, tag = "4")]
    pub node_properties: Option<NodeProperties>,
}

/// `Directory`: the files, directories and links of one level of a tree.
#[derive(Clone, PartialEq, Message)]
pub struct Directory {
    #[prost(message, repeated, tag = "1")]
    pub files: Vec<FileNode>,
    #[prost(message, repeated, tag = "2")]
    pub directories: Vec<DirectoryNode>,
    #[prost(message, repeated, tag = "3")]
    pub symlinks: Vec<SymlinkNode>,
    #[prost(message, optional, tag = "5")]
    pub node_properties: Option<NodeProperties>,
}

/// `Tree`: what an `OutputDirectory` digest names.
#[derive(Clone, PartialEq, Message)]
pub struct Tree {
    #[prost(message, optional, tag = "1")]
    pub root: Option<Directory>,
    #[prost(message, repeated, tag = "2")]
    pub children: Vec<Directory>,
}

/// `ExecutedActionMetadata`: when and for how long a task ran. The sharding of later
/// initiatives reads its durations.
#[derive(Clone, PartialEq, Message)]
pub struct ExecutedActionMetadata {
    #[prost(string, tag = "1")]
    pub worker: String,
    #[prost(message, optional, tag = "2")]
    pub queued_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "3")]
    pub worker_start_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "4")]
    pub worker_completed_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "5")]
    pub input_fetch_start_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "6")]
    pub input_fetch_completed_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "7")]
    pub execution_start_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "8")]
    pub execution_completed_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "12")]
    pub virtual_execution_duration: Option<Duration>,
    #[prost(message, optional, tag = "9")]
    pub output_upload_start_timestamp: Option<Timestamp>,
    #[prost(message, optional, tag = "10")]
    pub output_upload_completed_timestamp: Option<Timestamp>,
    #[prost(message, repeated, tag = "11")]
    pub auxiliary_metadata: Vec<Any>,
}

/// `ActionResult`: the record of a task (DEC-0054 2). Field 1 is reserved in the proto, and
/// the deprecated `output_file_symlinks` (10) and `output_directory_symlinks` (11) are not
/// written.
#[derive(Clone, PartialEq, Message)]
pub struct ActionResult {
    #[prost(message, repeated, tag = "2")]
    pub output_files: Vec<OutputFile>,
    #[prost(message, repeated, tag = "12")]
    pub output_symlinks: Vec<OutputSymlink>,
    #[prost(message, repeated, tag = "3")]
    pub output_directories: Vec<OutputDirectory>,
    #[prost(int32, tag = "4")]
    pub exit_code: i32,
    #[prost(bytes = "vec", tag = "5")]
    pub stdout_raw: Vec<u8>,
    #[prost(message, optional, tag = "6")]
    pub stdout_digest: Option<Digest>,
    #[prost(bytes = "vec", tag = "7")]
    pub stderr_raw: Vec<u8>,
    #[prost(message, optional, tag = "8")]
    pub stderr_digest: Option<Digest>,
    #[prost(message, optional, tag = "9")]
    pub execution_metadata: Option<ExecutedActionMetadata>,
}

/// `Platform.Property`.
#[derive(Clone, PartialEq, Message)]
pub struct PlatformProperty {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

/// `Platform`.
#[derive(Clone, PartialEq, Message)]
pub struct Platform {
    #[prost(message, repeated, tag = "1")]
    pub properties: Vec<PlatformProperty>,
}

/// `Command.EnvironmentVariable`.
#[derive(Clone, PartialEq, Message)]
pub struct EnvironmentVariable {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

/// `Command`: the fixed command of every action. The task is in the key blob of the input
/// root, not in the command.
#[derive(Clone, PartialEq, Message)]
pub struct Command {
    #[prost(string, repeated, tag = "1")]
    pub arguments: Vec<String>,
    #[prost(message, repeated, tag = "2")]
    pub environment_variables: Vec<EnvironmentVariable>,
    #[prost(string, repeated, tag = "7")]
    pub output_paths: Vec<String>,
    #[prost(string, tag = "6")]
    pub working_directory: String,
    #[prost(string, repeated, tag = "8")]
    pub output_node_properties: Vec<String>,
    #[prost(int32, tag = "9")]
    pub output_directory_format: i32,
}

/// `Action`: what a REAPI server would be asked to run.
#[derive(Clone, PartialEq, Message)]
pub struct Action {
    #[prost(message, optional, tag = "1")]
    pub command_digest: Option<Digest>,
    #[prost(message, optional, tag = "2")]
    pub input_root_digest: Option<Digest>,
    #[prost(message, optional, tag = "6")]
    pub timeout: Option<Duration>,
    #[prost(bool, tag = "7")]
    pub do_not_cache: bool,
    #[prost(bytes = "vec", tag = "9")]
    pub salt: Vec<u8>,
    #[prost(message, optional, tag = "10")]
    pub platform: Option<Platform>,
}

/// The directory of the input root that holds the key: `.codebase`.
pub const KEY_DIRECTORY: &str = ".codebase";
/// The file of that directory that holds the key: `.codebase/key`.
pub const KEY_FILE: &str = "key";
/// The only argument of the fixed command.
pub const COMMAND_ARGUMENT: &str = "codebase";

/// Everything the action of a key is made of, each message with its digest, so that a store
/// can keep the blobs a REAPI server would ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionParts {
    /// The blob `.codebase/key`: the key in lower-case hex, no newline.
    pub key_blob: Vec<u8>,
    /// The directory `.codebase`, holding the file `key`.
    pub key_directory: Directory,
    /// The input root, holding the directory `.codebase`.
    pub input_root: Directory,
    /// The fixed command.
    pub command: Command,
    /// The action.
    pub action: Action,
    /// The digest of the action: what a remote cache is asked for.
    pub action_digest: Digest,
}

impl ActionParts {
    /// Every blob of the action with its bytes: what a remote CAS holds for the action digest
    /// (the key file, the two directories, the command, the action itself).
    #[must_use]
    pub fn blobs(&self) -> Vec<(Digest, Vec<u8>)> {
        vec![
            (Digest::of(&self.key_blob), self.key_blob.clone()),
            (
                digest_of(&self.key_directory),
                self.key_directory.encode_to_vec(),
            ),
            (digest_of(&self.input_root), self.input_root.encode_to_vec()),
            (digest_of(&self.command), self.command.encode_to_vec()),
            (self.action_digest.clone(), self.action.encode_to_vec()),
        ]
    }
}

/// The digest of a message: the SHA-256 of its encoding.
#[must_use]
pub fn digest_of<M: Message>(message: &M) -> Digest {
    Digest::of(&message.encode_to_vec())
}

/// The REAPI action of the task key `key` (DEC-0054 1): an input root holding the one blob
/// `.codebase/key`, the key in hex, and a fixed command. A pure function of the key: the same
/// key gives the same action digest on every machine, two keys give two.
#[must_use]
pub fn action_for_key(key: &Sum) -> ActionParts {
    let key_blob = key.hex().into_bytes();
    let key_directory = Directory {
        files: vec![FileNode {
            name: KEY_FILE.to_owned(),
            digest: Some(Digest::of(&key_blob)),
            is_executable: false,
            node_properties: None,
        }],
        ..Directory::default()
    };
    let input_root = Directory {
        directories: vec![DirectoryNode {
            name: KEY_DIRECTORY.to_owned(),
            digest: Some(digest_of(&key_directory)),
        }],
        ..Directory::default()
    };
    let command = Command {
        arguments: vec![COMMAND_ARGUMENT.to_owned()],
        ..Command::default()
    };
    let action = Action {
        command_digest: Some(digest_of(&command)),
        input_root_digest: Some(digest_of(&input_root)),
        ..Action::default()
    };
    let action_digest = digest_of(&action);
    ActionParts {
        key_blob,
        key_directory,
        input_root,
        command,
        action,
        action_digest,
    }
}
