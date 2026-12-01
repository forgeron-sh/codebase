//! `latest` for the sources of versions other than GitHub releases (design/05 section 4,
//! MIS-0031): a JSON index (`json-index`, Node's `index.json`) and the tags of a git repository
//! (`git-tags`). One rule says which version is the latest, whatever the source
//! ([`newest_release`], `docs/tools.md`).
//!
//! The answers are kept where those of the releases API are, `cache/releases/` of the home, in
//! the same format (the time, then what the source wrote), for the same time.

use std::cmp::Reverse;
use std::fs;
use std::path::Path;
use std::time::Duration;

use codebase_fetch::{Transport, fetch_limited};
use serde::Deserializer;
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};

use crate::error::{StoreError, codes, io_error};
use crate::home::check_home;
use crate::install::Options;
use crate::layout;
use crate::releases::{Release, cache_path, escape_control, is_plain_version, keep, kept, now};
use crate::tree::unique;

/// The size an index may have, in bytes: 8 MiB. Node's `index.json` was about 0.3 MB on
/// 2026-11-30. An index over it is an error that names this constant.
pub const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;

/// The newest release among `names`, as the source wrote them, by the rule of `docs/tools.md`:
///
/// - with a `template` (`bun-v{version}`), a name is what the template leaves of it, and a name
///   the template does not make is not a candidate, and the version is what `{version}`
///   matched, with no `v` removed (`bun-vv9.9.9` is not a candidate of `bun-v{version}`);
///   without a template, a leading `v` is removed; nothing else is rewritten;
/// - a candidate is an exact version (the test of the lock, no empty part between dots) whose
///   core is three numbers `X.Y.Z` without a leading zero, with no `-` after the core (no
///   pre-release; a `-` in the build metadata counts too), and optional build metadata (`+...`)
///   of semantic versioning: dot-separated identifiers, none empty, of `[0-9A-Za-z-]`
///   (`2.0.0+a+b` is not a candidate);
/// - the highest core wins, each number compared by its value, however large (by its length,
///   then its digits: a leading zero is refused); build metadata is ignored for the order, and a version that has it
///   loses to the same core without it; between equal cores that all have it, the first by
///   byte order wins, so the order of the source never decides.
///
/// The [`Release`] has the name as the source wrote it (`tag`) and the version (`version`).
#[must_use]
pub fn newest_release<'a>(
    names: impl IntoIterator<Item = &'a str>,
    template: Option<&str>,
) -> Option<Release> {
    names
        .into_iter()
        .filter_map(|name| candidate(name, template).map(|(key, version)| (key, name, version)))
        .max_by(|(a, a_name, a_version), (b, b_name, b_version)| {
            a.cmp(b)
                .then_with(|| Reverse(a_version.as_str()).cmp(&Reverse(b_version.as_str())))
                .then_with(|| Reverse(*a_name).cmp(&Reverse(*b_name)))
        })
        .map(|(_, name, version)| Release {
            tag: name.to_owned(),
            version,
        })
}

/// The order of a candidate: its core, then `true` when it has no build metadata.
type Key<'a> = ((Number<'a>, Number<'a>, Number<'a>), bool);

/// A number of a core, as its decimal digits without a leading zero: ordered by its value,
/// however large, since a longer number is a larger one (MIS-0034: no number above
/// `u64::MAX` is dropped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Number<'a>(&'a str);

impl Ord for Number<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .len()
            .cmp(&other.0.len())
            .then_with(|| self.0.as_bytes().cmp(other.0.as_bytes()))
    }
}

impl PartialOrd for Number<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The key and the version of `name`, when it is a candidate.
fn candidate<'a>(name: &'a str, template: Option<&str>) -> Option<(Key<'a>, String)> {
    // With a template, the template says where the version starts: no `v` is removed after
    // it (MIS-0034, NB-0050).
    let version = match template {
        Some(template) => {
            let (prefix, suffix) = template.split_once("{version}")?;
            name.strip_prefix(prefix)?.strip_suffix(suffix)?
        }
        None => name.strip_prefix('v').unwrap_or(name),
    };
    if !is_plain_version(version) {
        return None;
    }
    let (core, build) = match version.split_once('+') {
        Some((core, build)) => (core, Some(build)),
        None => (version, None),
    };
    if version.contains('-') || build.is_some_and(|build| !is_semver_build(build)) {
        return None;
    }
    let mut parts = core.split('.');
    let mut number = || -> Option<Number<'a>> {
        let part = parts.next()?;
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        Some(Number(part))
    };
    let numbers = (number()?, number()?, number()?);
    if parts.next().is_some() {
        return None;
    }
    Some(((numbers, build.is_none()), version.to_owned()))
}

