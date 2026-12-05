//! The remote level of the task cache (MIS-0070, DEC-0026, DEC-0027, `docs/remote-cache.md`).
//!
//! The local store stays the only place a restore reads. On a local miss the remote is asked for
//! the record of the key; a record that comes is written to the local store, blob by blob, each
//! checked against its digest, and the lookup is made again, so that every check of a local hit
//! (the preimage hashes to the key, every blob is whole, the restore plan) applies to what the
//! remote said. After a miss that ran and was stored, the record and its blobs are uploaded when
//! this run may write (a trusted ref), the record last. A remote that fails never fails the run:
//! the first failure that says the server is not usable turns the level off for the rest of it.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use codebase_broker::{RemoteConfig, RemoteWrite};
use codebase_cache::key::Sum;
use codebase_cache::record::{ActionResult, Digest, action_for_key};
use codebase_cache::store::{Store, blobs_named};
use codebase_remote::{Config, Error, Remote, Secret};

/// A blob this size or smaller travels in a batch.
const SMALL: u64 = 1024 * 1024;

/// The most bytes one remote record may make this machine store, in all and for one blob: the
/// bound of a record of the local store (`Limits::record`).
const PULL_LIMIT: u64 = 4 * 1024 * 1024 * 1024;

/// The most blobs one remote record may name.
const PULL_BLOBS: usize = 100_000;

/// The blobs a batch read answered, each with its bytes or `None` when the server lacks it.
type Batch = Vec<(Digest, Option<Vec<u8>>)>;

/// The calls of the remote that the run makes; [`Remote`] implements them, a test gives its own.
pub(super) trait Backend {
    fn can_update(&self) -> Result<bool, Error>;
    fn get(&self, action: &Digest) -> Result<Option<ActionResult>, Error>;
    fn update(&self, action: &Digest, result: &ActionResult) -> Result<(), Error>;
    fn missing(&self, digests: &[Digest]) -> Result<Vec<Digest>, Error>;
    fn put_small(&self, blobs: &[(Digest, Vec<u8>)]) -> Result<(), Error>;
    fn put_file(&self, digest: &Digest, path: &Path) -> Result<(), Error>;
    fn read_small(&self, digests: &[Digest]) -> Result<Batch, Error>;
    fn fetch(&self, digest: &Digest, out: &mut dyn Write, max: u64) -> Result<(), Error>;
}

impl Backend for Remote {
    fn can_update(&self) -> Result<bool, Error> {
        Ok(self.capabilities()?.action_cache_update)
    }
    fn get(&self, action: &Digest) -> Result<Option<ActionResult>, Error> {
        self.get_action_result(action)
    }
    fn update(&self, action: &Digest, result: &ActionResult) -> Result<(), Error> {
        self.update_action_result(action, result)
    }
    fn missing(&self, digests: &[Digest]) -> Result<Vec<Digest>, Error> {
        self.find_missing(digests)
    }
    fn put_small(&self, blobs: &[(Digest, Vec<u8>)]) -> Result<(), Error> {
        self.upload_blobs(blobs)
    }
    fn put_file(&self, digest: &Digest, path: &Path) -> Result<(), Error> {
        let path = path.to_path_buf();
        self.upload_stream(digest, &move || {
            Ok(Box::new(File::open(&path)?) as Box<dyn Read + Send>)
        })
    }
    fn read_small(&self, digests: &[Digest]) -> Result<Batch, Error> {
        self.read_blobs(digests)
    }
    fn fetch(&self, digest: &Digest, out: &mut dyn Write, max: u64) -> Result<(), Error> {
        self.download_blob(digest, out, max)
    }
}

/// What a run decided about writing, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Trust {
    Writes,
    /// Reads only; the reason is said once, with no secret in it.
    ReadsOnly(String),
}

/// The ref a run is on: in GitHub Actions `GITHUB_REF`, and none for a `pull_request` event;
/// elsewhere the full name of the branch `HEAD` is on, none when it is detached.
pub(super) fn current_ref(
    env: &dyn Fn(&str) -> Option<String>,
    branch: &dyn Fn() -> Option<String>,
) -> Option<String> {
    if env("GITHUB_ACTIONS").as_deref() == Some("true") {
        if env("GITHUB_EVENT_NAME").is_some_and(|event| event.starts_with("pull_request")) {
            return None;
        }
        return env("GITHUB_REF").filter(|name| !name.is_empty());
    }
    branch()
        .filter(|name| !name.is_empty())
        .map(|name| format!("refs/heads/{name}"))
}

