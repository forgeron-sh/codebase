+++
id = "MIS-0009"
title = "The three inputs of an update: old render, new render, working tree, and the plan"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0006"]
decided = ["DEC-0014", "DEC-0015", "DEC-0039", "DEC-0046"]
touches = ["crates/codebase-update/", "crates/codebase-template/", "crates/codebase-vcs/", "tests/fixtures/update/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/src/selftest.rs"]
risk = "T1"
needs_owner = []
+++

## Objective

A new crate `codebase-update` computes, without writing anything, what an update starts from: `O`, the files the locked layers render with the recorded answers, each checked against the hash recorded in `.codebase/answers.toml`; `N`, the files the target layers render with the new answers; `W`, the files of the working tree; and the **plan**: for every path, its ownership, which of `o`, `w`, `n` exist, and the action of `design/04` §5.2 for the cases that need no merge. `codebase-vcs` lists the tags of a layer source so that the target of an update can be "the latest version".

## Why

Every later mission of INI-0002 needs these inputs, and the part of the update that can go silently wrong is here: a base that is not the one the repository was made from gives a wrong merge with no visible error. Recording file hashes (MIS-0006) was done so that this mission can refuse such a base.

## Constraints

- `codebase-update` is a library with no I/O of its own: it takes resolved `Layer` values, the parsed `Lock` and `AnswersFile` of `codebase-template`, the new answers, and a reader of the working tree (a trait or a closure over relative paths). Fetching layers, reading the disk and git stay in `codebase-vcs` and in the binary. Its place in the crate graph is the one of `design/11` §2 (`template ◄── update`); `deny.toml` gets a `[[bans.deny]]` entry so that only `codebase` uses `codebase-update`, with a failing fixture in `cargo xtask lint-selftest`.
- `O` includes the kind templates of every `[project."<path>"]` record of the answers file (`render_kind` with the recorded answers), so that files of projects made by `add` are part of the update.
- Verification (`design/04` §5.4): a file of `O` whose SHA-256 differs from the hash recorded for it is a **base that cannot be reproduced**: the plan marks that path `two-way` and carries a `CBK-0412` diagnostic (DEC-0039: code, what, why, fix) whose text names the path and both hashes (`recorded sha256:…, rendered sha256:…`). Other paths are not affected. A `path:` layer whose tree hash differs from the lock cannot render its old version at all (DEC-0050 is `proposed`; this mission implements its option a): every path that layer contributes to is `two-way`, with one `CBK-0412` per path.
- `L_new`: a request names a target per layer (`<layer>@<ref>`); a layer without a request goes to its latest version. The latest version of a `git:` or `gh:` source is the highest tag that parses as `X.Y.Z` or `vX.Y.Z`; tags with a pre-release or build part are ignored; no such tag is an error naming the source. A `path:` source's target is the directory as it is. A target whose tree differs from what an existing lock entry recorded for the same tag is refused with `CBK-0406` unless the caller accepts a moved tag (MIS-0006 behaviour, reused).
- Version comparison uses the semver code that exists (`crates/codebase-ecosystems/src/semver.rs`) if it fits; otherwise a small parser of `X.Y.Z` in `codebase-update`. No new semver crate (a new dependency would need a spike).
- `A_new` = the recorded answers, plus, for each question of `L_new` that has no recorded answer, the answer the caller gives or else its default; an answer the caller gives for a question that is already answered is an error (answers change through `codebase.toml`, not through update). Recorded answers of questions that no layer of `L_new` asks are dropped from `A_new` and listed in the plan.
- `W` is read through the reader for the union of the paths of `O`, `N` and the managed paths of the lock. Line endings are not changed here.
- The plan is a value sorted by path, the same for the same inputs (no hash map iteration, no clock). Per path: `ownership` (from `N`, else from the lock), `o`, `w`, `n` present or not, and one action: `unchanged` (w = o = n), `create`, `update` (w = o, n differs: take n), `keep` (n = o, w differs: keep w), `same` (w = n), `delete` (n absent, w = o), `merge` (all three differ), `conflict-add` (o absent, w and n differ), `conflict-delete` (n absent, w differs from o), `conflict-modify-deleted` (w absent, n differs from o), `two-way` (base not reproduced), and for `seeded` files only `create` (o and w absent) or `keep`. `regions` and `patch` files whose three versions differ are `merge`: MIS-0011 merges inside them.
- `codebase-vcs` gets `list_tags(url)` over `git ls-remote --tags` (DEC-0046), returning tag names and commits, peeled tags preferred. No network in the tests: they use repositories they create.
- Library code follows `design/11` §6: no `unwrap`, `expect`, `panic` or indexing.

