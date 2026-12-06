+++
id = "TSK-0127"
title = "MIS-0094 leftovers: the staged cache key, scratch cleanup, what the hook does not do yet"
status = "triage"
priority = ""
source = "NB-0127 (archive/notebook/NB-0127-mis-0094-leftovers.md)"
closed_by = ""
+++

From the coder of MIS-0094 (`work/runs/MIS-0094/report.md`).

- **Fixed from NB-0126.** N1 (the contract is loaded once per hook run and handed down) and N9 (the dispatcher runs `<name>.codebase-previous` only when `[ -x ]`; `hooks install --mode chain` over a file that is not executable stops with exit 1 and names `chmod +x`) are fixed here, with tests.
- **N1.** The cache key of a staged run reads the listed files in the working tree, because `crates/codebase/src/cache/gather.rs` selects its inputs there and refuses a task with no inputs. A real fix is a key that can read a snapshot (a file source other than the working tree); it was outside the `touches` of MIS-0094. Until then an unstaged edit of a staged file is a cache miss (safe, not a wrong hit).
- **N2.** The spec of a staged task is found by `codebase hook exec DIGEST` by scanning `.git/codebase-hook/*/spec-DIGEST.json`; two hooks running at once in one repository on identical staged content could find the other's scratch directory, which the first to finish removes. Rare and only a failure, never a wrong result.
- **N3.** Scratch directories of a hook that was killed with SIGKILL are removed by the next hook run (by the pid in the name), not at once.
- **N4.** `{files}` must be a word of its own in a `staged.run`; `{files}` inside a longer word (`--files={files}`) is refused at run time (exit 2), not at load time.
- **N5.** Hook execution is not tested on Windows (the staged tests are Unix only, as the contract said); a post-merge check for the thread.
