# Observing what a task writes: `codebase run --observe`

`codebase run --observe <target>... [--observe-report <file>]` runs the targets as `codebase run` does (`docs/run.md`) and reports every file each task created, modified or removed **outside its declared outputs**. It is a detector, never a gate: the exit code of `codebase run` is the same with and without `--observe`, and a task is never failed, stopped or slowed by what observe finds. It needs no privilege, no `unsafe` and no sandbox, and it works the same on Linux, macOS and Windows (MIS-0042; the write-diff half of DEC-0025, which stays proposed for the rest).

## Options

| Option | Meaning |
| --- | --- |
| `--observe` | a snapshot of the working tree before and after each task, and the report after the summary; the tasks run one at a time |
| `--observe-report <file>` | also write the report as JSON (`codebase-observe/1`, below) to `<file>`, created or replaced; only with `--observe` |

The tasks run one at a time: `codebase: --observe runs one task at a time` says so on standard error. `--observe` with `--jobs` above 1, and `--observe-report` without `--observe`, are usage errors (exit 2), and nothing starts. Every other option of `codebase run` applies as without `--observe`.

## Attribution

Since one task runs at a time, every change between the snapshot before a task and the one after it is that task's. The snapshot before a task is taken immediately before its first attempt, and the one after it once its last attempt has ended: a file created by attempt 1 and removed by attempt 2 is not reported. The snapshot after one task stands for the one before the next, since nothing of the run executes between them. A failed or timed-out task is observed like a successful one. A task that never started (skipped, interrupted while it waited) is not observed, and the JSON says so (`observed: false`). The built-in steps of a workflow (`codebase:check`) are observed like tasks, with no outputs. Steps with `needs` change nothing here: a gate has no task to observe, and the tasks run one at a time in an order that respects the barriers.

The time the snapshots and the diff take is not counted in a task's timeout nor in its duration in the summary.

A process a task left running in the background, which writes after the task has ended, is attributed to whichever task is running then, or to none.

## What a snapshot records

The paths are the ones git lists as the working tree: `git ls-files -z --cached --others --exclude-standard`, the tracked files and the untracked files that are not ignored (`design/06` section 8). Ignored directories (`target/`, `node_modules/`...) are not looked at, so a write into one is never reported. The git of the PATH runs it, as for the layers (DEC-0046).

For each path, Codebase reads its metadata without following a link (`symlink_metadata`), and never opens a file or reads its content:

- Unix: the kind, the inode, the size, the modification and status change times with their nanoseconds, the mode;
- Windows: the kind, the attributes, the size, the last write time and the creation time.

A path whose metadata changed is `modified`; one that appeared is `created`; one that went is `removed`; one whose kind changed (a file that became a link, a directory that became a file, and the reverse) is `type changed`.

## Links

A link (a symbolic link; on Windows also a junction) is recorded as a link, its target as text: it is never followed. A path below a directory component that is a link, or that is not a directory, is recorded as `under_link` and not looked at: a task that writes into a directory outside the repository through a link reports nothing for those files, and the files out there are never counted. A task that replaces a directory by a link reports the directory's path as `type changed` and the files that were in it as `removed`; nothing below the link is looked at. Each directory component is checked once per snapshot.

## Outputs

A write is hidden when one of the task's `outputs` matches it, with the glob matcher of the contract (`codebase_model::glob_matches`, `design/06` section 8): a pattern is relative to the task's project, a leading `/` roots it at the repository, `**` crosses directories, a `!` pattern excludes, the last pattern that matches decides, and a pattern that matches a directory covers the files below it.

