# MIS-0039 review (reviewer, light lane)

Reviewed: `d144b90` (coder commits `ed4184e..be8283c`, report `83e94b5`). Owner's instruction for this review: only the Linux CI counts for now; macOS and Windows were not examined.

## Verdict: not valid

One blocking finding on the central property, and one milestone line that is false for a reason outside the coder's `touches` (owner decision).

- **B1. `--affected` returns fewer tasks than changed when `codebase.toml` is not at the root of the git repository.** `codebase plan` works from a subdirectory of a repository: `GitSource::open` lists the index relative to that directory (`crates/codebase-vcs/src/lib.rs:79-80`), so the model's paths are relative to the workspace. But the changed paths are relative to the git root (`git diff --name-only`, and `ls-files --others --full-name`, which also lists only the files under the current directory: `crates/codebase-vcs/src/history.rs:121-158`), and `GitSource::at_commit` uses `--full-tree`, so the contract "at the merge base" is the git root's `codebase.toml`, not the workspace's (`crates/codebase-vcs/src/lib.rs:139`, `crates/codebase/src/affected.rs:199`). Reproduced outside the repository: a git repository with `codebase.toml` + `src/x.ts` at its root and the same in `ws/`; in `ws/`, edit `ws/src/x.ts` (uncommitted, then committed) and run `codebase plan build --affected --base base`: `changed = ["ws/src/x.ts"]`, **no task** (`.#build` has `inputs = ["src/**"]` and its input really changed). Without an outer `codebase.toml`, every such run is a silent "everything" (`codebase.toml does not exist at the merge base`), which is safe but always wrong. This breaks DEC-0055 ("never a subset"), the Objective of the mission, and A1/A5 ("paths relative to the root of the repository" was written assuming the workspace root is the git root; the coder's `at_commit` doc says "`dir` is its root"). Fix inside `touches`: either re-root (`git rev-parse --show-prefix`, keep and strip the prefix for every changed path, read `<prefix>codebase.toml` and the model under the prefix at `M`), or refuse `--affected` outside the top level with a code (CBK-0704 or a new one) and say so in `docs/plan.md`; plus a test in `affected_cli` with the workspace in a subdirectory.
- **B2. J4 "the `--help` of both commands names them" is false.** The workspace's clap is built without the `help` feature (`Cargo.toml:30`): `codebase plan --help` prints `error: unexpected argument found`, exit 2, and `codebase help plan` is an unknown subcommand. The text is in `crates/codebase/src/main.rs` (`after_help`, `affected_args`) only, and no test checks it. The coder reported it; the cause predates the mission and `Cargo.toml` is outside `touches`, so this is a contract defect for the owner (amend J4, or allow the feature), not rework for the coder. Strictly, AGENTS.md asks a coder in that case to set the mission `blocked` and ask, rather than finish as `review`.

J4's "CI green on the three systems" is not verified: no CI run exists for this mission. My local Linux run below stands in for the Linux `check` job until the PR is opened.

## Command results (Linux, local, `d144b90`)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1242 passed, 9 skipped (includes `xtask::j2 lint_selftest_passes`, `xtask::shop a_fresh_generation_equals_the_committed_examples`) |
| `cargo nextest run -p codebase-plan --test affected --test affected_property` | 16 passed |
| `cargo deny check` | not run separately; `deny.toml`, `Cargo.toml` and `Cargo.lock` are unchanged by `ed4184e..be8283c` |

## Milestones

| Id | Covering check | Status |
| --- | --- | --- |
| J1 | `crates/codebase/tests/affected_cli.rs` (15 goldens `tests/expect/plan/affected-*.{json,txt}`, schema validation, `run_affected_runs_the_planned_tasks`, `the_affected_plan_is_a_part_of_the_plan`) and `crates/codebase-plan/tests/affected.rs` | met for the cases listed; B1 is a case the list does not name |
| J2 | `affected_cli`: `a_shallow_clone_without_the_base_then_without_the_merge_base_then_unshallowed`, `an_unknown_revision_exits_2`, `unrelated_histories_exit_4`, the two usage errors; `plan_cli` codes check | met |
| J3 | `crates/codebase-plan/tests/affected_property.rs` (2,000 valid cases, seed printed), `affected_cli::the_binary_gives_the_pure_function_s_plan_on_generated_repositories` (30 repositories) | met; the generator never puts the workspace in a subdirectory nor uses submodules |
| J4 | docs check test (`0dd5eb9`), `docs/plan.md` "Affected tasks", `docs/run.md`, `docs/cli.md` | docs met; `--help` false (B2); CI not run |

## Tests first, mutations

