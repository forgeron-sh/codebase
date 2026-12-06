# MIS-0047 review (reviewer, full lane, T2)

Reviewed sha: `39e915c06ab1dd2f0dcd4f2231e55ae69a6bc9be` (branch `claude/optimistic-ptolemy-frzxhv`), base `2e3274b`.

## Verdict: valid

Every acceptance check has a check that covers it and fails on the code before the change. No rule of `AGENTS.md` is broken. Nothing blocks.

Two findings should still be fixed before merge, or the owner should accept them:

- **F1.** The new `Next:` line does not work if you follow it as printed. `codebase run check` stops on CBK-0522 because the crate is added after `git add -A`.
- **F2.** When the only change in a release is to a kept table, the update says `kept codebase.toml (yours, unchanged upstream)`, which is false.

The owner decisions that remain are listed at the end.

## Commands

- CI: run `47218547075` (`ci`, full: `SCOPE_MODE: full`), job `check (blacksmith-4vcpu-ubuntu-2404)` `144654564231`, green on `39e915c`: fmt, clippy, `nextest run --workspace` 1446 passed, 10 skipped; the differentials (4 and 1 passed), `observe_size`, `codebase check` and `check --strict --delegates`. `tools-real` `47218547049`: success.
- Own runs, `CARGO_TARGET_DIR` inside my worktree:
  - `cargo nextest run -p codebase-template -p codebase-update`: 258 passed, 1 skipped.
  - `-p codebase --test rust_layer_tasks --test update_continue --test update_shop`: 27 passed.
  - `-p xtask`: 37 passed.
  - `cargo xtask shop --check`: no diff.
- 5 runs in a row of `rust_layer_tasks` and `update_continue` (`--no-capture`): 21 of 21 passed each time, in 21.0, 13.0, 14.0, 13.1 and 13.5 s. The `ran:` lines show the awk tests ran under `original-awk` (20231127), `mawk` 1.3.4, `busybox awk` 1.36.1, `gawk --posix` 5.2.1 and `awk`.
- I validated with `jsonschema` 4.26.0 (Draft 2020-12, `check_schema` first) against `schema/codebase-update-status-1.json`. Seven documents were valid: the two committed expectations, and five real outputs (pending with 2 kept, none, none with kept, odd and escaping `[kept]` records). Five mutations were all rejected: an extra field in an entry, no `key`, `kept` missing, `kept` not a list, `key` not a string.

## Milestones

| # | Line | Covering check | Fails on the old code |
|---|---|---|---|
| 1 | kept line, exit 0, `--status --json` lists it | `rust_layer_tasks::a_kept_table_is_said_remembered_and_given_back_when_the_owner_deletes_it` (exact line, a single `kept tasks.` line, `[kept]` content, `status_kept`, the exact `--status` text); `update_continue::status_says_what_is_left` and `continue_finishes_only_a_resolved_and_untouched_update` (expected JSON with `kept`) | yes: at b2e315c (`:502`, no kept line); at fe22409 (`update --status --json has no kept list`, both update_continue tests) |
| 2 | next release keeps it, line again; owner deletes it and the layer's comes back | same CLI test (v9.0.0 changes `fmt`, v9.1.0 changes only the version, with `fmt --verbose --check` asserted); `codebase-update/tests/patch_keys.rs` (4 new tests and the guard `without_the_record_..._conflicts`); `codebase-template/tests/lock.rs::the_tables_kept_..._read_back` | CLI yes. The library tests use the new API and cannot be built on the old code. The guard shows the old conflict |
| 3 | `new --shape rust-workspace` prints `Next:` with `add crate` | `new_rust_workspace_says_to_add_a_crate_before_run_check` (order of the two substrings, AGENTS.md, `simple` keeps its line) | yes. But the check never runs the line (F1) |
| 4 | `name = 'x'` and `[lib] name` first pass `run check` | `run_check_reads_a_single_quoted_name_and_a_package_after_a_lib_name` (real cargo, strict PATH, six `ok` lines); `the_awk_program_..._under_every_awk`, `the_lookup_reads_each_name_with_real_cargo_under_every_awk` | yes (exit 1 at b2e315c). The awk tests fail on the old tree only because it has no lookup (`:778`): that proves nothing. The coder's mutation is meaningful, and I reproduced it: `match(s, re, hit)` is a syntax error under original-awk and mawk and an error under `gawk --posix`. busybox accepts it silently |
| Obj. 2 doc | when a kept table stops being kept | `docs/update.md` lines 97-104, `design/04` | n/a |

