//! The task key, schema 1 (DEC-0060): SHA-256 over a canonical, length-prefixed encoding.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod report;
pub mod why;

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

/// The component `engine` of the key of a task an engine made (MIS-0098): the capability, the
/// engine, the mode, the digest of the engine file as the merge of the layers left it and the
/// digest of the settings of the capability for the project, and, for an engine whose adapter
/// names a config renderer (MIS-0100), the SHA-256 of the bytes it rendered. It is written after
/// `options` and only when there is one, so that the key of a task with no engine is the key it
/// always was; the digest of the config follows the settings only when there is one, so that the
/// key of a task whose engine has no renderer is the key it was before MIS-0100.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EngineKey {
    pub capability: String,
    pub engine: String,
    pub mode: String,
    pub file: Sum,
    pub settings: Sum,
    /// The SHA-256 of the rendered config; `None` when the engine has no renderer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Sum>,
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
    /// Only for a task an engine made; `None` for every other.
    pub engine: Option<EngineKey>,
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

/// The components a preimage holds, or `None` when the bytes are not the preimage of any set of
/// components (MIS-0056): the reverse of [`preimage`], so that two keys can be compared
/// component by component from the store alone. Bytes that decode but are not the canonical
/// encoding of what they decode to (a list not sorted, an unused byte) are refused too, so that
/// `preimage(decode(bytes)) == bytes` whenever there is an answer.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Components> {
    let mut reader = Reader { bytes };
    let components = reader.components()?;
    if !reader.bytes.is_empty() || preimage(&components) != bytes {
        return None;
    }
    Some(components)
}

/// The reverse of [`Writer`]: reads fields from the front of the bytes that are left. A count
/// that claims more items than there are bytes ends at the end of them, so no allocation is
/// ever made from a number read.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn take(&mut self, len: usize) -> Option<&[u8]> {
        let (head, rest) = self.bytes.split_at_checked(len)?;
        self.bytes = rest;
        Some(head)
    }

    fn u64(&mut self) -> Option<u64> {
        let raw: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(raw))
    }

    fn field(&mut self) -> Option<&[u8]> {
        let len = usize::try_from(self.u64()?).ok()?;
        self.take(len)
    }

    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.field()?.to_vec()).ok()
    }

    fn sum(&mut self) -> Option<Sum> {
        Some(Sum(self.field()?.try_into().ok()?))
    }

    fn flag(&mut self) -> Option<bool> {
        match self.field()? {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        }
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.u64()?;
        let mut out = Vec::new();
        for _ in 0..count {
            out.push(item(self)?);
        }
        Some(out)
    }

    fn named(&mut self) -> Option<Named> {
        Some(Named {
            name: self.text()?,
            digest: self.sum()?,
        })
    }

    fn pair(&mut self) -> Option<(String, String)> {
        Some((self.text()?, self.text()?))
    }

    fn components(&mut self) -> Option<Components> {
        if self.text()? != DOMAIN || self.field()? != SCHEMA.to_le_bytes() {
            return None;
        }
        let platform = self.text()?;
        let project = self.text()?;
        let task = self.text()?;
        let matrix = self.list(Self::pair)?;
        let command = match self.byte()? {
            0 => Command::Run {
                segments: self.list(|r| {
                    Some(Segment {
                        env: r.list(Self::pair)?,
                        argv: r.list(Self::text)?,
                    })
                })?,
            },
            1 => Command::Script {
                shell: self.text()?,
                text: self.text()?,
            },
            _ => return None,
        };
        let mut components = Components {
            platform,
            project,
            task,
            matrix,
            command,
            cwd: self.text()?,
            toolchain: self.sum()?,
            env_hashed: self.list(|r| {
                let name = r.text()?;
                let value = match r.byte()? {
                    0 => None,
                    1 => Some(r.sum()?),
                    _ => return None,
                };
                Some(EnvHashed { name, value })
            })?,
            env_pass_names: self.list(Self::text)?,
            env_files: self.list(Self::named)?,
            inputs: self.list(|r| {
                Some(InputFile {
                    path: r.text()?,
                    executable: r.flag()?,
                    digest: r.sum()?,
                })
            })?,
            input_symlinks: self.list(|r| {
                Some(Link {
                    path: r.text()?,
                    target: r.text()?,
                })
            })?,
            dep_keys: self.list(Self::named)?,
            dep_projects: self.list(Self::named)?,
            manifests: self.list(Self::named)?,
            lockfiles: self.list(Self::named)?,
            global: self.list(Self::named)?,
            outputs_decl: self.list(Self::text)?,
            options: Options {
                network: match self.byte()? {
                    0 => None,
                    1 => Some(self.text()?),
                    _ => return None,
                },
                protected: self.list(Self::text)?,
            },
            engine: None,
        };
        if !self.bytes.is_empty() {
            components.engine = Some(EngineKey {
                capability: self.text()?,
                engine: self.text()?,
                mode: self.text()?,
                file: self.sum()?,
                settings: self.sum()?,
                config: if self.bytes.is_empty() {
                    None
                } else {
                    Some(self.sum()?)
                },
            });
        }
        Some(components)
    }
}