/// Whether a run on `current` may write, by the `[remote]` table.
pub(super) fn trust(config: &RemoteConfig, current: Option<&str>) -> Trust {
    if config.write == RemoteWrite::Never {
        return Trust::ReadsOnly("`write = \"never\"`".to_owned());
    }
    match current {
        Some(name) if config.trusted_refs.iter().any(|trusted| trusted == name) => Trust::Writes,
        Some(name) => Trust::ReadsOnly(format!(
            "`{}` is not in `trusted_refs`",
            codebase_store::escape_control(name)
        )),
        None => Trust::ReadsOnly("this run is on no trusted ref".to_owned()),
    }
}

/// The remote level of a run.
pub(super) struct Level {
    backend: Box<dyn Backend>,
    write: bool,
    /// A failure said the server is not usable: nothing more is asked of it in this run.
    off: bool,
    /// Whether the server says that the action cache can be updated, once asked.
    can_update: Option<bool>,
    restored: u64,
    uploaded: u64,
    failed: u64,
}

static SPOOL: AtomicU64 = AtomicU64::new(0);

impl Level {
    pub(super) fn new(backend: Box<dyn Backend>, write: bool) -> Self {
        Self {
            backend,
            write,
            off: false,
            can_update: None,
            restored: 0,
            uploaded: 0,
            failed: 0,
        }
    }

    /// The level of the machine configuration: `None` (and the line to say) when it cannot be
    /// made. The value of the authorization is read here and goes nowhere but the client.
    pub(super) fn from_config(
        config: &RemoteConfig,
        env: &dyn Fn(&str) -> Option<String>,
        trust: &Trust,
    ) -> Result<Self, String> {
        let mut client = Config::new(config.endpoint.clone());
        client.instance_name.clone_from(&config.instance);
        if let Some(name) = &config.authorization_env {
            let Some(value) = env(name).filter(|value| !value.is_empty()) else {
                return Err(format!(
                    "codebase: the remote cache is off for this run: `authorization_env` names `{name}`, which is not set (docs/remote-cache.md)\n"
                ));
            };
            client.authorization = Some(Secret::new(value));
        }
        let remote = Remote::connect(&client).map_err(|error| {
            format!(
                "codebase: the remote cache is off for this run: {error} (docs/remote-cache.md)\n"
            )
        })?;
        Ok(Self::new(Box::new(remote), *trust == Trust::Writes))
    }

    /// The line said once at the start.
    pub(super) fn start_line(&self, trust: &Trust) -> String {
        match trust {
            Trust::Writes => {
                "codebase: the remote cache is on, reading and writing (docs/remote-cache.md)\n"
                    .to_owned()
            }
            Trust::ReadsOnly(why) => format!(
                "codebase: the remote cache is on, reading only: {why} (docs/remote-cache.md)\n"
            ),
        }
    }

    /// The line said at the end of a run that used it.
    pub(super) fn end_line(&self) -> Option<String> {
        if self.restored + self.uploaded + self.failed == 0 {
            return None;
        }
        let failed = if self.failed > 0 {
            format!(", {} failed", self.failed)
        } else {
            String::new()
        };
        Some(format!(
            "codebase: remote cache: {} restored, {} uploaded{failed}\n",
            self.restored, self.uploaded
        ))
    }

    /// A failure of a call: the line to say. A server that is not usable ends the level for the
    /// run; a refused write only ends the writes.
    fn fail(&mut self, error: &Error, writing: bool) -> String {
        self.failed += 1;
        let what = match error {
            Error::Denied(_) if writing => {
                self.write = false;
                "the remote cache refused the write, so this run reads only"
            }
            Error::Unavailable(_) | Error::Denied(_) | Error::Unsupported(_) | Error::Config(_) => {
                self.off = true;
                "the remote cache is off for the rest of this run, which uses the local cache only"
            }
            Error::Corrupt(_) | Error::Failed(..) | Error::Io(_) => {
                "an answer of the remote cache was not used"
            }
        };
        format!(
            "codebase: warning: {what}: {}; see docs/remote-cache.md\n",
            codebase_store::escape_control(&error.to_string())
        )
    }