/// Whether `build`, what follows the `+` of a version, is semantic versioning's build metadata:
/// dot-separated identifiers, none empty, each of `[0-9A-Za-z-]` (MIS-0036, NB-0049). A
/// version with other build metadata (`2.0.0+a+b`) is not a candidate for `latest`; the lock
/// and an explicit pin do not apply this rule.
fn is_semver_build(build: &str) -> bool {
    build.split('.').all(|identifier| {
        !identifier.is_empty()
            && identifier
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// The latest release of a JSON index, and how many of its entries had no string version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexAnswer {
    /// The version as the index wrote it (`tag`), and without its `v` (`version`).
    pub release: Release,
    /// The entries without the key, or whose value is not a string.
    pub skipped: usize,
}

/// The latest release listed by the JSON index at `url` (by [`newest_release`], without a
/// template): the document is a JSON array of objects, and the version of each is the string
/// under its top-level key `path` (a name, not a dotted path). An entry without the key, or
/// whose value is not a string, is skipped and counted. The document is fetched with the
/// transport given, within [`MAX_INDEX_BYTES`], into a temporary name of `tools/.downloads/`
/// that is removed before the call returns.
///
/// # Errors
///
/// The request fails (the code of `codebase-fetch`; over [`MAX_INDEX_BYTES`],
/// `codebase_fetch::codes::LIMIT_DOWNLOAD` naming the constant); the document is not a JSON
/// array of objects ([`codes::RELEASE_UNREADABLE`]); no entry is a release
/// ([`codes::NO_RELEASE`]). Each names `url`.
pub fn latest_in_index(
    home: &Path,
    url: &str,
    path: &str,
    transport: &dyn Transport,
    options: &Options,
) -> Result<IndexAnswer, StoreError> {
    check_home(home)?;
    let scratch = layout::downloads(home).join(unique("tmp-index-"));
    let fetch_options = codebase_fetch::Options {
        limits: options.limits.clone(),
        offline: options.offline,
    };
    let fetched = fetch_limited(
        url,
        &scratch,
        &fetch_options,
        transport,
        MAX_INDEX_BYTES,
        "MAX_INDEX_BYTES",
    );
    let bytes = fetched
        .map_err(|error| fetch_failed(&error, home, url))
        .and_then(|file| fs::read(&file.path).map_err(|e| io_error(home, "read", &file.path, &e)));
    if scratch.exists() {
        drop(fs::remove_dir_all(&scratch));
    }
    read_index(&bytes?, url, path)
}

/// [`latest_in_index`], from an answer kept under `cache/releases/` of the home when it is
/// younger than `max_age`, keeping the answer it asks for, as
/// [`crate::latest_release_cached`] does. The second value says whether the answer came from
/// the cache.
///
/// # Errors
///
/// Those of [`latest_in_index`].
pub fn latest_in_index_cached(
    home: &Path,
    url: &str,
    path: &str,
    transport: &dyn Transport,
    options: &Options,
    max_age: Duration,
) -> Result<(Release, bool), StoreError> {
    check_home(home)?;
    let file = cache_path(home, &format!("json-index\n{url}\n{path}"));
    let now = now();
    if let Some(name) = kept(&file, now, max_age)
        && let Some(release) = newest_release([name.as_str()], None)
    {
        return Ok((release, true));
    }
    let answer = latest_in_index(home, url, path, transport, options)?;
    keep(&file, now, &answer.release.tag);
    Ok((answer.release, false))
}

/// The newest release of the index `bytes`. The document is read as it is parsed, keeping
/// only the string under `path` of each entry (MIS-0034, NB-0049): no tree of the whole
/// document is built, so memory stays near the size of the document. Every value is still
/// parsed as JSON (numbers in range, strings valid), so what is not JSON is refused as before,
/// and a document that is not an array of objects is said so only once it is known to be JSON.
fn read_index(bytes: &[u8], url: &str, path: &str) -> Result<IndexAnswer, StoreError> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let index = IndexSeed { path }
        .deserialize(&mut deserializer)
        .and_then(|index| deserializer.end().map(|()| index))
        .map_err(|error| {
            index_unreadable(
                url,
                format!(
                    "the index {url} is not JSON: {}",
                    escape_control(&error.to_string())
                ),
            )
        })?;
    let Index {
        versions,
        entries,
        skipped,
        shape,
    } = index;
    match shape {
        Some(Shape::NotArray) => {
            return Err(index_unreadable(
                url,
                format!("the index {url} is not a JSON array"),
            ));
        }
        Some(Shape::NotObject(at)) => {
            return Err(index_unreadable(
                url,
                format!(
                    "the index {url} is not an array of objects: its entry {at} is not an object"
                ),
            ));
        }
        None => {}
    }
    let release = newest_release(versions.iter().map(String::as_str), None).ok_or_else(|| {
        let skipped_note = if skipped == 0 {
            String::new()
        } else {
            format!("; {skipped} of them have no string `{path}`")
        };
        StoreError::new(
            codes::NO_RELEASE,
            format!("the index {url} lists no release among its {entries} entries{skipped_note}"),
            "`latest` is the highest version `X.Y.Z` of the source without a pre-release part (docs/tools.md); an empty source, or one of pre-releases only, has none",
            "pin an exact version, or check `versions.url` and `versions.path` of the manifest",
            url,
            "versions.url",
        )
    })?;
    Ok(IndexAnswer { release, skipped })
}

/// What [`read_index`] keeps of a document that is JSON.
struct Index {
    /// The strings under `path`, in the order of the entries.
    versions: Vec<String>,
    /// The number of entries of the array.
    entries: usize,
    /// The objects without a string under `path`.
    skipped: usize,
    /// The first reason the document is not an array of objects, if any.
    shape: Option<Shape>,
}

/// Why a JSON document is not an array of objects.
enum Shape {
    NotArray,
    /// The position of the first entry that is not an object.
    NotObject(usize),
}

/// Reads a document as [`Index`].
struct IndexSeed<'p> {
    path: &'p str,
}

