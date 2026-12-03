+++
id = "MIS-0037"
title = "A faster flow: no full CI for a change of work/ alone, a Rust cache, no check run twice in a job, the review beside the CI"
initiative = "INI-0003"
status = "running"
depends_on = []
decided = ["DEC-0052"]
touches = [".github/workflows/", "work/FLOW.md", "work/prompts/", "xtask/", "docs/"]
risk = "T1"
needs_owner = []
+++

## Objective

A mission spends less time waiting for CI, and no check that has ever found a defect is removed. Four changes: (1) a commit that changes only the ignored paths (L1) gets a short Linux job, `gate`, instead of the full three-system run, when the rest of its tree was already fully tested; (2) the CI keeps a Rust cache and cancels the superseded runs of a pull request; (3) `cargo deny check` and `lint-selftest` run once per job, not twice; (4) `work/FLOW.md` and the prompts say that the pull request is a draft from the first commit, that the review starts beside the CI instead of after it, that the reviewer cites the CI run instead of running the full suite again on the same sha, and that the coder runs targeted tests while iterating and the full suite once at the end.

## Why

The time study of 2026-12-03 (MIS-0013 to MIS-0036, read at `70782a2`; not in the repository, its figures are summarised here). In the current way of working (MIS-0029 to MIS-0036) a light mission takes 56 minutes from `ready` to merge (median), and 32 % of that is waiting for CI on the critical path, about 18 minutes per mission:

- 44 of 121 comparable `ci` runs (36 %) tested only changes to `work/**` or `*.md` with no code changed since the previous run, 417 runner-minutes; about 7 minutes per mission were spent waiting for a full three-system run on a report, review or `done` commit.
- The coder waited for CI before setting `review` (about 55 minutes over five missions). MIS-0034 and MIS-0036, which started the review beside the CI, had no CI wait at all (35 and 32 minutes).
- There is no Rust cache: every job compiles everything (Windows: 34 + 99 + 14 + 7 + 7 s of compilation in a 7.1-minute job), and no `concurrency`, so the runs of a superseded commit go on to the end.
- `cargo deny check` and `lint-selftest` run twice in each job: as their own steps and inside `nextest` (`xtask/tests/j2.rs`), about 30 times per mission.
- The reviewer runs `fmt`, `clippy` and `nextest` again on the sha the Linux CI job is testing at the same moment. None of the 21 blocking findings of the flow log came from that rerun: they came from the reviewers' attacks and reading, and from the macOS, Windows and `tools-real` jobs (19 of the 22 red CI rounds since DEC-0052 were on macOS or Windows).

So the Linux duplicates can go, and nothing that runs on macOS or Windows, no attack of the reviewer and no "fails before" replay may.

## Constraints

- **L1, the ignored paths.** Exactly `work/**`, `design/**` and `research/**`. Not `docs/**`: the code-list tests read `docs/*.md` (`crates/codebase-store/tests/exec_codes.rs`, `crates/codebase-run/tests/codes.rs`, `crates/codebase-broker/tests/codes.rs` and others). Not the root `*.md` (`README.md`, `AGENTS.md`, `CLAUDE.md`...): the files of the layer `base` that `codebase check` and its tests are about. Not `.github/**`. The report shows, with the command and its output, that no Rust source, test, fixture, layer, shape or xtask reads a path under the three ignored trees (a search such as `rg -n 'design/|research/|work/' crates xtask tests layers shapes`, each hit explained: a message string, a comment). A tree found to be read leaves the set; that is not a stop.
- **L2, when a run is reduced: one rule, fail-safe.** Every `ci` run starts a Linux job `scope` that decides `full` or `reduced` and prints its reasons in the job log. A run is `reduced` only if `scope` finds a commit B such that all of these hold, and `full` in every other case, including any error, timeout, missing history or unreadable API answer:
  1. B is the commit under test or one of its ancestors (`git merge-base --is-ancestor`);
  2. a `ci` run of this repository on B (its `head_sha`) concluded `success` with every `check (...)` matrix job `success`: not skipped, not cancelled; a reduced run never counts as B's;
  3. `git diff --name-only B <commit under test>` lists only ignored paths (an empty list included);
  4. for a `pull_request` event, the base commit of that earlier run equals the current base, or differs from it only in ignored paths; if the base of the earlier run cannot be read, the run is `full`.
  `scope` prints B, the id of B's run, the changed paths and the verdict. It reads the runs with `gh api` and the job's `GITHUB_TOKEN` (job permission `actions: read`, nothing wider); `git` and `gh` are on the runners. No third-party action for this filter. The logic is a shell step in `ci.yml`, or an `xtask` subcommand whose pure part (the path predicate and the decision from given inputs) has unit tests; the coder picks one and says why in the report. Why not `on.pull_request.paths-ignore`: for a pull request GitHub compares the whole branch with its base, so a report commit on a branch that changed code would still run in full; and a workflow that does not start leaves a required check pending, while a skipped job counts as passed.
