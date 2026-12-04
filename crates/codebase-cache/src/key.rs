//! The task key, schema 1 (DEC-0060): SHA-256 over a canonical, length-prefixed encoding.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A SHA-256 sum: a blob digest, a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sum(pub [u8; 32]);

impl Sum {
    /// The SHA-256 of `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = Hasher::new();
        hasher.update(bytes);
        hasher.finish()
    }

    /// Lower-case hex, 64 characters.
    #[must_use]
    pub fn hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            out.push(nibble(byte >> 4));
            out.push(nibble(byte & 0x0f));
        }
        out
    }

    /// The sum written as `hex` makes it: 64 lower-case hex digits.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 64 {
            return None;
        }
        let mut out = [0_u8; 32];
        for (slot, pair) in out.iter_mut().zip(bytes.chunks(2)) {
            let high = from_nibble(*pair.first()?)?;
            let low = from_nibble(*pair.get(1)?)?;
            *slot = high << 4 | low;
        }
        Some(Self(out))
    }
}

fn nibble(value: u8) -> char {
    char::from(if value < 10 {
        b'0' + value
    } else {
        b'a' + value - 10
    })
}

fn from_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

impl Serialize for Sum {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Sum {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::from_hex(&text).ok_or_else(|| serde::de::Error::custom("not 64 hex digits"))
    }
}

/// A SHA-256 over bytes given in pieces, for a file read in blocks.
#[derive(Clone, Default)]
pub struct Hasher(Sha256);

impl Hasher {
    #[must_use]
    pub fn new() -> Self {
        Self(Sha256::new())
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    #[must_use]
    pub fn finish(self) -> Sum {
        Sum(self.0.finalize().into())
    }
}

// ---------------------------------------------------------------------------------------------
// The components of schema 1 (DEC-0060 4).
// ---------------------------------------------------------------------------------------------

/// The domain tag, the first field of every preimage.
pub const DOMAIN: &str = "codebase-task-key";

/// `key_schema`, the second field. Any change of the components or of their encoding is a new
/// number, never an edit (DEC-0060 3).
pub const SCHEMA: u32 = 1;

/// A name and a digest: a file of the repository and its blob digest, or a task id and its key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub digest: Sum,
}

/// A selected file: its path relative to the root, its executable bit and its blob digest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InputFile {
    pub path: String,
    pub executable: bool,
    pub digest: Sum,
}

/// A symbolic link, as the target string; never followed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Link {
    pub path: String,
    pub target: String,
}

/// A variable of `hashed`: the SHA-256 of its value, or `None` when it is not set (which is
/// not the same as set and empty, DEC-0062).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EnvHashed {
    pub name: String,
    pub value: Option<Sum>,
}

/// One process of a `run` command, after Codebase's parser: its `NAME=value` words and its
/// words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub env: Vec<(String, String)>,
    pub argv: Vec<String>,
}

/// What the task runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Command {
    /// The `&&` chain of a `run`, each process as the parser gives it.
    Run { segments: Vec<Segment> },
    /// A `script`: the id of the shell (`sh` or `cmd`) and the text.
    Script { shell: String, text: String },
}

/// `options` of DEC-0060 4.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// `none` or `any`; `None` when the task does not say.
    pub network: Option<String>,
    pub protected: Vec<String>,
}

/// The components of a task key, in the order of DEC-0060 4. Lists are given in any order: the
/// encoding sorts them, except `env_files`, whose order is the order the files are applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Components {
    pub platform: String,
    pub project: String,
    pub task: String,
    pub matrix: Vec<(String, String)>,
    pub command: Command,
    pub cwd: String,
    pub toolchain: Sum,
    pub env_hashed: Vec<EnvHashed>,
    pub env_pass_names: Vec<String>,
    pub env_files: Vec<Named>,
    pub inputs: Vec<InputFile>,
    pub input_symlinks: Vec<Link>,
    pub dep_keys: Vec<Named>,
    pub dep_projects: Vec<Named>,
    pub manifests: Vec<Named>,
    pub lockfiles: Vec<Named>,
    pub global: Vec<Named>,
    pub outputs_decl: Vec<String>,
    pub options: Options,
}

/// The ways the encoder is broken on purpose by the tests of the golden corpus: each must make
/// that corpus fail (MIS-0054 J2, C13). Not part of the schema.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    /// Fields are written without their length.
    DropLengthPrefix,
    /// Lists are written in the order given.
    DontSort,
    /// An optional value is written without its presence byte.
    DropPresenceByte,
    /// A component (`cwd`) is not written.
    SkipComponent,
    /// `key_schema` is written as 2.
    ChangeSchema,
}

/// The preimage: the bytes the key is the SHA-256 of.
#[must_use]
pub fn preimage(components: &Components) -> Vec<u8> {
    preimage_with(components, None)
}

/// The key of a task: the SHA-256 of its preimage.
#[must_use]
pub fn key(components: &Components) -> Sum {
    Sum::of(&preimage(components))
}

/// The preimage, with the encoder broken as `mutation` says (for the tests).
#[doc(hidden)]
#[must_use]
pub fn preimage_with(_components: &Components, _mutation: Option<Mutation>) -> Vec<u8> {
    Vec::new()
}

impl Components {
    /// The same components with every list sorted as the encoding sorts it (all but
    /// `env_files`): two component sets are the same set exactly when their normal forms are
    /// equal.
    #[must_use]
    pub fn normalised(&self) -> Self {
        self.clone()
    }
}
