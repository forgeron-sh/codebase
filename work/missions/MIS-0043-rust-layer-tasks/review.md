# MIS-0043 review (reviewer, full lane, T2)

Reviewed sha: `98ed33989016f9cbcb3f11f1fd47a29c77904669` (branch `claude/optimistic-ptolemy-frzxhv`).

## Verdict: valid

No blocking finding. Every acceptance check has a test that reads it and that fails on the code before the change. The engine change (`toml_paths`, `json_paths`) refuses every malformed list cleanly and never panicked under attack. `codebase update` from rust 1.0.0 to 1.1.0 lost nothing the owner wrote and wrote no conflict markers in any scenario I tried. Points for the owner are below: the severity of `exact_versions`, a fresh repository that fails `run check` until it has a crate, a kept table that is never reported, and the conflict it causes at the next release.

## Command results

- CI `ci` run 47156773762, head sha `98ed339`, event `pull_request`, conclusion success. The scope job says `mode full`. Linux `check` job 144433081326: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` with **1412 passed, 10 skipped**, the differentials (ecosystems 4/4, update `merge_differential` 1 passed 1 skipped), `observe_size`, and `codebase check` / `check --strict --delegates` both conform. `tools-real` run 47156773782 passed.
- My own runs, with `CARGO_TARGET_DIR` inside the worktree (`.review-target`, deleted at the end):
  - `cargo nextest run -p codebase-template -p codebase-update`: 252 passed, 1 skipped.
  - `cargo nextest run -p codebase --test rust_layer_tasks`: 9 passed, 0 skipped. With `--no-capture`, no test printed `skipped:`, so the cargo and cargo-deny paths really ran on this machine.
  - `rust_layer_tasks` 5 times in a row: 1.078 s, 0.961 s, 1.065 s, 1.200 s, 1.118 s, all 9/9. `merge_differential --run-ignored only`: 1 passed, 3.644 s.
  - `cargo xtask shop --check`: exit 0. `codebase check` of this repository: conform, 16 rules.

## Acceptance checks and the check that covers each

| # | Line | Covering check (all in `crates/codebase/tests/rust_layer_tasks.rs` unless named) | Fails before the change |
|---|---|---|---|
| 1 | `workspace` lists the root and both crates | `every_crate_is_a_project_of_the_workspace` (exact set of `(id, kind)`) | yes, at e3d0384: left `{(".", "repository")}` |
| 1 | `plan check` lists the tasks | `plan_check_lists_the_tasks_of_each_crate_and_the_built_in_check` | yes |
| 1 | `run check` exits 0 | `run_check_passes_then_names_the_fmt_of_the_crate_whose_formatting_broke` (strict PATH, cleared environment, real cargo) | yes |
| 2 | broken formatting: exit 1, names that crate's `fmt` | same test, second half (`failed crates/core#fmt`, not `crates/utils#fmt`) | yes |
| 2 | `--affected --base HEAD` selects only that crate | `affected_selects_only_the_tasks_of_the_crate_that_changed` | yes |
| 3 | update from rust 1.0.0 brings the ecosystem and tasks, keeps owner files | `update_from_rust_1_0_0_brings_the_ecosystem_and_the_tasks_and_keeps_the_owners`; engine side `crates/codebase-update/tests/patch_keys.rs::a_table_the_owner_wrote_under_a_newly_patched_key_is_kept_whole` | yes (both) |
| 4 | `cargo xtask shop --check`; `codebase check` of this repository | CI steps and my own runs above | n/a |
| Engine | several keys per file, each recorded in the lock | `crates/codebase-template/tests/patch_keys.rs` (7 tests) | 6 of 7 fail on 334af00. Only the regression `a_single_toml_path_is_still_one_key` passes. The three refusal tests fail only on the wording of the message, because the old code also refused `toml_paths` as an unknown field. Of the 4 update tests, only the guard `..._kept_whole` fails, as the report says |
| Settled | deny skips without cargo-deny; message when cargo is missing | `deny_skips_with_a_line_when_cargo_deny_is_not_installed`, `a_task_says_where_it_looked_when_there_is_no_cargo` | yes |
| Settled | `deny.toml` of a proprietary repository | `cargo_deny_does_not_check_the_licence_of_the_workspace_own_crates`. I replayed it by hand: with `[licenses.private]` removed, `cargo deny check licenses` exits 4 (`rejected: license is not explicitly allowed`); with it, exit 0 | yes |