impl<'de> DeserializeSeed<'de> for IndexSeed<'_> {
    type Value = Index;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Index, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl IndexSeed<'_> {
    fn not_array() -> Index {
        Index {
            versions: Vec::new(),
            entries: 0,
            skipped: 0,
            shape: Some(Shape::NotArray),
        }
    }
}

impl<'de> Visitor<'de> for IndexSeed<'_> {
    type Value = Index;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON document")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Index, A::Error> {
        let mut index = Index {
            versions: Vec::new(),
            entries: 0,
            skipped: 0,
            shape: None,
        };
        while let Some(entry) = seq.next_element_seed(EntrySeed { path: self.path })? {
            match entry {
                Entry::Version(version) => index.versions.push(version),
                Entry::Skipped => index.skipped += 1,
                Entry::NotObject => {
                    if index.shape.is_none() {
                        index.shape = Some(Shape::NotObject(index.entries));
                    }
                }
            }
            index.entries += 1;
        }
        Ok(index)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Index, A::Error> {
        AnyValue.visit_map(map)?;
        Ok(Self::not_array())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Index, E> {
        Ok(Self::not_array())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Index, E> {
        Ok(Self::not_array())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Index, E> {
        Ok(Self::not_array())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Index, E> {
        Ok(Self::not_array())
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Index, E> {
        Ok(Self::not_array())
    }

    fn visit_unit<E: de::Error>(self) -> Result<Index, E> {
        Ok(Self::not_array())
    }
}

/// What [`read_index`] keeps of an entry.
enum Entry {
    /// An object with a string under `path` (the last one, when the key is given twice).
    Version(String),
    /// An object without a string under `path`.
    Skipped,
    /// Not an object.
    NotObject,
}

/// Reads an entry as [`Entry`].
struct EntrySeed<'p> {
    path: &'p str,
}

impl<'de> DeserializeSeed<'de> for EntrySeed<'_> {
    type Value = Entry;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Entry, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for EntrySeed<'_> {
    type Value = Entry;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entry, A::Error> {
        // A key given twice keeps its last value, as a whole-document parse does.
        let mut found = None;
        while let Some(is_path) = map.next_key_seed(KeySeed { path: self.path })? {
            if is_path {
                found = Some(map.next_value_seed(StringSeed)?);
            } else {
                map.next_value_seed(AnyValue)?;
            }
        }
        Ok(found.flatten().map_or(Entry::Skipped, Entry::Version))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Entry, A::Error> {
        AnyValue.visit_seq(seq)?;
        Ok(Entry::NotObject)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Entry, E> {
        Ok(Entry::NotObject)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Entry, E> {
        Ok(Entry::NotObject)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Entry, E> {
        Ok(Entry::NotObject)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Entry, E> {
        Ok(Entry::NotObject)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Entry, E> {
        Ok(Entry::NotObject)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Entry, E> {
        Ok(Entry::NotObject)
    }
}

/// Reads a key of an entry: whether it is `path`, compared after its escapes are decoded.
struct KeySeed<'p> {
    path: &'p str,
}

impl<'de> DeserializeSeed<'de> for KeySeed<'_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for KeySeed<'_> {
    type Value = bool;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a key")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<bool, E> {
        Ok(key == self.path)
    }
}

/// Reads the value under `path`: the string, or `None` for any other value, read whole.
struct StringSeed;

impl<'de> DeserializeSeed<'de> for StringSeed {
    type Value = Option<String>;

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StringSeed {
    type Value = Option<String>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Option<String>, E> {
        Ok(Some(text.to_owned()))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Option<String>, A::Error> {
        AnyValue.visit_map(map).map(|()| None)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Option<String>, A::Error> {
        AnyValue.visit_seq(seq).map(|()| None)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Option<String>, E> {
        Ok(None)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Option<String>, E> {
        Ok(None)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Option<String>, E> {
        Ok(None)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Option<String>, E> {
        Ok(None)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Option<String>, E> {
        Ok(None)
    }
}

/// Reads any JSON value and keeps nothing of it. Unlike `serde::de::IgnoredAny`, which
/// `serde_json` skips without checking its numbers, it parses every value as a whole-document
/// parse does (a number out of range is an error), so the same documents are JSON.
#[derive(Clone, Copy)]
struct AnyValue;

impl<'de> DeserializeSeed<'de> for AnyValue {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for AnyValue {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_key_seed(AnyValue)?.is_some() {
            map.next_value_seed(AnyValue)?;
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(AnyValue)?.is_some() {}
        Ok(())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }
}

fn index_unreadable(url: &str, what: String) -> StoreError {
    StoreError::new(
        codes::RELEASE_UNREADABLE,
        what,
        "the versions of a `json-index` source are the strings under `versions.path` in the objects of a JSON array",
        "check `versions.url` and `versions.path` of the manifest, or pin an exact version",
        url,
        "versions",
    )
}

/// An error of the request of an index; over [`MAX_INDEX_BYTES`], one that names the constant.
fn fetch_failed(error: &codebase_fetch::FetchError, home: &Path, url: &str) -> StoreError {
    if error.code() == codebase_fetch::codes::LIMIT_DOWNLOAD {
        return StoreError::new(
            codebase_fetch::codes::LIMIT_DOWNLOAD,
            format!(
                "the index {url} is over {MAX_INDEX_BYTES} bytes (limit `codebase_store::MAX_INDEX_BYTES`)"
            ),
            "an index is read whole into memory, so its size is limited, so that a hostile or broken server cannot exhaust it",
            "the limit is a constant of this version of Codebase: pin an exact version, or check `versions.url` of the manifest",
            url,
            "MAX_INDEX_BYTES",
        );
    }
    StoreError::from_fetch(error, home)
}

/// The latest release among the tags of the git repository at `url` (by [`newest_release`]
/// with the manifest's tag `template`, if it has one), which `list` lists: the caller runs `git
/// ls-remote` (`codebase-vcs`, which this crate does not reach). Offline, `list` is not called.
///
/// # Errors
///
/// Offline (`codebase_fetch::codes::OFFLINE`); the error of `list`, as it is; no tag is a
/// release ([`codes::NO_RELEASE`], naming `url`).
pub fn latest_in_tags(
    url: &str,
    template: Option<&str>,
    options: &Options,
    list: impl FnOnce() -> Result<Vec<String>, StoreError>,
) -> Result<Release, StoreError> {
    if options.offline {
        return Err(StoreError::new(
            codebase_fetch::codes::OFFLINE,
            format!("not listing the tags of {url}: the network is off"),
            "`CODEBASE_OFFLINE=1`, or an offline call, forbids any network access",
            "unset `CODEBASE_OFFLINE`, or pin an exact version",
            url,
            "CODEBASE_OFFLINE",
        ));
    }
    let names = list()?;
    newest_release(names.iter().map(String::as_str), template).ok_or_else(|| {
        let made = template.map_or_else(String::new, |template| {
            format!(" made by `{template}`")
        });
        StoreError::new(
            codes::NO_RELEASE,
            format!(
                "the repository {url} has no tag{made} that is a release among its {} tags",
                names.len()
            ),
            "`latest` is the highest version `X.Y.Z` of the source without a pre-release part (docs/tools.md); a repository without tags, or with pre-releases only, has none",
            "pin an exact version, or check `versions.url` of the manifest",
            url,
            "versions.url",
        )
    })
}

/// [`latest_in_tags`], from an answer kept under `cache/releases/` of the home when it is
/// younger than `max_age` (then `list` is not called, offline included), keeping the answer
/// it asks for, as [`crate::latest_release_cached`] does. The second value says whether the
/// answer came from the cache.
///
/// # Errors
///
/// Those of [`latest_in_tags`].
pub fn latest_in_tags_cached(
    home: &Path,
    url: &str,
    template: Option<&str>,
    options: &Options,
    max_age: Duration,
    list: impl FnOnce() -> Result<Vec<String>, StoreError>,
) -> Result<(Release, bool), StoreError> {
    check_home(home)?;
    let file = cache_path(home, &format!("git-tags\n{url}"));
    let now = now();
    // The template may have changed since: the version is read from the tag again.
    if let Some(name) = kept(&file, now, max_age)
        && let Some(release) = newest_release([name.as_str()], template)
    {
        return Ok((release, true));
    }
    let release = latest_in_tags(url, template, options, list)?;
    keep(&file, now, &release.tag);
    Ok((release, false))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{latest_in_tags, latest_in_tags_cached, newest_release, read_index};
    use crate::error::{StoreError, codes};
    use crate::install::Options;

    fn newest(names: &[&str], template: Option<&str>) -> Option<(String, String)> {
        newest_release(names.iter().copied(), template).map(|r| (r.tag, r.version))
    }

    fn pair(tag: &str, version: &str) -> Option<(String, String)> {
        Some((tag.to_owned(), version.to_owned()))
    }

    #[test]
    fn the_newest_stable_version_wins_whatever_the_order_of_the_source() {
        let names = [
            "v27.0.0-alpha.0.2.0",
            "v26.0.0-rc.1",
            "v25.2.0",
            "v24.22.3",
            "v25.10.0",
            "v25.9.1",
        ];
        assert_eq!(newest(&names, None), pair("v25.10.0", "25.10.0"));
        // Numbers are compared as numbers, not as text.
        assert_eq!(
            newest(&["1.9.0", "1.10.0", "1.2.0"], None),
            pair("1.10.0", "1.10.0")
        );
        assert_eq!(newest(&["9.0.0", "10.0.0"], None), pair("10.0.0", "10.0.0"));
    }

    #[test]
    fn a_leading_v_is_removed_and_nothing_else_is_rewritten() {
        assert_eq!(newest(&["v1.2.3"], None), pair("v1.2.3", "1.2.3"));
        assert_eq!(newest(&["1.2.3"], None), pair("1.2.3", "1.2.3"));
        for not_a_release in [
            "V1.2.3",
            "vv1.2.3",
            "release-1.2.3",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.02.3",
            "1.2.x",
            "1..2",
            "1.2.3.",
            "latest",
            "",
            "v",
        ] {
            assert_eq!(newest(&[not_a_release], None), None, "{not_a_release:?}");
        }
    }

    #[test]
    fn a_pre_release_is_never_chosen() {
        assert_eq!(
            newest(&["2.0.0-rc.1", "2.0.0-alpha", "1.9.9"], None),
            pair("1.9.9", "1.9.9")
        );
        // A `-` after the core numbers, in the build metadata too, is not a release.
        assert_eq!(
            newest(&["2.0.0+build-1", "1.0.0"], None),
            pair("1.0.0", "1.0.0")
        );
        assert_eq!(newest(&["v2.0.0-rc.1", "v2.0.0-beta"], None), None);
    }

    #[test]
    fn build_metadata_is_ignored_for_order_and_loses_to_the_same_version_without_it() {
        assert_eq!(
            newest(&["1.2.3+b.2", "1.2.3", "1.2.3+b.1"], None),
            pair("1.2.3", "1.2.3")
        );
        assert_eq!(
            newest(&["1.2.3", "1.2.3+b.1"], None),
            pair("1.2.3", "1.2.3")
        );
        // A higher version with build metadata beats a lower one without.
        assert_eq!(
            newest(&["1.2.3", "1.2.4+b.1"], None),
            pair("1.2.4+b.1", "1.2.4+b.1")
        );
        // Between two equal versions that both have it, the first by byte order: the choice
        // does not depend on the order of the source.
        assert_eq!(
            newest(&["1.2.3+b.2", "1.2.3+b.1"], None),
            pair("1.2.3+b.1", "1.2.3+b.1")
        );
        assert_eq!(
            newest(&["1.2.3+b.1", "1.2.3+b.2"], None),
            pair("1.2.3+b.1", "1.2.3+b.1")
        );
    }

    #[test]
    fn an_empty_or_all_pre_release_source_has_no_latest() {
        assert_eq!(newest(&[], None), None);
        assert_eq!(
            newest(&["1.0.0-rc.1", "v2.0.0-alpha.1", "next"], None),
            None
        );
    }

    #[test]
    fn a_template_keeps_only_its_own_tags() {
        let tags = [
            "bun-v1.1.0",
            "bun-v1.2.0",
            "bun-v1.3.0-canary.1",
            "v9.9.9",
            "9.9.9",
            "bun-v1.2.0^{}",
            "bun-1.5.0",
        ];
        assert_eq!(
            newest(&tags, Some("bun-v{version}")),
            pair("bun-v1.2.0", "1.2.0")
        );
        assert_eq!(
            newest(&["acme-1.0.0-final"], Some("acme-{version}-final")),
            pair("acme-1.0.0-final", "1.0.0")
        );
        assert_eq!(newest(&tags, Some("none-{version}")), None);
        // A template without `{version}` matches nothing.
        assert_eq!(newest(&tags, Some("bun-v")), None);
    }

    /// MIS-0032: the kinds of tags Bun's repository holds besides its releases (NB-0049).
    #[test]
    fn the_bun_template_skips_the_other_tags_of_the_repository() {
        let tags = [
            "v0.1.1",
            "canary",
            "bun-build-8",
            "bun-v1.4.4",
            "bun-v1.4.5",
            "bun-v1.5.0-canary.1",
        ];
        assert_eq!(
            newest(&tags, Some("bun-v{version}")),
            pair("bun-v1.4.5", "1.4.5")
        );
        // Without the template, the old `v0.1.1` is the only tag that is a version.
        assert_eq!(newest(&tags, None), pair("v0.1.1", "0.1.1"));
    }

    /// MIS-0034 H2 (NB-0049): a core number above `u64::MAX` is ranked by its value, not
    /// dropped: by its length, then its bytes (a leading zero is refused, so a longer number is
    /// a larger one).
    #[test]
    fn a_core_number_above_u64_is_ranked_by_its_value() {
        let huge = "99999999999999999999.0.0";
        assert_eq!(newest(&[huge, "1.0.0"], None), pair(huge, huge));
        assert_eq!(newest(&["1.0.0", huge], None), pair(huge, huge));
        assert_eq!(
            newest(&["v99999999999999999999.0.0", "v1.0.0"], None),
            pair("v99999999999999999999.0.0", huge)
        );
        // Just above `u64::MAX` against `u64::MAX`, and against a longer number.
        assert_eq!(
            newest(
                &["18446744073709551616.0.0", "18446744073709551615.0.0"],
                None
            ),
            pair("18446744073709551616.0.0", "18446744073709551616.0.0")
        );
        assert_eq!(
            newest(&["18446744073709551616.0.0", huge], None),
            pair(huge, huge)
        );
        // In the minor and the patch numbers too.
        assert_eq!(
            newest(&["1.99999999999999999999.0", "1.2.0"], None),
            pair("1.99999999999999999999.0", "1.99999999999999999999.0")
        );
        assert_eq!(
            newest(&["1.2.3", "1.2.99999999999999999999"], None),
            pair("1.2.99999999999999999999", "1.2.99999999999999999999")
        );
        // A leading zero is still refused, whatever the length.
        assert_eq!(
            newest(&["099999999999999999999.0.0", "1.0.0"], None),
            pair("1.0.0", "1.0.0")
        );
        // Through a template, and in an index.
        assert_eq!(
            newest(
                &["bun-v1.4.5", "bun-v99999999999999999999.0.0"],
                Some("bun-v{version}")
            ),
            pair("bun-v99999999999999999999.0.0", huge)
        );
        let index = br#"[{"version": "v1.0.0"}, {"version": "v99999999999999999999.0.0"}]"#;
        let read = read_index(index, "https://acme.example/index.json", "version");
        assert_eq!(read.ok().map(|a| a.release.version), Some(huge.to_owned()));
    }

    /// MIS-0034 H4 (NB-0050): with a template, the version is what `{version}` matched, no `v`
    /// removed; without one, a leading `v` is removed as before.
    #[test]
    fn a_template_says_where_the_version_starts_and_no_v_is_removed_after_it() {
        let template = Some("bun-v{version}");
        assert_eq!(
            newest(&["bun-v1.4.5", "bun-vv9.9.9"], template),
            pair("bun-v1.4.5", "1.4.5")
        );
        assert_eq!(newest(&["bun-vv9.9.9"], template), None);
        assert_eq!(newest(&["v1.2.3"], Some("{version}")), None);
        assert_eq!(
            newest(&["v1.2.3"], Some("v{version}")),
            pair("v1.2.3", "1.2.3")
        );
        // Without a template the leading `v` is removed, in tags and in an index.
        assert_eq!(newest(&["v24.22.3"], None), pair("v24.22.3", "24.22.3"));
        let index = br#"[{"version": "v24.22.3"}, {"version": "v24.22.3-rc.1"}]"#;
        let read = read_index(index, "https://acme.example/index.json", "version");
        assert_eq!(
            read.ok().map(|a| (a.release.tag, a.release.version)),
            Some(("v24.22.3".to_owned(), "24.22.3".to_owned()))
        );
    }

    /// MIS-0034 H3: what the index reader keeps of an entry is the string under `path`; the
    /// other values, however nested, are read and passed over, and a value under `path` that is
    /// not a string (an object, an array) is skipped and counted. A key given twice keeps its
    /// last value, as the whole-document parse did.
    #[test]
    fn an_index_entry_keeps_only_the_string_under_its_key() {
        let url = "https://acme.example/index.json";
        let index = br#"[
            {"files": ["a", {"b": [1, 2.5, null, true]}], "version": "v1.0.0", "lts": {"x": "9.9.9"}},
            {"version": {"inner": "v8.0.0"}},
            {"version": ["v7.0.0"]},
            {"version": "v6.0.0", "version": "v2.0.0"},
            {"version": "v1.5.0"}
        ]"#;
        let Ok(answer) = read_index(index, url, "version") else {
            panic!("the index was not read");
        };
        assert_eq!(answer.release.tag, "v2.0.0");
        assert_eq!(answer.skipped, 2);
        // An escaped key is the key it names, compared once its escapes are decoded: `\u006e`
        // is `n` (MIS-0036 L3, NB-0055). The same entry with the key written plainly ranks
        // lower, so only the escaped key can give `3.0.0`.
        let escaped = br#"[{"versio\u006e": "3.0.0"}, {"version": "1.0.0"}]"#;
        assert_eq!(
            read_index(escaped, url, "version")
                .ok()
                .map(|a| (a.release.version, a.skipped)),
            Some(("3.0.0".to_owned(), 0))
        );
        // JSON that is not valid after a non-object entry is said to be not JSON, as the
        // whole-document parse said; so is a number out of range in a value passed over.
        for (bytes, what) in [
            (&b"[1, "[..], "is not JSON"),
            (&br#"[{"version": "1.0.0", "x": 1e400}]"#[..], "is not JSON"),
            (&br#"[{"version": "1.0.0"}, 2] x"#[..], "is not JSON"),
            // A byte-order mark is not removed (docs/tools.md, MIS-0034 H5).
            (
                &b"\xef\xbb\xbf[{\"version\": \"1.0.0\"}]"[..],
                "is not JSON",
            ),
            (
                &br#"[{"version": "1.0.0"}, 2]"#[..],
                "its entry 1 is not an object",
            ),
        ] {
            let Err(error) = read_index(bytes, url, "version") else {
                panic!("{:?} was read", String::from_utf8_lossy(bytes));
            };
            assert_eq!(error.code(), "CBK-0501", "{}", error.render());
            assert!(error.diagnostic().what.contains(what), "{}", error.render());
        }
    }

    /// MIS-0036 L3 (NB-0055): the index reader passes numbers over through `deserialize_any`,
    /// which gives the same answers as a whole-document parse only while `serde_json`'s
    /// `arbitrary_precision` feature is off in the workspace. With it on, a number reaches the
    /// visitors as a map: an entry that is a number would be read as an object, and a number
    /// out of range would be accepted. This test fails if the feature is ever turned on.
    #[test]
    fn the_index_reader_needs_serde_json_without_arbitrary_precision() {
        let url = "https://acme.example/index.json";
        // A number out of range anywhere is not JSON; an entry that is a number is not an
        // object.
        for (bytes, what) in [
            (&br#"[{"version": "1.0.0", "x": 1e400}]"#[..], "is not JSON"),
            (
                &br#"[{"version": "1.0.0", "x": [-1e400]}]"#[..],
                "is not JSON",
            ),
            (
                &br#"[{"version": "1.0.0"}, 7]"#[..],
                "its entry 1 is not an object",
            ),
            (
                &br#"[{"version": "1.0.0"}, 1.5]"#[..],
                "its entry 1 is not an object",
            ),
        ] {
            let Err(error) = read_index(bytes, url, "version") else {
                panic!("{:?} was read", String::from_utf8_lossy(bytes));
            };
            assert_eq!(error.code(), "CBK-0501", "{}", error.render());
            assert!(error.diagnostic().what.contains(what), "{}", error.render());
        }
        // A number under the key is not a string version: skipped and counted, never read as
        // the text of the number.
        let Ok(answer) = read_index(
            br#"[{"version": 3.0}, {"version": 12345678901234567890123}, {"version": "1.0.0"}]"#,
            url,
            "version",
        ) else {
            panic!("the index was not read");
        };
        assert_eq!(answer.release.version, "1.0.0");
        assert_eq!(answer.skipped, 2);
    }

    /// MIS-0036 L4 (NB-0049): build metadata that is not semantic versioning's (dot-separated,
    /// non-empty identifiers of `[0-9A-Za-z-]`) is not a candidate, like a pre-release.
    #[test]
    fn build_metadata_outside_semver_is_not_a_candidate() {
        for odd in [
            "2.0.0+a+b",
            "2.0.0+a_b",
            "2.0.0+a b",
            "2.0.0+\u{e9}",
            "v2.0.0+a+b",
        ] {
            assert_eq!(
                newest(&[odd, "1.0.0"], None),
                pair("1.0.0", "1.0.0"),
                "{odd}"
            );
            assert_eq!(newest(&[odd], None), None, "{odd}");
        }
        assert_eq!(
            newest(&["bun-v2.0.0+a+b", "bun-v1.0.0"], Some("bun-v{version}")),
            pair("bun-v1.0.0", "1.0.0")
        );
        // Semantic versioning's build metadata is still a candidate.
        assert_eq!(
            newest(&["1.0.0+build.7", "0.9.0"], None),
            pair("1.0.0+build.7", "1.0.0+build.7")
        );
        assert_eq!(
            newest(&["1.0.0+Build.07.x9Z", "0.9.0"], None),
            pair("1.0.0+Build.07.x9Z", "1.0.0+Build.07.x9Z")
        );
    }

    #[test]
    fn an_index_is_an_array_of_objects_whose_key_holds_the_version() {
        let index = br#"[
            {"version": "v3.0.0-alpha.1", "lts": false},
            {"version": "v2.10.0+build.7"},
            {"version": "v2.10.0"},
            {"date": "2026-11-30"},
            {"version": 2},
            {"version": "v2.9.1", "lts": "Argon"},
            {"version": null}
        ]"#;
        let Ok(answer) = read_index(index, "https://acme.example/index.json", "version") else {
            panic!("the index was not read");
        };
        assert_eq!(answer.release.tag, "v2.10.0");
        assert_eq!(answer.release.version, "2.10.0");
        assert_eq!(
            answer.skipped, 3,
            "a missing key or a value that is not a string"
        );
        // The key is a name, not a path: a dotted name is looked up as it is written.
        let dotted = br#"[{"a": {"b": "1.0.0"}, "a.b": "2.0.0"}]"#;
        let read = read_index(dotted, "https://acme.example/i.json", "a.b");
        assert_eq!(
            read.ok().map(|a| a.release.version),
            Some("2.0.0".to_owned())
        );
    }

    #[test]
    fn an_index_that_is_not_an_array_of_objects_or_has_no_release_is_an_error_naming_it() {
        let url = "https://acme.example/index.json";
        for (bytes, code) in [
            (&b"{}"[..], "CBK-0501"),
            (&b"not json"[..], "CBK-0501"),
            (&b"[1, 2]"[..], "CBK-0501"),
            (&br#"[{"version": "1.0.0"}, "2.0.0"]"#[..], "CBK-0501"),
            (&b"[]"[..], "CBK-0502"),
            (
                &br#"[{"version": "v1.0.0-rc.1"}, {"version": "2.0.0-alpha"}]"#[..],
                "CBK-0502",
            ),
            (&br#"[{"other": "1.0.0"}]"#[..], "CBK-0502"),
        ] {
            let Err(error) = read_index(bytes, url, "version") else {
                panic!("{:?} was read", String::from_utf8_lossy(bytes));
            };
            assert_eq!(error.code(), code, "{}", error.render());
            assert!(error.diagnostic().what.contains(url), "{}", error.render());
        }
    }

    const GIT_URL: &str = "https://git.acme.example/acme.git";

    fn listed(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_tags_of_a_repository_give_their_newest_stable_version() {
        let options = Options::default();
        let tags = listed(&["bun-v1.1.0", "bun-v1.2.0", "bun-v1.3.0-canary.1", "v9.9.9"]);
        let release = latest_in_tags(GIT_URL, Some("bun-v{version}"), &options, || {
            Ok(tags.clone())
        });
        assert_eq!(
            release.ok().map(|r| (r.tag, r.version)),
            Some(("bun-v1.2.0".to_owned(), "1.2.0".to_owned()))
        );
        // Without a template a tag is taken whole, its `v` removed.
        let release = latest_in_tags(GIT_URL, None, &options, || Ok(tags.clone()));
        assert_eq!(
            release.ok().map(|r| (r.tag, r.version)),
            Some(("v9.9.9".to_owned(), "9.9.9".to_owned()))
        );
        // MIS-0034: a version above `u64::MAX` among the tags is ranked by its value, and a
        // `v` after the template is not removed.
        let more = listed(&["v1.0.0", "v99999999999999999999.0.0"]);
        let release = latest_in_tags(GIT_URL, None, &options, || Ok(more.clone()));
        assert_eq!(
            release.ok().map(|r| r.version),
            Some("99999999999999999999.0.0".to_owned())
        );
        let doubled = listed(&["bun-v1.4.5", "bun-vv9.9.9"]);
        let release = latest_in_tags(GIT_URL, Some("bun-v{version}"), &options, || {
            Ok(doubled.clone())
        });
        assert_eq!(release.ok().map(|r| r.version), Some("1.4.5".to_owned()));
        // No release among the tags: an error naming the repository.
        for none in [
            listed(&[]),
            listed(&["v2.0.0-rc.1", "latest", "bun-v1.0.0"]),
        ] {
            let Err(error) = latest_in_tags(GIT_URL, None, &options, || Ok(none.clone())) else {
                panic!("{none:?} has a release");
            };
            assert_eq!(error.code(), codes::NO_RELEASE, "{}", error.render());
            assert!(
                error.diagnostic().what.contains(GIT_URL),
                "{}",
                error.render()
            );
        }
        // An error of the listing is returned as it is.
        let failed = StoreError::new(codes::IO, "listing failed", "", "", GIT_URL, "");
        let Err(error) = latest_in_tags(GIT_URL, None, &options, || Err(failed.clone())) else {
            panic!("the listing failed");
        };
        assert_eq!(error, failed);
    }

    #[test]
    fn offline_the_tags_are_not_listed() {
        let options = Options {
            offline: true,
            ..Options::default()
        };
        let mut called = false;
        let result = latest_in_tags(GIT_URL, None, &options, || {
            called = true;
            Ok(listed(&["1.0.0"]))
        });
        assert!(!called, "offline, `git ls-remote` is not run");
        assert_eq!(
            result.err().map(|e| e.code()),
            Some(codebase_fetch::codes::OFFLINE)
        );
    }

    #[test]
    fn the_answer_of_the_tags_is_kept_and_used_offline() {
        let home = std::env::temp_dir().join(format!("cbk-tags-cache-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&home));
        let day = Duration::from_secs(86_400);
        let online = Options::default();
        let first = latest_in_tags_cached(&home, GIT_URL, None, &online, day, || {
            Ok(listed(&["v1.0.0", "v1.1.0"]))
        });
        assert_eq!(
            first.ok().map(|(r, cached)| (r.version, cached)),
            Some(("1.1.0".to_owned(), false))
        );
        let mut called = false;
        let offline = Options {
            offline: true,
            ..Options::default()
        };
        let second = latest_in_tags_cached(&home, GIT_URL, None, &offline, day, || {
            called = true;
            Ok(listed(&["v2.0.0"]))
        });
        assert!(!called, "a kept answer is used");
        assert_eq!(
            second.ok().map(|(r, cached)| (r.tag, r.version, cached)),
            Some(("v1.1.0".to_owned(), "1.1.0".to_owned(), true))
        );
        // Another repository has its own answer.
        let other = latest_in_tags_cached(
            &home,
            "https://git.acme.example/other.git",
            None,
            &online,
            day,
            || Ok(listed(&["3.0.0"])),
        );
        assert_eq!(
            other.ok().map(|(r, cached)| (r.version, cached)),
            Some(("3.0.0".to_owned(), false))
        );
        drop(std::fs::remove_dir_all(&home));
    }
}
