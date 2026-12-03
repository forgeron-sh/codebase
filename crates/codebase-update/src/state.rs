//! The state of an update that stopped on conflicts (design/04 section 5.6, MIS-0015):
//! `.codebase/update/state.json`, what `--continue` verifies, and what `--status` says.
//!
//! The state is a pure function of the update: keys in the order of the structs, paths with
//! `/`, LF, no clock, no user name, so the file is byte-identical on every system for the same
//! update and the same sources. Nothing here reads the disk or starts `git`.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use codebase_template::sha256_hex;

/// The value of the `schema` field of `state.json`.
pub const STATE_SCHEMA: &str = "codebase-update-state/1";
/// The value of the `schema` field of `update --status --json`.
pub const STATUS_SCHEMA: &str = "codebase-update-status/1";
/// The directory of a pending update, relative to the root of the repository.
pub const STATE_DIR: &str = ".codebase/update";
/// The state file, relative to the root of the repository.
pub const STATE_FILE: &str = ".codebase/update/state.json";

/// The error codes of a pending update.
pub mod codes {
    /// `update` while an update is pending.
    pub const PENDING: &str = "CBK-0419";
    /// `--continue` or `--abort` with no update in progress.
    pub const NO_UPDATE: &str = "CBK-0420";
    /// `--continue` while a conflict marker or a sidecar is left.
    pub const UNRESOLVED: &str = "CBK-0421";
    /// `--continue` while files outside what the update allows have changed.
    pub const OUTSIDE: &str = "CBK-0422";
    /// `.codebase/update/state.json` cannot be read.
    pub const STATE: &str = "CBK-0423";
    /// `--abort` cannot put a file back.
    pub const RESTORE: &str = "CBK-0424";
}

/// `.codebase/update/state.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "codebase update state, schema 1",
    description = "What an update that stopped on conflicts leaves in `.codebase/update/state.json`.",
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-update-state-1.json")
)]
pub struct State {
    /// Always `codebase-update-state/1`.
    #[schemars(extend("const" = "codebase-update-state/1"))]
    pub schema: String,
    /// The commit `HEAD` pointed to when the update started: what `--abort` puts back.
    pub start: String,
    /// The layers being updated, in the order of the lock.
    pub layers: Vec<LayerState>,
    /// Every path the update wrote, created or deleted, and every conflicted path, by path.
    pub paths: Vec<PathState>,
    /// The paths that hold a conflict, by path.
    pub conflicts: Vec<String>,
    /// The `.rej` and `.upstream` files the update wrote, by path.
    pub sidecars: Vec<String>,
    /// The paths a resolution may change: at first the conflicted paths, then every path a
    /// finding of `codebase check` named.
    pub allowed: Vec<String>,
    /// What `--continue` writes, so that it needs no network.
    pub pending: Pending,
    /// The labels of the conflict markers.
    pub markers: Markers,
    /// The steps of the migrations that changed something, for the guide of the handoff
    /// (MIS-0016); absent in a state written before it.
    #[serde(default)]
    pub migrations: Vec<MigrationState>,
    /// What `codebase check` found the last time `--continue` ran and failed; empty before.
    #[serde(default)]
    pub findings: Vec<FindingState>,
}

/// A step of a migration that changed something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MigrationState {
    /// The path the step starts from.
    pub path: String,
    /// What the step did: `a.md moved to b.md`.
    pub what: String,
    /// `base/2.0.0/rename-support`.
    pub origin: String,
}

/// An error that `codebase check` found when `--continue` ran and failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FindingState {
    pub rule: String,
    pub code: String,
    /// The file, with `/`; `null` for a finding about no file.
    pub path: Option<String>,
    /// The 1-based line in `path`.
    pub line: Option<u32>,
    pub message: String,
    /// What to do about it.
    pub fix: String,
}