Replays were run from `git archive` copies outside the repository, each with its own target dir:
- `t1` = b2e315c (the CLI tests on the old code): 3 of 12 fail, the three new ones.
- `t2` = fe22409 (the status tests, before 9a7bb2d): 3 of 21 fail, the kept test and the two status tests.
- `t3` = 2e3274b plus the final `rust_layer_tasks.rs` and the final status expectations: 7 of 21 fail, every new check.

Both test commits compile on their own. cc4dc80 is the reviewed tree minus documentation commits.

## Process

- Tests first. The CLI tests (b2e315c, fe22409) come before the code (5bcbb84, c3b3d06, d8a22d0, 9a7bb2d). The library tests (`patch_keys.rs` +4, `lock.rs` +1) are in the code commit 5bcbb84, so they were not written first. This is not blocking: the acceptance checks were first and fail on the old code.
- Tests changed after their commit:
  - existing tests: 5bcbb84 (struct literals gain `kept`); d8a22d0 (`update_shop.rs:364`, the three expectations, the golden guide, `expired-waiver.json` line 166 to 207, all version strings or line moves); `policy_repository` and the 1.0.0 update test now follow the tree version.
  - new tests: cc4dc80 (`found[0]` became `first()`); 5bcbb84 also reflows one line of `run_check_reads_...` (rustfmt only), which the report does not name.
  - No assertion was weakened. The update test now covers 1.0.0 to 1.2.0 instead of 1.0.0 to 1.1.0.
- Every touched file is inside `touches`, after ca545bf. `examples/` matches `cargo xtask shop --check`. No dependency was added, and `Cargo.lock` is unchanged. No secret. No decision was edited. The coder changed only the mission's status and Log; the orchestrator widened `touches` in ca545bf.
- Public API: `merge_keys_kept` (the caller's `recorded`), `FileInputs.kept`, `kept_tables` and `AnswersFile.kept` are plain data. There is no trait and no closure. A caller that passes a wrong record changes only which tables are treated as the owner's. Writing still goes only through `confined::write_required`.

## What I tried to break (outside the repository, real git policy repositories, real binaries of 39e915c and 2e3274b)

The policy repository had these tags:
- `v1.0.0`: the fixture rust 1.0.0.
- `v1.1.0`: the layers of 2e3274b (rust 1.1.0).
- `v1.2.0`: the layers of 39e915c. This release really changes the `fmt` script.
- Further tags made from 39e915c:
  - `v1.3.0`: version only.
  - `v1.4.0`: `fmt --verbose --check`.
  - `v1.5.0`: `fmt` renamed to `format`.
  - `v1.6.0`: `tasks` no longer patched.
  - `v2.0.0` to `v2.2.0`: a second patched file `extra.toml`, and a dotted table `[tasks."lint.x"]`.

**1. The MIS-0043 scenario and its variants.**
- `new` at v1.0.0, `add crate utils`, own `[tasks.fmt] run = ...`, update to v1.1.0. The result was `merged codebase.toml`, then `kept tasks.fmt of codebase.toml: your table, the layer's was not applied`, exit 0, and `[kept] "codebase.toml" = ["tasks.fmt"]`.
- Update to v1.2.0: no conflict, the kept line again, exit 0, the owner's `run` intact, `clippy` and `test` updated. The O4 conflict is gone.
- The same history with the update to v1.1.0 made by the 2e3274b binary, then 39e915c to v1.2.0: `conflict codebase.toml (key tasks.fmt.script changed on both sides)`, exit 1. A repository updated before this mission has no record and still hits O4 (owner decision D3).
- Owner deletes the table, then v1.3.0 (template unchanged): the layer's `fmt` comes back, `[kept]` is dropped, exit 0.
- The owner then puts back a similar own table in place of the layer's, then v1.4.0: `conflict ... tasks.fmt.script`. This is as `docs/update.md` says (the old render had the layer's table).
- Owner rewrites the recorded table to equal the layer's: v1.3.0 gives no line and the record stays. v1.4.0 gives `kept tasks.fmt ...`: the layer's new `fmt` is never applied, and only a deletion releases the table. This is documented (D2).
- Only `fmt` changes (v1.2.0 to v1.4.0): `kept codebase.toml (yours, unchanged upstream)` followed by `kept tasks.fmt ...`. The first line is false (F2).
- Rename (v1.5.0): the owner's `fmt` stays, recorded, and is no longer in `workflows.check`. No line says so.
- Key no longer patched (v1.6.0): `tasks.fmt` stays recorded and no line is printed. The layer's other tasks become empty `[tasks.clippy]`, `[tasks.deny]` and `[tasks.test]` headers, exit 0. The 2e3274b binary does the same, so this is older than the mission.
- Dotted key `[tasks."lint.x"]`: recorded as `tasks.lint.x`, and the next release gives `conflict codebase.toml (key tasks.lint.x.run changed on both sides)`, exit 1. This is the known NB-0095 leftover, now confirmed.
- Two kept tables in two files (`tasks.fmt`, `b.two` of `extra.toml`): both are said and recorded, and the next release changes both with no conflict. `--status` lists all three entries.
- Re-run at the same version: `rust 1.2.0 (unchanged)`, the kept line, no change. Dirty tree: CBK-0414.
- Stdout closed after 2 lines: exit 101 (a panic on EPIPE in `println!`) before anything was written. The tree was clean. This is older than the mission.

