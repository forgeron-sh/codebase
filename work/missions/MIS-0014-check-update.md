+++
id = "MIS-0014"
title = "`codebase check-update`: is an update available, without changing anything"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0009"]
decided = ["DEC-0014", "DEC-0015", "DEC-0039", "DEC-0046"]
touches = ["crates/codebase/", "crates/codebase-update/", "schema/", "tests/expect/check-update/"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase check-update [--json]` reads `codebase.lock`, finds the latest version of every layer as MIS-0009 defines it, prints what is behind, and exits with a code a CI policy can act on: 0 up to date, 10 a minor or patch update is available, 11 a breaking update is available, 2 the lock is missing or invalid (`design/04` §5.5), and 4 when `git` is missing or a source cannot be reached. It writes nothing.

## Why

CI can then say "an update has been waiting for 30 days" without running one, the way `cruft check` and `copier check-update` are used (`design/04` §5.5). INI-0009's bot uses the same test to select the repositories that are behind (DEC-0045).

## Constraints

- Versions are the `version` of each layer's `layer.toml` (semver per layer, `design/04` §6), not the tag: one tag of a policy repository can carry `base` 1.1.0 and `ts` 2.0.0. For a `git:` or `gh:` layer: the latest tag is the highest semver tag without pre-release (MIS-0009); `current` is the `version` the lock recorded; `latest` is the `version` of the layer's `layer.toml` at the latest tag, read from a fetch into a temporary directory; the layer is behind when its tree at the latest tag differs from the locked tree. A locked reference that is not a semver tag (a branch) is compared with the branch's current commit. For a `path:` layer: behind when the tree hash of the directory differs from the lock; `latest` is the `version` of the directory's `layer.toml`.
- Breaking: the major part of `latest` is greater than the major part of `current`, or, when the major part of both is 0, the minor part is greater (semver's rule for 0.x).
- Text output, one line per layer that is behind, in the order of the lock: `base 1.0.0 → 1.1.0 available (minor).`, `kit 1.0.0 → 2.0.0 available (breaking).`; `Up to date.` when none is.
- `--json`: one object, keys in this order, `{"schema":"codebase-check-update/1","behind":<bool>,"layers":[{"name":…,"source":…,"current":…,"latest":…,"behind":<bool>,"breaking":<bool>}]}`, every layer of the lock listed, a newline at the end. Its JSON Schema is committed as `schema/codebase-check-update-1.json` and a test fails when it is out of date, as `schema/codebase-workspace-1.json` is kept in step.
- Exit codes: 11 when at least one layer has a breaking update, else 10 when at least one is behind, else 0; 2 with a `CBK-0411` diagnostic when the lock is missing or invalid; 4 when `git` is missing or a source cannot be reached, naming the source.
- It changes nothing: no file written in the repository, no `.codebase/` entry; layers are fetched into a temporary directory that is removed.
- Works without a working tree change requirement (a dirty tree is fine). Linux, macOS and Windows (DEC-0035).

## Spikes

None (tag listing is in MIS-0009).

## Out of scope

The "older than 30 days" policy itself (it needs dates of tags; a later addition). Fleet use (INI-0009). Notifications.

## Context

`design/04` §5.5, §6 (semver of layers); `design/10` §2, §13 (the transcript); DEC-0039; MIS-0009 (tags and latest version).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the exit codes, the text and the JSON are right, and nothing changes | `cargo nextest run -p codebase --test check_update`: with the fixture policy of MIS-0009 and a repository made at v1.0.0: tags up to v1.1.0 only (in which both layers are 1.1.0) give exit 10 and the text and JSON of `tests/expect/check-update/minor.txt` and `minor.json`; adding the tag v2.0.0 (in which `kit` is 2.0.0) gives exit 11 (`breaking.txt`, `breaking.json`); a tag `v2.1.0-rc.1` changes nothing; the repository at its latest gives exit 0 and `Up to date.`; a `path:` layer whose directory changed gives exit 10; a missing lock gives exit 2 with `CBK-0411`; an unreachable source gives exit 4 naming it; for every case the hash of every file and `git status --porcelain` are unchanged; the JSON validates against `schema/codebase-check-update-1.json`, and the committed schema equals the generated one |

## Stop when

The latest version cannot be told from tags for a source form the lock allows (for example a `gh:` reference to a commit): record it and ask.

## Log
- 2026-11-26: built by the coder session on `claude/mis-0014-check-update` (b0a6e80 running, d07e9dc tests, cd9e545 code). J1 passes on Linux: `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo nextest run --workspace --locked` (535 passed, 7 skipped), `cargo deny check bans` ok. Not run: macOS and Windows. The Stop-when case of a layer locked at a commit (40 or 64 hex digits, not a tag) is refused with CBK-0407 and exit 1, not guessed: please confirm that, or say what the latest version of such a layer is. `work/runs/MIS-0014/report.md` could not be written by the coder session (the tool refused file reports); its content is in the coder's final message.
- 2026-11-26, reviewer (`work/runs/MIS-0014/review.md`, light lane): valid, no blocking finding; 535 passed with `cargo deny` installed.
- 2026-11-26, owner, by the orchestrator, taking the most conservative option: a layer locked on a commit that is not a tag stays refused with `CBK-0407` and exit 1 for the whole command; a softer rule (`latest` equal to the current version, `behind` from the tree) is a later decision. A lock whose source string is invalid keeps `CBK-0407`, not `CBK-0411`.
- 2026-11-26, merged into `main` (PR 19), before MIS-0015 and MIS-0013.
