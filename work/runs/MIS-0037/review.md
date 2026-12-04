# MIS-0037 review (reviewer, light lane)

Reviewed: `f971c4d` (coder commits `5c6367b..a77c78f`, report `f971c4d`).

## Verdict: not valid

Two blocking findings. The first is real: a check is lost. The second is a gap in the report only.

- **B1. `cargo deny check` now covers only `xtask`'s 10 crates, not the workspace's 155.** The removed step `Licences and bans` ran `cargo deny check` at the root, a virtual manifest, so every workspace crate was a root of the graph. `xtask::j2 cargo_deny_check_passes` (`xtask/tests/j2.rs:13-19`) runs `cargo deny check` with `current_dir(CARGO_MANIFEST_DIR)`, which is `xtask/`. cargo-deny then checks only the graph of the `xtask` package. Proof, in a scratch worktree of `f971c4d` with `CDLA-Permissive-2.0` removed from `deny.toml`'s `allow` (that licence is used only by `webpki-roots`, which is not in xtask's graph):
  - `cargo deny check licenses` run from `xtask/` exits 0;
  - the same command run from the root exits 4 with `error[rejected]: failed to satisfy license requirements`;
  - `cargo nextest run -p xtask --test j2` gives `PASS xtask::j2 cargo_deny_check_passes`.
  - `cargo deny list` lists 10 crates from `xtask/` and 155 from the root.

  So licences, bans, advisories and sources are no longer checked for 145 crates on any system. This makes the Objective ("no check that has ever found a defect is removed") false, along with L7 ("none lost") and J4 ("every step of the two workflows still running ... for every tree"). The contract's premise that j2 equals the step was wrong; the coder followed it. The fix stays inside `touches`: either keep the `Licences and bans` step in `check`, or make the j2 test run on the workspace (`cargo deny --workspace check`, or `--manifest-path` to the root `Cargo.toml`). If the test is changed, show that it fails on the scratch `deny.toml` above.
  `lint_selftest_passes` is equivalent to the removed step: the root comes from `CARGO_MANIFEST_DIR` (`xtask/src/selftest.rs:361`), so the working directory does not matter.
- **B2. The report lacks items that milestone lines name as their check.** Missing:
  - L7's before/after table of the steps of `ci.yml` and `tools-real.yml` (J1, J4);
  - L1's search command with its output and the explanation of each hit (J2 (g));
  - L3's statement that the workflow stays correct if `gate` and `check (...)` are made required;
  - L6's account of what is cached where and what a fresh branch restores.

  The report was condensed by the orchestrator, so the coder's text may have had them. Fixing this needs a report edit only. I checked the substance myself (below), and except for deny (B1) it holds.

**J2 (f): owner ruling needed, not a coder fix.** I reproduced it in a scratch worktree with gitleaks 8.30.0 (SHA-256 checked) and a fabricated `ghp_` token in `work/runs/leak.md`, which was never committed:
- plain `codebase check` exits 0 and evaluates no delegate rule (CBK-0340, as before this mission);
- `check --strict --delegates` exits 1 (`warning[CBK-0351] ... gitleaks found something that looks like a secret`, made an error by `--strict`).

The letter of J2 (f), "makes gate's **two** codebase check commands fail", is false. Its purpose holds: a step fails, so the `gate` job is red, so the merge rule refuses the merge. Making the first command fail would need a change in `crates/`, outside `touches`. Under `AGENTS.md`, the owner decides whether the line reads "makes the `gate` job fail". I do not count it against the coder.

## Command results

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean (local, `f971c4d`).
- `cargo nextest run -p xtask --locked`: 26 passed, 0 skipped (22 `scope`, 2 `j2`, 2 `shop`).
- CI on the reviewed sha: run `47081111901` on `f971c4d`:
  - `scope` success (verdict `full`, candidates rejected correctly) and `gate` success;
  - the three `check` jobs were `cancelled`, superseded by `66dca98`.
- CI on `66dca98` (descendant, adds MIS-0038 code): run `47081439060`.
  - Linux `check` success: 1198 passed, 9 skipped. macOS success: 1162 passed, 8 skipped. Windows was still running when this was written.
  - `PASS xtask::j2 cargo_deny_check_passes` and `lint_selftest_passes` appear on Linux and macOS.
  - Cache miss, then `Cache saved with key: cargo-check-<os>-...`. Linux `target` 1.2G, registry 262M before pruning.

## Milestones

