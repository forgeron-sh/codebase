+++
id = "MIS-0062"
title = "A GitHub Action `forgeron-sh/codebase` installs the pinned release with its SHA-256, restores the task cache, saves it on the default branch only, and runs a workflow as checks"
initiative = "INI-0006"
status = "done"
depends_on = ["MIS-0045", "MIS-0059", "MIS-0061"]
decided = ["DEC-0066", "DEC-0061", "DEC-0059", "DEC-0065", "DEC-0030"]
touches = ["action.yml", ".github/workflows/ci.yml", "xtask/tests/", "docs/ci.md", "docs/release.md", "docs/cache.md", "design/08-remote-cache-and-ci.md", "work/notebook/", "work/runs/MIS-0062/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

A repository can write `uses: forgeron-sh/codebase@<tag>` (one composite action, `action.yml` at the root of this repository) and get `codebase` on the `PATH`, `CODEBASE_HOME` set, the task cache restored, and, when asked, a task or workflow run with its report published (`--report-md`, `--checks github`). Codebase's own `ci` workflow uses the action.

## Why

The generated `check.yml` of the layer `base` installs the binary with a 40-line shell step and caches nothing: a hosted runner starts with an empty store, so the cache that is on by default (DEC-0066) never hits in CI. `design/08` section 5.1 plans an Action for this. T2: a step that downloads and runs a binary, and a cache that a pull request must not be able to poison.

## Constraints

- `action.yml` is `runs.using: composite`, named `setup-codebase`. Inputs: `version` (a release tag of forgeron-sh/codebase, default `v0.1.0`, the one release that exists; the default is bumped by hand at each release), `sha256` (optional: the expected hash of the asset, checked against the file instead of the one of the release when given), `cache` (`true` default), `run` (empty default: the targets of one `codebase run`, for example `check`), `report` (`true` default, used only with `run`: adds `--report-md "$GITHUB_STEP_SUMMARY" --checks github`), `working-directory` (default `.`), `token` (default `${{ github.token }}`, given to the step that runs only, as `GITHUB_TOKEN`). Outputs: `version`, `cache-hit`, `cache-key`, `home`.
- Install: the same checks as the install step of `layers/base/files/.github/workflows/check.yml.j2` (tag pattern `^[A-Za-z0-9][A-Za-z0-9._+-]*$` checked before any download, https only, asset `codebase-x86_64-unknown-linux-musl` and its `.sha256` of exactly one non-empty line in either `sha256sum` spelling, hash compared before the binary goes on the `PATH`). On a runner that is not Linux x86_64 the action fails with a message that says so. No `${{ inputs.* }}` is written inside a `run:` script: every input reaches a script through `env:`.
- `CODEBASE_HOME` is set to an absolute path under the runner's home directory (not `RUNNER_TEMP`, so that the cache path, which is part of the cache version, is the same on every run), through `$GITHUB_ENV`.
- Cache: `actions/cache/restore` (pinned by commit; `1bd1e32a3bdc45362d1e726936510720a7c30a57` is v4.2.0, already used by `ci.yml`) of `$CODEBASE_HOME/cache` with the coarse key `codebase-${{ runner.os }}-${{ hashFiles('codebase.lock', 'tools/**') }}-${{ github.sha }}` and `restore-keys` `codebase-${{ runner.os }}-${{ hashFiles('codebase.lock', 'tools/**') }}-` then `codebase-${{ runner.os }}-`. It is saved by `actions/cache/save` only when the event is a push to the default branch (`github.event_name == 'push' && github.ref == format('refs/heads/{0}', github.event.repository.default_branch)`), after the `run` step, `always()`, and not when the restore was an exact hit. A pull request, a fork and any other ref only restore, so a pull request cannot write a cache that the default branch or another pull request reads. Only `$CODEBASE_HOME/cache` is cached, never the downloaded tools or the binary.
- When `run` is empty the action cannot save (no post step in a composite action): it says so in its output `cache-key` and `docs/ci.md` shows the `actions/cache/save` step to add after the user's own steps. With `cache: false` nothing is restored or saved and `--no-cache` is not added (the repository and the machine configuration decide that, DEC-0066).
- Every `uses:` of the action and of `ci.yml` is pinned by a 40-hex commit with the tag as a comment, confirmed with `git ls-remote`. No new third-party action beyond `actions/cache`.
- Dogfood: `ci.yml` gets a job `action` (permissions `contents: read`, `checks: write`, bounded by `timeout-minutes`, skipped when `scope` says `reduced`) that checks the repository out, then uses `./` with the default version to run `check` on a copy of `tests/fixtures/run/checks-report/` made a repository of its own in a temporary directory (as the job `checks-report` does), and fails when the report or the install is wrong. It does not use the binary built from the commit (that is `checks-report`).
- Tests: `xtask/tests/action.rs`, in the same no-YAML-dependency style as `xtask/tests/release_workflow.rs`, hold the committed `action.yml` to the rules above, each shown failing on an edited copy: composite, every `uses` pinned, no `inputs.` or `github.event` inside a `run:`, the tag pattern, the cache save condition (default branch push only, never on `pull_request`), the key and restore-keys, the token only on the running step. The install script is run for real against a fake release served from a scratch directory (good asset installed on the `PATH`; tampered asset, two-line checksum file, bad tag and bad `sha256` input refused with nothing on the `PATH`), reusing the technique of `crates/codebase/tests/ci_install.rs` (`run_step`).
- Rules of `AGENTS.md`; tests first. Docs in English; no em dashes.

## Out of scope

macOS, Windows and arm64 binaries; signature or attestation of the release; a moving tag (`v0`); publishing to the Marketplace; changing the generated `check.yml` of the layer `base` to use the action (a later mission: it needs the tag of a release that holds `action.yml`); upload of SARIF.

## Context

`layers/base/files/.github/workflows/check.yml.j2` (the install step), `docs/release.md`, `docs/cache.md`, `docs/ci.md`, `.github/workflows/release.yml` and `ci.yml` (job `checks-report`), `design/08` section 5.1, `crates/codebase/tests/ci_install.rs`, `xtask/tests/release_workflow.rs`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| A1 | install, `CODEBASE_HOME`, inputs and outputs | `cargo nextest run -p xtask --test action`: the install cases above, run on the extracted script |
| A2 | cache restore, save on the default branch only, `run` and `report` | `action` test: key, restore-keys, save condition, token scoping, each failing on an edited copy |
| A3 | dogfood job in `ci.yml` | `action` test holds the job's shape (permissions, `scope`, `uses: ./`, pins); the job itself runs in the gate on the pull request |
| A4 | documented | `docs/ci.md` section "The Action" (usage, inputs, outputs, the cache rule, the manual save, the tag), `docs/release.md` and `docs/cache.md` pointers, `design/08` 5.1 aligned; notebook notes; `codebase check` at the root exits 0 |

## Stop when

- The commit of an action cannot be confirmed against its tag with `git ls-remote`: record it and ask.
- A step the action needs cannot be written in a composite action (for example the save): record why in the report and take the documented fallback of the Constraints, do not widen the contract.

## Log

- 2026-12-05, thread: contract written (lint passed) at the request of the owner, who asked for "une action GitHub setup-codebase". The action lives in this repository (`uses: forgeron-sh/codebase@<tag>`), no new repository. Post-merge step for the owner: the action exists at a tag only once a tag is pushed from a commit that holds `action.yml` (the cloud cannot push tags): `git tag v0.2.0 <merge sha> && git push origin v0.2.0` (the release workflow then builds the binary, and the default `version` can be bumped).
- 2026-12-05, coder: A1 to A4 done, status `review`. `cargo test -p xtask --test action` (23 tests) passes; the job `action` and the cache save run in the gate only. Commit pins confirmed with `git ls-remote`: `actions/cache` v4.2.0 `1bd1e32a3bdc45362d1e726936510720a7c30a57`, `actions/checkout` v4.2.2 `11bd71901bbe5b1630ceea73d27597364c9af683`. Report: `work/runs/MIS-0062/report.md`.
- 2026-12-05, reviewer (Sonnet): `valid`, no blocking finding, `ci` run 47529144183 green (2046 tests); notebook NB-0115 N6 to N8. `done`, merged with PR 67. Post-merge, owner: push a tag from the merge commit so that `uses: forgeron-sh/codebase@<tag>` resolves.