/// A layer of the update, at the version it goes to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerState {
    pub name: String,
    /// The source as it is written in `extends` after the update.
    pub source: String,
    /// The version before the update.
    pub from: String,
    /// The version after the update.
    pub to: String,
    /// The tag the source names; git sources only.
    pub tag: Option<String>,
    /// The commit of that tag; git sources only.
    pub commit: Option<String>,
    /// The hash of the layer's tree, as the lock records it.
    pub tree: String,
    /// The sections of the layer's `CHANGELOG.md` for the versions after `from` up to `to`;
    /// `null` when the layer has no changelog, empty when it has no such section.
    #[serde(default)]
    pub changelog: Option<String>,
}

/// A path the update wrote or that holds a conflict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathState {
    pub path: String,
    /// `created`, `updated`, `merged`, `conflict`, `kept` or `deleted` (design/04 section 5.3).
    pub outcome: String,
    /// `managed`, `regions`, `seeded` or `patch`.
    pub ownership: String,
    /// Set when the path holds a conflict.
    pub conflict: Option<ConflictState>,
    /// `sha256:<hex>` of the content the update left in the file; `null` when it deleted it.
    pub sha256: Option<String>,
}

/// Where a conflict is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConflictState {
    /// `lines`, `keys`, `binary`, `add`, `deleted-upstream`, `deleted-locally`, `no-base`,
    /// `ownership-changed`, `region-deleted`, `region-missing` or `unreadable`.
    pub kind: String,
    /// The lines of the file that held markers when the update wrote it.
    pub lines: Vec<Span>,
    /// The keys changed on both sides, for a patched file.
    pub keys: Vec<String>,
    /// The layers that produce the file, in order.
    #[serde(default)]
    pub layers: Vec<String>,
    /// The regions concerned, for a file of regions.
    #[serde(default)]
    pub regions: Vec<String>,
    /// Both values of every key in `keys`.
    #[serde(default)]
    pub values: Vec<KeyValues>,
    /// The three versions of the file, so that the handoff needs no network.
    #[serde(default)]
    pub versions: Option<Versions>,
}

/// The two values of a key that both sides changed; `null` is a key that is absent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyValues {
    pub key: String,
    pub yours: Option<String>,
    pub upstream: Option<String>,
}

/// The three versions of a conflicted file; `null` is a version that does not exist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Versions {
    /// `O`: the old render; `null` when it does not exist or could not be reproduced.
    pub base: Option<Blob>,
    /// `W`: the file in the working tree when the update started.
    pub yours: Option<Blob>,
    /// `N`: the new render.
    pub upstream: Option<Blob>,
}

/// The bytes of a file inside the state: the text when it is UTF-8, else hexadecimal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blob {
    /// `utf8` or `hex`.
    pub encoding: String,
    pub content: String,
}

impl Blob {
    /// The blob of some bytes.
    #[must_use]
    pub fn new(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self {
                encoding: "utf8".to_owned(),
                content: text.to_owned(),
            },
            Err(_) => Self {
                encoding: "hex".to_owned(),
                content: bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
            },
        }
    }

    /// The bytes; `None` when the blob is not well formed.
    #[must_use]
    pub fn bytes(&self) -> Option<Vec<u8>> {
        match self.encoding.as_str() {
            "utf8" => Some(self.content.clone().into_bytes()),
            "hex" => {
                let digits = self.content.as_bytes();
                if !digits.len().is_multiple_of(2) {
                    return None;
                }
                digits
                    .chunks(2)
                    .map(|pair| {
                        let text = std::str::from_utf8(pair).ok()?;
                        u8::from_str_radix(text, 16).ok()
                    })
                    .collect()
            }
            _ => None,
        }
    }
}

/// A range of lines, 1-based, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

/// The texts `--continue` writes once the resolution is verified.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    /// The text of `codebase.lock` for the new layers.
    pub lock: String,
    /// The text of `.codebase/answers.toml` for the new answers.
    pub answers: String,
    /// The references of `extends` that change.
    pub extends: Vec<ReferenceState>,
}