Replays on the old code were run from `git archive` copies outside the repository, each with its own target dir: 334af00 (tests, engine before 99dc52a) and e3d0384 (tests, rust layer 1.0.0). Both test commits compile on their own.

## What I tried to break (outside the repository, real git repositories, real `codebase` binary)

**1. Update from rust 1.0.0 to 1.1.0 with owner edits.** I used a policy repository tagged v1.0.0 (the fixture `tests/fixtures/update/rust-1.0.0` over the tree) and v1.1.0 (the tree), with `codebase new` plus `add crate utils` at v1.0.0, owner commit, then `update --to rust@v1.1.0`.
- The owner wrote `[ecosystems.cargo] projects = "workspace"`, an own `[tasks.fmt] run = ...` and `[workflows.check] steps = ["fmt"]`. All three were kept byte for byte, with nothing added. `clippy`, `test` and `deny` were added. There were no markers, exit 0, and the line was `merged codebase.toml (local + upstream, no conflict)`. Nothing tells the owner that the layer's `fmt`, `ecosystems.cargo` and `workflows.check` were not applied (see O3).
- The owner deleted `[kinds.crate]`: the deletion was kept. The owner deleted `paths` inside it: the deletion was kept. The owner edited `paths`: the edit was kept. The owner added their own `[tasks.lint]` and `[workflows.release]`: both were kept. There were no markers in any of these cases. In the two delete cases the new `[workflows.check]` then fails `plan check` with CBK-0522 (no project has `fmt`). That follows from the owner removing the kind, but `update` reports success.
- Re-run on its own result (`--to rust@v1.1.0` again): `rust 1.1.0 (unchanged)`, `codebase.toml` kept. A dirty tree is refused with CBK-0414.
- **Next release.** I made a v1.2.0 that changes the `fmt` script and adds `--locked` to clippy, and updated the repository whose `[tasks.fmt]` was kept. Result: `conflict codebase.toml (key tasks.fmt.script changed on both sides)`, exit 1, and no markers in the file. The owner never had a `script`. The old render (1.1.0) has the layer's `fmt`, so the table that was "kept whole" now counts as an owner deletion. See O4.
- Interrupted run: piping `update` into `head -3` killed it after it had written `codebase.toml` and before it wrote `.codebase/update/`. The tree was left half-updated with no `--abort` available. This happens before this mission (state is written after the listing) and is not caused by it. See the notebook candidates.

**2. Hostile `patch` tables in `layer.toml`** (through `codebase new --policy path:`). Every case below is refused with CBK-0400 or CBK-0413, with a clear message and no panic:
- `toml_paths = []`: "names no key".
- `["kinds","tasks","kinds"]`: "names `kinds` twice".
- `["kinds","tasks","tasks.fmt"]`, and the same in reverse order: "`tasks.fmt`, which is inside `tasks`".
- `"tasks..fmt"`, `""`, `"kinds."`: "has an empty part".
- `toml_path` together with `toml_paths`, and `toml_paths` together with `json_paths`: "needs exactly one of".
- A string instead of a list: a TOML type error.
- A key absent from the template: CBK-0413.
- `kinds` together with `kindsx` is not treated as nested. Correct.

A second layer `extra` that also patches `tasks` and `workflows` merges deterministically: three renders were identical except for the name, and the lock lists `rust:...` then `extra:...`. With `merge = "deep"`, though, `[tasks.fmt]` ends up holding both the rust `script` and the extra `run`. `codebase new` exits 0 and the following `codebase check` refuses the result with CBK-0114. With `merge = "replace"`, extra wins whole. A hand-edited `codebase.lock` with nested, repeated or empty patch keys did not panic `update`.