/// The preimage, with the encoder broken as `mutation` says (for the tests).
#[doc(hidden)]
#[must_use]
pub fn preimage_with(components: &Components, mutation: Option<Mutation>) -> Vec<u8> {
    let mut out = Writer {
        bytes: Vec::new(),
        mutation,
    };
    out.encode(components);
    out.bytes
}

/// The canonical encoding (DEC-0060 2, `docs/cache.md`):
///
/// - a field is its length as a `u64` little endian, then its bytes; a string is its UTF-8
///   bytes, a digest its 32 bytes, a flag one byte, the schema four bytes (`u32` little endian);
/// - a list is its count as a `u64` little endian, then its items; every list is sorted by the
///   bytes of its fields, but the words of a command, the processes of a `&&` chain and the
///   environment files, whose order is the order they are used in;
/// - an optional value is a presence byte, `0` or `1`, then the value when present;
/// - a command is a tag byte, `0` for a `run` and `1` for a `script`, then its fields.
struct Writer {
    bytes: Vec<u8>,
    mutation: Option<Mutation>,
}

impl Writer {
    fn field(&mut self, bytes: &[u8]) {
        if self.mutation != Some(Mutation::DropLengthPrefix) {
            self.bytes
                .extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        }
        self.bytes.extend_from_slice(bytes);
    }

    fn text(&mut self, text: &str) {
        self.field(text.as_bytes());
    }

    fn sum(&mut self, sum: &Sum) {
        self.field(&sum.0);
    }

    fn flag(&mut self, flag: bool) {
        self.field(&[u8::from(flag)]);
    }

    fn count(&mut self, count: usize) {
        self.bytes.extend_from_slice(&(count as u64).to_le_bytes());
    }

    fn present<T>(&mut self, value: Option<&T>, write: impl FnOnce(&mut Self, &T)) {
        let keep = self.mutation != Some(Mutation::DropPresenceByte);
        match value {
            None => {
                if keep {
                    self.bytes.push(0);
                }
            }
            Some(value) => {
                if keep {
                    self.bytes.push(1);
                }
                write(self, value);
            }
        }
    }

    /// A list sorted by the key of its items.
    fn sorted<T, K: Ord>(
        &mut self,
        items: &[T],
        key: impl Fn(&T) -> K,
        write: impl Fn(&mut Self, &T),
    ) {
        self.count(items.len());
        let mut order: Vec<&T> = items.iter().collect();
        if self.mutation != Some(Mutation::DontSort) {
            order.sort_by_cached_key(|item| key(item));
        }
        for item in order {
            write(self, item);
        }
    }

    /// A list in the order given: the order is part of its meaning.
    fn ordered<T>(&mut self, items: &[T], write: impl Fn(&mut Self, &T)) {
        self.count(items.len());
        for item in items {
            write(self, item);
        }
    }

    fn named(&mut self, named: &Named) {
        self.text(&named.name);
        self.sum(&named.digest);
    }

    fn pair(&mut self, pair: &(String, String)) {
        self.text(&pair.0);
        self.text(&pair.1);
    }

    fn header(&mut self) {
        self.text(DOMAIN);
        let schema = if self.mutation == Some(Mutation::ChangeSchema) {
            SCHEMA + 1
        } else {
            SCHEMA
        };
        self.field(&schema.to_le_bytes());
    }