A pattern observe cannot read (`{...}`, `[...]`, a `\` escape, one that starts with `^` or `@`, an empty one, one that leaves the repository) hides nothing: then none of the task's outputs hides a write, every write of the task is reported, and one line names the patterns (`observe: <task>: outputs it cannot read, so none hides a write: ...`). Observe reports more rather than less.

Two paths are never reported: the home of the store (`$CODEBASE_HOME`) when it is inside the repository, and the `--observe-report` file.

## Output

After the summary of `codebase run`, on standard output:

```text
observe: packages/a#gen wrote 2 files outside its outputs
  created   packages/a/src/generated.rs
  modified  packages/a/src/lib.rs
observe: 1 task observed, 1 wrote outside its outputs (2 files)
```

A task that wrote nothing outside its outputs has no line. At most 20 paths are printed per task, then `  ... and N more (see the report)`. A path that is not valid UTF-8 is written with `\xNN` for each such byte, and a control character as `\u{..}`.

When observe cannot work, one line on standard error says so, the report carries the status, and the run goes on as it would have:

- `codebase: observe: cannot list the files of the repository, <why>; no task is observed from here on` (not a git work tree, no git);
- `codebase: observe: stopped, <limit>; no task is observed from here on` (a hard limit, below);
- `codebase: observe: the report cannot be written to `<file>`, <why>`.

## Bounds

A snapshot holds at most **1,000,000 paths** and **64 MiB of path text** (the JSON's `limits`). Past either, observe stops for the rest of the run with the status `too_large`; the tasks still run. A path costs about 72 bytes plus its text in memory, and the snapshot before a task is freed as the one after it is taken, so the peak is about one and a half snapshots.

On a repository of 100,000 tracked files with an ignored `target/` of 20,000, both snapshots and the diff of a task take at most 20 s on Linux, 40 s on macOS and 120 s on Windows (a debug build), and on Linux the peak resident memory is at most 128 MiB: the test `crates/codebase/tests/observe_size.rs`, run by `ci.yml`. On the Linux machine of MIS-0042 the two snapshots took 0.7 s in a debug build with a peak of 46 MiB, and 0.4 s in a release build with a peak of 37 MiB.

Ctrl-C is checked every 1,000 paths of a snapshot: a run interrupted while a snapshot is taken ends within a moment, with 130, and the report's status is `interrupted`.

## Limits

What observe does not see:

- **Reads.** Only writes are observed: a task that reads a file it does not declare is not reported (the ptrace tracer of `design/07` section 3 is a later mission).
- **Ignored directories and the outside of the repository**: never looked at (above).
- **Empty directories**: git does not list them, so one created or removed is not reported (a file in it is).
- **A write that changes no metadata observe records.** A file rewritten within the resolution of the file system's timestamps, with the same size, is not seen: on Linux the times come from the kernel's coarse clock, which advances once per tick (1 to 10 ms), so two writes within one tick can leave the same time; FAT and some network file systems keep 2 s or 1 s. On Windows, where no change time is kept, a rewrite of the same size within the resolution of the last write time is not seen either.
- **A change undone before the task ends**: a file created then removed, a file restored with its exact metadata.
- **What happens between two tasks** other than the run itself (another process of the machine writing in the repository) is attributed to the task that runs then.

## The JSON: `codebase-observe/1`

The schema is `schema/codebase-observe-1.json` (generated by `cargo run -p codebase-observe --example generate-observe-schema`). The document:

- `schema`: `"codebase-observe/1"`;
- `status`: `complete`, `too_large`, `unavailable` (git could not list the files) or `interrupted`, with `reason` when it is not `complete`;
- `limits`: `max_entries` and `max_path_bytes`;
- `tasks`: every task of the plan, in its order: `task` (the id of the summary), `observed`, `outputs` (as declared), `unreadable_outputs`, `writes` (`path`, `change`: `created`, `modified`, `removed` or `type_changed`; `kind`: `file`, `link`, `other` or `under_link`; `lossy` when the path is not UTF-8), `total_writes` and `truncated` (at most 10,000 writes per task are kept, sorted by the bytes of their path);
- `stats`: `entries` and `path_bytes` of the largest snapshot, `snapshot_ms`, `diff_ms`, and `peak_rss_bytes` (Linux; `null` elsewhere).

`codebase run` has no JSON document of its own yet (`codebase-run/1` is MIS-0041's). The report is shaped so that such a document can later embed it whole under one key, with no field renamed.

## Test-only settings

Two variables lower the hard limits, so that a test reaches them without a repository of a million files: `CODEBASE_OBSERVE_TEST_MAX_ENTRIES` and `CODEBASE_OBSERVE_TEST_MAX_PATH_BYTES` (a number). They are never needed otherwise; the limits they give are the ones the JSON shows.

## The nightly run on Codebase itself

`.github/workflows/observe.yml` runs `codebase run --observe check` on Codebase's own repository every night at 02:47 UTC when something changed since the last good night (`.github/workflows/changed.sh`: not when the last successful scheduled run tested the same commit, nor when only `work/`, `design/` or `research/` changed), on a manual dispatch, and on a pull request that edits the workflow. The `check` task of `codebase.toml` (project `kind:repository`) runs clippy and the workspace's tests with rustup's `cargo`, `"${CARGO_HOME:-$HOME/.cargo}/bin/cargo"`, with `CARGO_HOME`, `RUSTUP_HOME` and `CARGO_TARGET_DIR` passed: the strict environment and PATH of `run` are unchanged. Its outputs are `/target/**`. The job's status is the exit code of `codebase run`; the report (`report.json`) and the summary (`summary.txt`) are uploaded as the artefact `observe-report`, kept 90 days, whatever the status. It runs on Linux only: observe on macOS and Windows is certified by the tests of `ci.yml`.

## Error codes

Observe uses no error code: it never fails the run, and its lines are warnings. The codes CBK-0580 to CBK-0599 are kept for it.