**2. A hand-edited `[kept]`.**
- Refused with CBK-0411 (exit 2) and a clear serde message, nothing written: a string instead of a list, a list of integers, and `kept = 3`. `--status` says `No update in progress.` with no hint (NB-0095 says so).
- Pruned at the next update of the file, with no panic: a key that does not exist, `""`, `tasks..x`, `tasks`, `tasks.fmt.run`, a duplicate.
- A path no layer generates (`nope.toml`, `../outside.toml`, `/etc/passwd`): nothing is read or written there. These entries are never pruned, and `--status` prints `kept a.b of /etc/passwd: ...` (F6).
- 20 002 entries and a 4 000-byte key: 1.0 s, pruned.
- A recorded `tasks.clippy` that the owner never wrote: kept as the owner's from then on. A hand edit, accepted.
- `extra.toml` a link to an outside file: `skipped extra.toml (it is a symbolic link ...)`, the outside file unchanged, the record kept.
- `.codebase/answers.toml` a link: `--status` reads it. `update` refuses: `cannot be written: it is a symbolic link ... nothing was written`. The outside file is unchanged.
- The 2e3274b binary on a file with `[kept]`: `update --status` works. `update`, `update --dry-run` and `add crate` exit with `CBK-0411 ... unknown field kept, expected one of version, answers, files, project`, with `fix: restore it from git, or run codebase new again`. The cause is shown, but the fix is wrong and harmful advice (F3). The same binary on `version = 2` says `fix: upgrade codebase`.

**3. `update --status`**, text and JSON, with and without a pending update: see Commands. While an update is pending, the text says `recorded in .codebase/answers.toml` for tables that are not recorded yet (F5).

**4. `Next:` line.**

| Case | Line printed |
|---|---|
| `simple` | `... && codebase check` (unchanged) |
| `rust-workspace` and `polyglot-monorepo` | `... && git add -A && codebase add crate <name> && codebase run check` |
| `--into-existing`, every shape | the old line |
| A custom layer that declares kinds `aaa` (no task) then `svc` (task `build`), plus a task for an undeclared `kind:ghost` | `codebase add svc <name>` |

Following the rust line literally (with `utils` for `<name>`) exits 1 with 3 errors CBK-0522 (`no project has a task fmt`) in both shapes: the new crate is untracked (F1). After a second `git add -A`, `run check` gives 7 `ok`.

**5. Package-name lookup**: the scripts' own text, under each of `original-awk`, `mawk`, `busybox awk` and `gawk --posix`, with real cargo 1.93. Every awk gave the right name for each of these:
- single quotes;
- `[package] # comment, name = "no"`;
- `[package.metadata.x] name/version`, after `[package]` and also in an earlier member;
- a nested inline `{ name, version }` in metadata;
- CRLF;
- directories `q"uote`, `back\slash` and `ü né`;
- `[lib] name` first;
- a renamed path dependency;
- an escaped JSON description;
- a multi-line string name;
- `package.name =` dotted;
- an inline `package = {...}` table;
- the unicode name `café`;
- 400 crates on one JSON line of about 1 MB.

The task fails (exit 1), with no silent pass:
- A member and a path dependency with the same name: cargo's `two packages named same`.
- A member reached through a link, and a crate under `crates/` that is no member: cargo's `believes it's in a workspace`.
- An invalid `Cargo.toml`: cargo's parse error, for the crate and for its siblings.
- `locate-project` printing a path not in the metadata, `{"root":""}` or garbage: `cargo metadata lists no package for <dir>/Cargo.toml`.
- The one silent case is a `locate-project` that exits 0 with empty output. It yields the first package of the workspace (F12, theoretical).

**6. NB-0084 is not weakened.** In this test, a layer `extra` patches `tasks.fmt` while rust patches `tasks`, and the owner wrote `[tasks.fmt]`. The 2e3274b binary gives no conflict at 1.1.0, then `conflict (keys tasks.fmt.inputs, tasks.fmt.run, tasks.fmt.script)` at 1.2.0. The 39e915c binary keeps the table whole at both releases (`for` and `run` only, no mix of `run` and `script`), with one kept line and `codebase check` exit 0. `owner_tables` still applies to old keys, as NB-0095 says.

**7. Cost of three cargo starts**, `codebase run check` on two warm crates, 5 runs each, median:

| Run | 2e3274b + rust 1.1.0 | 39e915c + rust 1.2.0 | Difference |
|---|---|---|---|
| `--jobs 4` | 326 ms | 516 ms | +190 ms, +58% |
| `--jobs 1` | 936 ms | 1532 ms | +596 ms, about +100 ms per task |
| `crates/utils#fmt` alone | 225 ms | 306 ms | +81 ms |