/// A reference of `extends` that changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceState {
    /// The source as `extends` writes it today, with its old reference.
    pub source: String,
    pub from: String,
    pub to: String,
}

/// The labels of the conflict markers: `<<<<<<< <yours>` and `>>>>>>> <upstream> <layer>@<version>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Markers {
    pub yours: String,
    pub upstream: String,
}

impl State {
    /// The text of the file: pretty JSON, LF, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// Reads a state file.
    ///
    /// # Errors
    ///
    /// The text is not a state of schema 1; the message says why.
    pub fn parse(text: &str) -> Result<Self, String> {
        let state: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if state.schema == STATE_SCHEMA {
            Ok(state)
        } else {
            Err(format!(
                "its schema is `{}`, not `{STATE_SCHEMA}`",
                state.schema
            ))
        }
    }

    /// `base 1.1.0, kit 1.1.0`: the layers and the versions they go to.
    #[must_use]
    pub fn versions(&self) -> String {
        let parts: Vec<String> = self
            .layers
            .iter()
            .map(|layer| format!("{} {}", layer.name, layer.to))
            .collect();
        parts.join(", ")
    }

    /// Adds `paths` to `allowed`, sorted and without duplicates. True when one was new.
    pub fn allow<I: IntoIterator<Item = String>>(&mut self, paths: I) -> bool {
        let mut set: BTreeSet<String> = self.allowed.iter().cloned().collect();
        let before = set.len();
        set.extend(paths);
        let grew = set.len() > before;
        self.allowed = set.into_iter().collect();
        grew
    }

    /// The path entry of `path`.
    #[must_use]
    pub fn path(&self, path: &str) -> Option<&PathState> {
        self.paths.iter().find(|entry| entry.path == path)
    }
}

/// `sha256:<hex>` of some bytes, as the state records the content of a file.
#[must_use]
pub fn content_hash(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

/// What a marker line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// `<<<<<<< yours`.
    Open,
    /// `=======` between an opening and a closing marker.
    Separator,
    /// `>>>>>>> upstream <layer>@<version>`.
    Close,
}

/// A conflict marker found in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    /// 1-based.
    pub line: usize,
    pub kind: MarkerKind,
    /// The line as written, without its end of line.
    pub text: String,
}

/// The marker lines of a text: a line that starts with `<<<<<<< <yours>` or with
/// `>>>>>>> <upstream> `, and a line `=======` between two such lines. A `=======` anywhere
/// else (under a Markdown heading) is text.
#[must_use]
pub fn find_markers(text: &str, markers: &Markers) -> Vec<Marker> {
    let open = format!("<<<<<<< {}", markers.yours);
    let close = format!(">>>>>>> {} ", markers.upstream);
    let mut found = Vec::new();
    let mut inside = false;
    for (index, line) in text.lines().enumerate() {
        let kind = if line.starts_with(&open) {
            inside = true;
            MarkerKind::Open
        } else if line.starts_with(&close) {
            inside = false;
            MarkerKind::Close
        } else if inside && line == "=======" {
            MarkerKind::Separator
        } else {
            continue;
        };
        found.push(Marker {
            line: index + 1,
            kind,
            text: line.to_owned(),
        });
    }
    found
}

/// The blocks of lines that still hold markers: from an opening marker to its closing one. An
/// opening marker that is never closed, or a closing one that was never opened, is a block of
/// one line.
#[must_use]
pub fn marker_blocks(found: &[Marker]) -> Vec<Span> {
    let line = |marker: &Marker| u32::try_from(marker.line).unwrap_or(u32::MAX);
    let mut blocks = Vec::new();
    let mut open: Option<u32> = None;
    for marker in found {
        match marker.kind {
            MarkerKind::Open => {
                if let Some(start) = open.replace(line(marker)) {
                    blocks.push(Span { start, end: start });
                }
            }
            MarkerKind::Separator => {}
            MarkerKind::Close => {
                let end = line(marker);
                blocks.push(Span {
                    start: open.take().unwrap_or(end),
                    end,
                });
            }
        }
    }
    if let Some(start) = open {
        blocks.push(Span { start, end: start });
    }
    blocks
}