    fn encode(&mut self, c: &Components) {
        self.header();
        for (_, write) in PARTS {
            write(self, c);
        }
        self.engine(c);
    }

    fn platform(&mut self, c: &Components) {
        self.text(&c.platform);
    }

    fn task(&mut self, c: &Components) {
        self.text(&c.project);
        self.text(&c.task);
        self.sorted(&c.matrix, Clone::clone, Self::pair);
    }

    fn command(&mut self, c: &Components) {
        match &c.command {
            Command::Run { segments } => {
                self.bytes.push(0);
                self.ordered(segments, |w, segment| {
                    w.ordered(&segment.env, Self::pair);
                    w.ordered(&segment.argv, |w, word| w.text(word));
                });
            }
            Command::Script { shell, text } => {
                self.bytes.push(1);
                self.text(shell);
                self.text(text);
            }
        }
    }

    fn cwd(&mut self, c: &Components) {
        if self.mutation != Some(Mutation::SkipComponent) {
            self.text(&c.cwd);
        }
    }

    fn toolchain(&mut self, c: &Components) {
        self.sum(&c.toolchain);
    }

    fn env_hashed(&mut self, c: &Components) {
        self.sorted(&c.env_hashed, Clone::clone, |w, var| {
            w.text(&var.name);
            w.present(var.value.as_ref(), Self::sum);
        });
    }

    fn env_pass_names(&mut self, c: &Components) {
        self.sorted(&c.env_pass_names, Clone::clone, |w, name| w.text(name));
    }

    fn env_files(&mut self, c: &Components) {
        self.ordered(&c.env_files, Self::named);
    }

    fn inputs(&mut self, c: &Components) {
        self.sorted(&c.inputs, Clone::clone, |w, file| {
            w.text(&file.path);
            w.flag(file.executable);
            w.sum(&file.digest);
        });
    }

    fn input_symlinks(&mut self, c: &Components) {
        self.sorted(&c.input_symlinks, Clone::clone, |w, link| {
            w.text(&link.path);
            w.text(&link.target);
        });
    }

    fn dep_keys(&mut self, c: &Components) {
        self.sorted(&c.dep_keys, Clone::clone, Self::named);
    }

    fn dep_projects(&mut self, c: &Components) {
        self.sorted(&c.dep_projects, Clone::clone, Self::named);
    }

    fn manifests(&mut self, c: &Components) {
        self.sorted(&c.manifests, Clone::clone, Self::named);
    }

    fn lockfiles(&mut self, c: &Components) {
        self.sorted(&c.lockfiles, Clone::clone, Self::named);
    }

    fn global(&mut self, c: &Components) {
        self.sorted(&c.global, Clone::clone, Self::named);
    }

    fn outputs_decl(&mut self, c: &Components) {
        self.sorted(&c.outputs_decl, Clone::clone, |w, glob| w.text(glob));
    }

    fn options(&mut self, c: &Components) {
        self.present(c.options.network.as_ref(), |w, network| w.text(network));
        self.sorted(&c.options.protected, Clone::clone, |w, path| w.text(path));
    }

    /// Nothing for a task with no engine.
    fn engine(&mut self, c: &Components) {
        if let Some(engine) = &c.engine {
            self.text(&engine.capability);
            self.text(&engine.engine);
            self.text(&engine.mode);
            self.sum(&engine.file);
            self.sum(&engine.settings);
            if let Some(config) = &engine.config {
                self.sum(config);
            }
        }
    }
}

/// An entry of the list of files of a project: a file or a link.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FileEntry {
    File(InputFile),
    Link(Link),
}

/// The domain tag of the digest of a project's list of files.
pub const FILE_LIST_DOMAIN: &str = "codebase-file-list";

