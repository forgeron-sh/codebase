+++
id = "MIS-0003"
title = "Level-1 rules, waivers, severities and exit codes"
initiative = "INI-0001"
status = "done"
depends_on = ["MIS-0002"]
decided = ["DEC-0007", "DEC-0009", "DEC-0017", "DEC-0039"]
touches = ["crates/codebase-rules/", "crates/codebase-report/", "crates/codebase/", "tests/fixtures/rules/", "tests/expect/", "Cargo.toml", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase check` evaluates every level-1 primitive of `design/03` §3.2 over the workspace model, with severities, expiring waivers and the exit codes of `design/03` §6, and prints findings in the error standard. Every rule has a self-test.

## Why

The certify loop is the product's core and the first thing the owners use. Rules are pure functions of the model, so they can be tested without a repository on disk.

## Constraints

- A rule is a pure function of the model (and of file contents read through `FileSource`): no network, no environment, no clock except an injected `now`.
- Primitives: `requires`, `forbids`, `require_mention`, `file_contains`, `file_matches`, `json_path`, `toml_path`, `deps.rule` (allow, deny, allow_only), `versions.exact`, `licence` per path, `toolchain.pinned`, `commit-msg` (Conventional Commits, built in), `codeowners.covers`. Behaviour as in `design/03` §3.2.
- Severities `error`, `warning`, `info`; exit codes 0 conform, 1 non-conform, 2 contract invalid, 3 internal error, 4 environment problem (`design/03` §6). `--strict` makes warnings fail.
- A rule marked `locked` cannot be waived or downgraded by a repository (DEC-0016). Waivers follow DEC-0017; an expired or unused waiver is reported.
- A new rule can carry `becomes_error = <date>`: warning before the date, error after (update fatigue, `design/04` §6).
- Findings carry rule id, severity, project, path, line, a `fix` text written for an agent as much as a human (a command or a precise edit, never "consider"), and a docs anchor. `--format text|json` here; SARIF and GitHub annotations come with MIS-0004.
- `codebase check --staged` evaluates only the staged files and must stay under one second on a mid-size repo.
- `codebase rules test` runs each rule against its `pass` and `fail` fixtures (`design/03` §9). A rule without both fixtures fails the self-test.

## Out of scope

Level 2 (MIS-0005), delegate rules (MIS-0004), autofix beyond "create the file from the layer" (MIS-0006).

## Context

`design/03` §3, §6, §7, §9, §10; `design/02` §3.10; `design/10` §4, §5. The worked examples of `design/02` §4 and §5 (derived from two real repositories) are a source of realistic rules.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | every primitive has pass and fail fixtures and the self-test is green | `cargo nextest run -p codebase-rules` and `cargo run -p codebase -- rules test tests/fixtures/rules/` exit 0, and a test proves the self-test fails when a rule's fail fixture is removed |
| J2 | findings are exact on a mid-size generated repository | `cargo nextest run -p codebase --test rules_exact`: a fixture repository with one violation per primitive; findings equal `tests/expect/rules/*.json` with no more and no fewer (the shop of MIS-0008 later reuses the same rules) |
| J3 | severities, waivers and exit codes behave as specified | `cargo nextest run -p codebase --test check_cli`: exit 0, 1, 2, 3, 4 each reproduced; expired waiver reported; locked rule cannot be waived; `--strict` and `becomes_error` covered |

## Stop when

A rule needs I/O beyond the model. A fixture needs a code-level import graph (then it is a delegate rule, MIS-0004).

## Log

- 2026-11-23: milestones, all run locally on Linux. J1: `cargo nextest run -p codebase-rules` and `cargo run -p codebase -- rules test tests/fixtures/rules/` (16 rules, 0 failed) exit 0; `cargo nextest run -p codebase --test rules_selftest` proves the self-test fails when a `fail` fixture, a `pass` fixture or a finding is removed or changed. J2: `cargo nextest run -p codebase --test rules_exact`. J3: `cargo nextest run -p codebase --test check_cli`. The CI commands (`cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`, the differential step, `cargo deny check` with cargo-deny 0.21.0, `cargo xtask lint-selftest`) pass. UNVERIFIED: macOS and Windows (CI has not run on this branch); temporary git repositories set `user.name`, `user.email`, `commit.gpgsign`, `init.defaultBranch`, `core.autocrlf` and `GIT_CONFIG_NOSYSTEM`, no symlink is used, output has no CR and paths use `/`.
- Process note: the implementation of J1 already contained the `check` command, the waivers and the exit codes, so the J2 and J3 checks were written after the code they exercise and were green on their first run; J2 was red only on the findings JSON Schema (`codebase_report::json_schema`, `schema/codebase-findings-1.json`), which was then added. The expected findings of `tests/expect/rules/*.json` were produced by the command and then reviewed line by line against the fixture. One J1 fixture of mine was wrong and was corrected after its commit, before any implementation depended on it: `forbids-env-files/pass/apps/web/.env.example.txt` matched the rule's own `.env.*` pattern and was renamed `example.env`.
- New dependency: `regex` 1.13.2 (exact, `default-features = false`, features `std`, `unicode`, `perf`), already in the lockfile through `jsonschema`; `globset` was not needed (`codebase_model::glob_matches` does the globs). `codebase-rules` also uses `serde_json` and `toml`, `codebase-report` uses `serde`, `serde_json` and `schemars`, all already pinned. `deny.toml` needed no change.
- Deviations from `touches`, all additive: `crates/codebase-contract/` (the L1 primitives need keys in `[[rule]]`, which `deny_unknown_fields` refused; `schema/codebase-1.json` regenerated), `crates/codebase-model/` (the `Finding` type, shared by rules and report because `deny.toml` lets neither depend on the other; `Locator` and `Step` made public), `crates/codebase-vcs/` (`GitSource::staged_files`), `schema/codebase-findings-1.json`, `crates/codebase-report/examples/`.
- Contract additions (schema 1 stays 1, all keys optional): on `[[rule]]`: `requires`, `forbids` (lists of globs), `file_contains = {file, text}`, `file_matches = {file, pattern}`, `json_path` and `toml_path = {file, path, equals | matches | exists}`, `codeowners = {covers, file?}`, `commit_msg = {types?, scopes?, subject_max?}` and `becomes_error`; on `[[deps.rule]]`: `allow` (exceptions to a `deny`, refused without one), `severity`, `becomes_error`. A rule has exactly one of the primitives, `expr` or `delegate` (CBK-0114 names them all). `becomes_error` is validated as a date (CBK-0113).
- Interpretations, for the owner to confirm or change: (1) `file` and glob arguments are relative to the project, `/x` is relative to the repository root; the exception is `require_mention.file`, which is relative to the root as in the design example. A `forbids` pattern with no `/` matches at any depth (`.env` forbids `apps/web/src/.env`). (2) `file_contains` is a literal substring; `file_matches` and `matches` are regexes anchored at both ends (`\A(?:...)\z`). (3) A mention is a whole path: `packages/a` is not mentioned by `packages/ab` or `xpackages/a`. (4) The sections of the contract are built-in rules with fixed ids: `required-files` (kinds' `requires`), `versions-exact` (`ecosystems.<n>.exact_versions`), `licence`, `toolchain-pinned`, `commit-msg` (default Conventional Commits when the contract has no `commit_msg` rule), `unclassified` (the notices of the model, with their own severity). They take the severity of `[policy] severity_default` and cannot be waived by anything but a `[[waiver]]` of their id. (5) `versions.exact`: npm requires `1.2.3` (not `workspace:`, `catalog:`, `file:`, `link:`, git and URL specs, `npm:alias@1.2.3`, which pass), `peerDependencies` are not checked; Cargo requires `=1.2.3` (path, git and `workspace = true` pass); `apps-only` means kind or tag `app`. (6) `licence`: the licence of a project is `[project."x"].licence`, else the `[[licences.override]]` matching its id, else its kind's, else the default; the manifest SPDX string must be equal; `licences.file` must exist at the root when a default is set; an override's `requires` must exist in each matching project. (7) `toolchain.pinned`: a pin must be one to three numeric parts (a channel such as `stable` is refused); `from` is read for `rust-toolchain.toml`, `go.mod`, `Cargo.lock:<package>` and one-line version files; a pin in the contract is compared with `rust-toolchain.toml`, `.nvmrc`, `.node-version`, `.python-version`, `go.mod` and the `packageManager` of the root `package.json`. (8) `codeowners.covers` follows gitignore-style matching (anchored when the pattern has a slash in the beginning or middle, last matching line wins, a line with no owner leaves the path unowned); a project is covered when a pattern matches it or a directory above it. (9) `commit-msg` passes the messages git writes itself (`Merge `, `Revert "`, `fixup! `, `squash! `), ignores `#` lines, allows scopes that are a project path or its last segment when `scopes = "projects"`, and limits the first line to 100 characters by default; it runs through `codebase commit-msg FILE` (the hook of design/02 section 3.11) and not in `codebase check`. (10) An expired waiver is a finding (`waiver-expired`, CBK-0330, error, names the owner), not a contract error: `check` parses again without the date when CBK-0111 is the only problem; a waiver is valid on its last day. An unused waiver is `waiver-unused` (CBK-0331, info), reported only on a full run, not with `--staged`. A waiver of a locked rule is `waiver-locked` (CBK-0332, error) and has no effect. Merging layers (`merge`, CBK-0120/0121) is untouched; `extends` is not resolved yet and is reported as an info (CBK-0341). Rules of level 2 and delegate rules are reported as an info (CBK-0340) so that "conform" never hides a rule that did not run. (11) `becomes_error = D`: a warning before D, an error from D on, whatever `severity` says. (12) `--staged`: the model is the index; the projects evaluated are those that contain a staged file (a deleted file counts); findings without a project are kept when they point at a staged file. `--today YYYY-MM-DD` (hidden) injects the date; without it the system clock is read in the binary only. (13) Exit codes of `check`: 0, 1 (an error, or a warning with `--strict`), 2 (contract invalid, a selector or a pattern that does not compile, no contract), 3 (a file listed by git cannot be read), 4 (no git, not a repository, no clock); a manifest that cannot be parsed is 1 as in `codebase workspace`. (14) Unclassified notices keep the severity of the model (info, or warning with `classify = "all"`), although the schema comment says `classify = "all"` is an error. (15) Self-test layout: `rule.toml` is a contract fragment merged under the optional `codebase.toml` of each fixture; the directory is named after the rule id; `expect.toml` lists `[[finding]]` with optional `project`, `path`, `line`, compared exactly; `--fix` equals `pass` is not checked (no autofix yet); a `COMMIT_EDITMSG` in a fixture is the message for `commit-msg`; the self-test runs at the fixed date 2026-11-23. Codes: CBK-0300 to 0302 for mistakes in rules, CBK-0310 to 0323 for the findings of the primitives, CBK-0330 to 0332 for waivers, CBK-0340 and 0341 for what is not evaluated. The docs link of a finding is `https://docs.codebase.invalid/r/<rule>`, a placeholder like the error links.
- `codebase check` without `--contract` is the new command; `--contract` keeps its behaviour. New commands: `codebase rules test [DIR]`, `codebase commit-msg FILE`. SARIF and GitHub annotations are left to MIS-0004.