- At `3217f70` (tests of J1 and J2, before the code): `affected_cli` 19 of 21 fail; the 2 that pass are the usage errors, which clap already refused as unknown arguments. Matches the report. Code before its tests (first coder) and the pure J1 test in the code commit are reported.
- Mutations reproduced in a scratch worktree of `be8283c`, `cargo nextest run -p codebase-plan --test affected_property`:
  - rule 7 removed (`first.filter(|_| false)` at `crates/codebase-plan/src/affected.rs:487`): FAIL, `seed 4: p/0#t2 is not reported affected, but it needs p/0#t1`;
  - a task with no inputs not affected (`globs.is_empty() && false` at `:381`): FAIL, `seed 4: p/0#t0 is not reported affected, but no inputs changed`.
  Both pass again once reverted. The oracle uses `codebase_plan::resolve` for definitions but its own matcher, as J3 allows.

## What I tried to break (outside the repository, debug binary, `plan build --affected --base base`)

| Case | Result |
| --- | --- |
| untracked then committed file named `we ird\nname.ts` in `src/` | `input`, path printed exactly |
| deletion; rename across projects; mode change only (worktree) | affected; rename gives both paths |
| input `../../shared/**`; cross-project `needs = ["packages/a#build"]` | `input`; `needs packages/a#build` |
| contract only (`run` changed) | `definition` on every `build` |
| `git rm --cached` (staged deletion, file on disk) | `input` |
| shallow `--depth 1` clone, base absent | CBK-0701, exit 4 |
| `--base=--output=x`; `--base HEAD~0` | CBK-0702 exit 2 (not passed to git as an option); empty plan exit 0 |
| workspace in a subdirectory | **miss (B1)** |
| submodule under a task, input `vendor/*.ts` matching a file inside it | **not affected**: the changed path is the gitlink `packages/a/vendor` (input `vendor/**` does match it) |
| symlink in `src/` to a file outside the inputs, target edited | not affected: consistent with `design/06` section 7 (the link's target string is hashed, the target only if a glob matches it) |
| untracked file read by the task but ignored through `.gitignore` | not affected: ignored files are out of scope (`include_ignored`) |
| `git update-index --skip-worktree` then edit | not affected: git reports nothing |
| `extends` added | the head plan already fails (CBK-0411) without a layer; rule 6 is covered by `affected-layer` |

## Other points

- Departure from `design/06` section 9 (uncommitted changes always included): defensible. It is the contract's own A1, it follows DEC-0055 (an opt-in flag would give a subset of what `run` executes), and `docs/plan.md` states it and why.
- No existing golden changed (`tests/expect/` gains only `affected-*`). The `plan_cli.rs` codes check (MIS-0025) is not weakened: the plan's codes are still required to be 517, 518, ... without a gap, and the `07xx` codes 701, 702, ... It only lost the explicit "first is 517" message in the degenerate case where `ALL` holds no code below 700.
- Codes CBK-0701 to 0704 are each described once in `docs/plan.md`; exits as A2. Every touched file is inside `touches`; no decision edited; the mission file changed only in `status` and the Log. No `unsafe`, `unwrap`, `expect`, `panic` or indexing in the new library code (`graph::order_of` uses `rsplit_once(..).unwrap_or(..)`). No secret.
- Cost: the report's 0.66 to 0.80 s at 10,000 tasks is for a small change. The analysis is O(tasks x changed paths x globs), with a `format!` per match (`reaches`, `affected.rs:126`) and per-project scans of every changed path (`project_hits`). Measured, release build: 2,000 projects, 4,000 tasks, 4,000 changed paths: `plan` 0.31 s, `plan --affected` **18.1 s** (debug: 111 s). A large PR (a formatter run, a rename of a directory) on a 10,000-task repository would take minutes. No budget is set by the contract, so not blocking.

## Notebook candidates

1. Cost quadratic in tasks x changed paths (above): index the changed paths by owning project / directory prefix, precompute `glob/**` once per glob, and add a timing case with thousands of changed paths.
2. Submodules: a changed gitlink should reach every input glob that can match a path under it (treat `p` as `p/**` when `p` is a gitlink), or `docs/plan.md` should state that files inside submodules are not seen. Likewise `skip-worktree`/`assume-unchanged` files and ignored files read by a task: say so in "Limits".
3. J4's `--help` line: either enable clap's `help` feature (with its golden impact) or drop the line from future contracts; then add a test.
4. The two J2 usage-error tests could not fail before the code (clap refused the unknown flags with the same exit 2); a check on the message would make them meaningful.
5. `plan_cli` codes check: keep an explicit assertion that the first code is CBK-0517.