/// `update --status --json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase update status, schema 1",
    description = "What `codebase update --status --json` prints.",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-update-status-1.json")
)]
pub struct Status {
    /// Always `codebase-update-status/1`.
    #[schemars(extend("const" = "codebase-update-status/1"))]
    pub schema: String,
    /// An update is in progress.
    pub pending: bool,
    /// The layers being updated.
    pub layers: Vec<StatusLayer>,
    /// The conflicts that still need a decision, by path.
    pub conflicts: Vec<StatusConflict>,
    /// The paths a resolution may change.
    pub allowed: Vec<String>,
    /// The tables kept as the owner's under a key a layer patches (`[kept]` of
    /// `.codebase/answers.toml`, MIS-0047), by path then key; while an update is pending, those
    /// it will record once finished.
    pub kept: Vec<StatusKept>,
    /// The next command; `null` when nothing is pending.
    pub next: Option<String>,
}

/// A table kept as the owner's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct StatusKept {
    /// The file, with `/`.
    pub path: String,
    /// The dotted path of the table (`tasks.fmt`).
    pub key: String,
}

impl StatusKept {
    /// The entries of a `[kept]` record, sorted by path then key.
    #[must_use]
    pub fn list(kept: &std::collections::BTreeMap<String, Vec<String>>) -> Vec<Self> {
        let mut out: Vec<Self> = kept
            .iter()
            .flat_map(|(path, keys)| {
                keys.iter().map(|key| Self {
                    path: path.clone(),
                    key: key.clone(),
                })
            })
            .collect();
        out.sort_by(|a, b| (&a.path, &a.key).cmp(&(&b.path, &b.key)));
        out
    }
}

/// A layer being updated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct StatusLayer {
    pub name: String,
    pub from: String,
    pub to: String,
}

/// A conflict that is not resolved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct StatusConflict {
    pub path: String,
    pub kind: String,
    /// The lines of the file that still hold markers.
    pub lines: Vec<Span>,
}

impl Status {
    /// No update in progress.
    #[must_use]
    pub fn none() -> Self {
        Self {
            schema: STATUS_SCHEMA.to_owned(),
            pending: false,
            layers: Vec::new(),
            conflicts: Vec::new(),
            allowed: Vec::new(),
            kept: Vec::new(),
            next: None,
        }
    }

    /// The text of the JSON form: pretty, LF, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }
}

