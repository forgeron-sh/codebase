# MIS-0036 review (reviewer, light lane)

Branch `claude/mis-0036-notebook-leftovers` at fee2a38, against `main` at add28ab (the merge base). Prompt `work/prompts/reviewer-light.md`.

## Verdict: valid

No blocking finding. Every milestone line has a check that can fail, the two riskiest invariants (L1 output unchanged for valid contracts, L2 replay equal to the real merge) held under attack, and both L3 mutations were reproduced.

## Command results

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1173 run, 1173 passed, 9 skipped (includes `xtask::j2 lint_selftest_passes` and `xtask::shop a_fresh_generation_equals_the_committed_examples`) |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| CI, run 46635808296 (`ci`, head fee2a38) | success on ubuntu-2404 (job 142601865063), windows-2025 (142601865434), macos-15 (142601865780) |
| CI, run 46635808333 (`tools-real`, head fee2a38) | success: node and bun on ubuntu, windows and macos (jobs 142601864032 to 142601864518) |

## Milestones and their checks

| Id | Covering check | Can it fail? |
| --- | --- | --- |
| J1 | `crates/codebase/tests/tool_workflow.rs`: `the_tool_commands_refuse_a_workflow_problem_of_the_merged_contract` (`tool add`, `tool outdated`, `setup --frozen --offline`, `exec`, `doctor` on `workflow-layered`: exit 2, CBK-0539 with `rules/flow/rule.toml:8 (layer path:layer)`, empty stdout, `setup`'s stderr equal to `check`'s); `the_tool_commands_accept_a_valid_merged_contract_with_a_workflow`; existing tool, setup, exec, doctor, check, plan, run tests unchanged (no existing test file lost a line); `docs/cli.md` paragraph after the exit-code table | yes: reproduced by the differential below (main gives exit 0 or 1 on these five commands). `tool check` does not exist (`main.rs` has `tool add` and `tool outdated`); the contract named it, the coder used the five real commands. |
| J2 | `crates/codebase-plan/tests/workflow.rs`: `a_step_repeated_in_a_layer_and_in_a_later_layer_points_at_the_entry_it_comes_from` (real `merge`, `["all","all"]` then `["x","all"]`: `rules/one/rule.toml:5` and `:6`; `["!all","all"]`: `rules/two/rule.toml:6`); the rule in the doc comment of `Sources::steps` | yes: copied onto `main` in a scratch tree, it fails (8 passed, 1 failed). |
| J3 | `latest::tests::build_metadata_outside_semver_is_not_a_candidate` (L4); `the_tag_of_github_releases_has_one_version` and the invalid fixture `tests/fixtures/tools/invalid/release-tag-two-versions.toml` with `tests/expect/tools/release-tag-two-versions.txt` (L5); `docs/tools.md` (Versions, Licence), `registry/tools/README.md` (Bun), `docs/exec.md` (LOCALAPPDATA) (L6) | yes for L4 and L5 (tests committed in 256e383, code in dc97f57). L6 is docs only, as the contract says. Only the two invalid fixtures have a `tag` with two `{version}` (searched `registry/`, `tests/fixtures/`, `examples/`). |
| J4 | L3: the escaped-key case of `an_index_entry_keeps_only_the_string_under_its_key` and `the_index_reader_needs_serde_json_without_arbitrary_precision`; the commands above; CI | yes: both mutations reproduced below. No change to `Cargo.toml`, `Cargo.lock` or `examples/`. |

## What I tried to break