- **L3, the jobs of `ci`.** `gate` (Linux, every run, full or reduced): installs gitleaks exactly as `check` does today (same version, same SHA-256 per archive) and the other tools the delegate rules of `codebase.toml` need, at the same pinned versions as `check`, then runs `cargo run -p codebase --locked -- check` and `... -- check --strict --delegates`. It is the only barrier against a secret pasted in a review or a report, so it never depends on `scope`. `check (os)` (the three systems, unchanged matrix): `needs: scope`, runs only when `scope` says `full`, and is then *skipped* (not absent) when it says `reduced`. Job names stay stable: `scope`, `gate`, `check (<runner>)`. The branch protection of `main` cannot be read (`gh api repos/forgeron-sh/codebase/branches/main/protection` and `.../rulesets` answer 403 "Upgrade to GitHub Pro or make this repository public", 2026-12-03): no check is enforced by GitHub today, the merge rule is the one `work/FLOW.md` states (L8). The workflow stays correct if `gate` and `check (...)` are made required later: say so in the report.
- **L4, push on `main` keeps a run, reduced by the same rule.** Every push on `main` runs `scope` and `gate`; the three-system `check` runs unless L2 proves that the tree differs from a fully tested commit only in ignored paths. Decided: not "always full" and not "never". The study shows that the push on `main` repeats a pull request already green on the same tree (53 runs, about 250 runner-minutes) and is off the critical path; but no branch protection forces a branch to be up to date before it merges, parallel missions merge into each other, and MIS-0014 to MIS-0017 were merged red before their CI ended, so the push on `main` is the only test of the merged tree when it is new. With L2, a merge of an up-to-date green branch (the merge commit's tree equals the branch head's) and a bookkeeping merge are reduced; a merge whose tree was never tested is full. No run on `main` is ever cancelled or replaced by `concurrency` (L5).
- **L5, concurrency.** `ci` and `tools-real`: a `concurrency` group per pull request with `cancel-in-progress: true` for `pull_request` events; on `main` the group is per commit (for example `${{ github.workflow }}-${{ github.event.pull_request.number || github.sha }}`), so that a run on `main` is never cancelled nor left pending behind another. A cancelled run is never a B of L2, so cancelling a code commit's run by pushing a report right after it gives a full run on the report.
- **L6, Rust cache.** The cargo registry and `target/` are cached in `check` (and `gate`; `tools-real` may use it too), keyed on the runner's system, `rust-toolchain.toml` and `Cargo.lock`, with a fallback on system and toolchain. Pinned exactly: `actions/cache` at an exact tag as the workflows do today (`v4.2.0`), or `Swatinem/rust-cache` (MIT) pinned by its full 40-character commit SHA with the tag in a comment; no other new action. `--locked` stays on every cargo command. A cache saved by a pull request is only readable by that pull request: the cache is saved on `main` at least, and the report says what is saved where and what a run on a fresh branch restores. The report gives the cache sizes and, for one full run with a hit and the last run before the mission (`46637639787`: Linux 2.6, macOS 2.1, Windows 7.1 minutes), the duration of each job. A cache that does not shorten Windows is reported, not a stop.
- **L7, no check run twice in a job, none lost.** The steps `Licences and bans` (`cargo deny check`) and `Lint self-test` (`cargo xtask lint-selftest`) leave the `check` job. The tests `cargo_deny_check_passes` and `lint_selftest_passes` of `xtask/tests/j2.rs` stay: they are MIS-0000's J2 acceptance check, run inside `nextest` on the three systems, and they also run for the coder. Shown: their `PASS` lines in the `nextest` log of each system on the full proof run; and, locally, that `cargo_deny_check_passes` fails (not skips) when `cargo-deny` is not on `PATH`. Every other step of `check` stays on the three systems (fmt, clippy, tests with `CODEBASE_REQUIRE_DELEGATE_TOOLS`, both differential tests, both `codebase check` steps, the tool installs). The report has a table: each step of `ci.yml` and `tools-real.yml` before the mission, and where it runs after.
- **L8, the flow.** `work/FLOW.md`, `work/prompts/coder.md`, `work/prompts/reviewer-light.md` (and `reviewer-full.md` only where it refers to the reran suite):
  - the pull request is opened as a draft as soon as the first commit (the tests) is pushed, by the coder, or by the orchestrator when the coder cannot; it is marked ready when the status is `review`;
  - the coder iterates with targeted commands (`cargo check -p <crate>`, `cargo nextest run -p <crate>` or `cargo test -p <crate>`, for the crates touched and those that depend on them) and runs the full suite once, at the end, before `review` (`cargo fmt --all`, clippy on the workspace, `cargo nextest run --workspace --locked`); the coder does not wait for CI to set `review`;
  - the orchestrator launches the reviewer as soon as the status is `review`, beside the CI;
  - the reviewer does not run `fmt`, `clippy` or the full suite again when the Linux `check` job of a full run is green on the reviewed sha, or when that run is reduced and `scope` cites a green full run (L2): the review cites the run id and the sha. If that job is red, its failure is reported (blocking when it makes a milestone line false); if it has not finished when the review is otherwise written, the reviewer waits for it. The reviewer still runs the mission's new tests by name, its attacks from outside the repository, and in the full lane the replay of the new checks on the old code: nothing of these changes, and the `full` lane is unchanged otherwise;
  - a CI failure after the review started (a macOS or Windows job) goes back to the coder session, which is still open; a new review only if the fix goes beyond that failure, as for a blocking finding of the light lane;
  - the merge rule: verdict `valid`; `gate` green on the head; the `check` jobs green on the three systems on the head, or the head's run reduced with `scope` citing that green full run; `tools-real` green when it ran. The orchestrator does not wait for anything more on a commit that changes only ignored paths. A bookkeeping pull request needs `gate` only.
  DEC-0052 is not changed: it settles the roles, lanes and rounds, not when the reviewer runs the suite. If the coder finds a sentence of DEC-0052 that this contradicts, stop.