## Spikes

None. Rendering, the lock and the answers exist (MIS-0006); git access is settled (DEC-0046).

## Out of scope

Merging text (MIS-0010), applying the plan per ownership (MIS-0011), the command line and writing files (MIS-0012), migrations (MIS-0013), `check-update` (MIS-0014). Asking questions interactively (MIS-0012). Option b of DEC-0050.

## Context

`design/04` §5.1, §5.2, §5.4, §6, §7; `design/11` §2, §6; the Log of MIS-0006 (the lock and answers formats, `path:` tree hashes); `crates/codebase-template/src/lock.rs`, `render.rs`, `source.rs`; `crates/codebase-vcs/src/fetch.rs`.

## Milestones and acceptance checks

The fixtures are three versions of a small policy under `tests/fixtures/update/policy/{v1.0.0,v1.1.0,v2.0.0}/` (layers `base` and `kit`, each version a full tree): between them, a `managed` file changes, a `regions` file changes inside one region, a `seeded` file changes, a `patch` key changes, a file is added, a file is removed, a question with a default is added (v1.1.0) and a question is removed (v2.0.0), and a kind template gains a file. In v1.1.0 both layers are version 1.1.0; in v2.0.0 `base` is 1.2.0 and `kit` is 2.0.0 (one tag carries several layer versions, `design/04` §6). The tests build a git repository from these trees with one commit and tag per version.

| Id | Result | Check |
| --- | --- | --- |
| J1 | the crate exists and only the binary uses it | `cargo deny check bans` exits 0; `cargo xtask lint-selftest` exits 0 and includes a fixture in which a crate other than `codebase` depends on `codebase-update` and is refused |
| J2 | the inputs are computed and the base is verified | `cargo nextest run -p codebase-update --test inputs`: a repository rendered from v1.0.0 (with one project added by a kind template) gives an `O` whose every file matches its recorded hash, zero `CBK-0412`; editing one hash in the answers file marks exactly that path `two-way` with one `CBK-0412` naming both hashes; a `path:` layer whose tree changed marks every path it contributes to `two-way`; `A_new` for v1.1.0 holds the new question's default, or the caller's answer when given; answering an already answered question is an error; v2.0.0 drops the removed question and lists it |
| J3 | the plan is right and deterministic | `cargo nextest run -p codebase-update --test plan`: one test per action listed in the constraints (each built from small `o`, `w`, `n` texts), the two `seeded` cases, and an insta snapshot of the whole plan from v1.0.0 to v2.0.0 with one local edit, identical when computed twice |
| J4 | the latest version is found | `cargo nextest run -p codebase-vcs --test tags`: a repository with tags `v1.0.0`, `1.1.0`, `v2.0.0`, `v2.1.0-rc.1` and `latest` lists all five with their commits; `cargo nextest run -p codebase-update --test target`: the latest is `v2.0.0`, a request `base@v1.1.0` is honoured, no semver tag is an error naming the source, a retagged `v1.0.0` with another tree is `CBK-0406` |

## Stop when

The old render of a fixture cannot be made to match its recorded hashes with the renderer of MIS-0006 (rendering is not deterministic after all): record the differing bytes and stop, MIS-0006's guarantee is broken. A design question about the plan comes up that `design/04` §5 does not answer: write it in the Log and ask.