    /// Asks the remote for the record of `key` and, when it holds one that is whole, writes it
    /// and its blobs to `store`. `true` when the store now holds a record to look up again; the
    /// lookup is the local one, which checks everything.
    pub(super) fn pull(&mut self, store: &Store, key: &Sum, lines: &mut Vec<String>) -> bool {
        if self.off {
            return false;
        }
        let parts = action_for_key(key);
        let record = match self.backend.get(&parts.action_digest) {
            Ok(Some(record)) => record,
            Ok(None) => return false,
            Err(error) => {
                lines.push(self.fail(&error, false));
                return false;
            }
        };
        match self.fill(store, key, &record) {
            Ok(()) => {
                self.restored += 1;
                true
            }
            Err(Failure::Remote(error)) => {
                lines.push(self.fail(&error, false));
                false
            }
            Err(Failure::Refused(why)) => {
                self.failed += 1;
                lines.push(format!(
                    "codebase: warning: the remote cache gave a record that was not used: {why}; the task runs; see docs/remote-cache.md\n"
                ));
                false
            }
        }
    }

    fn fill(&mut self, store: &Store, key: &Sum, record: &ActionResult) -> Result<(), Failure> {
        let mut wanted: Vec<Digest> = Vec::new();
        let mut seen = HashSet::new();
        let mut total = 0_u64;
        for digest in blobs_named(record) {
            let size = u64::try_from(digest.size_bytes)
                .map_err(|_| Failure::refused("a blob has a negative size"))?;
            if store.blob_file(&digest).is_none() && !is_digest(&digest) {
                return Err(Failure::refused("it names something that is no digest"));
            }
            if !seen.insert(digest.hash.clone()) {
                continue;
            }
            total = total.saturating_add(size);
            if size > PULL_LIMIT || total > PULL_LIMIT || seen.len() > PULL_BLOBS {
                return Err(Failure::refused("it is over the bounds of a record"));
            }
            if store.blob_file(&digest).is_none() {
                wanted.push(digest);
            }
        }
        let (small, large): (Vec<Digest>, Vec<Digest>) = wanted
            .into_iter()
            .partition(|digest| u64::try_from(digest.size_bytes).is_ok_and(|n| n <= SMALL));
        let mut large = large;
        if !small.is_empty() {
            match self.backend.read_small(&small) {
                Ok(found) => {
                    for (digest, bytes) in found {
                        let Some(bytes) = bytes else {
                            return Err(Failure::refused("a blob it names is missing"));
                        };
                        let stored = store
                            .put_bytes(&bytes)
                            .map_err(|problem| Failure::refused(&problem.what))?;
                        if stored != digest {
                            return Err(Failure::refused("a blob is not the one it names"));
                        }
                    }
                }
                // A server whose batch limit is below `SMALL`: one by one.
                Err(Error::Unsupported(_)) => large.extend(small),
                Err(error) => return Err(Failure::Remote(error)),
            }
        }
        for digest in large {
            self.fetch_one(store, &digest)?;
        }
        store
            .put_record(key, record)
            .map_err(|problem| Failure::refused(&problem.what))
    }

    /// One blob, into a file of the store's `tmp/`, then into the store by its digest.
    fn fetch_one(&mut self, store: &Store, digest: &Digest) -> Result<(), Failure> {
        let size = u64::try_from(digest.size_bytes).unwrap_or(0);
        let dir = store.root().join("tmp");
        fs::create_dir_all(&dir).map_err(|e| Failure::refused(&e.to_string()))?;
        let spool = dir.join(format!(
            "remote-{}-{}",
            std::process::id(),
            SPOOL.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            let mut file = File::create(&spool).map_err(|e| Failure::refused(&e.to_string()))?;
            self.backend
                .fetch(digest, &mut file, size)
                .map_err(Failure::Remote)?;
            file.flush().map_err(|e| Failure::refused(&e.to_string()))?;
            drop(file);
            let mut file = File::open(&spool).map_err(|e| Failure::refused(&e.to_string()))?;
            let stored = store
                .put_reader(&mut file, size)
                .map_err(|problem| Failure::refused(&problem.what))?;
            if stored == *digest {
                Ok(())
            } else {
                Err(Failure::refused("a blob is not the one it names"))
            }
        })();
        fs::remove_file(&spool).ok();
        result
    }

