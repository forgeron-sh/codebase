# MIS-0037 report (coder)

Condensed by the orchestrator from the coder's reply: the harness refuses subagents the write of this file. The first coder session was killed by a container restart after five commits; a second session verified them and ran the local proofs. Nothing was pushed by the coders. Light lane (T1), no spike.

## Commits

| Commit | Milestone | What |
| --- | --- | --- |
| `5c6367b` | J1 | `ci.yml`: deny and lint-selftest steps removed from `check` (they run inside nextest as `xtask::j2`), Rust cache, `concurrency`; `tools-real.yml`: `concurrency` only |
| `fb6c4eb` | J2 tests | `xtask/tests/scope.rs`: the decision of `scope` on real git repositories, with a fake `gh` |
| `c713ae0` | J2 code | `.github/workflows/scope.sh`, jobs `scope` and `gate`, `check` with `needs: scope` |
| `8c85f4f` | J3 | `work/FLOW.md`, `work/prompts/coder.md`, `reviewer-light.md`, `reviewer-full.md` |
| `11ec755` | J2 tests | a test fixed after its commit: the helper reading a `GITHUB_OUTPUT` key now requires exactly one line (stricter), plus `cargo fmt` |
| `a77c78f` | J4 | Log, `status = "review"` |

No crate outside `xtask/` changed; no dependency added.

## What was built

- `scope` is a shell script (`.github/workflows/scope.sh`), not an xtask subcommand, so it answers before anything is compiled. It decides `reduced` only if it finds an ancestor B with a green run of `ci.yml` on all three systems whose diff to the commit touches only `work/`, `design/`, `research/` (renames count both sides), and, on a pull request, whose base differs from the current base only in those paths. Any doubt, error or unreadable API answer gives `full`.
- `gate` (Linux, every run, no `needs`): gitleaks 8.30.0, then `codebase check` and `codebase check --strict --delegates`.
- Cache: `actions/cache@v4.2.0`, key per OS, toolchain and `Cargo.lock`; the workspace's own crates are pruned before saving. `concurrency` cancels a superseded pull request run; a run on `main` is per commit and never cancelled.
- Flow: `work/FLOW.md` section "The pull request and the CI (MIS-0037)": draft from the first commit, targeted tests while iterating and the full suite once, reviewer launched at `review` beside the CI and citing the run, merge rule.

## Local results

- fmt and clippy clean; `cargo nextest run -p xtask --locked`: 26 passed (22 scope, 2 j2, 2 shop).
- Workspace nextest: 1194 passed, 1 failed, 9 skipped. The failure, `codebase-fetch` `deep_paths_stay_within_the_bound_of_the_path_table`, is a 60 s timing bound that took 86.6 s with the whole suite on 4 CPUs and passes alone in 54.5 s. No crate changed: a notebook candidate.
- `cargo_deny_check_passes` fails (not skips) when `cargo-deny` is off `PATH`.
- J2 (f): a fake token under `work/` makes `check --strict --delegates` exit 1; plain `check` stays 0 because it does not evaluate delegate rules (CBK-0340), as before. The reviewer judges this against the milestone wording.
- J2 (g): no code reads `work/`, `design/` or `research/`.

## Proofs that need real GitHub runs (not done by the coders)

1. First full run on the pull request: green on three systems, `PASS` lines of `xtask::j2` in the Tests log, `scope` says `full`, `gate` green; record run id and durations against `46637639787` (Linux 2.6, macOS 2.1, Windows 7.1 min).
2. A second run with the same `Cargo.lock`: cache restored; sizes.
3. Two commits in quick succession: the first run `cancelled`.
4. After a green full run, a `work/`-only commit: `scope` reduced, citing `B <sha>, run <id>`, the three `check` jobs `skipped`, `gate` green.
5. A `docs/`-only commit and a code-comment commit: full.
6. After the merge: the push runs on `main`.
Watch on the first run: `scope` needs the merge commit of a pull request (`HEAD^1`, `HEAD^2`) from `actions/checkout` with `fetch-depth: 0`; otherwise it says `full` every time (safe, but nothing is ever reduced).