1. **L1, byte-identical output for valid contracts.** Built `codebase` from `main` (add28ab) and from the branch, each in its own tree. For every fixture with a `codebase.toml` under `tests/fixtures/` (migrations excluded) and `examples/` (19 repositories), in a fresh copy inside a scratch directory, `codebase lock` then each of `check`, `check --contract`, `plan`, `plan check`, `run zz-none`, `doctor`, `tool outdated`, `tool add acme@1.0.0`, `setup --frozen --offline`, `exec -- true`, with `HOME`, `CODEBASE_HOME` in the scratch directory and `CODEBASE_OFFLINE=1`; compared stdout, stderr, exit code and the resulting file tree. 185 of 190 identical. The 5 differences are all `tests/fixtures/plan/workflow-layered` (the fixture with a merged workflow problem) through `tool outdated`, `tool add`, `setup`, `exec` and `doctor`: main exit 0 (or 1 with CBK-0505 for `tool add`), branch exit 2 with CBK-0539. `check`, `plan` and `run` are identical on it. The tools step of `run` uses the same `tool_common::load_contract`, whose only change is the call to `extends::load`; that function is the former `check.rs` code moved without change (`file` was always `CONTRACT_FILE` there), and `workflow_errors` returns nothing for a valid contract, so a valid contract goes through the same calls.
2. **L2, the replay against the real merge.** A scratch crate outside the repository includes `replay` verbatim from `sources.rs` and compares its values with `codebase_contract::merge` folded from `Contract::default()` as `extends.rs` does, over 200,000 random layouts of 1 to 4 texts (no list, an empty list, or 1 to 4 entries from `a b c !a !b !c`: `!` removals, entries repeated inside a later text, lists emptied by removals, three and four layers). 118,012 layouts were accepted by `parse` and `merge` (the rest are `steps = []`, which `parse` refuses): 0 mismatches, and every replayed entry is the value at its recorded text and index. So the command line never reaches the fallback; the fallback is reached by the test helper `merged` of `workflow.rs`, which extends instead of merging.
3. **L3, the two mutations,** in a copy of the branch outside the repository with its own target directory, never committed:
   - `KeySeed::visit_str` returns `false` and a new `visit_borrowed_str` compares: `an_index_entry_keeps_only_the_string_under_its_key` fails, `Some(("1.0.0", 1))` instead of `Some(("3.0.0", 0))`, as the report says.
   - `serde_json` with `features = ["std", "arbitrary_precision"]` in the workspace `Cargo.toml`: `the_index_reader_needs_serde_json_without_arbitrary_precision` fails (`[{"version": "1.0.0", "x": 1e400}]` was read), and so does the existing `an_index_entry_keeps_only_the_string_under_its_key`, as NB-0057 says.

## Process checks

- Tests before code: 86d5ee1 before 9269202 (J1), 838216c before 812920f (J2), 256e383 before dc97f57 (J3, J4). No test file changed after its commit; the only removed test lines are the old escaped-key case, replaced by the stronger one the contract asked for.
- Every touched file is in `touches`, plus `work/runs/MIS-0036/`, `work/notebook/NB-0057` and the mission's `status` and Log, which `work/FLOW.md` allows. No decision edited; the contract's commits (3d55cbe, e13f053, 0ae7cea) precede the coder's start.
- No dependency added; `examples/` unchanged; no secret in the diff; no `unsafe`, `unwrap`, `expect` or indexing added in library code (`replay` uses `get`).

## Findings

None blocking.

## Notebook candidates

- `crates/codebase-plan/src/sources.rs`, `replay`: the `list.is_empty()` branch is unreachable from a valid text, since `parse` refuses `steps = []` (and `Workflow` drops an empty `steps` when serialised). Harmless; it keeps the doc comment's third rule true for callers that build `Contract` values by hand.
- `crates/codebase-store/src/latest.rs`: the new `the_index_reader_needs_serde_json_without_arbitrary_precision` adds little beyond the existing `1e400` case, which already failed under the feature; of its cases, `7` and the numbers under the key do not detect the feature (NB-0057 says so). The test does state the dependency by its name, which is what NB-0055 lacked.
- `docs/tools.md`, Licence: the reason given for the manifest's licence check ("no such dependency is accepted in this repository") and the new sentence (the rule covers dependencies built into Codebase, not tools) pull in two directions. Not a contradiction with `AGENTS.md`, whose rule speaks of dependencies; already in NB-0057.
- The contract named a `tool check` command that does not exist; contracts should name the commands of `main.rs` (NB-0057).
- `crates/codebase/src/extends.rs`, doc comment of `load`: it lists `setup` but not its alias `install`, which `docs/cli.md` names. Cosmetic.
- L4 reaches `candidate` only; `latest` of a `github-releases` source (`version_of`) does not apply it (NB-0057). The contract asked for `candidate` only.