**8. Differential, 2e3274b against 39e915c, each with its own tree as policy.**
- `new` of the three shapes, `add crate`, `add app`, `add package`, and update v1.0.0 to v1.1.0 to v1.2.0 with no local change.
- Stdout is identical except `rust@1.1.0` becoming `rust@1.2.0` and the two `Next:` lines.
- The trees, once the policy path is normalised, differ only in the rust layer's `codebase.toml` lookup, the moved `AGENTS.md` line, `version`/`tree` in `codebase.lock` and the matching hashes. No `[kept]` appears when nothing is kept, and the update trees are byte-identical.

## Findings (none blocks)

- **F1. The `Next:` line fails when followed** (`crates/codebase/src/scaffold.rs:429-433`). `git add -A` comes before `codebase add crate <name>`, so the crate is untracked and `codebase run check` stops on CBK-0522, the very error O2 wanted to prevent. `rust_layer_tasks.rs:613` checks only the order of the substrings. A line like `cd demo && git init && codebase add crate <name> && git add -A && codebase run check`, plus a test that runs the line, would fix it. Not blocking: acceptance check 3 ("a Next: line with add crate") is literally true.
- **F2. A false file line next to the kept line** (`crates/codebase-update/src/ownership.rs:261-263`). When the merge leaves the file as it is, the outcome is always `Kept`/`UpstreamUnchanged`. Through a recorded table this now happens when upstream did change (v1.2.0 to v1.4.0, also v2.0.0 and v2.1.0): `kept codebase.toml (yours, unchanged upstream)` is followed by `kept tasks.fmt ...: the layer's was not applied`.
- **F3. An older binary gives the wrong fix** (`crates/codebase-template/src/lock.rs:422` of the old binary). `[kept]` is written under `version = 1`, so a binary before MIS-0047 says to restore the file from git or to run `codebase new` again. With `version = 2` it would say `upgrade codebase` (D1).
- **F4. Dotted keys**: recorded with `.` joins, then a conflict at the next release (NB-0095, confirmed).
- **F5.** `crates/codebase/src/pending.rs:345`: while an update is pending, the text says `recorded in` for tables not recorded yet.
- **F6.** `crates/codebase-update/src/record.rs:125`: entries for paths no layer generates (including `../x` and absolute paths) are never pruned and are printed by `--status`. Harmless, since nothing reads or writes them.
- **F7.** The library tests are in the code commit 5bcbb84, and a rustfmt-only reflow of a test in that commit is not named in the report.
- **F8.** About +80 to 100 ms per rust task (three cargo starts), +58% on a two-crate `run check`.

## Notebook candidates

- Rename and stop-patching (v1.5.0, v1.6.0): an orphaned recorded table stays recorded and nothing says so. When a key stops being patched, the layer's tables are left as empty headers, exit 0. That second part is older than the mission.
- `schema/codebase-update-status-1.json` gained a required `kept` under the same `/1` name. A consumer validating with the previous schema rejects the new output, which I checked with the old schema.
- The awk tests return Ok when no awk is found. CI's `ran:` lines are not visible, so the CI awk set is unknown (probably only mawk).
- Exit 101 on EPIPE before the state is written: older, NB-0084.
- A `locate-project` that exits 0 with empty output selects the first package. `case "$manifest" in '{"root":"'*) ;; *) exit 1;; esac` would close it.

## Owner decisions that remain

- **D1. Where the record lives**: `[kept]` in `.codebase/answers.toml`, under `version = 1`, or a version bump so that older binaries say `upgrade codebase` (F3), or the lock.
- **D2. When a table stops being kept.** Today a recorded table stays the owner's even when it equals the layer's, so it never receives the layer's changes again, and it stays recorded after a rename or when the key is no longer patched. Only deletion releases it. Alternatives: release it when it equals the old render, or say so in the line.
- **D3. Repositories updated before MIS-0047** have no record and still conflict at the next release (O4). They could be accepted as they are, given a one-time migration, or covered by a note in the CHANGELOG.
- **D4. Wording**:
  - the update line: `kept tasks.fmt of codebase.toml: your table, the layer's was not applied`;
  - the status line, `recorded in .codebase/answers.toml`, also used while an update is pending (F5);
  - the file line of F2;
  - the order in the `Next:` line (F1).
