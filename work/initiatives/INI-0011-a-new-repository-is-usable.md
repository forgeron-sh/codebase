+++
id = "INI-0011"
title = "A new repository is usable: tasks, a clear README, a socle, and a contract any machine can replay"
justified_by = ["DEC-0030", "DEC-0046"]
status = "done"
+++

## Outcome

`codebase new` followed by `codebase run check` works on a fresh Rust repository, on the owner's machine and in CI, with no path of the author's machine in the contract. The README that is generated looks like a project's front door (centred logo, badges, a short table), the licence can be proprietary, and the socle files (`CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, the templates of `.github/`) fit a private repository of an organisation.

## Why

The hand test of 2026-12-03 on a fresh `demo-rust` showed four gaps: the `rust` layer ships no task, so `plan` and `run` find nothing (CBK-0522); the cargo ecosystem is not declared, so the crates are not projects of the workspace model; the contract records `path:/Users/<name>/...` sources that no other machine can read; and the generated CI runs `codebase check` on a runner where `codebase` is not installed. The README is four lines and the licence choice has no proprietary option, which the first real target (the Ward repository) needs.

## Entry criteria

None. Nothing here touches the cache or the record.

## Effort

About 1 week (estimate).

## Missions

MIS-0043 (tasks, ecosystem and `check` workflow in the `rust` layer), MIS-0044 (README, licence and socle of the `base` layer), MIS-0045 (a contract that any machine can replay, and the install step of the generated CI).

- 2026-12-05, orchestrator: MIS-0043, MIS-0044 and MIS-0045 done; `v0.1.0` released, a repository read from it passes `codebase check` on a fresh clone and installs the binary. Set `done`.
- 2026-12-05, MIS-0059 done: release and install leftovers of MIS-0045 (NB-0110 N4, NB-0111 N1 N4 N6 N7), base 1.4.0. The allowlist of `publish` still has gaps (NB-0113 N1).
- 2026-12-05, MIS-0110: the first CI run of a repository made at v0.2.0 failed (forgeron-sh/minifactory PR #161): the parallel tasks of `codebase run check` each installed the toolchain of `rust-toolchain.toml` and the installs raced. `base` 1.6.0 installs it once before the tasks. The outcome held on render only until then; the post-merge proof is the first CI run of a new Rust repository after the next release.
