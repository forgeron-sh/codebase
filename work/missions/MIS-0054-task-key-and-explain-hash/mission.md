+++
id = "MIS-0054"
title = "The task key, schema 1, and `codebase explain hash`: canonical encoding, goldens on three systems, the record as an `ActionResult`, no store yet"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0051"]
decided = ["DEC-0060", "DEC-0062", "DEC-0063", "DEC-0054", "DEC-0055", "DEC-0056", "DEC-0064", "DEC-0023", "DEC-0046", "DEC-0039"]
touches = ["crates/codebase-cache/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/src/selftest.rs", "design/11-architecture-and-codebase.md", "crates/codebase-model/src/path.rs", "crates/codebase-model/tests/", "crates/codebase-vcs/src/", "crates/codebase-vcs/tests/", "crates/codebase-plan/src/", "crates/codebase-plan/tests/", "crates/codebase-store/src/identity.rs", "crates/codebase-store/tests/", "crates/codebase/Cargo.toml", "crates/codebase/src/main.rs", "crates/codebase/src/explain.rs", "crates/codebase/src/cache/", "crates/codebase/src/exec.rs", "crates/codebase/src/identity.rs", "crates/codebase/src/plan.rs", "crates/codebase/src/run/prepare.rs", "crates/codebase/src/affected.rs", "crates/codebase/tests/", "tests/fixtures/cache/", "tests/expect/cache/", "schema/codebase-key-1.json", "docs/cache.md", "docs/cli.md", "docs/plan.md", "docs/exec.md", "examples/", "work/notebook/", "work/runs/MIS-0054/"]
risk = "T2"
needs_owner = []
+++

## Objective

Every task of a plan, task instances included, gets a key, schema 1 (DEC-0060): SHA-256 over a canonical, length-prefixed encoding of the components of DEC-0060 4, or no key and the reason why (DEC-0060 6). `codebase explain hash <target>... [--platform <id>] [--format text|json]` prints, for each task, its key, every component with its digest, the inputs it selected, what was left out of the key and why (the passed names and the allowlist, never a value: DEC-0062), and the warning CBK-0602 for an input glob that matched no file (`design/06` §8). The record format of DEC-0054 is settled by spike S7: an `ActionResult` encoded by `prost`, round-tripped, and the REAPI action digest shown to be a pure function of the key. Nothing is stored, restored or skipped: `codebase run` is unchanged.

## Why

The key is the correctness surface of the whole cache: a component missing is a false hit, an unstable encoding a cache that never hits, an encoding change without a new schema a silent poisoning (`design/06` §15 C3, C11, C12, C13). It is built and tested alone, before anything trusts it, and printed in full so that every later miss and hit can be explained. DEC-0054 asks the first cache mission for the encoding goldens and the record round trip.

## Constraints

### K1. The crate

- A new crate `crates/codebase-cache`, used by the binary only (`deny.toml` ban with `wrappers = ["codebase"]` and a case in `xtask/src/selftest.rs`, as for `codebase-plan`; one line in `design/11` §2). In this mission it holds two modules, both pure (no file, no process, no clock): `key` (the components of DEC-0060 4 as typed values, the encoding, the digest, the preimage) and `record` (the REAPI v2 messages DEC-0054 needs, `ActionResult` and what it holds, plus the `Action`, `Command` and `Directory` messages needed to compute the action digest of DEC-0054 1). The store is MIS-0055's.
- `prost` enters here, pinned exactly, `default-features = false` with only what derive needs, wrapped by `codebase-cache` alone (a `deny.toml` ban with a self-test case). No `protoc`, no build script, no `tonic`, no `tokio`: the messages are written as Rust structs with `prost` derives, field numbers copied from the REAPI v2 `remote_execution.proto` at a pinned commit, named in a comment.
- `sha2` 0.11.1 (pinned already) for every digest.

### K2. The components, gathered by the binary

- The binary (`crates/codebase/src/cache/`) gathers the values of DEC-0060 4 for a task of the plan and hands them to `codebase-cache::key`. The file list is the one git gives for the working tree (`git ls-files -z --cached --others --exclude-standard` and the modes of the index, through `codebase-vcs`, once per command), matched with the model's glob matcher (`codebase_model::path`, the matcher `--affected` uses, with `!` exclusions applied here, since the key must not include an excluded file); an entry the matcher cannot read makes the task keyless (DEC-0060 6), never a second glob engine.
- The executable bit: on Unix from the file's mode; on Windows from the git index mode of a tracked file, `0` for an untracked one. Symbolic links: the target string, never followed; one whose target leaves the repository makes the task keyless. File contents are read as stored on disk (no line-ending conversion).
- `toolchain` is the `codebase-identity/1` digest of `codebase exec --print-identity` for the platform (the same function, `codebase_store::identity`, not a copy). `dep_projects` and the lockfile and manifest names are those `--affected` reads (MIS-0039: one function each, shared). The `env_hashed` values are read from Codebase's environment as the run would pass them (the run's own function, shared), and only their SHA-256 enters the encoding.
- A file is read and digested once per command, however many tasks select it. Reading is streamed (no file held whole in memory).
- The key of a task is computed after the keys of the tasks it needs (`dep_keys`); `explain hash` computes them all from the files as they are now, and says that a task whose needs would generate its inputs is keyed on the files present (the run keys it when it is ready, MIS-0055).

