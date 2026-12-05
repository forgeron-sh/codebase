+++
id = "MIS-0015"
title = "A pending update: the state file, `--continue`, `--abort` and `--status`"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0012"]
decided = ["DEC-0014", "DEC-0039", "DEC-0044", "DEC-0046"]
touches = ["crates/codebase/", "crates/codebase-update/", "crates/codebase-vcs/", "schema/", "tests/fixtures/update/", "tests/expect/update/"]
risk = "T1"
needs_owner = []
+++

## Objective

When `codebase update` stops on conflicts it writes `.codebase/update/state.json`. `codebase update --continue` verifies the resolution and finishes the update; `codebase update --abort` puts back the exact tree the update started from; `codebase update --status [--json]` says what is left. Codebase, not whoever resolved the conflicts, decides that the update is finished (DEC-0044).

## Why

An update that stops halfway must be either finished or undone without guessing. The same verifier serves a human with an editor and an agent with a guide (MIS-0016); the agent cannot declare itself done.

## Constraints

- `state.json`, schema `codebase-update-state/1`, written by `update` when conflicts remain, holds: the schema string; the commit `HEAD` pointed to when the update started; per layer, the name, source, old and new version, tag, commit and tree; per path that the update wrote, created or deleted, its outcome (MIS-0011), ownership, conflict kind, line ranges or keys, and the SHA-256 of the content the update wrote (or `null` when it deleted it); the list of conflicted paths and sidecars (`.rej`, `.upstream`); `allowed`, the paths a resolution may change (at first: the conflicted paths); the pending `codebase.lock` and `.codebase/answers.toml` texts and the new `extends` references, so that `--continue` needs no network; the labels of the markers. Its JSON Schema is committed as `schema/codebase-update-state-1.json` and kept in step by a test. Keys are written in a fixed order, paths with `/`, LF, no timestamp, no absolute path of the machine except inside layer sources as the user wrote them, no user name: the file is byte-identical on the three systems for the same update and the same sources.
- After a stop, the summary of `update` ends with: `Resolve the conflicts, then run \`codebase update --continue\`. Undo everything: \`codebase update --abort\`.`
- While `.codebase/update/state.json` exists, `update` (without one of the three flags) refuses with exit 1 and names `--continue`, `--abort` and `--status`.
- `--continue`: (1) refuses, exit 1, while a conflicted path still holds a marker line: a line that starts with `<<<<<<< yours` or `>>>>>>> upstream ` (the labels of the state), or a line `=======` between two such lines; or while a sidecar remains. Text that only looks like a marker (`=======` under a Markdown heading, outside any marker pair) is not a marker. The message names each file and line. (2) refuses, exit 1, when a path outside `allowed` differs from what the update wrote (hash in the state), or when an untracked, not ignored file appeared; the message lists them and the fix says to undo those edits. (3) writes `extends`, the lock and the answers from the state, runs `codebase check`. Conform: removes `.codebase/update/`, prints `✓ updated to base 1.1.0, kit 1.1.0 · codebase check: conform`, exit 0. Errors: prints the findings, keeps the state, adds to `allowed` every path the findings name, and exits 1; `--abort` still restores everything, the three files included.
- `--abort`: puts back every path the state lists to its content at the start commit (read through `git`, DEC-0046), deletes created paths and sidecars, puts back `codebase.toml`, the lock and the answers, removes `.codebase/update/`. Afterwards `git status --porcelain` is empty and every file has the bytes it had before `update`. Exit 0.
- `--status`: prints the layers being updated, the conflicted paths still holding markers, the allowed paths and the next command; `--json` prints `{"schema":"codebase-update-status/1",...}` with `pending`, `layers`, `conflicts` (path, kind, lines still in conflict), `allowed`, `next`; schema committed as `schema/codebase-update-status-1.json`. Read-only. Without a pending update: `No update in progress.`, exit 0 (`pending: false` in JSON).
- `--continue` and `--abort` without a pending update: exit 1, `No update in progress.`
- Codes from the next free `CBK-04xx`, listed in the Log; DEC-0039 for every message.

## Spikes

None.

## Out of scope

