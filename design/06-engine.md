# 06. The engine

The engine runs tasks: a graph, a scheduler, a hash, a content-addressed store, restore, affected detection, watch. The landscape research flagged cache correctness as the main long-term cost and recommended delegating to moon (§9). The owners lean towards owning the engine. This file takes the owners' direction but changes its shape: **one engine, no adapter interface, built in two steps (a runner without cache, then a cache behind a verification gate)**, and a test strategy that is budgeted as a product feature, not an afterthought.

## 1. Why not an adapter interface

The leaning decision (DEC-0003) puts the engine "behind the same interface as an adapter, so a moon/proto adapter can exist and be removed". I recommend against it (DEC-0006):

- An `Engine` trait with a moon implementation and a native implementation forces the contract to the intersection of what both express. moon's inheritance model, input defaults (greedy `**/*` [M2]) and task options are moon's; every Codebase semantic (no-input-no-cache, resource classes, Assay's `protected`) needs an "unsupported on moon" branch.
- The moon implementation still requires installing moon and proto, which is the thing the owners want to remove.
- Fonderie's own rule: "No trait or abstraction layer without two real uses" [I2]. The adapter is a use that is meant to be deleted.
- Forgeron, the main repo that uses moon, uses it lightly: CI calls `bun run` scripts in sequence and `moon run :typecheck` once [I1]. Moving Forgeron's tasks into `codebase.toml` is a few hours of work, not a migration that needs an adapter.

Instead: **`codebase import moon`** converts `moon.yml`/`.moon/` into `[tasks]` (a one-shot migration tool), and, if users demand it, **`codebase export moon`** generates moon config from the contract (a one-way convenience). Neither sits behind a runtime interface.

What would change my mind: a paying user with a large moon investment who wants Codebase's check/update but refuses to move execution; then `export moon` becomes a supported feature, still not a runtime abstraction.

## 2. Task model

```text
Task (resolved, per project)
  id: TaskId { project: "packages/sdk", name: "test" }
  command: Command::Argv(Vec<String>) | Command::Script { shell, text }
  cwd: project dir (default) | repo root
  inputs: InputSpec { globs, files_from_deps: [TaskId outputs], named_sets }
  outputs: Vec<Glob>
  needs: Vec<TaskId>        # resolved: same project or project#task, plus ^ expansions
  env: { hashed: Map, pass: Set }   # values resolved at run time
  toolchain: Vec<ToolIdentity>      # tools on PATH for this task
  options: { cache, timeout, retries, network, persistent, protected, resources }
  provenance: layer/file/line for each field
```

Inheritance: tasks declared with `for = <selector>` are instantiated for every matching project; a `[project."x".tasks.y]` table merges into the inherited task field by field (`inputs` concatenates unless it starts with `"!replace"`). This is moon's `inheritedBy` with explicit merge rules [M8], expressed with the same selectors as rules (03).

## 3. Graph and scheduler

```text
plan(targets, flags):
  roots = select(targets)                          # "test", "sdk#test", "--affected test", "tag:neutral#build"
  G = closure over needs (task edges) and ^ (project edges)
  reject cycles (report the cycle path with provenance)
  for each node in topo order: compute key (§4) lazily when all deps keyed
  schedule:
    ready queue ordered by (critical path length desc, historical duration desc)
    run while slots available AND resource budget allows (§10)
    on finish: cache store (§5), mark dependents ready
    on failure: stop scheduling new tasks unless --continue; let running ones finish (or --fail-fast kills)
```

- Critical-path-first ordering using durations from the last runs (stored in the local store) is cheap and gives most of the benefit of smarter schedulers.
- Concurrency default: number of CPUs; tasks declare `resources.cpus` (default 1); `class = "heavy"` tasks have their own limit (default 1 per machine, §10).
- No daemon in v1 (§12).

## 4. Hashing specification

The key is the identity of "this task, on these inputs, with this toolchain and environment". It is specified as data, versioned, and printed in full by `--dry=json` and `codebase explain hash <task>`.

Digest function: **SHA-256** for task keys and CAS blobs (DEC-0022). Reason: REAPI interop. REAPI's `DigestFunction` enum includes BLAKE3 (=9) [X45], but bazel-remote keys its CAS by "the lowercase SHA256 hash" [X46], and SHA-256 is the only function every REAPI server supports (servers must declare supported functions in Capabilities [X45]). Counter: BLAKE3 is faster and Fonderie uses it [I2]. With SHA-NI on x86 and the ARMv8 SHA extensions, SHA-256 hashing is rarely the bottleneck next to reading files (estimate, to be benchmarked). Revisit if profiling shows hashing > 10 % of a warm no-op run, or if Codebase ever shares a store with Fonderie's Lode (BLAKE3).

Key derivation (canonical encoding: a sorted, length-prefixed binary encoding, not JSON, so no float/escaping ambiguity):

```text
key = SHA256(
  "codebase-task-key"            # domain separation
  key_schema: u32 = 1            # bumped on any change to this list or its encoding
  platform: "linux-x64-gnu"      # os + arch + libc family; hashed because outputs are platform-specific
  project_id, task_name
  command: argv | {shell id + version, script text}
  cwd: relative path
  toolchain: sorted [(name, version, artifact sha256 or self-reported identity)]
  env_hashed: sorted [(name, value)]          # strict mode: only declared names
  env_files: sorted [(path, blob digest)]
  inputs: sorted [(relative path, file mode bit (exec), blob digest)]   # §8 for semantics
  input_symlinks: sorted [(path, target string)]
  dep_keys: sorted [(dep TaskId, dep key)]    # transitive by construction
  dep_outputs: sorted [(dep TaskId, output tree digest)]  # when inputs reference ^:outputs
  outputs_decl: sorted globs
  options_hashed: network, protected paths
  lockfiles: [(path, digest)]                 # the ecosystem lockfiles that affect this project (§4.1)
  global: [(path, digest)] from [tasks] global_inputs
)
```

Not hashed (and printed as such by `--summarize`): pass-through env values, timeout, retries, resources, the absolute repo path, user name, time.

### 4.1 Lockfiles in the key

| Ecosystem | What is hashed | Why |
| --- | --- | --- |
| bun/npm/pnpm/yarn | the lockfile entries reachable from the project (the "pruned lockfile" idea), falling back to the whole lockfile | whole-file hashing invalidates everything on any dependency bump; turbo hashes globally and per package [T3]; Nx documents the "lockfile change affects everything" trap [N2] |
| Cargo | `Cargo.lock` entries reachable from the crate's dependency closure | same |
| uv | `uv.lock` entries for the project's dependencies | same |
| Go | `go.sum` lines for modules in the module's `require` closure | |

Pruning requires a per-ecosystem lockfile parser. v1 ships whole-file hashing (correct, coarse) and pruning for bun and Cargo (the owners' ecosystems); others follow. Pruning is a correctness-critical feature: it is in the differential test corpus (§15).

## 5. Local content-addressed store

Machine-wide, shared by every repository and every worktree of the user (DEC-0023). This is the feature with the clearest value for the owners: agents run many worktrees in parallel (`.claude/worktrees/*` in Forgeron [I1]), and a shared store means a task built in one worktree is a hit in the next.

```text
$CODEBASE_HOME/
  cas/sha256/ab/cd/abcdef…            blobs, immutable, written via tmp + rename; mode 0444
  ac/sha256/12/34/1234…               ActionResult-like records (protobuf or canonical CBOR)
  logs/sha256/…                       stdout/stderr blobs (also in cas; ac points to them)
  meta/
    stats.sqlite                      durations, hit rates, last access (for GC and scheduling)
  locks/
```

The action record mirrors REAPI's `ActionResult` (output files with digest and executable bit, output directories as `Tree` digests, output symlinks, exit code, stdout/stderr digests) so the remote client (08) is a transport, not a translation.

- **Writes are atomic**: write `cas/tmp/<rand>`, fsync, rename to the final path; if it exists, discard (content-addressed, so identical). The AC record is written last; a crash leaves orphan blobs, never a record pointing to missing blobs.
- **Reads verify**: a blob's digest is checked on restore when `verify = "always"` (CI default) or sampled (1 %) locally; a mismatch deletes the blob and turns the hit into a miss with a warning.
- **GC**: LRU by `meta.last_access`, target size (default 10 GiB, `codebase cache gc --max 20GiB`), never during a run holding the store lock in shared mode.
- **Hard links vs copies on restore**: copy by default (reflink when the FS supports it: APFS, Btrfs, XFS; Fonderie's stack notes `reflink-copy` and that APFS behaviour is unverified [I2]); hard links are unsafe because a task that modifies its own restored output would corrupt the store (the 0444 mode mitigates but tools `chmod` freely).

## 6. Output capture and restore

- After a successful run, outputs are the files matching `outputs` globs **that were created or modified during the run** (mtime/ctime ≥ start, or content changed vs a pre-run snapshot of those globs). Files matching an output glob that existed before and did not change are still captured (they are part of the declared result). Files the task wrote outside `outputs` are reported by observe mode (07 §3), not captured.
- Restore: delete existing files matching `outputs` (so stale extra files from a previous build do not survive), then materialise the recorded tree. Deletion is limited to paths matching the output globs inside the project; it never follows symlinks out of the repo.
- **Logs are outputs too**: stdout and stderr are stored and replayed on a hit (`--log=replay|hash-only|errors-only`), with the original timing compressed.
- Exit code non-zero is never cached by default (`cache_failures = false`); some tasks (lint) benefit from cached failures, opt-in per task.

## 7. Symlinks, permissions, timestamps

| Aspect | Rule |
| --- | --- |
| Input symlink | hash the link target string, not the target content, and also include the target as an input if it is inside the repo and matched by a glob; a link pointing outside the repo is an error unless `allow_external_symlinks` |
| Output symlink | stored as a symlink (target string); restored only if the target stays inside the repo (relative, normalised); else refused |
| Directory symlinks in inputs | not followed during glob expansion (turbo's recent symlink/directory-link fixes show this is a live bug class [T7]) |
| Permissions | only the executable bit is hashed and restored; other bits from umask |
| Timestamps | never hashed; restored files get the current time (tools like make that compare mtimes see restored outputs as fresh, which is the desired behaviour) |
| Case sensitivity | paths compared byte-exact; a repo containing two paths differing only by case is a `check` error on macOS/Windows layers |
| Line endings | content hashed as stored on disk; `.gitattributes` `eol` settings make Windows and Unix checkouts differ, so keys differ across OS anyway (platform is in the key); a base-layer rule sets `* text=auto eol=lf` |

## 8. Glob semantics for inputs and outputs

- Syntax: globset (ripgrep's, `**`, `*`, `?`, `{a,b}`, `[..]`) [X70]; patterns starting with `/` are repo-root-relative, others project-relative; `!pattern` excludes.
- **Inputs are matched against git-tracked files plus untracked-not-ignored files**, never ignored files (so `node_modules/`, `target/` never enter by accident). An explicit opt-in `include_ignored = ["generated/**"]` exists for the rare case.
- An input glob that matches nothing is a warning (`CBK-0602: input "src/**/*.rs" of crates#test matched no file`), like moon's `warnOnMissingInputs` [M6]. A typo in an input glob is the most common silent cache bug.
- Outputs are matched against the filesystem after the run (they are usually ignored files).
- Ordering: sorted by byte path; Unicode normalisation is not applied (macOS NFD file names are hashed as stored; documented).

## 9. Affected detection

```text
affected(base, head):
  changed = git diff --name-only base...head  ∪ (if --include-uncommitted) working tree changes
  if shallow clone and base not present: error CBK-0701 "fetch-depth 0 or --base <sha> needed"
  for each task in plan:
     affected if any changed path matches its inputs
              or its project's manifests or the reachable lockfile entries changed (§4.1)
              or any dep task is affected
              or a global input changed
              or codebase.toml/codebase.lock changed in a way that changes this task's definition
```

- **Task-level, by declared inputs** (Nx's current default is task-based [N2]; turbo has it behind a future flag [T2]).
- Polyglot edges count: a change in `crates/fg-blueprint` affects `packages/blueprint` through its declared `depends_on`, and through its `^:outputs` input if declared.
- Shallow clones are an error, not "everything changed" silently (turbo treats every package as changed [T2], which is safe but expensive and invisible).
- `--affected` with a dirty contract: the definition-diff of tasks is computed by keying the task definitions at base and head (Codebase parses `codebase.toml` at both revisions through gix without checking out).

## 10. Concurrency, locking and resources

Forgeron's pre-push hook wraps `bun run check` in a machine-wide `mkdir` lock because "parallel worktrees each running the whole suite exhausted memory", and caps vitest at 4 workers [I1]. That is a resource problem, not a mutual-exclusion problem. Modelled directly (DEC-0023):

```toml
[resources]                         # machine-level, in the user's config (~/.config/codebase/config.toml)
memory = "24GiB"                    # default: 75 % of physical memory
cpus = 10
[resources.class.heavy]
max_concurrent = 1                  # across ALL codebase processes on the machine
```

- A **machine-wide resource broker** with no daemon: a small file in `$HALLMARK_HOME/locks/` per slot, taken with OS advisory locks (`flock`/`LockFileEx`), released automatically when a process dies. A `heavy` task in worktree A and one in worktree B queue on the same slot; the waiting one prints `waiting for slot heavy (held by pid 4312, worktree feat-x, task test, 2m10s)`.
- Memory accounting is declarative (`resources.memory`), not measured: the broker admits a task if the sum of declared memory of running tasks across processes fits. Measuring RSS reactively is a v2 idea.
- **Store locking**: readers and writers of the CAS need no lock (atomic renames); GC takes an exclusive lock and runs only when no process holds the shared lock.
- **Repo-level lock**: two `codebase run` in the *same* worktree serialise tasks writing the same outputs (lock per output root), so `codebase watch` and a manual run cannot interleave writes.

## 11. Failure and retry semantics

| Case | Behaviour |
| --- | --- |
| task exits non-zero | failed; dependents not started; `--continue` keeps independent branches running |
| `retries = n` | re-run up to n times; a task that fails then passes on the same key is **flaky**: reported, counted, not cached, and (in CI) annotated. Assay allows one retry and raises a question [I2]: the default here is 0 retries, and a retry is never silent |
| timeout | SIGTERM to the process group, then SIGKILL after 10 s; Windows: Job object termination |
| Ctrl-C | first: stop scheduling, SIGINT to running groups, wait; second: kill |
| Codebase crash | children in their own process group / Job object die with it (Linux: `PR_SET_PDEATHSIG`; macOS: polling the parent; Windows: Job with `KILL_ON_JOB_CLOSE`) |
| output capture fails (disk full) | task reported succeeded, not cached, warning |

## 12. Daemon or no daemon

No daemon in v1 (DEC-0021). The costs a daemon removes (re-reading the git index, re-parsing manifests, re-hashing unchanged files) are handled by a **persistent stat cache**: `(path, size, mtime_ns, ctime_ns, inode) → digest` in `$CODEBASE_HOME/meta`, per worktree, the same technique git's index uses. A daemon adds lifecycle bugs (stale state after branch switch, version skew, Windows services), and turbo, Nx and moon have each spent effort on theirs (from background knowledge, **unverified** in detail). Revisit when the keys of a warm no-op `run` on a 2,000-project repo exceed 1 s with the stat cache.

Built (MIS-0067, `docs/cache.md` "The stat cache and the listing"): the stat cache is `$CODEBASE_HOME/meta/stat/<sha256 of the root>`, trusted only for a file whose size, times, inode and device are the recorded ones and that was stable for 2 s before it was hashed (git's racy-clean rule), and the listing of the files is kept across a hit that left it as `git ls-files` would give it. Measured on a generated repository of 10,002 files and 2,000 tasks: a warm no-op run 99.7 s before, 4.0 s after, of which keys 146 ms (3.6 %); on this repository 6.4 s before, 0.47 s after, keys 10 %. The revisit rule is stated on the keys, which a daemon would remove, and not on the whole run, whose rest is the scheduler and the output of 2,000 tasks; the keys are at 0.15 s, so the daemon stays out.

## 13. Watch mode and persistent tasks

- `codebase watch <targets>`: notify 9 (crate [X70]) on the union of input roots; debounce 100 ms; on change, re-plan affected tasks only; cancel running tasks whose inputs changed (configurable).
- Persistent tasks (`persistent = true`: dev servers) start once, never cached, restarted when their inputs change if `restart_on_change = true`. A task may depend on a persistent task only through `ready_when = { log = "Listening on", port = 5173, timeout = "60s" }`.
- Watch never writes to the remote cache.

## 14. Workflows

```toml
[workflows.release]
steps = [
  { run = "check" },
  { run = "build", matrix = { target = ["linux-x64-musl", "darwin-arm64", "windows-x64"] } },
  { run = "publish", when = "env.CI == 'true' && git.branch == 'main'" },
]
```

- A workflow is a named set of targets with ordering between steps; within a step, tasks run as a graph. Matrices expand into tasks with the matrix value hashed. `when` is CEL over `{env (declared names only), git, platform}`.
- Deliberately small: no loops, no secrets handling, no approval steps. Anything bigger belongs in the CI system. A task runner that grows a CI language becomes a worse GitHub Actions.

## 15. Cache-correctness failure modes and the test strategy

This is the heart of the engine's cost. Each known failure class, how Codebase prevents or detects it, and the test that guards it.

| # | Failure mode | Prevention | Detection | Test |
| --- | --- | --- | --- | --- |
| C1 | undeclared input read (stale hit) | no inputs = no cache; warn on globs matching nothing | observe mode (07 §3) in CI; `verify` re-runs | traced fixture tasks that read an undeclared file must be flagged by observe |
| C2 | env var not hashed | strict env (only declared names reach the process) | `--summarize` lists pass-through vars | property test: any undeclared var set in parent is absent in child |
| C3 | toolchain change not in key | PATH built by engine; tool artifact sha256 in key | | golden: same task, two Node versions → different keys |
| C4 | lockfile change missed (pruned too much) | pruning only for audited parsers | differential vs whole-file hashing | corpus: random dependency bumps; pruned key must change iff the bumped package is reachable |
| C5 | lockfile change over-invalidates | pruning | hit-rate stats | same corpus, other direction |
| C6 | non-deterministic output (timestamps, absolute paths) | n/a (tools' problem) | `codebase cache verify` re-runs a sample of hits and compares output digests; non-reproducible tasks flagged | fixture task writing `date` is flagged |
| C7 | file changed during the run | snapshot input digests before; re-stat after; mismatch → do not store (Bazel's concurrent-change guard idea [B2]) | | test: mutate an input mid-run, assert no AC write |
| C8 | symlink escapes / directory links | §7 rules | | fuzz: random symlink trees |
| C9 | outputs incomplete (missing restore) | output globs required for cached tasks with side effects | `verify` compares the tree after a real run vs after restore | golden |
| C10 | stale outputs survive restore | delete matching outputs before restore | | test |
| C11 | path/case/Unicode differences across OS | platform in key; check rule for case collisions | | cross-OS CI matrix |
| C12 | hash encoding ambiguity (`a`,`bc` vs `ab`,`c`) | length-prefixed canonical encoding | | fuzz: generate pairs of distinct input sets, assert distinct encodings (property) |
| C13 | key schema change without bump | key spec as a golden file; CI fails if encoder output for the golden corpus changes without a `key_schema` bump | | golden |
| C14 | poisoned or corrupt remote entry | 07 §5, 08 | digest verification on read | adversarial server in tests |
| C15 | task reads its own previous outputs (incremental tools: tsc `.tsbuildinfo`, cargo `target/`) | declare them as outputs and inputs, or `cache = false` | observe mode flags reads of output paths | fixture |
| C16 | affected misses a change via cross-language edge | edges from `depends_on` and `^:outputs` | differential: affected set vs "run everything and diff outputs" | corpus |

### Test strategy, budgeted

1. **Golden tests of the key**: a corpus of ~50 small repos (fixtures), each with expected `--dry=json` output (keys and the full input lists). Any change is a reviewed diff. Cheap, catches C3, C12, C13.
2. **Property and fuzz tests of hashing inputs** (proptest, cargo-fuzz): random file trees, symlinks, env sets, glob sets; properties: determinism (same tree → same key, across 100 runs, across thread counts), sensitivity (flip any input byte → key changes), insensitivity (change an unmatched file → key unchanged), encoding injectivity.
3. **Differential testing against real repositories**: a corpus of ~20 public monorepos pinned at fixed commits (TS, Rust, mixed). For each: (a) clean build; (b) replay the next N commits; at each, run with cache and without cache, compare output trees byte for byte (excluding declared non-reproducible files). A difference with a cache hit = false hit = release blocker. This is the test that catches C1, C4, C9, C16 in the wild.
4. **Differential against turbo and moon**: on the same corpus, compare *affected sets* (not keys, which differ by design) for each commit: Codebase's affected set must be a superset of what a no-cache diff proves changed, and differences with turbo/moon are triaged (either they are wrong or we are). Turbo and moon are MIT and scriptable [X64][X65].
5. **Observe mode in CI on Codebase's own repo and the owners' repos**, weekly: any undeclared read is a bug in someone's declaration.
6. **Chaos tests**: kill -9 during store writes, full disk, two processes writing the same key, GC during restore.

Effort, as an estimate: building and keeping this corpus and its CI is roughly a third of the engine's ongoing cost (one day per week for one developer once the cache ships). Gate (DEC-0024): **the cache is off by default until the differential corpus has run clean for 8 consecutive weeks**; until then `codebase run` is a correct, uncached runner (which already replaces moon for Forgeron's use) and the cache is `--cache=experimental`.

## 16. Terminal UI and logs

- Default (TTY): one line per running task with a spinner and elapsed time, completed tasks collapse to `✓ packages/sdk#test 4.2s (cached)`; failures print the full log immediately, then a summary. Non-TTY: prefixed line-buffered logs (`packages/sdk#test | ...`), grouped per task in GitHub Actions with `::group::`.
- `--log=stream|grouped|errors|none`. Colours honour `NO_COLOR` and `CLICOLOR_FORCE`.
- `--summarize` writes `.codebase/runs/<id>.json`: every task, key, inputs count, hit/miss, and for a miss, **why**: the first differing component vs the most recent record for the same task id (`miss: input packages/sdk/src/index.ts changed (digest 9c1e… → 41ab…)`). This is the turbo `--summarize` feature [T2] made explanatory.
- `--dry=json`: the plan with full keys and inputs, no execution, stable schema.
- Accessibility: no information carried by colour alone (✓/✗ symbols and words), `--plain` disables spinners for screen readers ([10](10-developer-experience.md) §11).

## 17. Cross-platform semantics

- Commands: `run = "tsc --noEmit"` is parsed by Codebase (argv split with shell-like quoting; `&&`, `||` and `VAR=x cmd` prefixes supported) and executed directly, so it behaves the same on Windows. `script = "..."` runs in `sh` (Unix) or the configured shell; on Windows a POSIX shell is required (Git Bash) or `shell = "pwsh"`. Forgeron's `crates/moon.yml` uses `script` with `&&` and an env prefix [I1]: covered by `run`.
- Paths in the contract are always `/`; converted at the process boundary.
- Executables resolved with `PATHEXT` on Windows.

## 18. Decisions of this file

1. **One engine, no adapter trait; `import moon` as migration and optional `export moon`** (DEC-0006, supersedes part of DEC-0003).
2. **SHA-256 keys and CAS, canonical encoding, versioned key schema** (DEC-0022).
3. **Machine-wide store shared by worktrees; machine-wide resource broker replaces ad hoc locks** (DEC-0023).
4. **No daemon; persistent stat cache** (DEC-0021).
5. **Runner first; cache off by default until the differential corpus is clean for 8 weeks** (DEC-0024). Counter: users will compare with Turborepo's cache and leave. Answer: the first users are the owners; a false hit in a certification product costs more than a slow week. What would change my mind: the corpus is clean from week one and stays so. *Superseded by DEC-0066 (2026-12-05): the corpus was clean on its first runs, and the cache is on by default once the tests and the corpus are green, with no week count (MIS-0061); a false hit on the weekly corpus is a release blocker.*
6. **Small workflows only; no CI language.**
