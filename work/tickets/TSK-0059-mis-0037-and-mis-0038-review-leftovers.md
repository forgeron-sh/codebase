+++
id = "TSK-0059"
title = "MIS-0037 and MIS-0038 review leftovers: a skipped matrix job name, the cache across pull requests, a kept tag"
status = "triage"
priority = ""
source = "NB-0059 (archive/notebook/NB-0059-mis-0037-and-mis-0038-review-leftovers.md)"
closed_by = ""
+++

From the reviews of MIS-0037 and MIS-0038 (`work/runs/MIS-0037/review.md`, `work/runs/MIS-0038/review.md`).

MIS-0037:
- A matrix job skipped by its `if` is probably shown as `check (${{ matrix.os }})`, one literal name. If `check (...)` is ever made a required check, a reduced run stays pending. The usual remedy is one summary job that collects the `check` results and is the one made required. Not an issue while no check is required (branch protection is unavailable on this plan).
- The runners use the Blacksmith cache: confirm that a pull request's cache cannot be read by `main` as a poisoned entry (GitHub's own rule is that a pull request cannot write a cache `main` reads).
- A Windows-invalid file name under `work/` goes unseen in a reduced run.
- On a push, a B taken from a pull request run was tested merged with its base: it matters only after a revert.
- The "off PATH" proof for `cargo-deny` also needs it absent from `$CARGO_HOME/bin`.
- `codebase-fetch` `deep_paths_stay_within_the_bound_of_the_path_table` took 70 to 87 s against its 60 s bound when the whole suite runs on 4 CPUs (54 s alone). A timing bound that flakes under load.
- macOS and Windows are switched off in `ci.yml` and `tools-real.yml` by the owner's call (cost), 2026-12-03. Re-enable by uncommenting two lines in each matrix; the text of MIS-0037 still says three systems.

MIS-0038:
- The rustdoc of `latest_release_cached` and `docs/cli.md` ("Offline, a kept answer is used") do not mention that a kept tag with build metadata outside semver is now refused; no `tool outdated` test covers it.
- `github-releases` accepts `+build-1` while `json-index` and `git-tags` do not (the `-` in build metadata, see NB-0057).
- `is_plain_version` lets tags like `0.0.1.+-` and `1.2+x` through; this predates the mission.
- A "fails before" run needs its own target directory per worktree: one that shared the main checkout's target directory passed a test that should fail, because cargo reused the HEAD binary.