/// The JSON Schema (2020-12) of `state.json`, with a final newline. It is committed at
/// `schema/codebase-update-state-1.json`.
#[must_use]
pub fn state_schema() -> String {
    let schema = schemars::schema_for!(State);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The JSON Schema (2020-12) of `update --status --json`, with a final newline. It is committed
/// at `schema/codebase-update-status-1.json`.
#[must_use]
pub fn status_schema() -> String {
    let schema = schemars::schema_for!(Status);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markers() -> Markers {
        Markers {
            yours: "yours".to_owned(),
            upstream: "upstream".to_owned(),
        }
    }

    fn kinds(text: &str) -> Vec<(usize, MarkerKind)> {
        find_markers(text, &markers())
            .iter()
            .map(|marker| (marker.line, marker.kind))
            .collect()
    }

    #[test]
    fn a_whole_pair_is_found_line_by_line() {
        let text = "a\n<<<<<<< yours\nmine\n=======\ntheirs\n>>>>>>> upstream base@1.1.0\nz\n";
        assert_eq!(
            kinds(text),
            [
                (2, MarkerKind::Open),
                (4, MarkerKind::Separator),
                (6, MarkerKind::Close)
            ]
        );
    }

    #[test]
    fn a_heading_underline_outside_a_pair_is_text() {
        assert_eq!(kinds("Title\n=======\n\ntext\n"), []);
        // Also after a pair that was closed.
        let text = "<<<<<<< yours\n=======\n>>>>>>> upstream x@1\nTitle\n=======\n";
        assert_eq!(kinds(text).len(), 3);
    }

    #[test]
    fn a_half_marker_is_found() {
        assert_eq!(kinds("<<<<<<< yours\nmine\n"), [(1, MarkerKind::Open)]);
        assert_eq!(
            kinds("theirs\n>>>>>>> upstream base@1.1.0\n"),
            [(2, MarkerKind::Close)]
        );
        // Another label is not ours.
        assert_eq!(kinds("<<<<<<< HEAD\n=======\n>>>>>>> branch\n"), []);
    }

    #[test]
    fn carriage_returns_do_not_hide_a_marker() {
        assert_eq!(
            kinds("<<<<<<< yours\r\n=======\r\n>>>>>>> upstream a@1\r\n").len(),
            3
        );
    }

    #[test]
    fn blocks_run_from_the_opening_to_the_closing_marker() {
        let text = "a\n<<<<<<< yours\nm\n=======\nt\n>>>>>>> upstream a@1\nb\n<<<<<<< yours\n";
        let found = find_markers(text, &markers());
        assert_eq!(
            marker_blocks(&found),
            [Span { start: 2, end: 6 }, Span { start: 8, end: 8 }]
        );
    }

    #[test]
    fn findings_widen_what_is_allowed() {
        let mut state = State {
            schema: STATE_SCHEMA.to_owned(),
            start: "0".repeat(40),
            layers: Vec::new(),
            paths: Vec::new(),
            conflicts: vec!["b.md".to_owned()],
            sidecars: Vec::new(),
            allowed: vec!["b.md".to_owned()],
            pending: Pending {
                lock: String::new(),
                answers: String::new(),
                extends: Vec::new(),
            },
            markers: markers(),
            migrations: Vec::new(),
            findings: Vec::new(),
        };
        assert!(state.allow(["c.md".to_owned(), "a.md".to_owned()]));
        assert_eq!(state.allowed, ["a.md", "b.md", "c.md"]);
        assert!(!state.allow(["a.md".to_owned()]));
        let again = State::parse(&state.to_json());
        assert_eq!(again, Ok(state));
    }

    #[test]
    fn a_blob_keeps_text_and_bytes() {
        let text = Blob::new("a\r\nb é\n".as_bytes());
        assert_eq!(text.encoding, "utf8");
        assert_eq!(text.bytes(), Some("a\r\nb é\n".as_bytes().to_vec()));
        let bytes = [0x00, 0xff, 0x10, 0x80];
        let binary = Blob::new(&bytes);
        assert_eq!(binary.encoding, "hex");
        assert_eq!(binary.content, "00ff1080");
        assert_eq!(binary.bytes(), Some(bytes.to_vec()));
        let odd = Blob {
            encoding: "hex".to_owned(),
            content: "abc".to_owned(),
        };
        assert_eq!(odd.bytes(), None);
    }

    #[test]
    fn a_state_of_mis_0015_is_still_read() {
        let old = r#"{"schema":"codebase-update-state/1","start":"0","layers":[{"name":"base","source":"s","from":"1.0.0","to":"1.1.0","tag":null,"commit":null,"tree":"t"}],"paths":[{"path":"a","outcome":"conflict","ownership":"managed","conflict":{"kind":"lines","lines":[],"keys":[]},"sha256":null}],"conflicts":["a"],"sidecars":[],"allowed":["a"],"pending":{"lock":"","answers":"","extends":[]},"markers":{"yours":"yours","upstream":"upstream"}}"#;
        let state = State::parse(old);
        assert!(state.is_ok(), "{state:?}");
    }

    #[test]
    fn a_state_of_another_schema_is_refused() {
        assert!(State::parse("{}").is_err());
        assert!(State::parse("not json").is_err());
    }
}