| Line | Covering check | Status |
| --- | --- | --- |
| J1 deny/lint once per job | steps removed in `ci.yml`; `xtask::j2` PASS lines (run `47081439060`) | false for deny's coverage: B1 |
| J1 cache | `actions/cache@v4.2.0`, key OS + toolchain + lock, pruning on a miss | first save seen; hit and durations are orchestrator proofs |
| J1 concurrency | run `47081111901` `cancelled` when `66dca98` was pushed | shown |
| J1 deny absent fails | `j2` test with cargo-deny absent from both `PATH` and `$CARGO_HOME/bin`: `no such command: deny`, FAILED | shown (see notebook on the wording) |
| J2 (a)-(e) | `xtask/tests/scope.rs` (22 tests on real git repositories) plus real runs | logic sound; real runs pending (orchestrator) |
| J2 (f) | local reproduction above | owner ruling |
| J2 (g) | my search (`rg` for `join("work"`, `include_str!`, `../work` and repo-root readers in `crates xtask tests layers shapes schema`): only comments, and scratch directories named `work` | holds; missing from the report (B2) |
| J3 | `work/FLOW.md` §"The pull request and the CI" states each point of L8; `reviewer-full.md` diff removes nothing; `coder.md` step 8 names deny and lint-selftest through `xtask::j2` | holds |
| J4 | L4 comment `ci.yml:30-36`; fmt/clippy/nextest above; L7 table | table missing (B2); deny lost (B1); push runs pending |

Process checks:
- Tests came before code: `fb6c4eb` before `c713ae0`.
- `11ec755` changed a test after its commit, made it stricter (one `GITHUB_OUTPUT` line per key), and the report names it.
- Every touched file is inside `touches`, or is the report or the mission's status and Log.
- No dependency was added, `examples/` is untouched, and the diff contains no secret pattern.
- Actions are pinned to exact tags.

## What I tried to break (`scope.sh`, in temporary repositories with a fake `gh`)

Every case ended `full` where it should:
- a newline in a name under `work/` (git quotes it as `"work/a\ncrates"`);
- a `"` in a name;
- `worktree/x`, a file named `workx`, and `Work/x`;
- a rename from `work/` into `crates/`, and a mode change in `crates/`;
- a merge on `main` after `main` moved in code;
- a shallow clone (`--depth 1`);
- a truncated runs answer and a truncated jobs answer;
- an error object answered with exit 0;
- one `check` job `skipped`, and checks with conclusion `null`;
- a `SCOPE_HEAD` of `HEAD;touch /tmp/pwn`.

These ended `reduced`, as they should:
- a space in a name, a non-ASCII name, and a symlink under `work/`;
- a merge of an up-to-date green branch on `main`.

One case is not refused: a tree entry `work/../lib.rs` built with `git mktree` gives `reduced`. It is harmless today: `git checkout` refuses the path (`invalid path`) and `git fsck` flags `hasDotdot`, so every job would fail at checkout. It is a notebook item.

Real API: `jobs[].steps[].name` renders `Base of the run: 70782a2…` on all three systems (run `47081111901`), so L2.4 can read the base.

Workflow security:
- top-level `contents: read`; `scope` adds only `actions: read`;
- the trigger is `pull_request`, not `_target`;
- branch names, file names and shas reach `scope.sh` through `env`, never through `${{ }}` in a `run:`;
- a fork controls only its own run, with a read-only token.

## Notebook candidates

- `scope.sh` `ignored()`: refuse `.`/`..`/empty path segments (`work/../x` is accepted today; harmless only because checkout fails).
- A reduced run skips `check (matrix)`: GitHub likely creates one skipped job named `check (${{ matrix.os }})`, not three expanded ones. Watch J2 (a). If that happens, required checks named `check (<runner>)` would stay pending, which contradicts L3's "stays correct if required".
- The runners use "Blacksmith transparent cache" (gate log). L6's claim that a PR cache is unreadable from `main` is GitHub's rule. Verify that Blacksmith keeps that scoping before relying on it against poisoning.
- `ci.yml:166-167` interpolates `needs.scope.outputs.*` into `run:`. The values are validated today; pass them through `env` for hygiene.
- In reduced runs, a name under `work/` that Windows cannot check out (`aux.md`, `a:b.md`) no longer reaches a Windows job, and `gate` is Linux only. Consider a path-validity rule in `gate`.
- On a push, a B taken from a `pull_request` run was tested as merge(B, base_B), not as B. Only a revert on `main` makes this differ. L2.4 checks the base for pull requests only.
- The local proof "fails when cargo-deny is off `PATH`": cargo also looks in `$CARGO_HOME/bin`, so cargo-deny must be absent from there too.
- `codebase-fetch` `deep_paths_stay_within_the_bound_of_the_path_table` timing flake (coder's note).