### K3. The encoding

- DEC-0060 2 and 3 exactly: length-prefixed fields (u64 little endian), sorted lists with their count, presence bytes, the domain tag `codebase-task-key`, `key_schema = 1` first. The preimage (the encoded bytes) is available as bytes so MIS-0055 can store it.
- `tests/fixtures/cache/key-schema-1/` holds a golden corpus: for each of at least 20 component sets, the expected preimage (hex) and key. A test fails when the encoder's output for any of them changes; the test's message says that a change needs `key_schema = 2` and a new decision (C13).

### K4. `codebase explain hash`

- `codebase explain hash <target>... [--platform <id>] [--affected --base <rev>] [--format text|json]`: targets as `codebase plan` reads them (workflows included: the tasks and task instances of their steps; skipped instances have no tasks). It runs nothing and writes nothing.
- Text: per task, `key <hex>` or `no key: <reason>`, then one line per component (`inputs  12 files  sha256:…`), the inputs (path, mode, digest), the passed names with `value not hashed`, the allowlist names that are set with `not hashed`, and the warnings. JSON: `codebase-key/1`, its schema `schema/codebase-key-1.json` generated from the types (never written by hand), as the other schemas are.
- Codes from **CBK-0600** on (the `06xx` range of the engine, `design/10` §4), **CBK-0602** being the warning that an input glob matched no file, as `design/06` §8 names it. Each code described once in `docs/cache.md`, checked by a codes test of the kind `plan_cli` has. Exit codes: 0 printed (warnings included), 1 a plan error, 2 the contract or usage, 4 the environment (no git, a tool identity that cannot be read), as `codebase plan`.

### K5. Common

Rules of `AGENTS.md`; the only new dependency is `prost` (and what it pulls), settled by S7; CI portability lessons (git repositories in temporary directories with their own configuration, LF goldens, `core.autocrlf=false` per repository so that Windows reads the same bytes); targeted commands, then the full gate once before `review`.

## Spikes