    /// Uploads a record that was just stored locally, when this run may write: the action, the
    /// blobs the server lacks, and the record last.
    pub(super) fn push(
        &mut self,
        store: &Store,
        key: &Sum,
        record: &ActionResult,
        lines: &mut Vec<String>,
    ) {
        if self.off || !self.write {
            return;
        }
        let allowed = match self.can_update {
            Some(allowed) => allowed,
            None => match self.backend.can_update() {
                Ok(allowed) => {
                    self.can_update = Some(allowed);
                    if !allowed {
                        lines.push(
                            "codebase: warning: the remote cache does not accept writes: this run reads only; see docs/remote-cache.md\n"
                                .to_owned(),
                        );
                    }
                    allowed
                }
                Err(error) => {
                    lines.push(self.fail(&error, false));
                    return;
                }
            },
        };
        if !allowed {
            self.write = false;
            return;
        }
        match self.upload(store, key, record) {
            Ok(()) => self.uploaded += 1,
            Err(Failure::Remote(error)) => lines.push(self.fail(&error, true)),
            Err(Failure::Refused(why)) => {
                self.failed += 1;
                lines.push(format!(
                    "codebase: warning: a record was not uploaded to the remote cache: {why}; see docs/remote-cache.md\n"
                ));
            }
        }
    }

    fn upload(&self, store: &Store, key: &Sum, record: &ActionResult) -> Result<(), Failure> {
        let parts = action_for_key(key);
        let mut small = parts.blobs();
        let mut asked: Vec<Digest> = small.iter().map(|(digest, _)| digest.clone()).collect();
        let named = blobs_named(record);
        asked.extend(named.iter().cloned());
        let mut seen = HashSet::new();
        asked.retain(|digest| seen.insert(digest.hash.clone()));
        let lacking = self.backend.missing(&asked).map_err(Failure::Remote)?;
        let lacking: HashSet<String> = lacking.into_iter().map(|digest| digest.hash).collect();
        small.retain(|(digest, _)| lacking.contains(&digest.hash));
        let mut files: Vec<(Digest, std::path::PathBuf)> = Vec::new();
        for digest in named {
            if !lacking.contains(&digest.hash) || small.iter().any(|(d, _)| d.hash == digest.hash) {
                continue;
            }
            let size = u64::try_from(digest.size_bytes).unwrap_or(u64::MAX);
            if size <= SMALL {
                let bytes = store
                    .read_bytes(&digest, SMALL)
                    .map_err(|_| Failure::refused("a local blob could not be read"))?;
                small.push((digest, bytes));
            } else if let Some(path) = store.blob_file(&digest) {
                files.push((digest, path));
            } else {
                return Err(Failure::refused("a local blob is missing"));
            }
        }
        if !small.is_empty() {
            self.backend.put_small(&small).map_err(Failure::Remote)?;
        }
        for (digest, path) in files {
            self.backend
                .put_file(&digest, &path)
                .map_err(Failure::Remote)?;
        }
        self.backend
            .update(&parts.action_digest, record)
            .map_err(Failure::Remote)
    }
}

fn is_digest(digest: &Digest) -> bool {
    codebase_cache::store::is_hex_digest(&digest.hash)
}

enum Failure {
    Remote(Error),
    Refused(String),
}

