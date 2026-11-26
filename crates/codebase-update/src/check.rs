//! The answer of `codebase check-update`: which layers are behind, and by how much
//! (design/04 section 5.5, MIS-0014).
//!
//! The binary fetches the layers; this module decides what a version difference means and
//! prints the report, as text for a person and as `codebase-check-update/1` JSON for a CI
//! policy. Nothing here reads a file or the network.

use schemars::JsonSchema;
use serde::Serialize;

/// The value of the `schema` field of the JSON form.
pub const CHECK_SCHEMA: &str = "codebase-check-update/1";

/// Nothing is behind.
pub const EXIT_CURRENT: u8 = 0;
/// A minor or patch update is available.
pub const EXIT_BEHIND: u8 = 10;
/// A breaking update is available.
pub const EXIT_BREAKING: u8 = 11;

/// How big the update of a layer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateKind {
    /// The major part grew, or the minor part of a `0.x` version.
    Breaking,
    /// The major or minor part grew.
    Minor,
    /// Anything else that is behind: a patch, or a changed tree with the same version.
    Patch,
}

impl UpdateKind {
    /// The word of the text output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Breaking => "breaking",
            Self::Minor => "minor",
            Self::Patch => "patch",
        }
    }
}

/// `1.2.3`, `1.2.3-rc.1` and `1.2` as numbers; the pre-release and build parts are ignored. A
/// missing part is 0. `None` when the text does not start with a number.
fn numbers(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let mut next = |required: bool| -> Option<u64> {
        match parts.next() {
            Some(part) => part.parse().ok(),
            None if required => None,
            None => Some(0),
        }
    };
    Some((next(true)?, next(false)?, next(false)?))
}

/// How big going from `current` to `latest` is, by the rule of semver for `0.x`: the major
/// part is the breaking one, and while it is 0 the minor part is. Versions that cannot be read
/// are not called breaking.
#[must_use]
pub fn update_kind(current: &str, latest: &str) -> UpdateKind {
    let (Some((cur_major, cur_minor, _)), Some((new_major, new_minor, _))) =
        (numbers(current), numbers(latest))
    else {
        return UpdateKind::Minor;
    };
    if new_major > cur_major || (cur_major == 0 && new_major == 0 && new_minor > cur_minor) {
        UpdateKind::Breaking
    } else if new_major != cur_major || new_minor != cur_minor {
        UpdateKind::Minor
    } else {
        UpdateKind::Patch
    }
}

/// One layer of the lock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct LayerStatus {
    /// The name of the layer, as in `codebase.lock`.
    pub name: String,
    /// The source as `codebase.lock` records it.
    pub source: String,
    /// The version the lock recorded.
    pub current: String,
    /// The version of the layer's `layer.toml` at the latest release (the directory as it is
    /// for a `path:` layer).
    pub latest: String,
    /// The tree of the latest release is not the locked one.
    pub behind: bool,
    /// Behind, and the major part of `latest` is greater than the one of `current` (the minor
    /// part, while both majors are 0).
    pub breaking: bool,
}

impl LayerStatus {
    #[must_use]
    pub fn new(
        name: String,
        source: String,
        current: String,
        latest: String,
        behind: bool,
    ) -> Self {
        let breaking = behind && update_kind(&current, &latest) == UpdateKind::Breaking;
        Self {
            name,
            source,
            current,
            latest,
            behind,
            breaking,
        }
    }

    fn kind(&self) -> UpdateKind {
        update_kind(&self.current, &self.latest)
    }
}

/// What `codebase check-update --json` prints: `codebase-check-update/1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase check-update, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-check-update-1.json")
)]
pub struct CheckReport {
    /// Always `codebase-check-update/1`.
    #[schemars(extend("const" = "codebase-check-update/1"))]
    pub schema: String,
    /// At least one layer is behind.
    pub behind: bool,
    /// Every layer of the lock, in the order of the lock.
    pub layers: Vec<LayerStatus>,
}

impl CheckReport {
    #[must_use]
    pub fn new(layers: Vec<LayerStatus>) -> Self {
        Self {
            schema: CHECK_SCHEMA.to_owned(),
            behind: layers.iter().any(|layer| layer.behind),
            layers,
        }
    }

    /// 11 when a layer has a breaking update, else 10 when one is behind, else 0.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        if self.layers.iter().any(|layer| layer.breaking) {
            EXIT_BREAKING
        } else if self.behind {
            EXIT_BEHIND
        } else {
            EXIT_CURRENT
        }
    }

    /// One line per layer that is behind, in the order of the lock; `Up to date.` when none is.
    #[must_use]
    pub fn to_text(&self) -> String {
        if !self.behind {
            return "Up to date.\n".to_owned();
        }
        let mut out = String::new();
        for layer in self.layers.iter().filter(|layer| layer.behind) {
            out.push_str(&format!(
                "{} {} → {} available ({}).\n",
                layer.name,
                layer.current,
                layer.latest,
                layer.kind().as_str()
            ));
        }
        out
    }

    /// The JSON form: one line, keys in the order of the types, a final newline. The same text
    /// on every operating system.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).map_or_else(|_| String::new(), |text| text + "\n")
    }
}

/// The JSON Schema (2020-12) of [`CheckReport::to_json`], with a final newline. It is committed
/// at `schema/codebase-check-update-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(CheckReport);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

#[cfg(test)]
mod tests {
    use super::{UpdateKind, numbers, update_kind};

    #[test]
    fn versions_are_read_leniently() {
        assert_eq!(numbers("1.2.3"), Some((1, 2, 3)));
        assert_eq!(numbers("1.2.3-rc.1+b"), Some((1, 2, 3)));
        assert_eq!(numbers("1.2"), Some((1, 2, 0)));
        assert_eq!(numbers("x"), None);
        assert_eq!(numbers(""), None);
    }

    #[test]
    fn what_is_breaking() {
        let kind = update_kind;
        assert_eq!(kind("1.0.0", "2.0.0"), UpdateKind::Breaking);
        assert_eq!(kind("1.9.9", "2.0.0"), UpdateKind::Breaking);
        assert_eq!(kind("1.0.0", "1.1.0"), UpdateKind::Minor);
        assert_eq!(kind("1.0.0", "1.0.1"), UpdateKind::Patch);
        assert_eq!(kind("1.0.0", "1.0.0"), UpdateKind::Patch);
        // 0.x: the minor part is the breaking one.
        assert_eq!(kind("0.1.0", "0.2.0"), UpdateKind::Breaking);
        assert_eq!(kind("0.1.0", "0.1.1"), UpdateKind::Patch);
        assert_eq!(kind("0.9.0", "1.0.0"), UpdateKind::Breaking);
        // A version that cannot be read is not called breaking.
        assert_eq!(kind("x", "2.0.0"), UpdateKind::Minor);
    }
}