**S7** (DEC-0054's encoding check), first, recorded in the Log before K3:

1. `cargo info prost` and `prost-derive`: the exact version to pin, its licence (Apache-2.0 or MIT, on the allow list of `deny.toml`), what it pulls, and that it builds on the targets CI has.
2. The REAPI messages written with derives, encoded, decoded and encoded again: byte-identical, for a record with output files, an output directory as a `Tree` digest, an output symlink, exit code, stdout and stderr digests and `ExecutedActionMetadata` with durations.
3. One record encoded by hand in the test from the protobuf wire format (tags, varints, lengths), compared with `prost`'s bytes: identical.
4. The action digest: an `Action` whose input root is a `Directory` holding one file `.codebase/key` (the key's hex) and whose `Command` is fixed, as DEC-0054 1 says; two keys give two action digests, the same key the same digest, on the three systems.
Pass: all four. Fail: stop and ask (DEC-0054 says it is revisited if this check fails); do not hand-write an encoder instead.

## Out of scope

The store, hits, restore, replay, `--cache` (MIS-0055); `--summarize`, `cache stats`, `gc`, `verify` (MIS-0056); the corpus (MIS-0057); pruning lockfile entries; `^:outputs` and `@file:` (keyless here); the stat cache of `design/06` §12; `include_ignored`; the remote (INI-0006).

## Context

DEC-0060 (the whole of it), DEC-0062, DEC-0063 2, DEC-0054, DEC-0055, DEC-0064; `design/06` §4, §4.1, §7, §8, §15 (C3, C11, C12, C13 and test strategy 1 and 2); `design/08` §2 (the REAPI messages); `docs/plan.md` ("Affected tasks", "Limits"), `docs/exec.md` ("The toolchain identity"), `docs/run.md` ("Environment"); MIS-0039 (rules 1 to 7, its J3 generator), MIS-0023, MIS-0051; `crates/codebase-plan/src/affected.rs`, `crates/codebase-model/src/path.rs`, `crates/codebase-vcs/src/`, `crates/codebase-store/src/identity.rs`, `crates/codebase/src/run/prepare.rs`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | S7 and the record | `cargo nextest run -p codebase-cache --test record`: the four points of S7 as tests (round trip, the hand-encoded record, the action digest's purity and sensitivity); the S7 result in the Log; `deny.toml` bans `prost` outside `codebase-cache` and `cargo xtask lint-selftest` has the failing case. |
| J2 | the encoding is injective and frozen | `cargo nextest run -p codebase-cache --test key`: the golden corpus of K3 (at least 20 sets) equal byte for byte; a property test with at least 5,000 pairs of distinct component sets from fixed seeds (including the `a`,`bc` / `ab`,`c` shapes of C12, empty and absent values, unset and empty variables, reordered lists) gives distinct preimages, and equal sets give equal preimages; a test that mutates the encoder in each of five ways named in the report (a length prefix dropped, a list unsorted, a presence byte dropped, a component skipped, the schema number changed) makes the golden test fail. |
| J3 | the key is sensitive and insensitive where DEC-0060 says | `cargo nextest run -p codebase --test explain_hash` (new), on fixture repositories `tests/fixtures/cache/repo-*` turned into git repositories by the test: one byte of a selected input, its executable bit, a selected symlink's target, a `hashed` value, a `pass` name, an environment file, the identity of a tool (two lock entries), a matrix value, a file of a dependency project, a manifest, a lockfile, `codebase.lock`, a `needs` task's key, a declared output glob and `network` each change the key; an unselected file, a `pass` value, an allowlist variable, `timeout`, `retries`, `resources`, `reports`, the absolute path (the same repository cloned to two directories) and the time do not; the keyless reasons of DEC-0060 6 each appear; CBK-0602 is given for a glob matching nothing. |
| J4 | the same keys on three systems | `explain hash --platform linux-x64-gnu --format json` on every `repo-*` fixture (those of J4 declare no tool of the store, so the identity is that of their native files, the same bytes everywhere; the tool case of J3 runs on one system) equals `tests/expect/cache/repo-*.json` byte for byte on Linux, macOS and Windows in CI (keys included); the JSON validates against the generated `schema/codebase-key-1.json`. |
| J5 | the key agrees with `--affected` | `cargo nextest run -p codebase-cache --test key_vs_affected` (or in `codebase-plan`, reusing MIS-0039's J3 generator): at least 2,000 generated base and head repositories from fixed seeds; for every task whose key is equal at base and head, the independent oracle of MIS-0039 J3 finds its definition, every file its inputs could match, its manifests, its lockfiles, the files of the projects it depends on, the global files and the keys of its needs unchanged (no false hit on generated repositories); the report shows it failing under three mutations (`dep_projects` dropped, `!` exclusions ignored in the key's expansion, the executable bit dropped). |
| J6 | documented, measured | `docs/cache.md` (new: what the key holds and leaves out, schema 1, keyless tasks, the limits of DEC-0062, `explain hash`, the codes), `docs/cli.md`; the time of `explain hash` on a generated repository of 10,000 input files and on this repository, release build, reported in the Log (no budget is set here; MIS-0056 sets one); the full gate (`cargo nextest run --workspace --locked`, clippy `-D warnings`, `cargo fmt --all --check`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `codebase check`) clean; `codebase run` and `codebase plan` outputs unchanged (their goldens). |

## Stop when

- S7 fails, or `prost` (or what it pulls) is not permissive.
- A component of DEC-0060 4 cannot be gathered without changing what `--affected`, `exec` or the run compute today (one function each must serve both).
- The golden keys differ between systems for a reason the encoding cannot remove (line endings, modes, path forms) without changing DEC-0060.
- A task would need a key from files that do not exist yet (generated by its needs) in a way K2 does not cover.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0060, DEC-0062, DEC-0064); `blocked` on `depends_on` (MIS-0051).
- 2026-12-04, coder, S7 passed (test: `cargo nextest run -p codebase-cache --test record`). (1) `prost` 0.14.6 (and `prost-derive` 0.14.6), Apache-2.0, rust-version 1.85; with `default-features = false, features = ["derive"]` it pulls `bytes` and, for the derive, `anyhow`, `itertools`, `proc-macro2`, `quote`, `syn`, all MIT or Apache-2.0 and on the allow list; no `protoc`, no build script, no `tonic`, no `tokio`; `cargo deny check` is clean and it builds on Linux here (macOS and Windows are the CI matrix's to confirm, the crate is plain Rust with no system dependency). (2) The messages, field numbers copied from `remote_execution.proto` at remote-apis commit `e0c0554bfc8a37abf336c3e78070684367738e1d`, round-trip byte for byte for a record with output files, an output directory as a `Tree` digest, an output symlink, exit code, stdout and stderr digests and `ExecutedActionMetadata` with a duration. (3) A record encoded by hand from the wire format equals `prost`'s bytes. (4) The action of a key (input root `.codebase/key`, fixed command) has a digest that is pure in the key, differs for 256 different keys and for one flipped bit, and the digest of the key `00..00` was recomputed apart from the crate by a script that hand-encodes the messages: equal.
- 2026-12-04, coder, J1 to J6 done. Measured with a release build (`cargo build --release -p codebase`), `codebase explain hash <target> --platform linux-x64-gnu --format json`, wall clock, second run, warm file cache: a generated repository of 10,000 input files (100 directories of 100 files of about 0.9 KB, one project, one task) 0.11 s (1.8 MB of JSON); this repository (2,391 files listed, task `suite`) 0.07 s. No budget is set here (MIS-0056). Debug builds are slower and were not measured.
- 2026-12-04, orchestrator: four review rounds (owner delegate authorized rounds 4 and 5). B1 lossy UTF-8, B2 submodules, B3 flag leak in list_files, B4 wildcard above a submodule, B5 partial exclusion; each fixed tests first. The last fix (B5, fix-round-4) was verified by the coder's gate and by CI, not by a fifth fresh review (orchestrator decision, the rule is small and its tests are explicit). Leftovers in NB-0104.