**3. The task scripts under hostile conditions.** These were real `codebase run check` runs with `env -i PATH=/usr/bin:/bin`.
- Crate directories `my crate`, `q$(touch PWNED_DIR)x`, `it's "q"`, and `nl<newline>x` all run fmt, clippy and test `ok`, and no file named PWNED was created anywhere.
- `name = "x$(touch .../PWNED_NAME)"` is refused by cargo (invalid character), with no execution.
- A `Cargo.toml` with no `name` breaks the whole cargo workspace, so every crate task fails. That is cargo's own behaviour.
- **Fragile name extraction**: `name = 'sq'` is valid TOML and valid Cargo, but `sed` extracts nothing and the result is `package name cannot be empty` / "package `` is not a member". A `[lib] name = "aaa"` written before `[package]` gives `package ID specification aaa did not match` (`layers/rust/files/codebase.toml.j2:26,43,61`). Not blocking. See the notebook candidates.
- With `HOME` unset and no `CARGO_HOME`, the task exits 127 with the message that lists every place it looked. With `HOME` unset and `CARGO_HOME` set, it works.
- **A fake `cargo` in `$CARGO_HOME/bin`** (prints, exits 0) is trusted. `run check` passed, exit 0, on a crate with broken formatting. The next run with the real cargo was not served from any cache: it re-ran and failed `fmt`, and a dependency's API change re-ran and failed the dependent's clippy. The risk: `CARGO_HOME` is searched before anything else and is passed through to the task. Whoever controls the environment of `codebase run`, or the contents of `$CARGO_HOME/bin`, decides what "fmt/clippy/test passed" means. Two cases make this real: a CI that restores `~/.cargo` from a cache a pull request can write, and the remote cache planned for later, because the cargo binary is not an input of the task key, so a result produced by a substituted cargo could be shared. This is the same trust level as PATH today, so it is not blocking. A fake cargo on the caller's PATH is not reached, because the strict PATH of `run` drops it (exit 127).

**4. `codebase run check` with no crate:** `codebase new --shape rust-workspace` with no crate added fails `plan check` and `run check` with three CBK-0522 errors (steps `fmt`, `clippy`, `test` select no task), although `codebase check` conforms. After `codebase add crate utils`: `codebase:check`, `utils#fmt`, `utils#clippy` and `utils#test` are all `ok`. The run leaves an untracked `Cargo.lock` at the root.

**5. `exact_versions = "all"` at error.** In the fresh repository, `cargo add serde` writes `serde = "1.0.229"`. Once staged, `codebase check` exits 1 with `error[CBK-0319]: serde is 1.0.229 in crates/utils/Cargo.toml, not an exact version` and a fix that names `"=1.0.229"` and `cargo update`. `run check` fails at `codebase:check`. The message is clear. An unstaged edit is not seen by `codebase check` (it reads the index), which is behaviour from before this mission.

**CBK-0539 and this repository.** The claim holds. The layer's `[workflows.check]` lives only in `layers/rust/files/codebase.toml.j2`, a file that is rendered at `new`/`update`. `extends` merges only `rules/`, which holds no task or workflow of rust. `codebase plan check` here gives `.#check`. On a copy of this repository, `codebase update` stops with CBK-0411 (no `.codebase/answers.toml`), so the template cannot reach it, and `codebase lock` leaves `codebase.lock` unchanged, which also confirms the re-pin. The protection depends on two things: this repository not being made by `codebase new`, and NB-0070 (layer fragments read by `workspace`) not moving the workflow into `rules/`.

## Process checks

- Tests came before code for the engine (334af00 then 99dc52a) and for the layer (e3d0384 then 0a6def9). 65ba7cd adds its test and the `deny.toml` change in one commit. I replayed that check by hand (above), so it does guard the change, but the order was not followed. Not blocking.
- Changed existing tests: `crates/codebase/tests/update_shop.rs:364`, `tests/expect/update/shop-{clean,conflict}.txt`, `tests/golden/update/shop/GUIDE.md` (`rust 1.0.0` became `rust 1.1.0`) and `tests/expect/shop/expired-waiver.json` (line 76 became 166). Only the expected version string and a line number changed. No assertion was weakened. The report's "tests fixed after their commit" names only the fixture `rust-1.0.0/layer.toml`, not these. `rust_layer_tasks.rs` only gained lines after e3d0384.
- Touches: `Cargo.lock` (root, one line, the `toml` dev-dependency of `codebase-update`) is not in `touches`, which names `codebase.lock` only. The dependency is a workspace dependency already pinned (MIT/Apache-2.0) and used for dev only. The changes under `layers/base`, `xtask/tests/socle.rs` and `crates/codebase/tests/layers_new.rs` come from the MIS-0044 merge. `design/04-scaffold-and-update.md` stands in for the `design/04-templates-and-update.md` that the mission names, which does not exist; the coder reported this.
- No decision edited. The mission file changed only in `status` and the Log. No secret. `examples/` matches `cargo xtask shop --check`.
- Public API: `FileDecl.patch` became `patches: Vec<PatchSpec>`. `Layer`'s declarations are private and come only from the parsed `layer.toml`, so the list checks cannot be bypassed through the API. A hand-edited lock is the only other source, and it did not panic.

