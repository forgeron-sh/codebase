+++
id = "MIS-0012"
title = "The `codebase update` command: clean tree, questions, dry run, conflict styles, lock, answers and check"
initiative = "INI-0002"
status = "ready"
depends_on = ["MIS-0011"]
decided = ["DEC-0014", "DEC-0015", "DEC-0035", "DEC-0039", "DEC-0046", "DEC-0048"]
touches = ["crates/codebase/", "crates/codebase-update/", "crates/codebase-template/", "crates/codebase-vcs/", "tests/fixtures/update/", "tests/expect/update/"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase update [--to <layer>@<ref>]... [--defaults] [--answers <file>] [--dry-run] [--conflict markers|rej|ours|theirs] [--accept-moved-tag]` updates the repository in the current directory: it resolves the old and the target layers, asks the new questions, computes and applies the merge of MIS-0011, writes the files, and, when no conflict is left, rewrites the layer references in `codebase.toml`, writes `codebase.lock` and `.codebase/answers.toml`, then runs `codebase check`.

## Why

This is the command users and agents run. It must be safe on a tree with local work (it refuses a dirty tree), honest about what it did (one line per file), and leave the repository either updated and checked, or in a state that says exactly what is left.

## Constraints

- The repository must be a git work tree whose tracked files have no change and with no untracked file that is not ignored (`git status --porcelain` empty, DEC-0046). Otherwise exit 1 with a `CBK-04xx` diagnostic whose fix says to commit or stash. `--allow-dirty` (stash) is not part of this mission.
- Old layers come from the lock: `git:` and `gh:` layers are fetched at their locked tag and verified against the locked commit and tree (`CBK-0406` unless `--accept-moved-tag`, which makes the base `two-way` for that layer); `path:` layers follow MIS-0009 (DEC-0050 option a).
- New questions are asked like `codebase new` asks them (same prompt code, at most six asked, defaults shown); `--defaults` takes every default; `--answers <file>` gives answers; with no terminal on standard input, a question without an answer and without a default is an error naming `--answers` and `--defaults` (`design/10` §2: no prompt without a TTY).
- `--dry-run` computes everything, prints the per-path lines and a unified diff of every file that would change (MIS-0010), and writes nothing: no file, no lock, no answers, nothing under `.codebase/`.
- Output, on standard output, one line per path whose outcome is not `unchanged`, sorted by path, in the format of `design/04` §5.3: the outcome padded to 10 characters, the path, and the reason in parentheses (`(new in base 1.1.0)`, `(no local changes)`, `(local + upstream, no conflict)`, `(both changed lines 12-18)`, `(seeded: yours since creation)`, `(key workspace.lints.clippy changed on both sides)`, `(CBK-0412: base not reproduced)`). Before them, a line `Updating <n> layers: base 1.0.0 → 1.1.0, kit 1.0.0 (unchanged)`; after them, a count line: `Updated, no conflict.` or `<k> conflict(s).` Lines after the count line (how to continue, abort, hand off) are added by MIS-0015 and MIS-0016 and are not part of this mission's expected output.
- Conflict markers use the labels `yours` and `upstream <layer>@<version>`. `--conflict=rej` writes `<path>.rej` next to the file and keeps `w`'s lines for the conflicting hunks; a binary or `no-base` conflict keeps `w` and writes `n` to `<path>.upstream`; `ours` and `theirs` leave no conflict.
- When conflicts remain: the files are written (with markers or sidecars), but `codebase.toml`, `codebase.lock` and `.codebase/answers.toml` are **not** changed, so the repository still describes the old version and `check-update` still reports it as behind. Exit 1.
- When no conflict remains: (1) every entry of `extends` in `codebase.toml` whose layer changed version gets its new reference, edited in place (format-preserving, DEC-0048; only the reference part of the string changes); (2) `codebase.lock` is written for `L_new` (sources, tags, commits, trees, file ownership); (3) `.codebase/answers.toml` gets `A_new` and the hash of every file of `N` (and of the projects' kind templates), never the hash of a merged file; (4) `codebase check` runs as `codebase check` would; its summary line is printed. Exit 0 when the check is conform, 1 when it reports errors.
- Nothing to update (every layer at its target and no `two-way` path): `Up to date: base 1.0.0, kit 1.0.0.` and exit 0, nothing written.
- Exit codes: 0 updated (or up to date) and conform; 1 refused (dirty tree), conflicts left, or the check reports errors; 2 the contract, the lock or the answers file is invalid; 4 `git` is missing or a layer cannot be fetched (as `codebase new`).
- Every error follows DEC-0039. New codes are taken from `CBK-0414` up (`CBK-0412` is the base not reproduced, already reserved) and listed in the Log.
- Linux, macOS and Windows are tier 1 for `update` (DEC-0035): paths with `/` in all output, no absolute path printed, the tests run in CI on the three systems.

## Spikes

None.

## Out of scope

`--continue`, `--abort`, `--status` and the state of a pending update (MIS-0015). The handoff (MIS-0016). Migrations (MIS-0013). `--allow-dirty`. Bot mode and pull requests (INI-0009). Updating `codebase.lock` of a repository that was not made by `new` (adoption, `init`).

## Context

`design/04` §5.1 to §5.4, §6, §9; `design/10` §2, §4, §13 (the update transcript); DEC-0039; `crates/codebase/src/scaffold.rs` (questions, writing, exit codes of `new`), `crates/codebase/src/extends.rs` and `layers.rs` (resolution and the lock check); MIS-0009 to MIS-0011.

## Milestones and acceptance checks

The tests build the git policy of MIS-0009 (tags v1.0.0, v1.1.0, v2.0.0), create a repository with `codebase new --policy git:<file url>@v1.0.0 --defaults`, add a project with `codebase add`, and commit it with a `git` that reads no machine configuration (`crates/codebase/tests/support`).

| Id | Result | Check |
| --- | --- | --- |
| J1 | the update works and is safe | `cargo nextest run -p codebase --test update_cli`: (a) `update --to base@v1.1.0 --to kit@v1.1.0 --defaults` on the untouched repository exits 0, its standard output equals `tests/expect/update/clean.txt`, every `managed` file equals the one `codebase new` produces at v1.1.0 with the same answers, every `seeded` file is unchanged, the lock pins the v1.1.0 commits and trees, the answers file holds the new question's default and the hashes of the v1.1.0 render, `extends` names `@v1.1.0` and the rest of `codebase.toml` is byte-identical, and `codebase check` exits 0; (b) a modified tracked file, and separately an untracked file, make `update` exit 1 with the new code and change nothing (hash of every file, `git status --porcelain`); (c) a committed local edit of a managed file on the lines that v1.1.0 changes gives exit 1, the lines up to the count line equal `tests/expect/update/conflict.txt`, the file holds the markers with the labels `yours` and `upstream base@1.1.0`, and `codebase.toml`, `codebase.lock` and `.codebase/answers.toml` are byte-identical to before; (d) the same with `--conflict=rej` writes `<path>.rej` and keeps `w`'s lines, with `--conflict=theirs` exits 0 and the file equals the v1.1.0 render; (e) the repository already at its targets prints `Up to date: ...` and exits 0, nothing written; (f) with no terminal, a new question without default and no `--answers` exits 1 and the message names `--answers` and `--defaults`; (g) `update` without `--to` goes to v2.0.0 |
| J2 | the dry run writes nothing | `cargo nextest run -p codebase --test update_dry_run`: `update --dry-run --defaults` on the repository at v1.0.0 with one local edit prints the per-path lines (equal to `tests/expect/update/dry-run.txt`, diff included) and exits as the real run would; the hash of every file and `git status --porcelain` are identical before and after |

## Stop when

Writing the lock while conflicts remain turns out to be needed by something this contract does not foresee: write it in the Log and ask. `codebase check` cannot pass after a clean update of the fixtures without changing a rule: record the finding and stop.

## Log
