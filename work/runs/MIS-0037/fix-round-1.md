# MIS-0037 fix round 1 (coder)

Findings of `work/runs/MIS-0037/review.md` (reviewed sha `f971c4d`). Commits on the coder branch, from `a77c78f`:

| Commit | What |
| --- | --- |
| `ee3965a` | test: `xtask::j2 cargo_deny_check_covers_every_crate_of_the_workspace` (fails on the old code) |
| `cc3b77e` | fix: `xtask::j2` runs `cargo deny` at the workspace root (B1) |
| `7e86b19` | test: `scope` refuses a `..` segment; the outputs of `scope` reach a `run:` of `ci.yml` only through `env` (both fail on the old code) |
| `a4b855e` | ci: the two non-blocking items |
| this commit | this file |

## B1, `cargo deny check` on the whole workspace

Choice: the `j2` test runs `cargo deny` at the workspace root, rather than the `Licences and bans` step coming back. Why: it keeps one run of `cargo deny check` per job (the point of L7), on the three systems, and the coder's local `cargo nextest run --workspace` keeps checking the same graph CI does. The root is a virtual manifest, so every member is a root of the graph, exactly as the removed step had it.

`xtask/tests/j2.rs`: one helper, `cargo_deny(args)`, with `current_dir` the parent of `CARGO_MANIFEST_DIR` (the root). `cargo_deny_check_passes` uses it. The new test `cargo_deny_check_covers_every_crate_of_the_workspace` runs `cargo deny list --layout crate --format tsv` through the same helper and requires `xtask`, `webpki-roots` (the one crate under `CDLA-Permissive-2.0`) and every crate directory of `crates/` with a `Cargo.toml` to be listed. On the old code (`ee3965a`) it fails:

```
cargo deny does not check ["webpki-roots", "codebase-ecosystems", "codebase-tools", "codebase-store", "codebase-rules", "codebase-template", "codebase-model", "codebase", "codebase-plan", "codebase-fetch", "codebase-vcs", "codebase-update", "codebase-report", "codebase-contract", "codebase-broker", "codebase-run"] (it lists 10 crates)
```

With the fix it passes (155 crates listed at the root, 10 from `xtask/`).

The reviewer's proof, replayed in two scratch worktrees outside the repository (`git worktree add --detach`), each with its own `CARGO_TARGET_DIR`, with the line `"CDLA-Permissive-2.0"` removed from `deny.toml`, running `cargo nextest run -p xtask --test j2 --locked -E 'test(cargo_deny_check_passes)'`:

- at `a77c78f` (deny from `xtask/`): `PASS xtask::j2 cargo_deny_check_passes`. The loss the reviewer found.
- at `cc3b77e` (deny at the root): `FAIL xtask::j2 cargo_deny_check_passes`, with `advisories ok, bans ok, licenses FAILED, sources ok`, `error[rejected]: failed to satisfy license requirements`, `rejected: license is not explicitly allowed`.

`lint_selftest_passes` is unchanged; it was already equivalent to the removed step. The comment in `ci.yml` where the two steps were now says that the deny check runs at the workspace root.

## B2, the four missing items

### L7: every step, before and after

`ci.yml`, the job `check` at 9c634ac (three systems), and where each step runs after the mission:

| Step before | After |
| --- | --- |
| checkout, Show the toolchain | `check`, three systems; also in `gate` |
| Cache the installed tools (nextest, deny) | `check`, three systems |
| Install cargo-nextest and cargo-deny | `check`, three systems |
| Install Node, Install dependency-cruiser | `check`, three systems |
| Install gitleaks | `check`, three systems; the same step in `gate` (Linux, every run) |
| Format | `check`, three systems |
| Clippy | `check`, three systems |
| Tests (`nextest --workspace`, `CODEBASE_REQUIRE_DELEGATE_TOOLS=1`) | `check`, three systems |
| Differential tests | `check`, three systems |
| Merge differential test | `check`, three systems |
| Licences and bans (`cargo deny check` at the root) | inside Tests: `xtask::j2 cargo_deny_check_passes`, at the root since `cc3b77e`, three systems; its coverage is guarded by `cargo_deny_check_covers_every_crate_of_the_workspace` |
| Lint self-test (`cargo xtask lint-selftest`) | inside Tests: `xtask::j2 lint_selftest_passes`, three systems |
| Codebase checks itself | `check`, three systems; also `gate` (every run) |
| Codebase checks itself, strictly, with the delegate rules | `check`, three systems; also `gate` (every run) |
| (new) Base of the run | `check`, three systems (an `echo`, its values through `env`) |
| (new) Cache the registry and the build, Keep only the dependencies | `check`, three systems; `gate` |
| (new) job `scope` | Linux, every run |

`tools-real.yml`, jobs `node (os)` and `bun (os)` on their three systems: Show the toolchain, Cache the installed tools, Install cargo-nextest, the real-download test. All unchanged, with the same triggers and paths. Only `concurrency` was added.