- The rules of `AGENTS.md`. `tools-real.yml`: its triggers, paths and steps unchanged (it is the only source of the Windows defect of MIS-0029); only L5 and, if useful, L6 apply to it. No secret, real or fabricated, is pushed, not even on a test branch: the secret proof of J2 is local.

## Spikes

None. The workflows can only be proven by real runs: the milestones say which.

## Out of scope

Merging automatically (axis 4 of the study), clippy for other targets locally, disk hygiene of worktrees, a bigger Windows runner, a merge queue, branch protection or required checks (the plan does not allow them, L3), any change to the triggers of `tools-real`, the coder's local `deny`, `lint-selftest` and `shop --check` (unchanged), `work/flow-log.md` (the orchestrator measures the next three missions with the same timeline).

## Context

`.github/workflows/ci.yml`, `.github/workflows/tools-real.yml`, `xtask/tests/j2.rs`, `xtask/src/main.rs`, `codebase.toml` (its delegate rules: which tools `gate` needs), `work/FLOW.md`, `work/prompts/`, DEC-0052, `work/flow-log.md` (MIS-0029 to MIS-0036). GitHub documentation on `concurrency`, on job `if` with `needs` (a skipped job), on `paths` filters for `pull_request`, and on cache scoping between branches.

## Milestones and acceptance checks

Run ids and job ids are written in the report and in the Log. "Test pull request": a branch from the mission branch with one commit, opened as a draft against `main` by the coder (or by the orchestrator at the coder's request), closed unmerged and its branch deleted once its run is recorded.

| Id | Result | Check |
| --- | --- | --- |
| J1 | one run of deny and lint-selftest per job; cache; concurrency | the full run on the mission pull request after the workflow commit: green on the three systems; the `PASS` lines of `xtask::j2 cargo_deny_check_passes` and `lint_selftest_passes` on each system; the local run of L7 with `cargo-deny` off `PATH` fails; a second full run of the same `Cargo.lock` restores the cache (log line) and its job durations against `46637639787`; L7's before/after table; a superseded run of the pull request shows `cancelled` |
| J2 | `scope` and `gate` | (a) a commit of the mission pull request that changes only `work/` (the report, for example), right after a green full run: `scope` says `reduced` and cites that run, the three `check` jobs are `skipped`, `gate` is green; (b) a test pull request changing only a file under `work/`: reduced, `gate` green; (c) a test pull request changing one line of code (a comment in a crate is enough): full on the three systems; (d) a code commit pushed and, before its run ends, a `work/`-only commit on top: the first run `cancelled`, the second `full`; (e) a commit changing only `docs/`: full; (f) locally, a scratch copy of the repository with a fabricated gitleaks-detectable value under `work/` makes `gate`'s two `codebase check` commands fail (output in the report; the value is never committed); (g) L1's search and its explanation |
| J3 | the flow says it | `work/FLOW.md` and the prompts state each point of L8; the table of FLOW no longer has the reviewer running fmt, clippy and the tests as its own work when the CI cites them; `git diff` of `reviewer-full.md` removes no attack and no replay; the coder prompt's step about what CI runs still names `deny` and `lint-selftest` (now through `xtask::j2`) |
| J4 | nothing removed, `main` covered | L7's table shows every step of the two workflows still running on the same systems for every tree that L2 does not prove already tested; L4 written in a comment of `ci.yml`; `cargo fmt --all --check`, clippy and `cargo nextest run --workspace --locked` green locally if `xtask/` changed. After the merge, the orchestrator records in the Log the push run of the merge commit (full, or reduced citing the branch's green full run when the branch was up to date) and the push run of the bookkeeping merge (reduced, `gate` green) before setting `done` |

## Stop when

A check would have to stop running on macOS or Windows for a tree L2 does not prove already tested; `scope` cannot be made to fall back to `full` on every doubt of L2; the gate needs a change outside `touches` (`codebase.toml`, `deny.toml`, a layer) to run `codebase check --strict --delegates`; the `j2` tests turn out to be skipped or ignored on one system (then the two steps stay and the reason goes in the Log); a sentence of DEC-0052 is contradicted by L8.

## Log

- 2026-12-03, orchestrator: contract written.
- 2026-12-03, coder: started from the contract at 9c634ac. No spike. The orchestrator asked for nothing to be pushed and no pull request to be opened from this session: the proofs that need real GitHub runs are listed in the report for the session pull request.
