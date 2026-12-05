+++
id = "MIS-0062"
title = "`codebase status --json` writes the status report of one repository, `codebase-status/1`"
initiative = "INI-0009"
status = "review"
depends_on = []
decided = ["DEC-0036", "DEC-0039", "DEC-0065", "DEC-0014"]
touches = ["Cargo.toml", "Cargo.lock", "deny.toml", "crates/codebase-status/", "crates/codebase/Cargo.toml", "crates/codebase/src/main.rs", "crates/codebase/src/status.rs", "crates/codebase/tests/", "schema/codebase-status-1.json", "tests/fixtures/status/", "tests/expect/status/", "docs/cli.md", "docs/status.md", "docs/ci.md", "design/11-architecture-and-codebase.md", "xtask/src/", "work/missions/MIS-0062-status-json.md", "work/initiatives/INI-0009-fleet.md", "work/notebook/", "work/flow-log.md", "work/runs/MIS-0062/"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase status` (text) and `codebase status --json` (the report `codebase-status/1` of `design/09` section 2) describe one repository: who and where it is, which layers it follows, whether it conforms, what is waived, which toolchains it pins and what projects it has. It reads, never writes, and needs no network unless `--latest` is given.

## Why

First mission of INI-0009 (fleet), exit criterion 1 (the report of a repository). The fleet commands that read these reports across an organisation (`status --org`, `fleet update`) are later missions. DEC-0029 (where fleet data lives) is still `proposed`: this mission builds only the single-repository report and does not depend on where it is published, so it is not blocked by it. Publishing by CI stays out of scope here (a recipe in `docs/status.md`, no workflow change).

## Constraints

### R1. Report model, pure

- A new crate `codebase-status` (no I/O, like `codebase-report`) holds the model, its JSON (two-space indentation, final newline, keys in the order of the types), its JSON Schema (committed at `schema/codebase-status-1.json`, regenerated and checked as the other schemas are) and the text renderer. Each is a pure function of the report.
- Fields, from `design/09` section 2, with these decisions:
  - `schema`: `codebase-status/1`.
  - `repo`: `forge` (`github`, or `unknown` when the origin is no GitHub remote), `owner`, `name` (parsed from `GITHUB_REPOSITORY`, else from the `origin` remote URL, https or ssh; absent when neither tells), `id` (`GITHUB_REPOSITORY_ID`, optional), `default_branch` (from `refs/remotes/origin/HEAD`, optional), `commit` (the full sha of `HEAD`), `at` (the committer date of that commit, UTC, RFC 3339: deterministic, never the wall clock).
  - `codebase`: `version` (the binary's) and `schema` (the contract's schema number).
  - `layers`: one entry per layer of `codebase.lock`, in its order: `source`, `version`, `commit` and `tree` as the lock records them. `latest` and `behind` (`minor`, `major` booleans) are present only with `--latest` (the logic of `codebase check-update`, shared, not copied; network only then). A layer that cannot be reached under `--latest` leaves its two fields absent and adds one line on standard error with the code of `check-update`; the exit code stays that of the report.
  - `conformance`: `status` is `conform` (no error finding, warnings allowed), `nonconform` (at least one error), or `error` (the contract or the lock cannot be loaded: the report is still written, with `errors` 0 and the reason in `error` as one line of the diagnostic's `what`); `errors`, `warnings`, `rules_evaluated` as `codebase check` counts them (the same evaluation, the same waivers and the same clock, `--today` accepted as in `check`). The strict mode and delegate rules are not run.
  - `findings`: one entry per `(rule, severity, project?)` with a `count`; the message, path and line of a finding are never in the report.
  - `waivers`: every waiver of the merged contract, `rule`, `project?`, `expires`, `owner`; the `reason` is not published (design/09 section 2 excludes free text). An expired waiver is listed with `expired = true`.
  - `toolchains`: one entry per pinned toolchain and tool (`name`, `version`) with `tofu` true when any lock entry of that tool is trusted on first use.
  - `projects`: `count`, `by_kind` and `by_language` maps (keys sorted); a project with no kind counts under `none`.
  - `ci`: `run_url` only when `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY` and `GITHUB_RUN_ID` are all set, else absent.
- Excluded, as the design says: file contents, messages, paths beyond project ids, people other than waiver owners. A test with a canary string in a finding message, a waiver reason and a file path asserts none appears in the JSON.
- Output is deterministic: the same repository state gives byte-identical JSON (sorted keys of maps, no wall clock, no absolute path, no host name).

### R2. The command

- `codebase status [--json] [--latest] [--today <date>]` in `crates/codebase/src/status.rs`; `main.rs` gets only the subcommand declaration and its arm (other threads may touch `main.rs`: keep that edit minimal and do not reformat or move anything).
- Exit codes: 0 when the report is written, whatever its conformance (the report is data; gating is `check`'s job); 2 when `codebase.toml` is missing (not a repository of Codebase: one diagnostic with a code, what, why, fix, docs link, DEC-0039) ; 4 when `git` is missing or the directory is no git repository. A contract or lock that exists but is invalid is not an exit 2: it is `conformance.status = "error"` (R1), so a fleet can list the repository as broken.
- The new codes start after the highest one in the repository (`CBK-0706` today: check again) and are each described once in `docs/status.md`.
- Nothing is written in the repository or in `.codebase/`.

### R3. Common

No new third-party dependency. `unsafe`, `unwrap`, `expect`, `panic` and indexing are forbidden in library code (`AGENTS.md`). `design/11` gets the new crate in its list (its section on crates), nothing else.

## Out of scope

`status --org`, `--rule`, `--stale`, `fleet update`, the GitHub custom property, downloading artifacts, publishing the report from CI (a recipe only), a ruleset sync, and any decision on DEC-0029. A second forge (DEC-0036).

## Context

`design/09-service-and-fleet.md` sections 2 to 4; INI-0009; `crates/codebase-update/src/check.rs` (`CheckReport`, the schema pattern); `crates/codebase/src/check_update.rs` (the latest-version logic to share: move the function that builds the layer statuses so both commands call it, keep `check-update`'s output and exit codes byte-identical); `crates/codebase/src/check.rs` (`evaluate`, `Evaluation`, waivers); `crates/codebase/src/workspace.rs` (`load_model`); `crates/codebase-report/src/lib.rs` (JSON and schema pattern); `crates/codebase-template/src/lock.rs`; `docs/cli.md`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| S1 | the model, JSON, schema and text of `codebase-status` | `cargo nextest run -p codebase-status`: golden JSON and text for fixture reports (a conform repo, a nonconform one with waivers, an expired waiver, an `error` one, one with `--latest` data and one without); the schema validates every golden and the committed `schema/codebase-status-1.json` equals the generated one; the canary test of R1 passes. |
| S2 | the command over fixture repositories | `cargo nextest run -p codebase --test status` (new): over fixtures in `tests/fixtures/status/` (a conform repo, one with an error finding and a waiver, a repo whose contract is invalid, a repo with a `tofu` tool), `codebase status --json` equals its golden in `tests/expect/status/` with a fixed `--today` and a committed fixture commit date; the output validates against the schema; two runs are byte-identical; exit 0 in all four cases; no `codebase.toml` gives exit 2 with a code; outside a git repository exit 4; the working tree and `.codebase/` are unchanged after each run. |
| S3 | `--latest` shares the logic of `check-update` | the same test file: with `path:` layers (no network) one behind and one up to date, `status --json --latest` has `latest` and `behind` for each; an unreachable `git:` source leaves the fields absent and exits 0; the existing `check-update` tests pass unchanged (goldens untouched). |
| S4 | docs and the CI recipe | `docs/status.md` (fields, exit codes, codes, a recipe uploading `codebase status --json` as the artifact `codebase-status.json` from CI on the default branch, noting DEC-0029 is `proposed`), a section in `docs/cli.md`; the existing docs and codes checks (`cargo xtask` checks the CI runs for codes and docs) pass. |

## Stop when

- `check-update`'s logic cannot be shared without changing its output: stop, record the diff needed, set `blocked`.
- A field of `design/09` section 2 cannot be filled from the repository alone (no network, no token): leave it optional and absent, record it in the report of the run; do not invent a source.
- A goal-changing choice (a different schema, a flag that gates by exit code): stop and ask the owner.

## Log

- 2026-12-05: contract written by the thread (lint of `work/prompts/contract.md` run: touches cover the new crate, schema, fixtures, goldens, docs, `Cargo.lock`; commands exist except those this mission creates; every check runs before merge; one crate family; DEC-0029 proposed, not needed).
- 2026-12-05: coder, S1 to S4 done on `claude/project-thread-rtu232`, status `review`. Report: `work/runs/MIS-0062-status/report.md` (not `work/runs/MIS-0062/`: `origin/main` has another MIS-0062, the Action, merged in PR 67; the thread is to renumber this mission). Notebook note NB-0117 (NB-0116 is the other mission's). `check_update.rs` was edited though it is not in `touches`, as the Context asks (a move only).
