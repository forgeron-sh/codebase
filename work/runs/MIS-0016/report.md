# MIS-0016 report (agent handoff)

Written by the orchestrator from the coder's final message: the coder's session could not create this file (the Write tool refused it). Nothing below was re-verified by the orchestrator.

Status: mission set to `review`, branch `claude/mis-0016-agent-handoff`. No pull request opened, nothing merged.

## Commits (from 874980a, in order)

- `ccafafa` test: J1 checks (guide goldens, fixtures, harness, changelog tests) plus the state types and stubs so that it compiles.
- `e3cfd4e` feat: the guide and the changelog excerpt.
- `e6e48fd` chore: regenerated state schema.
- `5b9465f` test: J2 checks (`update_handoff`), a `CHANGELOG.md` in the pending fixture, hint line in two older tests.
- `565f8fb` feat: `--handoff`, state population, findings kept after a failed `--continue`, hint line, regenerated `tests/expect/update/state.json`.
- `4c959e3` test: J3 check (`handoff_pointer`).
- `02f716c` feat: AGENTS.md pointer line in the `base` layer, `cargo xtask shop` regenerated examples, `codebase lock` refreshed, `docs/handoff.md`.
- `27a6cb8` docs: mission Log, status `review`.

## Results reported by the coder

- `cargo fmt --all`: no change left.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 603 run, 603 passed, 7 skipped. `cargo-deny` 0.21.0 and `cargo-nextest` were installed; `cargo deny check` passes and the xtask `cargo deny` and `lint-selftest` tests passed in the run.
- `cargo xtask shop --check`: exit 0. `cargo run -p codebase -- check --strict`: exit 0 (0 errors, 0 warnings, 1 info).
- The handoff, continue and abort tests passed 3 runs in a row.
- Not run: macOS and Windows.

## What was built

- `codebase update --handoff` writes `.codebase/update/GUIDE.md` and `conflicts/<path>/{base,yours,upstream}` from `state.json` alone. It replaces `conflicts/` entirely, so it is idempotent. It prints `Wrote .codebase/update/GUIDE.md: give it to your agent.` Without a pending update it exits 1 with `No update in progress.` (existing `CBK-0420`). It is mutually exclusive with `--continue`, `--abort`, `--status`, `--to`, `--defaults`, `--answers`, `--dry-run` and `--accept-moved-tag`.
- The stop summary of `update` has the extra line `Hand off to an agent: ...`.
- `codebase_update::guide(&State) -> String` is a pure function: header `<!-- codebase-update-guide/1 -->`; Goal; Files to edit (a fenced block, exactly the sorted `allowed`); one section per conflicted file; Migrations that ran; Findings to fix; Rules of resolution; How to finish. `codebase_update::changelog_excerpt` selects the sections in (old, new]; it ignores a `## ` inside a fenced block and tolerates a date after the version.
- State additions are optional fields, so the schema stays `codebase-update-state/1`: per layer `changelog`; per conflict `layers`, `regions`, `values` (both key values) and `versions` (base, yours, upstream as `{encoding: utf8|hex, content}`); top level `migrations` and `findings` (the errors of the last failed `--continue`). A MIS-0015 state still parses and still gives a guide ("not recorded").
- `layers/base/files/AGENTS.md.j2` has the pointer line once. Examples and `codebase.lock` are regenerated (the `base` tree hash changed, the version stays 1.0.0). `docs/handoff.md` documents the handoff and the optional layer `CHANGELOG.md`.
- No new error code was needed.

## Milestones to checks

| Line | Check |
| --- | --- |
| J1 | `cargo nextest run -p codebase-update --test guide --test changelog`: 7 state cases (one file; two layers with region and key conflicts; special kinds with no base, add, modify/delete both ways, binary; a migration; a failed `--continue` with 2 findings; a long diff; a legacy state), goldens byte for byte, header, no CR, the Files-to-edit block equals `allowed`, section order, the 200-line cut |
| J2 | `cargo nextest run -p codebase --test update_handoff` (9 tests): exit 0 and the exact line; GUIDE equals `guide(state.json)`; the three versions equal the v1.0.0 render, the committed file and the v1.1.0 render; a second `--handoff` gives the same bytes, also after the tree was edited; stale `conflicts/` files removed; no file other than `state.json` holds the temporary directory; `git status` shows nothing under `.codebase/update/`; exit 1 without an update; flag exclusions; findings after a failed `--continue`; a removed side is absent; a migration that ran; the `base` `.gitignore` line |
| J3 | `handoff_pointer` (the line once in the base layer, `examples/shop` and `examples/shop-rust`, absent from the rust and ts layers); `cargo xtask shop --check` exit 0; `check --strict` exit 0; `layers_new` passes in the workspace run |

## Decisions where the mission left room

- The old-to-working diff is computed by the guide from the stored versions, not stored itself (same information).
- The three versions are stored in the state because `--handoff` runs later, after the agent edited the tree, and layers are not fetched again.
- The guide does not print layer sources, so it never holds the policy path. `state.json` still does (sources as written, MIS-0015), so the J2 line "no file under `.codebase/update/` contains the temporary directory" is checked for every file except `state.json`. The owner may want `state.json` changed.
- The Findings section goes after "Migrations that ran".

## Deviations and things to know

- Outside `touches`: `schema/codebase-update-state-1.json` only (generated, needed by the state additions; a test compares it). `tests/expect/update/state.json` is inside `touches` (`tests/expect/update/`; the coder's message and this report first said otherwise, the reviewer corrected it). It changed for the new fields and because the pending fixture now has a `CHANGELOG.md`, so the `base` tree and commit hashes changed. They were taken from the real output, not computed independently; the `kit` tree is unchanged, which supports it.
- `update_cli::a_conflict_leaves_markers_and_the_bookkeeping_untouched` and `update_continue::the_state_is_written_when_conflicts_remain` now expect the extra hint line; the coder says no assertion was weakened.
- Tests first, with a caveat: the J1 tests commit includes the state types and stubs so that it compiles. Only the `one-file` golden was written by hand before the code, and it matched byte for byte; the other goldens were generated from the implementation and read through. The `expect/state.json` update is in the J2 code commit, not the J2 tests commit.
- The coder's own test `every_guide_is_well_formed` was adjusted: a state without versions (legacy) does not point to `conflicts/` files.
- No check guards a fix, so none was replayed on old code.
- A key conflict still leaves no marker (`work/notebook/NB-0001`): the guide tells the agent to set the keys; `--continue` cannot verify it.
- Left to the owner: the pull request, the review, the `flow-log` row, and macOS and Windows runs in CI.