The `check` jobs run on every run except a reduced one, that is, unless L2 proves that the commit differs from a commit already green on the three systems only in `work/`, `design/` or `research/`. For every other tree, every step above runs on the same systems as before.

### L1's search, command and output

```
$ ls -d crates xtask tests layers shapes
crates  layers  shapes  tests  xtask
$ rg -n 'design/|research/|work/' crates xtask tests layers shapes
```

About 170 hits, each of one of these kinds:

- Doc and line comments that cite the design, for example `crates/codebase-run/src/schedule.rs:1: //! The scheduler (design/06 sections 3 and 11)`. They are found in `crates/*/src/*.rs` and `crates/*/tests/*.rs`. They are comments.
- Message strings shown to the user that cite a section, for example `crates/codebase-fetch/src/extract/path.rs:96: "`..` leaves the destination: this is the zip-slip attack (design/07 section 6)"`. Others are in `crates/codebase-update/src/render.rs:136`, `crates/codebase/src/update.rs:80,238`, `crates/codebase/src/tool_add.rs:62`, `crates/codebase-tools/src/lock_check.rs` and `crates/codebase-template/src/*.rs`. The same strings appear in the expected outputs `tests/expect/tools/check-all.txt`, `check-tofu-info.txt` and `check-tofu-error.txt`. This is text: nothing is read.
- `crates/codebase-rules/tests/cel.rs:139`, a comment naming `work/missions/MIS-0005-cel.md`.
- `path:/work/layers/base` and `path:/work/layers/ts` in `crates/codebase-update/tests/target.rs:220` and `crates/codebase-template/tests/lock.rs:44,71,210,243,245`. These are absolute paths on a made-up machine, parsed as strings. They are not this repository's `work/`.
- `<scratch>/work/demo` and `<scratch>/work/shop` in comments of `crates/codebase/tests/support/update.rs:123` and `shop_update.rs:145`: a directory named `work` inside a test's temporary directory.
- `tests/fixtures/contract/valid/{all-sections,forgeron,fonderie}.toml:1`, comments that cite `design/02`.
- `xtask/tests/scope.rs`, the paths of its own scratch repositories.

A narrower search for a path literal or a `join` into the three trees:

```
$ rg -n '"(\.\./)*(design|research|work)(/|")|join\("(design|research|work)' crates xtask tests layers shapes
```

Its hits:

- `xtask/tests/scope.rs`: its scratch repositories.
- `scratch.0.join("work")` in `crates/codebase-vcs/tests/tags.rs:139`, `crates/codebase/tests/support/update.rs:136`, `crates/codebase/tests/support/shop_update.rs:148`, `crates/codebase/tests/support/pending.rs:53` and `crates/codebase/tests/check_update.rs:152`: a temporary directory.
- `crates/codebase-template/src/layer.rs:331`: a message string.

No Rust source, test, fixture, layer, shape or xtask reads a path under `work/`, `design/` or `research/`. The one test that reads the whole repository, `crates/codebase/tests/dogfood.rs` `check_at_the_repository_root_exits_zero`, runs `codebase check` at the root, and `gate` runs that same command on every run. L1 stays as written.

### L3, if `gate` and `check (...)` become required

What is true, checked against the API where possible:

- `scope` and `gate` exist on every run under those exact names, and `gate` depends on nothing. Making them required is correct.
- On a full run, the matrix expands to `check (blacksmith-4vcpu-ubuntu-2404)`, `check (blacksmith-6vcpu-macos-15)` and `check (blacksmith-4vcpu-windows-2025)`. Runs `47081439060` and `47082505842` show these names through `gh api .../runs/<id>/jobs`.
- On a reduced run, the job-level `if` is evaluated before the matrix is expanded. GitHub's documented and widely reported behaviour is that a skipped matrix job is not expanded: the run shows one skipped job whose name keeps the unevaluated expression, `check (${{ matrix.os }})`. I could not verify this, because no reduced run exists yet (the runs listed on 2026-12-03 are all full). J2 (a) will show it.
- If that holds, then requiring the three expanded names `check (<runner>)` would leave them "expected" (pending) on every reduced run and block its merge. The report's sentence "the workflow stays correct if they are made required" was therefore wrong for the `check` jobs. It is correct for `scope` and `gate`. For `check`, it holds only if what is required is the job as GitHub names it when skipped.
- The usual remedy, if required checks are ever introduced (out of scope here, L3 and Out of scope), is one aggregating job with `needs: [scope, check]` and `if: always()`. That job fails unless `check` succeeded, or `check` was skipped and `scope` said `reduced`. It would be the required one. I did not add it: L3 fixes the job names to `scope`, `gate` and `check (<runner>)`, and branch protection is out of scope. This is for the orchestrator or owner to decide when required checks come. No check is required today (the protection API answers 403), so nothing is wrong now.

### L6, the cache account