## Decisions and limits of the report: what the owner should decide

- **O1. `exact_versions` at error, not warning.** The mission settled "warning, to be confirmed by the owner". The layer cannot express that, because a built-in rule takes its severity only from `[policy] severity_default`. Today the first plain `cargo add` in a fresh repository fails `check`. The owner should choose between three options: accept error, which is the honest state of the policy; set the policy to warning repository-wide; or ask for per-rule severity of built-ins in the engine.
- **O2. A fresh rust repository fails `run check` (CBK-0522) until it has a crate.** This is the out-of-the-box state of `codebase new --shape rust-workspace`. It is what the mission's "Why" was fixing, now with a different code. The options are an engine rule that lets a workflow step select nothing, a first crate made by `new`, or documenting `add crate` as the first step.
- **O3. A kept table is never reported** (`kept_keys` is not printed, `crates/codebase-template/src/patch.rs:458`). The owner's `[tasks.fmt]` silently replaces the layer's, and `update` says `no conflict`. Combined with O4, I think this needs a decision rather than a notebook line.
- **O4 (found in review).** The table that was "kept whole" turns into a conflict at the next release that changes that task (`tasks.fmt.script changed on both sides`, above). `docs/update.md:95` promises "kept whole ... no conflict" without saying that this holds only for the update that first patches the key. The owner should decide whether a kept table is remembered as the owner's in the lock, or whether the doc says so.
- Notebook level, no decision needed: the untracked root `Cargo.lock` makes `--affected` select every crate until it is committed (the layer or `new` could create and commit it). `sh` scripts mean no Windows (out of scope). The cargo-finding loop is written four times. NB-0070.

## Notebook candidates

- `layers/rust/files/codebase.toml.j2:26,43,61`: the package name comes from `sed` and only matches double-quoted `name` lines, and it takes the first match in the file. `name = 'x'` and a `[lib] name` before `[package]` both break the crate's tasks. `cargo metadata --no-deps --format-version 1 --manifest-path Cargo.toml` (or `cargo pkgid`) would read the name the way cargo does.
- `$CARGO_HOME/bin/cargo` is trusted first and the cargo binary is not part of the task key. Before the remote cache lands, add the toolchain identity (`cargo --version`, `rustc -vV`) to the key, or mark these tasks as not shareable.
- `crates/codebase-template/src/patch.rs:396`: `owner_tables` applies to every patched key, not only to a key the old version did not patch. An owner's `[kinds.service]` under `kinds`, which rust 1.0.0 already patched, would also be kept whole and unreported if a later layer adds `kinds.service`. `docs/update.md` describes only the new-key case.
- Two layers that deep-patch the same task produce a task with both `run` and `script`. `codebase new` exits 0 and the next `check` fails with CBK-0114. The render could refuse this.
- `codebase update` writes merged files before `.codebase/update/state.json`. If it is interrupted in between (an EPIPE on stdout in my run), the tree is left half-updated with no `--abort`. This predates this mission.
- `rust_layer_tasks` tests that lack cargo or cargo-deny `return Ok(())` after an `eprintln!`, so they report PASS, not SKIP. A CI image without rustup at `~/.cargo/bin` would make acceptance checks 1 and 2 pass vacuously.
- Process: 65ba7cd puts its test and its change in one commit. The root `Cargo.lock` is outside `touches`. The report does not name the version-string updates of existing tests and expectations.