`GUIDE.md`, the `conflicts/` directory and `--handoff` (MIS-0016). MCP tools `update_status` and `update_conflict` (`design/10` §8; DEC-0034 is `proposed` and TC-10 is not run): `update --status --json` is their command-line equivalent for now. Bot mode (INI-0009).

## Context

`design/04` §5.3, §5.6; `design/10` §13; DEC-0044; MIS-0012 (the command, the outcome of a conflict, what is and is not written).

## Milestones and acceptance checks

The tests reuse the setup of MIS-0012: a repository made at v1.0.0 from the fixture policy, committed, with a committed local edit that conflicts with v1.1.0 in one managed file and in one patch key.

| Id | Result | Check |
| --- | --- | --- |
| J1 | a conflicting update can be finished, and only correctly | `cargo nextest run -p codebase --test update_continue`: after `update --to base@v1.1.0 --to kit@v1.1.0 --defaults` (exit 1), `state.json` validates against its schema and lists the two conflicts; a second `update` exits 1 naming `--continue`; `--continue` with a marker left exits 1 naming the file and line; resolving the managed file but also editing `README.md` exits 1 naming `README.md`; reverting `README.md` and resolving both conflicts makes `--continue` exit 0, `.codebase/update/` is gone, `codebase.lock`, `.codebase/answers.toml` and `extends` equal those of a clean update to v1.1.0 with the same answers, `codebase check` exits 0; a resolution that breaks a rule of the layers exits 1 with the finding, `update --status --json` then lists the finding's path in `allowed`, and fixing it makes `--continue` exit 0; a conflicted Markdown file whose resolution keeps a `=======` heading underline is accepted; `--status --json` before and after resolution equals `tests/expect/update/status-pending.json` and `status-none.json` |
| J2 | an update can be undone exactly | `cargo nextest run -p codebase --test update_abort`: after the conflicting update, after a partial resolution, and after a `--continue` that failed on a finding, `--abort` exits 0, `git status --porcelain` is empty and the hash of every file equals the one recorded before `update`; `--abort` and `--continue` without a pending update exit 1 with `No update in progress.`; `state.json` of the same conflicting update is byte-identical across two runs, and in CI on Linux, macOS and Windows it equals `tests/expect/update/state.json` once the URL of the test's policy repository is replaced by `<policy>` (the test fixes `GIT_AUTHOR_DATE` and `GIT_COMMITTER_DATE` so that commits are the same everywhere) |

## Stop when

The start commit cannot restore a file the update touched (for example because `git` reads it with other line endings on Windows): record it and stop. A resolution rule needed by the tests is not in `design/04` §5.6 or this contract.

## Log
- 2026-11-26, coder. Tests first (27ebeeb J1, 6abc11f J2), then the code (af64851). New codes: `CBK-0419` an update is already in progress (`update` refused), `CBK-0420` no update in progress, `CBK-0421` the resolution is not finished (marker or sidecar left), `CBK-0422` files outside what the update allows have changed, `CBK-0423` `state.json` unreadable or not a state, `CBK-0424` `--abort` cannot read a file at the start commit. They are defined in `codebase-update` (`state.rs`), not in `codebase-template`, which is outside `touches`. Interpretations and deviations are in `work/runs/MIS-0015/report.md`. Local run: `cargo fmt --all` no change, clippy clean, nextest 538 passed, 2 failed (`xtask::j2`: `cargo deny` is not installed here), 7 skipped.
- 2026-11-26, reviewer (`work/runs/MIS-0015/review.md`): valid, no blocking finding; 540 passed with `cargo deny` installed.
- 2026-11-26, owner, by the orchestrator, taking the most conservative option each time, nothing reopened: (1) `state.json` is compared after replacing `<policy>`, `start` and the hash of `codebase.toml` in the answers, because the lock holds the policy path; the J2 line is read that way. (2) A key conflict leaves no marker, so `--continue` accepts the file as the update wrote it; a check for it is a notebook item, not part of this mission. (3) `--abort` after a commit made during the update leaves `git status` non-empty and says so on its last line. (4) The codes `CBK-0419` to `CBK-0424` stay with this mission; MIS-0013 takes `CBK-0425` and `CBK-0426`.
- 2026-11-26, merged into `main` after `main` (with MIS-0014) was merged into it: 556 passed, 7 skipped.