## Log
- 2026-11-23: BLOCKED by a wrong frozen check of my own, owner decision needed. The checks and fixtures were committed first (4fbe8f0), the implementation after (2956a4b). `cargo test -p codebase-update -p codebase-vcs` (Linux, rustc 1.93.0; cargo-nextest, cargo-deny and gitleaks are not installed in this container): 11 of 13 pass in `tests/inputs.rs`, all 19 of `tests/plan.rs` (including the insta snapshot), all 8 of `tests/target.rs`, all 3 of `crates/codebase-vcs/tests/tags.rs`. The two failures are `the_old_render_matches_every_recorded_hash` and `a_hand_edited_hash_marks_exactly_that_path_two_way`: I wrote by hand that `POLICY.md` of v1.0.0 renders `Strict mode: true`, but MiniJinja prints a boolean as `True` (Python style), so the text, and the hand-computed `POLICY_V1_HASH` (`sha256:57fafdc1...`) built from it, are wrong. The renderer and the code under test are right and the fixture is untouched. The fix is two lines of `crates/codebase-update/tests/inputs.rs` (line 47: `True`; line 17: the hash of `# Policy of demo\n\nStrict mode: True\n\nReview every change.\n`, which is `printf` of that text through `sha256sum`). I did not make it because a frozen check may not be edited during a mission; please confirm the fix, or change the fixture to print `{{ strict | lower }}`.
- Done and passing, for the review: `codebase-update` (`render_old` with the CBK-0412 verification, `render_new`, `new_answers`, `latest_tag`, `parse_request`, `target_reference`, `check_target`, `classify`, `plan`), `codebase_vcs::list_tags`, `codes::BASE_NOT_REPRODUCED`, the `deny.toml` bans (`codebase-update` only for `codebase`; `codebase-template` and `codebase-model` also for `codebase-update`) and four ban fixtures in `xtask lint-selftest`. Not run yet: `cargo deny check`, `cargo xtask lint-selftest`, clippy, the full battery, because the mission stops here. Interpretations to confirm: a `seeded` file is never `two-way` (it keeps its seeded rule, the CBK-0412 is still reported); a file recorded but no longer rendered is `two-way`; the project name is the last component of its path; a request for a tag that is not in the list is an error; `codebase-update` cannot use `codebase-vcs` or `codebase-ecosystems` (`deny.toml`), so tags come in as names and the version parser is its own.
- 2026-11-23, review by the parent session, with the owner's agreement: the wrong expectation of the frozen check is corrected, two lines of `crates/codebase-update/tests/inputs.rs`: the text `Strict mode: True` (MiniJinja prints a boolean Python style) and `POLICY_V1_HASH` is the sha256 of that text. No assertion is weakened, only the expected value changes. The owner also gave the parent standing authority to fix a plainly wrong hand-written expectation of this kind, and to continue, with a Log entry. The mission goes back to `ready` for the remaining milestones and the full battery.
- 2026-11-23, finished after the owner approved the fix of the frozen check (9cd5bdb, `True` and its hash). Local battery on Linux (rustc 1.93.0, cargo-nextest 0.9.152, cargo-deny 0.21.0): `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `env -u CODEBASE_REQUIRE_DELEGATE_TOOLS cargo nextest run --workspace` (416 passed, 6 skipped: the dependency-cruiser and gitleaks tests, tools not installed here), `cargo deny check`, `cargo xtask lint-selftest` (four new ban fixtures), `cargo xtask shop --check` (also inside nextest), `check --strict` (0 errors, 0 warnings), `rules test tests/fixtures/rules/` (22 rules, 0 failed) all pass. J1 to J4 pass. The owner accepted the interpretations listed above (seeded never two-way, a recorded but unrendered file is two-way, the project name is the last path component, a request for an unknown tag is an error, own X.Y.Z parser). Deviations from `touches`, additive: `crates/codebase-vcs/src/fetch.rs` (`run_bytes`), `work/missions/`. No new dependency. UNVERIFIED: macOS and Windows (the tag test uses `git ls-remote` on a local path with `/` separators), dependency-cruiser and gitleaks tests.

