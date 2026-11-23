+++
id = "DEC-0046"
title = "Git access is the git subprocess, not gix"
kind = "tech"
status = "accepted"
supersedes = []
affects = []
+++

## Question

TC-05 (`design/11` §12): how does `codebase-vcs` read the file list and the file contents of a repository?

## Options

a. The `git` command line as a subprocess (the baseline): `git ls-files -s -z` for paths, modes and blob ids, one long-lived `git cat-file --batch` for contents.
b. `gix` 0.90.0 (candidate; `default-features = false`, features `sha1`, `index`, `worktree-mutation`). `git2` is excluded (licence, `design/11` §12).

## Spike result (MIS-0002, 2026-11-23, Linux x86_64, 4 vCPU, git 2.43.0, rustc 1.93.0)

Synthetic repository of 5,000 tracked files in 100 directories, one commit. Warm, median of 20 runs after 5 warm-up runs, process start included for the subprocess:

| Measure | git subprocess | gix 0.90.0 |
| --- | --- | --- |
| list 5,000 files with blob ids | 3.7 ms | 1.0 ms |
| read 100 blobs | 164 ms with one `git show` each; 6.2 ms with one `git cat-file --batch` | 1.4 ms |
| shallow clone (`--depth 1`) | works, 5,000 entries | works, same entries |
| sparse checkout (cone, 50 of 5,000 files on disk) | lists all 5,000 index entries, reads skipped files by blob id | same entries, reads skipped files |
| linked worktree | works | works |
| dependency cost | none | 171 crates, about 30 s of extra clean build time |

Both candidates are about 50 times under the 200 ms criterion, and gix is not worse than the baseline (it is 3.7 times faster, a gain of 2.7 ms that no user can see). The Linux part of the pass criteria therefore holds for both.

## NOT verified

The criteria ask for shallow, sparse and linked-worktree repositories on Linux, macOS and Windows. Only Linux could be run. Nothing is known about gix on macOS and Windows from this spike; for the subprocess the three systems are verified by the CI of this repository (the `codebase-vcs` tests build real repositories with `git`). The 200 ms criterion was not measured on macOS or Windows either; process creation is slower on Windows, which is why contents are read through one long-lived `cat-file --batch` instead of one process per file.

## Choice

**The `git` subprocess.** gix is faster but not clearly better where it counts: the gain is invisible, it adds 171 crates to audit and to build, and its behaviour on macOS and Windows is unverified, while `git` is known to behave on all three and is on the PATH of every developer and CI machine that has a repository. No new dependency is added. `deny.toml` keeps the ban on `gix` outside `codebase-vcs`.

The file list is the git index: stage 0 entries (stage 2 when a path is in conflict), regular files only (modes 100644 and 100755; symbolic links and submodules are not listed). Contents are the blobs of the index, so a sparse checkout, a partial working tree and unstaged edits do not change the model: it is a model of what is staged, which is also what a pre-commit hook needs.

Requirement: `git` on the PATH. Measured with git 2.43.0; only `ls-files -s -z` and `cat-file --batch` are used, both old and stable interfaces.

## Reversibility and revisit

Reversibility: H, the choice is behind the `FileSource` trait of `codebase-model` and lives in one crate. Revisit when: a measurement on a very large repository (500,000 files, `design/03` §10) shows the subprocess above its budget, or when `codebase-vcs` needs diff and history reads that the command line makes slow; then repeat TC-05 on the three systems and consider gix 0.90.0 or later.

## Source

Spike TC-05 of `work/missions/MIS-0002-model.md`; accepted under the rule of `work/README.md` that a technology passing its spike is recorded in a `tech` decision. The design is not edited: `design/11` §12 keeps TC-05 as written and this decision is its settled outcome.