/// The digest of the list of files of a project (`dep_projects`, DEC-0060 4): the domain tag
/// [`FILE_LIST_DOMAIN`], `key_schema`, then the entries sorted by path, each a tag byte (`0` a
/// file, `1` a link) and its fields as the key encodes them. A change of a byte, of the
/// executable bit, of a link's target, of a name or of a kind of any entry changes it.
#[must_use]
pub fn file_list_digest(entries: &[FileEntry]) -> Sum {
    let mut out = Writer {
        bytes: Vec::new(),
        mutation: None,
    };
    out.text(FILE_LIST_DOMAIN);
    out.field(&SCHEMA.to_le_bytes());
    out.sorted(
        entries,
        |entry| match entry {
            FileEntry::File(file) => file.path.clone(),
            FileEntry::Link(link) => link.path.clone(),
        },
        |w, entry| match entry {
            FileEntry::File(file) => {
                w.bytes.push(0);
                w.text(&file.path);
                w.flag(file.executable);
                w.sum(&file.digest);
            }
            FileEntry::Link(link) => {
                w.bytes.push(1);
                w.text(&link.path);
                w.text(&link.target);
            }
        },
    );
    Sum::of(&out.bytes)
}

/// One component of a key as it is written in the preimage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: &'static str,
    /// The length of a list component.
    pub count: Option<usize>,
    pub bytes: Vec<u8>,
}

/// The bytes before the first component: the domain tag and `key_schema`.
#[must_use]
pub fn header() -> Vec<u8> {
    let mut out = Writer {
        bytes: Vec::new(),
        mutation: None,
    };
    out.header();
    out.bytes
}

/// The components as the preimage holds them, in the order of DEC-0060 4: the preimage is
/// [`header`] then the bytes of each.
#[must_use]
pub fn parts(components: &Components) -> Vec<Part> {
    let mut parts: Vec<Part> = PARTS
        .iter()
        .map(|(name, write)| {
            let mut out = Writer {
                bytes: Vec::new(),
                mutation: None,
            };
            write(&mut out, components);
            Part {
                name,
                count: list_len(name, components),
                bytes: out.bytes,
            }
        })
        .collect();
    if components.engine.is_some() {
        let mut out = Writer {
            bytes: Vec::new(),
            mutation: None,
        };
        out.engine(components);
        parts.push(Part {
            name: "engine",
            count: None,
            bytes: out.bytes,
        });
    }
    parts
}

/// The length of the list a component is, `None` for the others.
fn list_len(name: &str, c: &Components) -> Option<usize> {
    match name {
        "env_hashed" => Some(c.env_hashed.len()),
        "env_pass_names" => Some(c.env_pass_names.len()),
        "env_files" => Some(c.env_files.len()),
        "inputs" => Some(c.inputs.len()),
        "input_symlinks" => Some(c.input_symlinks.len()),
        "dep_keys" => Some(c.dep_keys.len()),
        "dep_projects" => Some(c.dep_projects.len()),
        "manifests" => Some(c.manifests.len()),
        "lockfiles" => Some(c.lockfiles.len()),
        "global" => Some(c.global.len()),
        "outputs_decl" => Some(c.outputs_decl.len()),
        _ => None,
    }
}

type Write = fn(&mut Writer, &Components);

/// The components in the order of DEC-0060 4, each with the function that writes it.
const PARTS: [(&str, Write); 17] = [
    ("platform", Writer::platform),
    ("task", Writer::task),
    ("command", Writer::command),
    ("cwd", Writer::cwd),
    ("toolchain", Writer::toolchain),
    ("env_hashed", Writer::env_hashed),
    ("env_pass_names", Writer::env_pass_names),
    ("env_files", Writer::env_files),
    ("inputs", Writer::inputs),
    ("input_symlinks", Writer::input_symlinks),
    ("dep_keys", Writer::dep_keys),
    ("dep_projects", Writer::dep_projects),
    ("manifests", Writer::manifests),
    ("lockfiles", Writer::lockfiles),
    ("global", Writer::global),
    ("outputs_decl", Writer::outputs_decl),
    ("options", Writer::options),
];

impl Components {
    /// The same components with every list sorted as the encoding sorts it (all but the words
    /// of a command and `env_files`): two component sets are the same set exactly when their
    /// normal forms are equal, and exactly then their preimages are equal.
    #[must_use]
    pub fn normalised(&self) -> Self {
        let mut c = self.clone();
        c.matrix.sort();
        c.env_hashed.sort();
        c.env_pass_names.sort();
        c.inputs.sort();
        c.input_symlinks.sort();
        c.dep_keys.sort();
        c.dep_projects.sort();
        c.manifests.sort();
        c.lockfiles.sort();
        c.global.sort();
        c.outputs_decl.sort();
        c.options.protected.sort();
        c
    }
}
