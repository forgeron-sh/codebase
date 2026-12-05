# MIS-0054 review, round 1 (full lane)

Reviewer: fresh session, never the coder. Reviewed sha: `9035076` (head of `claude/optimistic-ptolemy-frzxhv`, mission commits `cbc18e6` to `48c3c2d`, status commit `e73ef8d`, report `9035076`). Base of the mission: `93515c4`. Date: 2026-12-04. Nothing was pushed.

## Verdict: not valid

Two blocking findings, both false hits of the key on inputs that DEC-0060 says the key must see, both reproduced from outside the repository with the built binary and real git repositories. Both fixes are small, change no encoding of a valid key (no new `key_schema`), and are inside `touches`. Everything else is non-blocking (notebook candidates at the end).

- B1. Lossy UTF-8 conversions make different states share one key: a selected file with a non-UTF-8 name is silently left out of the key, two `hashed` values that differ in invalid UTF-8 give the same key, two symlink targets that differ in invalid UTF-8 give the same key.
- B2. A selected path inside a submodule is left out of the key without a warning, so moving the submodule's commit never changes the key. Disclosed in the report and in `docs/cache.md`, but it breaks DEC-0060 6 ("Schema 1 never guesses an input").

## Command results (my own, `CARGO_TARGET_DIR` outside the repository, `CARGO_PROFILE_DEV_DEBUG=0`, cleaned at the end)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | ok |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| `cargo nextest run --workspace --locked --no-fail-fast` | 1704 run, 1704 passed, 10 skipped, 148.2 s (the one failure the report mentions, a `ci.yml` test, does not occur on this head) |
| `cargo xtask shop --check` | ok |
| `codebase check` (this repository) | conform, 0 errors, 0 warnings, 1 info (CBK-0340, `no-secrets` is a delegate rule), 16 rules |
| `cargo deny check` | advisories, bans, licenses, sources ok (two `unused-wrapper` warnings on lines 39 and 177 of `deny.toml`, not new, not this mission's) |
| `cargo xtask lint-selftest` | passed, with the four new cases `cache-outside-binary`, `cache-in-binary`, `prost-outside-cache`, `prost-in-cache` |

gitleaks and dependency-cruiser are missing in this session. Nothing failed, so nothing is explained by their absence. `codebase check --strict --delegates` was not run (needs gitleaks); I grepped the diff, the fixtures, the expected JSON and the docs for key and token shapes instead: nothing.

The mission's new tests, five runs in a row, all green each time: `codebase-cache` and `codebase-vcs` (54 tests) 0.62, 0.49, 0.72, 0.55, 0.55 s; `codebase --test explain_hash` (37 tests) 1.10, 0.86, 0.94, 0.99, 0.97 s; the `cache::` unit tests of the binary (8 tests, among them the 2,000 repository property of J5 and its three fault tests) 10.9, 11.0, 10.8, 11.2, 10.8 s. No flake.

## Replay of the new checks on the old code

A scratch worktree outside the repository with its own target directory, one commit at a time. Each tests commit compiles on its own.

| Commit (tests only) | Check | On the old code |
| --- | --- | --- |
| `c307899` (corpus, property, five mutations) | `codebase-cache --test key` | 4 of 6 fail (corpus equality, property, C12 shapes, empty/absent); the corpus-size test and the five-mutation test pass (the latter passes trivially against a stub encoder: it needs the corpus, not the encoder) |
| `6c6c243` (parts, file list digest) | `--test parts` | 4 of 5 fail |
| `eddfd1d` (`list_files`) | `codebase-vcs --test files` | 3 of 4 fail |
| `6861827` (`explain hash` CLI, schema, goldens) | `codebase --test explain_hash` | 36 of 37 fail; the one that passes (`the_fixtures_are_lf_text`) reads the fixtures only |
| `cbc18e6` (S7, `record`) | `--test record` | code and tests are in one commit, there is no failing-first state (N7) |
| `48c3c2d` (J5) | `cache::key_vs_affected` | test and gather hooks in one commit; the three fault tests show it can fail |

Mutations of my own on the gathering (scratch copy, `explain_hash` run each time): `toolchain` zeroed, `outputs_decl` dropped, `protected` dropped, `env_pass_names` dropped, `cwd` dropped, `global` dropped, `manifests` dropped, `lockfiles` dropped. Each is caught, but three only by the J4 golden comparison and not by the J3 test that names the component: `toolchain` zeroed and `cwd` dropped pass `the_identity_of_a_tool_changes_the_key` and `the_command_and_the_working_directory_change_the_key` (N4).

## Milestones

| Id | Covering check, read by me | Result |
| --- | --- | --- |
| J1 | `codebase-cache/tests/record.rs` (round trip, hand wire encoding, action digest purity and sensitivity, frozen digest of key `00..00`); `deny.toml` bans; four selftest cases. I recomputed the action digest apart: a Python encoder of my own for `Digest`, `FileNode`, `Directory`, `DirectoryNode`, `Command`, `Action` gives `d96e8cc3...4c56` for key `00..00` (the frozen value) and `23d9802c...347b` and `113cb4f1...c6c3` for keys `01..01` and `ff..ff`, equal to what `action_for_key` returns when called from a scratch crate. The field numbers I know from `remote_execution.proto` (Action 1, 2, 6, 7, 9, 10; Command 1, 2, 6, 7, 8, 9; ActionResult 2, 3, 4, 5 to 9, 12; OutputFile, OutputDirectory, OutputSymlink, FileNode, Directory, Tree, ExecutedActionMetadata) match the structs. I could not fetch the proto at `PROTO_COMMIT`, so the commit hash itself is the coder's word. | holds |
| J2 | `tests/key.rs`: corpus of 25 sets, 9,000 pair property test (the test itself asserts at least 1,000 equal and 5,000 distinct pairs, and passed), five mutations. `generate.py` read line by line against `key.rs`: it is a second implementation in Python, not a port by import, but by the same hand and from the same text, with the same sort keys and field order; it adds no knowledge the Rust does not have. I ran it in a scratch tree: it regenerates the 25 committed files byte for byte. I also recomputed the `file_list_digest` of `parts.rs` apart (Python, my own): equal. The corpus has no set with a duplicate entry, none exercises `file_list_digest`, and none has a non-ASCII path in a sorted list. | holds |
| J3 | `explain_hash.rs`, 37 tests, read. Sensitivity and insensitivity cases of DEC-0060 4 and 5 are present, including the clone to another directory, mtime, `pass` value, allowlist, `timeout`/`retries`/`resources`/`reports`. CBK-0602 and the keyless reasons are tested. Two of them cannot fail for the component they name (N4). | holds, with N4 |
| J4 | `tests/expect/cache/repo-*.json` (4 fixtures) compared byte for byte, validated against `schema/codebase-key-1.json`; the schema equals a fresh generation. The equality on macOS and Windows is asserted by the test but no job runs it today (N3). | holds on Linux only |
| J5 | `cache/key_vs_affected.rs`: 2,000 generated repositories (MIS-0039 generator), oracle with its own glob matcher, both directions, three faults. Its tree is in memory, so it does not exercise `DiskTree`. Lives in the binary, not in `codebase-cache` (the mission allows "or in `codebase-plan`", the binary is neither; the reason, `codebase-cache` is pure, is given in the report). | holds |
| J6 | `docs/cache.md`, `cli.md`, `plan.md`, `exec.md` read; gate above. Timing re-measured with a debug build on a generated repository of 10,000 files of 900 bytes: 0.63 to 0.70 s, JSON 1.78 MB, consistent with the coder's 0.11 s in release. `plan` and `run` output unchanged: I built the binary of `93515c4` and of this head and compared 84 commands byte for byte (stdout, stderr and exit code: `plan` text and JSON for every task of the four fixtures and for `check` of this repository, with `--platform linux-x64-gnu` and `windows-x64`, with `--affected --base HEAD`, and for the workflow): 0 differences. | holds |

## What I tried to break, and what happened

All with the built binary, `env -i`, real git repositories in a directory outside the repository, `GIT_CONFIG_GLOBAL=/dev/null`, `repo-basic` and `repo-keyless` as the base. The command writes nothing (tested by the coder, and I saw no file appear).

Encoding (scratch crate depending on `codebase-cache` by path): zero segments against one empty segment, a script against a run, a matrix split, a file against a link at the same path, `manifests` against `lockfiles` with the same entry, unset against empty, no network against empty network, NFC against NFD, a duplicated entry against one, `a/b` against `a\b`: ten pairs, ten distinct preimages. No ambiguity found in the encoder; the weaknesses are in what feeds it (B1, B2).

Gathering:

| Attempt | Result |
| --- | --- |
| Same run twice; clone to another directory (deep path); `TZ`, `TERM`, `USER` changed | identical keys; the whole JSON is byte for byte the same |
| mtime changed; same bytes rewritten | key unchanged |
| Ignored file added under a selected glob | key unchanged. Untracked, not ignored file added: key changes |
| CRLF content in a selected file | key changes (as stored on disk) |
| `git clone -c core.autocrlf=true` of the same commit | key changes (N2) |
| Secrets in `BUILD_MODE` (hashed), `API_TOKEN` (passed), `TERM` (allowlist) | none of the three values appears in text or JSON (0 hits); only the SHA-256 of the hashed value appears |
| `git update-index --chmod=+x` with the disk at 644 | key unchanged (the disk decides on Unix, N1); `chmod +x` on disk changes it, with `core.fileMode=false` too |
| Selected symlink to a directory, a loop, a dangling target | keyed by target string, never followed, no hang |
| FIFO in place of a selected file | no hang; `no key (CBK-0601): ... it is not a regular file`, exit 0 |
| Directory in place of a selected file | `no key`, kind `unreadable` |
| Tracked file deleted from the disk | silently left out (documented, key changes) |
| Non-UTF-8 file name selected by `src/**` (tracked, bytes edited) | the key does not change, `inputs` stays at 4: B1 |
| `hashed` value `a\xff` against `a\xfe` | same key: B1 |
| Symlink target `tgt\xff` against `tgt\xfe` | same key: B1 |
| Submodule added under `src/`, then its commit moved | key unchanged both times, no warning: B2 |
| From a subdirectory of the repository | CBK-0100, as `plan` |
| Workspace in a subdirectory of the git repository | same keys as at the root of a repository with the same content |
| Not a git repository | exit 4, CBK-0203 |
| `--platform linux-x64` against `linux-x64-gnu` | different keys, the alias is its own platform id (N8) |
| Unknown task, no target, unknown platform, unknown format, `--affected` without `--base`, unknown base | exit 1, 2, 2, 2, 2, 2 |
| All the keyless shapes of DEC-0060 6 on `repo-keyless`, in text | each prints `no key (CBK-0600/0603/0604)` with the reason |

## Blocking findings

### B1. Lossy conversions give one key to different states

DEC-0060 4 says `env_hashed` holds "the SHA-256 of its value", `inputs` the files git lists, `input_symlinks` the target string. Three places convert bytes to text lossily, so distinct inputs collide, and the first one drops a selected file from the key altogether:

1. `crates/codebase-vcs/src/files.rs` (`staged`, and the `--others` loop) uses `String::from_utf8_lossy` on the paths of `git ls-files -z`. A path with an invalid byte becomes a path with U+FFFD, `DiskTree::read` then finds nothing at that name and returns `Stat::Missing`, and `read_inputs` skips `Missing` with no warning. Repro (`repo-basic`, task `app#test`): `git add` a file named `app/src/bad\xff.ts`; the key and the input count are identical with and without it, and are identical again after the file's bytes change. A later change of that file is a false hit.
2. `crates/codebase/src/cache/gather.rs` line 223: `Sum::of(value.to_string_lossy().as_bytes())`. `BUILD_MODE=$'a\xff'` and `BUILD_MODE=$'a\xfe'` give the same key. The value is hashed, not printed, so the fix is to hash `OsStr::as_encoded_bytes` (the same bytes as today for any UTF-8 value, so no key changes and no new schema).
3. `crates/codebase/src/cache/tree.rs` line 98: `target.to_string_lossy()` for a link target; `ln -s $'tgt\xff'` and `ln -s $'tgt\xfe'` give the same key.

Fix direction (the coder decides): hash raw bytes where the value is only hashed (2); where the encoding wants a `String` (paths, link targets) make the task keyless with a CBK-0601 reason when a selected path, a link target or a file of a dependency project is not valid UTF-8, and say so in `docs/cache.md`; a test per site in `explain_hash.rs`.

### B2. A path inside a submodule is not in the key

`DiskTree::open` drops every entry of mode `160000`, and `docs/cache.md` says "a submodule [is] not there". With `inputs = ["src/**"]` and a submodule at `app/src/sm`, moving the submodule to another commit changes nothing, and the key does not warn (the glob still matches other files, so CBK-0602 does not fire). This is the false hit of `design/06` C3 for a repository that uses submodules, and DEC-0060 6 says schema 1 never guesses an input. It is not a rule of the mission that submodules are keyed; it is a rule of DEC-0060 6 that an input the key cannot see makes the task keyless. Fix direction: keep the gitlink as an entry of the listing (path, mode), and make a task keyless (CBK-0601, reason "a submodule is selected") when an input glob reaches a gitlink path, or when a project a task depends on contains one; or, if the owner prefers keying by the commit id of the gitlink, that is a decision and a new component (a new schema), so it goes to the owner, not to this fix round. `docs/cache.md` then drops the sentence about submodules or states the keyless rule.

## What depends on macOS or Windows, and could a divergence be caught

Not runnable here. The assertions that depend on them:

1. J4: `the_json_of_every_fixture_equals_its_expected_file_byte_for_byte` on `repo-basic`, `repo-env`, `repo-keyless`, `repo-matrix` (the four expected files). It is written so that it would catch a divergence on any OS it runs on: git repositories with their own configuration, `core.autocrlf=false`, LF fixtures (`the_fixtures_are_lf_text`), the executable bit set in the index by `git update-index --chmod=+x` on every OS, the same two environment variables. But `ci.yml`, `nightly.yml` and `tools-real.yml` all have `macos-15` and `windows-2025` commented out (owner's call of 2026-12-03, `a18f8c0`), so no job runs it there today. The claim "the same keys on three systems" is true by design and untested; it is only tested when the matrix is re-enabled, and nothing in the repository fails until then.
2. The executable bit from the index on Windows (`EXECUTABLE`, `modes`) and the link written as a file on Windows (`SYMLINK`, `read_to_string`): the `#[cfg(not(unix))]` branches of `tree.rs`. The only fixture with an executable bit is `repo-basic/app/scripts/gen.sh`, so the Windows exec-bit path is covered by the J4 comparison on Windows once it runs; no test has a link on Windows (the symlink tests are `#[cfg(unix)]`), so the link path of that branch is never executed anywhere. I could not compile for Windows (no target), so I flipped the `cfg(unix)` and `cfg(not(unix))` attributes of `tree.rs` in a scratch copy and ran `cargo check` and clippy `-D warnings` on Linux: both pass. That proves the branch type-checks, not that it runs.
3. A real Windows symlink (developer mode): `fs::read_link` may give backslashes or a `\\?\` prefix, the key would then differ from Linux's for the same commit. No fixture covers it, and the docs claim byte equality for "the same repository".
4. macOS: case-insensitive volume, NFD names (precomposed or not). The keys use the names git lists, so they follow the index, but nothing tests a case-only rename or an NFD name. The encoder keeps NFC and NFD apart (I checked), which is right for an index that holds both forms.
5. `the_identity_of_a_tool_changes_the_key` is `#[cfg(target_os = "linux")]` and uses an install in the store; the tool identity is not compared across systems anywhere (J4 fixtures declare no tool, as the mission says).

## Other checks

- Tests before code: yes for `key` (`c307899` before `f65a0bc`), `parts` (`6c6c243` before `bd66834`), `list_files` (`eddfd1d` before `7e4a72c`), `explain hash` (`6861827` before `8a27276`), schema and report types in `ef731d2` after the CLI tests that need them. Exceptions: S7 (`cbc18e6`, code and tests together, named in the report), J5 (`48c3c2d`, test file and gather hooks together), the `refactor(plan)` commit `459d953` (no new test, guarded by the existing `--affected` tests and my 84-command identity run).
- Tests changed after their commit, all in `explain_hash.rs`, all named in the report. Read with their lines: an unused `key` helper removed; `the_allowlist...` went from "the whole JSON has no `TERM`" to "the task's `env` has no `TERM`" (the static `left_out` text says "TERM, HOME", so the old assertion was wrong; narrower scope, same intent); `declared_outputs_and_network...` went from key equality of a task that `needs` the changed one to equality of its `outputs_decl` component (the old assertion was wrong because the key of `test` moves with `build`'s); a list order in `a_manifest_a_lockfile_and_the_lock...` reordered; `a_symlink_that_leaves...` gained one `..` (the old target stayed inside the root); the `CODEBASE_MATRIX_PROJECT` assertion removed (`project` is a selector axis, not a variable the run sets: `with_matrix` is called with `task.matrix`, which has no `project`); a `CODEBASE_BLESS` switch added (N5). No assertion on a sensitivity or an insensitivity was dropped; two were narrowed for a stated reason.
- `touches`: every changed file is inside `touches` except `.github/workflows/ci.yml` (`+checks: write`), which is the revert `20d840d` of the orchestrator's experiment commit, not the coder's work. The mission file changed only in `status` and two Log lines. No decision edited. `examples/` unchanged (`shop --check` ok).
- Dependencies: `prost` `=0.14.6` in the workspace table (no `^`), `default-features = false`, `features = ["derive"]`, Apache-2.0; the lock adds `prost`, `prost-derive`, `anyhow`, `itertools`, `either` (proc-macro side only), all permissive; `bytes` was already there. `cargo deny check` ok, bans for `codebase-cache` (wrapper `codebase`) and `prost` (wrapper `codebase-cache`) have failing and passing selftest cases. No `tonic`, `tokio`, `protoc` or build script.
- Library rules: no `unsafe`, `unwrap`, `expect`, `panic` or indexing outside test code in `codebase-cache`, `codebase-vcs/src/files.rs`, `cache/gather.rs`, `cache/tree.rs`, `explain.rs` (grep of the diff, and clippy `-D warnings` passes). `as u64` casts of lengths are the only casts, in the encoder.
- Public API: `codebase_cache::key::{preimage_with, Mutation}` are `pub` and `#[doc(hidden)]` in the shipped library, so any caller of the crate can ask for a deliberately broken preimage (N9). The crate is used by the binary only (deny ban), which never calls them. `Components` has public fields and `key()` accepts any value, so the rules of the gathering (what a key may be made from) are not enforceable by the pure crate; they live in `gather.rs` only, which is why B1 and B2 sit there.
- Secrets: none in the diff, fixtures, expected JSON or docs. Env values: never printed, in text or JSON (attack above). Env file contents: never read into the output, only their digest.
- `explain hash` is read-only: no file appeared in the repositories I ran it in.

## Notebook candidates (non-blocking)

- N1. The executable bit on Unix comes from the file's mode on disk, not from the index (as the mission says), and on Windows from the index. When the two disagree (`core.fileMode=false`, a repository on an NTFS or vfat mount, `git update-index --chmod`), Linux and Windows give different keys for the same commit. Preferring the index mode for tracked files on every system would remove the case; untracked files keep the disk.
- N2. `docs/cache.md` says the JSON is byte for byte the same "on Linux, macOS and Windows for the same repository". A clone with `core.autocrlf=true` (or `eol` attributes) has other bytes on disk and so other keys (`design/06` §8 line "Line endings" says so, `docs/cache.md` does not). Add a line to "Limits" and point to the base layer rule `* text=auto eol=lf`.
- N3. J4's cross-system equality is asserted by tests that no job runs while `macos-15` and `windows-2025` are commented out; the `#[cfg(not(unix))]` code of `tree.rs` is compiled by no job. When the matrix is re-enabled, `explain_hash` and `codebase-vcs --test files` are the first to check, and a symlink fixture on Windows is missing.
- N4. `the_identity_of_a_tool_changes_the_key` cannot fail if the `toolchain` component were dropped from the key, because the two repositories also differ by `codebase.lock` (a `global` component); a mutation that zeroes the toolchain passes it and is caught only by the J4 goldens. Assert the `toolchain` component digest differs and make the two locks differ only by what the identity reads, or assert on the component. `the_command_and_the_working_directory_change_the_key` never changes a working directory (it asserts that `cwd` stays equal when the command changes); a mutation that drops `cwd` passes it. Rename it or add a fixture where `cwd` changes.
- N5. The J4 test has a `CODEBASE_BLESS` switch that rewrites the expected files and passes without asserting. A stray variable in an environment makes the byte comparison vacuous on that run. Prefer a separate `#[ignore]` test or an `xtask` command that writes them.
- N6. `hashed_values` is a second loop over the scopes beside `declared_values`, which `run` uses; K2 asked for the run's own function, shared. The two agree today (names sorted and deduplicated against names in order of the lists); a test that compares them on the same scopes would pin it. `explain hash` also prints a key for a contract with `[env] mode = "loose"`, which `codebase run` refuses; MIS-0055 must not key a task the run does not run.
- N7. S7 was written with its tests in one commit (`cbc18e6`), so there is no failing-first state for `record`; the recomputed digest in `record.rs` is a good substitute. J5 lives in the binary and runs on an in-memory tree: the disk reading is not in that property.
- N8. `--platform linux-x64` and `linux-x64-gnu` are two platform ids and so two keys for the same machine, and `--help` lists both. `docs/cache.md` should say that the key's platform is the id as written and that `run` uses the full id.
- N9. `design/11` line for `cache` says it uses "`sha2` and `prost`"; it also uses `serde`, `serde_json` and `schemars` (reports and the schema generator). `Mutation` and `preimage_with` are public test hooks in the shipped crate; a `cfg(test)` or a feature would keep them out.
- N10. Tracked-but-missing files are dropped from the key without a warning (documented). A warning of the CBK-0602 family naming a selected path that git lists and the disk lacks would help a user who wonders why a deleted file changed a key.

No em dash appears in this review.
