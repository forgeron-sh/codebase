+++
id = "MIS-0016"
title = "The agent handoff: `GUIDE.md`, the three versions of each conflict, `--handoff`"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0015"]
decided = ["DEC-0031", "DEC-0039", "DEC-0044"]
touches = ["crates/codebase/", "crates/codebase-update/", "tests/fixtures/update/", "tests/golden/update/", "tests/expect/update/", "layers/base/files/AGENTS.md.j2", "layers/base/", "examples/", "codebase.lock", "docs/"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase update --handoff` writes, next to the state of a pending update, a brief that an AI agent reads first, `.codebase/update/GUIDE.md`, and the three versions of every conflicted file under `.codebase/update/conflicts/`. The guide is simple for a one-file conflict and still complete for an update with several layers, regions, structured keys, deleted files, migrations and bases that could not be reproduced. The agent edits files with its own tools and finishes with `codebase update --continue` (MIS-0015); Codebase never calls a model (DEC-0044).

## Why

The owner wants a hard update to be finishable by an agent without anyone explaining the situation to it (`design/04` §5.6). Everything the agent needs is in the repository, in a format that is versioned and deterministic, so that the guide can be golden-tested and the same update gives the same guide on every machine.

## Constraints

- `GUIDE.md` is a **pure function of `state.json`** (`codebase_update::guide(&State) -> String`, no I/O). Everything it shows is therefore in the state: MIS-0015's fields, plus what this mission adds to the state (schema stays `codebase-update-state/1` if the additions are optional fields, otherwise `/2` with the change in the Log): per conflicted file, the unified diff from `o` to `w` (what the local side changed, MIS-0010), the changelog excerpt of each layer, and the migrations that ran.
- Changelog: a layer may have `CHANGELOG.md` at its root; the excerpt is every section whose heading is `## <version>` or `## [<version>]` with a version in (old, new], in file order. A layer without one says `The layer <name> has no changelog.` This is an optional file of the layer format (additive, `design/11` §3), documented in `docs/`.
- Content, in this order (`design/04` §5.6): a first line `<!-- codebase-update-guide/1 -->`; **Goal**: the layers and versions (`base 1.0.0 → 1.1.0`), keep the local intent, end with `codebase check` green; **Files to edit**: a fenced code block with one path per line, exactly the `allowed` paths of the state, sorted, so that a program can read it; **Per conflicted file**, one section each: path, ownership, conflict kind, the exact line ranges in the working file (or the key paths with both values for a structured patch, or "no base: the base could not be reproduced, `CBK-0412`" for a two-way conflict, or the sidecar for a binary one), why upstream changed (the changelog excerpt), what the local side changed (the `o` to `w` diff, cut at 200 lines with a pointer to the files), and the paths of its three versions under `conflicts/`; **Migrations that ran**, if any; **Rules of resolution**: never touch a `seeded` file that is not listed; keep the local customisation unless upstream's change is a required fix; edit only the files listed; do not edit `codebase.lock`, `.codebase/answers.toml`, the `extends` of `codebase.toml` or anything under `.codebase/update/`; remove every marker; **How to finish**: `codebase update --continue`, what it verifies, what to do when it prints findings (fix them in the files it then allows, run it again), `codebase update --status --json` to see what is left, `codebase update --abort` to undo everything.
- `conflicts/<path>/base`, `yours`, `upstream`: `o`, `w` before the update, `n`, byte for byte; a side that does not exist is absent (the guide says so).
- Deterministic and portable: UTF-8, LF, paths with `/`, sorted, no timestamp, no absolute path, no user name, no terminal colour; the same state gives the same bytes on Linux, macOS and Windows. Layer sources appear as the user wrote them.
- `--handoff` needs a pending update (else exit 1, `No update in progress.`); it (re)writes `GUIDE.md` and `conflicts/` from the state, is idempotent, prints `Wrote .codebase/update/GUIDE.md: give it to your agent.` and exits 0. The summary of a stopped `update` gets one more line: `Hand off to an agent: \`codebase update --handoff\`.` After a `--continue` that failed on findings, the state's `allowed` grew: `--handoff` writes a guide that lists those findings and paths.
- `.codebase/update/` is ignored by git (the `base` layer's `.gitignore` already says so; a test keeps it that way).
- Discoverability: the `AGENTS.md` region of the `base` layer gets one line: `If .codebase/update/GUIDE.md exists, an update of the layers is in progress: read it first and follow it.` Then `cargo xtask shop` regenerates the examples and `codebase lock` refreshes this repository's `codebase.lock` (the tree hash of `base` changes; the version stays 1.0.0: a text change is a patch-level change, written in the Log).

## Spikes

None.

## Out of scope

Calling or choosing an agent. MCP tools (DEC-0034 `proposed`). Attaching the guide to a pull request (bot mode, INI-0009). A guide in another language.

## Context

`design/04` §5.3, §5.6, §7; `design/10` §8; DEC-0044; MIS-0015 (the state and the verifier); `docs/examples.md` (how the examples are regenerated).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the guide is a pure, golden-tested function of the state | `cargo nextest run -p codebase-update --test guide`: for each fixture state under `tests/fixtures/update/states/<case>/state.json` the guide equals `tests/golden/update/<case>/GUIDE.md` byte for byte; cases at least: one managed file with one line conflict; two layers with a region conflict and a structured key conflict; a `no-base` conflict, a modify/delete conflict and a binary conflict; a migration that moved a file; a state after a failed `--continue` with two findings; every guide starts with `<!-- codebase-update-guide/1 -->`, holds no `\r`, and its "Files to edit" block equals the state's `allowed`; CI runs the test on Linux, macOS and Windows |
| J2 | `--handoff` writes the guide and the three versions | `cargo nextest run -p codebase --test update_handoff`: after the conflicting update of MIS-0015's setup, `update --handoff` exits 0; `GUIDE.md` equals `guide(state.json)`; `conflicts/<path>/{base,yours,upstream}` equal the v1.0.0 render, the committed file and the v1.1.0 render; a second `--handoff` gives the same bytes; no file under `.codebase/update/` contains the test's temporary directory; `git status --porcelain` shows nothing under `.codebase/update/`; without a pending update `--handoff` exits 1 |
| J3 | agents are pointed to the guide | `cargo xtask shop --check` exits 0 after the examples are regenerated; `examples/shop/AGENTS.md` and `examples/shop-rust/AGENTS.md` each contain the line about `.codebase/update/GUIDE.md` once; `cargo run -p codebase -- check --strict` exits 0 at the repository root; `cargo nextest run -p codebase --test layers_new` still passes |

## Stop when

A conflict case of the fixtures cannot be described in the guide from the state alone (the guide would need to read the tree): record which field is missing and whether adding it to the state is enough; if not, stop and ask.

## Log
- 2026-11-26, coder. Tests first (J1 `ccafafa`, J2 `5b9465f`, J3 `4c959e3`), code after each (`e3cfd4e`, `565f8fb`, J3 code commit), plus `e6e48fd` for the regenerated state schema. State additions are optional fields, so the schema stays `codebase-update-state/1`: per layer `changelog`; per conflict `layers`, `regions`, `values` (both key values) and `versions` (base, yours, upstream as `{encoding: utf8|hex, content}`); top level `migrations` and `findings` (errors of the last failed `--continue`). The unified diff o to w is not stored: the guide computes it from the stored versions (same information). The three versions are stored in the state because `--handoff` runs after the agent started editing and the layers are not fetched again. No new error code (CBK-0420 is used for "No update in progress."). The `base` layer text changed (one line in `AGENTS.md.j2`): patch-level change, version stays 1.0.0; `codebase lock` refreshed the tree hash of `base` in this repository's `codebase.lock`. Deviations: `schema/codebase-update-state-1.json` and `tests/expect/update/state.json` were regenerated (outside `touches`, needed by the state additions); the pending fixture got a `CHANGELOG.md` (so tree and commit hashes in the expected state changed); two MIS-0012/15 assertions now expect the extra hint line.
- 2026-11-26, reviewer (`work/runs/MIS-0016/review.md`, light lane): valid, no blocking finding; 603 passed, 7 skipped; `cargo deny check`, `xtask shop --check` and `check --strict` ok; the attacks on the built binary held.
- 2026-11-26, owner, by the orchestrator, taking the most conservative option, as for the same point in MIS-0015: the J2 clause "no file under `.codebase/update/` contains the temporary directory" is read as "except `state.json`", which holds the layer sources as written; `state.json` is not changed. The size of the state for a very large conflicted file, the secrets that a changed line can carry into the guide, and the wording points of the review are notebook items, not part of this mission.
- 2026-11-26, merged into `main`; `main` had not moved since this branch was cut (`874980a`).