- What is cached: `~/.cargo/registry/index/`, `~/.cargo/registry/cache/`, `~/.cargo/git/db/` and `target/`. The key is `cargo-check-<os>-<sha256 of rust-toolchain.toml>-<sha256 of Cargo.lock>`, with restore key `cargo-check-<os>-<sha256 of rust-toolchain.toml>-`. `gate` uses its own prefix, `cargo-gate-`. Tools (nextest, deny) keep their earlier cache `tools-<os>-nextest-0.9.152-deny-0.21.0`.
- When it is saved: only on a miss, and only when the job is green (the post step of `actions/cache` is `post-if: success()`). The step `Keep only the dependencies` has already removed the workspace's own crates, the test binaries and `incremental/` by then. A hit saves nothing, because a key is immutable.
- Where it is saved, by GitHub's scoping rule: a push run on `main` saves under `refs/heads/main`, readable by every branch and pull request. A pull request run saves under `refs/pull/<n>/merge`, readable only by later runs of that pull request.
- What a fresh branch restores: `main`'s cache by its exact key if its `Cargo.lock` equals `main`'s. Otherwise the newest `main` cache for the same system and toolchain, through the restore key. Otherwise nothing. Until the first push run on `main` after this merge, no cache is readable outside the pull request that saved it.
- Measured on pull request 59 (branch `claude/optimistic-ptolemy-frzxhv`), read with `gh api .../actions/jobs/<id>/logs`:
  - Run `47081439060` (miss): Linux `Cache not found for input keys: cargo-check-Linux-e981f797...-4467fa40...`, then `Cache saved with key: ...`. After pruning, `du -sh` printed `1.2G target` and `262M ~/.cargo/registry` (this is after the pruning step, not before).
  - Run `47082505842` (same `Cargo.lock`): Linux `Cache Size: ~313 MB`, `Cache restored from key: cargo-check-Linux-...`. macOS `Cache Size: ~395 MB`, `Cache restored from key: cargo-check-macOS-...`.
  - The Actions cache list (`/actions/caches`) is refused by this session's proxy (403), so the full list of sizes is for the orchestrator.

Job durations:

| Run | Linux | macOS | Windows |
| --- | --- | --- | --- |
| before, `46637639787` | 2 min 42 s | 2 min 8 s | 7 min 12 s |
| `47081439060`, cache miss | 3 min 3 s | 1 min 58 s | cancelled at 5 min 27 s (superseded) |
| `47082505842`, cache hit | 2 min 8 s | 1 min 47 s | still running at 6 min, not recorded |

- Caveat from the review: the Linux runner logs "Enabling Blacksmith transparent cache". The scoping above is GitHub's rule. Whether Blacksmith's cache backend keeps the same scoping (a pull request cannot write a cache that `main` reads) is not verified. It matters against cache poisoning, so it is for the orchestrator to check before relying on it.
- J1's "superseded run shows `cancelled`": run `47081439060`'s Windows job, and run `47081111901` (whose `check` jobs the review saw `cancelled` when `66dca98` was pushed).

## Non-blocking items done

- `scope.sh` `ignored()` refuses a path with an empty, `.` or `..` segment: `case "/$1/" in */./* | */../* | *//*) return 1`. The test `a_path_with_a_dot_dot_segment_under_an_ignored_tree_is_full` builds `work/../lib.rs` with `git mktree` and `commit-tree`. On the old script it fails (`scope:   ignored  work/../lib.rs`, `scope: verdict reduced`). It now passes (`tested   work/../lib.rs`, `full`).
- `ci.yml`, step `Base of the run`: the `run:` now reads `SCOPE_BASE` and `SCOPE_MODE` from `env` (with `shell: bash` on the three systems). The step's `name:` still holds the expression, because that is what L2.4 reads from the API, and a name is never executed. The test `the_outputs_of_scope_reach_a_run_of_ci_yml_only_through_env` scans every `run:` of `ci.yml`, inline and block, for `${{`, and requires `SCOPE_MODE: ${{ needs.scope.outputs.mode`. On the old workflow it fails on line 167. It now passes.

Not done: the other notebook candidates of the review (Windows-invalid names under `work/` in reduced runs, the push-from-pull-request B subtlety, the `codebase-fetch` timing flake). `work/notebook/` is outside `touches`.

## Local runs

`CARGO_TARGET_DIR` in the session scratchpad, deleted at the end.

- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run -p xtask --locked`: 29 passed (24 scope, 3 j2, 2 shop).
- `cargo nextest run --workspace --locked`: 1198 run, 1197 passed, 1 failed, 9 skipped. The failure is again `codebase-fetch::extract memory::deep_paths_stay_within_the_bound_of_the_path_table`, its 60 s timing bound (69.8 s under the full suite's load; it passed alone in round 0). No crate changed.

Not verifiable here: everything that needs a new run on GitHub. That includes the new `j2` test on macOS and Windows, the `env` form of `Base of the run` on Windows, the name of a skipped matrix job on a reduced run (J2 (a)), the full list of cache sizes, the Windows duration with a cache hit, and Blacksmith's cache scoping.