impl Failure {
    fn refused(why: &str) -> Self {
        Self::Refused(codebase_store::escape_control(why))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::error::Error as StdError;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use codebase_cache::record::OutputFile;
    use codebase_cache::store::{Found, Options, set_preimage};

    use super::*;

    type Test = Result<(), Box<dyn StdError>>;

    /// What the fake server holds and did.
    #[derive(Default)]
    struct Server {
        blobs: HashMap<String, Vec<u8>>,
        results: HashMap<String, ActionResult>,
        calls: Vec<&'static str>,
        /// Every call of this name answers this error.
        fail: Option<(&'static str, Error)>,
        /// Reads answer other bytes than the blob's.
        lie: bool,
        updates: bool,
    }

    #[derive(Clone)]
    struct Fake(Arc<Mutex<Server>>);

    impl Fake {
        fn new() -> Self {
            Self(Arc::new(Mutex::new(Server {
                updates: true,
                ..Server::default()
            })))
        }
        fn with<T>(&self, f: impl FnOnce(&mut Server) -> T) -> T {
            let mut guard = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            f(&mut guard)
        }
        fn call(&self, name: &'static str) -> Result<(), Error> {
            self.with(|s| {
                s.calls.push(name);
                match &s.fail {
                    Some((on, error)) if *on == name || *on == "*" => Err(error.clone()),
                    _ => Ok(()),
                }
            })
        }
    }

    impl Backend for Fake {
        fn can_update(&self) -> Result<bool, Error> {
            self.call("can_update")?;
            Ok(self.with(|s| s.updates))
        }
        fn get(&self, action: &Digest) -> Result<Option<ActionResult>, Error> {
            self.call("get")?;
            Ok(self.with(|s| s.results.get(&action.hash).cloned()))
        }
        fn update(&self, action: &Digest, result: &ActionResult) -> Result<(), Error> {
            self.call("update")?;
            self.with(|s| s.results.insert(action.hash.clone(), result.clone()));
            Ok(())
        }
        fn missing(&self, digests: &[Digest]) -> Result<Vec<Digest>, Error> {
            self.call("missing")?;
            Ok(self.with(|s| {
                digests
                    .iter()
                    .filter(|d| !s.blobs.contains_key(&d.hash))
                    .cloned()
                    .collect()
            }))
        }
        fn put_small(&self, blobs: &[(Digest, Vec<u8>)]) -> Result<(), Error> {
            self.call("put_small")?;
            self.with(|s| {
                for (digest, bytes) in blobs {
                    s.blobs.insert(digest.hash.clone(), bytes.clone());
                }
            });
            Ok(())
        }
        fn put_file(&self, digest: &Digest, path: &Path) -> Result<(), Error> {
            self.call("put_file")?;
            let bytes = fs::read(path).map_err(|e| Error::Io(e.to_string()))?;
            self.with(|s| s.blobs.insert(digest.hash.clone(), bytes));
            Ok(())
        }
        fn read_small(&self, digests: &[Digest]) -> Result<Batch, Error> {
            self.call("read_small")?;
            Ok(self.with(|s| {
                digests
                    .iter()
                    .map(|d| {
                        let mut bytes = s.blobs.get(&d.hash).cloned();
                        if let (true, Some(first)) =
                            (s.lie, bytes.as_mut().and_then(|b| b.first_mut()))
                        {
                            *first ^= 1;
                        }
                        (d.clone(), bytes)
                    })
                    .collect()
            }))
        }
        fn fetch(&self, digest: &Digest, out: &mut dyn Write, _max: u64) -> Result<(), Error> {
            self.call("fetch")?;
            let bytes = self.with(|s| s.blobs.get(&digest.hash).cloned());
            let mut bytes = bytes.ok_or_else(|| Error::Failed(5, "no such blob".to_owned()))?;
            if let (true, Some(first)) = (self.with(|s| s.lie), bytes.first_mut()) {
                *first ^= 1;
            }
            out.write_all(&bytes).map_err(|e| Error::Io(e.to_string()))
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Result<Self, Box<dyn StdError>> {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "cbremote-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::remove_dir_all(&dir).ok();
            fs::create_dir_all(&dir)?;
            Ok(Self(dir))
        }
        fn store(&self, name: &str) -> Result<Store, Box<dyn StdError>> {
            Ok(Store::new(&self.0.join(name), Options::default())?)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    /// A record in `store` under a key whose preimage is in the store: two small outputs, the
    /// logs, and one of `large` bytes when it is not zero.
    fn stored(store: &Store, large: usize) -> Result<(Sum, ActionResult), Box<dyn StdError>> {
        let preimage = format!("preimage {large}").into_bytes();
        let key = Sum::of(&preimage);
        let file = |path: &str, bytes: &[u8]| -> Result<OutputFile, Box<dyn StdError>> {
            Ok(OutputFile {
                path: path.to_owned(),
                digest: Some(store.put_bytes(bytes)?),
                ..OutputFile::default()
            })
        };
        let mut record = ActionResult {
            output_files: vec![
                file("out/one.txt", b"first\n")?,
                file("out/two.txt", b"second\n")?,
            ],
            stdout_digest: Some(store.put_bytes(b"hello\n")?),
            stderr_digest: Some(store.put_bytes(b"")?),
            ..ActionResult::default()
        };
        if large > 0 {
            record
                .output_files
                .push(file("out/big.bin", &vec![7_u8; large])?);
        }
        set_preimage(&mut record, &store.put_bytes(&preimage)?);
        store.put_record(&key, &record)?;
        Ok((key, record))
    }

    fn level(fake: &Fake, write: bool) -> Level {
        Level::new(Box::new(fake.clone()), write)
    }

    fn config(refs: &[&str], write: RemoteWrite) -> RemoteConfig {
        RemoteConfig {
            endpoint: "grpc://127.0.0.1:1".to_owned(),
            instance: String::new(),
            authorization_env: None,
            write,
            trusted_refs: refs.iter().map(|r| (*r).to_owned()).collect(),
        }
    }

    #[test]
    fn a_pushed_record_is_pulled_into_another_store_and_found_there() -> Test {
        let scratch = Scratch::new()?;
        let (ci, dev) = (scratch.store("ci")?, scratch.store("dev")?);
        let (key, record) = stored(&ci, 1_500_000)?;
        let fake = Fake::new();
        let mut lines = Vec::new();
        let mut pusher = level(&fake, true);
        pusher.push(&ci, &key, &record, &mut lines);
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(
            pusher.end_line().as_deref(),
            Some("codebase: remote cache: 0 restored, 1 uploaded\n")
        );
        assert_eq!(fake.with(|s| s.results.len()), 1);
        // The record is the last thing sent.
        assert_eq!(fake.with(|s| s.calls.last().copied()), Some("update"));
        assert!(matches!(dev.find(&key), Found::Miss));
        let mut puller = level(&fake, false);
        assert!(puller.pull(&dev, &key, &mut lines));
        assert!(lines.is_empty(), "{lines:?}");
        let Found::Hit(found) = dev.find(&key) else {
            return Err("the pulled record is not found".into());
        };
        assert_eq!(*found, record);
        for digest in blobs_named(&record) {
            assert!(dev.blob_file(&digest).is_some());
        }
        assert_eq!(
            puller.end_line().as_deref(),
            Some("codebase: remote cache: 1 restored, 0 uploaded\n")
        );
        Ok(())
    }

    #[test]
    fn a_run_that_may_not_write_asks_for_nothing_to_upload() -> Test {
        let scratch = Scratch::new()?;
        let ci = scratch.store("ci")?;
        let (key, record) = stored(&ci, 0)?;
        let fake = Fake::new();
        let mut lines = Vec::new();
        let mut reader = level(&fake, false);
        reader.push(&ci, &key, &record, &mut lines);
        assert!(lines.is_empty());
        assert!(fake.with(|s| s.calls.is_empty()), "the remote was called");
        assert_eq!(reader.end_line(), None);
        // A server that does not accept updates: said once, nothing uploaded.
        fake.with(|s| s.updates = false);
        let mut writer = level(&fake, true);
        writer.push(&ci, &key, &record, &mut lines);
        writer.push(&ci, &key, &record, &mut lines);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(fake.with(|s| s.calls.clone()), vec!["can_update"]);
        Ok(())
    }

    #[test]
    fn the_policy_follows_the_ref() {
        let main = config(&["refs/heads/main"], RemoteWrite::Trusted);
        let none = |_: &str| None;
        let branch = |name: &'static str| move || Some(name.to_owned());
        let ci = |event: &'static str, reference: &'static str| {
            move |name: &str| match name {
                "GITHUB_ACTIONS" => Some("true".to_owned()),
                "GITHUB_EVENT_NAME" => Some(event.to_owned()),
                "GITHUB_REF" => Some(reference.to_owned()),
                _ => None,
            }
        };
        let on = |env: &dyn Fn(&str) -> Option<String>, b: &dyn Fn() -> Option<String>| {
            trust(&main, current_ref(env, b).as_deref())
        };
        assert_eq!(on(&ci("push", "refs/heads/main"), &|| None), Trust::Writes);
        assert!(matches!(
            on(&ci("push", "refs/heads/topic"), &|| None),
            Trust::ReadsOnly(_)
        ));
        assert!(matches!(
            on(&ci("push", "refs/tags/v1"), &|| None),
            Trust::ReadsOnly(_)
        ));
        // A pull request is never trusted, whatever its ref says.
        assert!(matches!(
            on(&ci("pull_request", "refs/heads/main"), &|| None),
            Trust::ReadsOnly(_)
        ));
        assert!(matches!(
            on(&ci("pull_request_target", "refs/heads/main"), &|| None),
            Trust::ReadsOnly(_)
        ));
        // Outside CI: the branch of HEAD.
        assert_eq!(on(&none, &branch("main")), Trust::Writes);
        assert!(matches!(on(&none, &branch("feature")), Trust::ReadsOnly(_)));
        assert!(matches!(on(&none, &|| None), Trust::ReadsOnly(_)));
        assert!(matches!(
            on(&none, &|| Some(String::new())),
            Trust::ReadsOnly(_)
        ));
        // `write = "never"` wins over a trusted ref.
        let never = config(&["refs/heads/main"], RemoteWrite::Never);
        assert!(matches!(
            trust(&never, Some("refs/heads/main")),
            Trust::ReadsOnly(_)
        ));
        // A ref named in the list is the whole name, not a prefix.
        assert!(matches!(
            trust(&main, Some("refs/heads/main2")),
            Trust::ReadsOnly(_)
        ));
    }

    #[test]
    fn the_record_is_never_published_after_a_failed_blob_upload() -> Test {
        let scratch = Scratch::new()?;
        let ci = scratch.store("ci")?;
        for failing in ["put_small", "put_file"] {
            let (key, record) = stored(&ci, 1_500_000)?;
            let fake = Fake::new();
            fake.with(|s| s.fail = Some((failing, Error::Failed(13, "boom".to_owned()))));
            let mut lines = Vec::new();
            let mut pusher = level(&fake, true);
            pusher.push(&ci, &key, &record, &mut lines);
            assert_eq!(fake.with(|s| s.results.len()), 0, "{failing}");
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(pusher.end_line().is_some_and(|l| l.contains("1 failed")));
        }
        Ok(())
    }

    #[test]
    fn the_first_unusable_answer_ends_the_remote_for_the_run() -> Test {
        let scratch = Scratch::new()?;
        let (ci, dev) = (scratch.store("ci")?, scratch.store("dev")?);
        let (key, record) = stored(&ci, 0)?;
        let fake = Fake::new();
        fake.with(|s| s.fail = Some(("*", Error::Unavailable("down".to_owned()))));
        let mut lines = Vec::new();
        let mut remote = level(&fake, true);
        assert!(!remote.pull(&dev, &key, &mut lines));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("local cache only"), "{lines:?}");
        let calls = fake.with(|s| s.calls.len());
        assert!(!remote.pull(&dev, &key, &mut lines));
        remote.push(&ci, &key, &record, &mut lines);
        assert_eq!(
            fake.with(|s| s.calls.len()),
            calls,
            "asked again after a failure"
        );
        assert_eq!(lines.len(), 1);
        // A refused write ends the writes, not the reads.
        let fake = Fake::new();
        fake.with(|s| s.fail = Some(("put_small", Error::Denied("no".to_owned()))));
        let mut remote = level(&fake, true);
        let mut lines = Vec::new();
        remote.push(&ci, &key, &record, &mut lines);
        assert!(lines[0].contains("reads only"), "{lines:?}");
        assert!(!remote.off);
        Ok(())
    }

    #[test]
    fn what_the_remote_gets_wrong_is_a_local_miss_with_one_line() -> Test {
        let scratch = Scratch::new()?;
        let ci = scratch.store("ci")?;
        let (key, record) = stored(&ci, 1_500_000)?;
        let fake = Fake::new();
        let mut lines = Vec::new();
        level(&fake, true).push(&ci, &key, &record, &mut lines);
        // Bytes that are not the blob, in a batch and in a stream.
        fake.with(|s| s.lie = true);
        let dev = scratch.store("dev1")?;
        let mut puller = level(&fake, false);
        assert!(!puller.pull(&dev, &key, &mut lines));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(matches!(dev.find(&key), Found::Miss));
        assert!(
            !puller.off,
            "a wrong answer for one task does not end the remote"
        );
        // A blob the server does not hold.
        fake.with(|s| {
            s.lie = false;
            s.blobs.retain(|_, bytes| bytes.len() != 6);
        });
        let dev = scratch.store("dev2")?;
        lines.clear();
        assert!(!level(&fake, false).pull(&dev, &key, &mut lines));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(matches!(dev.find(&key), Found::Miss));
        // A record published under another key: filled, and refused by the lookup that follows.
        let fake = Fake::new();
        level(&fake, true).push(&ci, &key, &record, &mut lines);
        let other = Sum::of(b"another key");
        let theirs = action_for_key(&other).action_digest.hash;
        let mine = action_for_key(&key).action_digest.hash;
        fake.with(|s| {
            let found = s.results.get(&mine).cloned();
            if let Some(found) = found {
                s.results.insert(theirs, found);
            }
        });
        let dev = scratch.store("dev3")?;
        lines.clear();
        assert!(level(&fake, false).pull(&dev, &other, &mut lines));
        assert!(matches!(dev.find(&other), Found::Bad(_)));
        assert!(
            matches!(dev.find(&other), Found::Miss),
            "the bad record was removed"
        );
        Ok(())
    }

    #[test]
    fn a_record_over_the_bounds_is_refused_before_anything_is_downloaded() -> Test {
        let scratch = Scratch::new()?;
        let dev = scratch.store("dev")?;
        let key = Sum::of(b"huge");
        let record = ActionResult {
            output_files: vec![OutputFile {
                path: "out/huge".to_owned(),
                digest: Some(Digest {
                    hash: "a".repeat(64),
                    size_bytes: i64::MAX,
                }),
                ..OutputFile::default()
            }],
            ..ActionResult::default()
        };
        let fake = Fake::new();
        let action = action_for_key(&key).action_digest.hash;
        fake.with(|s| s.results.insert(action, record));
        let mut lines = Vec::new();
        assert!(!level(&fake, false).pull(&dev, &key, &mut lines));
        assert_eq!(fake.with(|s| s.calls.clone()), vec!["get"]);
        assert_eq!(lines.len(), 1);
        Ok(())
    }

    #[test]
    fn the_authorization_is_read_from_the_environment_and_never_printed() -> Test {
        let mut table = config(&["refs/heads/main"], RemoteWrite::Trusted);
        table.authorization_env = Some("CB_REMOTE_AUTH".to_owned());
        let unset = |_: &str| None;
        let Err(line) = Level::from_config(&table, &unset, &Trust::Writes) else {
            return Err("an unset variable was accepted".into());
        };
        assert!(
            line.contains("CB_REMOTE_AUTH") && line.contains("not set"),
            "{line}"
        );
        // A server that cannot be reached: every line the run says is free of the secret.
        let set = |name: &str| (name == "CB_REMOTE_AUTH").then(|| "s3cret-token".to_owned());
        let mut level = Level::from_config(&table, &set, &Trust::ReadsOnly("x".to_owned()))?;
        let scratch = Scratch::new()?;
        let dev = scratch.store("dev")?;
        let mut lines = vec![level.start_line(&Trust::Writes)];
        level.pull(&dev, &Sum::of(b"k"), &mut lines);
        assert!(
            lines.iter().all(|line| !line.contains("s3cret-token")),
            "{lines:?}"
        );
        assert!(lines.len() >= 2, "{lines:?}");
        Ok(())
    }
}
