# MIS-0057 fix round 1 (coder)

Finding B1 of `work/runs/MIS-0057/review.md` (reviewed head `7ee272f`). Commits on `claude/project-thread-dao92l`, from `f2e90c5`:

| Commit | What |
| --- | --- |
| `90e12e7` | test: five new tests in `xtask/tests/corpus_workflow.rs`, one per bypass of the review (all fail on the old checker) |
| `5e95999` | fix: the line checks of `problems()` |
| this commit | this file and one Log line in the mission (the Stop-when deviation) |

## B1, the J3 checks could be bypassed

### The new cases (`90e12e7`)

Each is an edited copy of the committed `corpus.yml` fed to `problems()`. The committed file still passes (`the_committed_workflow_passes`).

| Test | Cases | Old checker |
| --- | --- | --- |
| `a_job_without_permissions_and_no_top_level_block_fails` | (D) top-level `permissions:` removed, a second block-style job with no `permissions:` appended | no problem |
| `the_secrets_context_in_any_spelling_fails` | (C) `${{ toJSON(secrets) }}`, `${{ secrets['SOME'] }}`, `${{ SECRETS.SOME }}` | no problem, each |
| `the_github_context_other_than_by_a_property_fails` | (C) `github['token']`, `github["token"]`, `toJSON(github)`, `GITHUB.TOKEN`, `github.*` | no problem, each |
| `a_flow_collection_fails` | (B) step `- { uses: actions/checkout@v4 }`; (A) job `other: { runs-on: ..., permissions: write-all, steps: [ { uses: actions/checkout@v4 } ] }` | no problem, each |
| `a_quoted_key_fails` | (F) `- "uses": actions/checkout@v4`, `- 'uses': actions/checkout@v4` | no problem, each |

At `90e12e7` the run is 5 passed, 5 failed (the five new tests). Since a test stops at its first failing case, every one of the 13 cases was also fed to the old `problems()` in a scratch test (not committed): each returned `[]`.

### The fix (`5e95999`)

Still line checks, no YAML dependency:
- **Contexts, on words.** Each line is lowercased (GitHub expressions ignore case) and cut into words. The word `secrets` is refused anywhere; `github_token` is refused; `github` is accepted only as `github.<property>` with a property other than `token`, or as an action owner (`github/...`). This covers `secrets.`, `secrets[`, `toJSON(secrets)`, `github[...]`, `toJSON(github)` and `github.*`. It runs on the whole line, comments and block scalars included (an expression in a `run:` script is still evaluated).
- **Block style only.** After the `- ` of sequence items, a line that starts with `{` or `[`, or a value that does, is a flow collection and is refused; the one exception is `permissions: { contents: read }`, which the existing test accepts. A quoted key (`"uses":`, `'uses':`) and an explicit key (`?`) are refused, as is a tab in the indent. The content of a block scalar (`run: |`) is skipped by these structural checks.
- **Keys** are read at the first `:` followed by a space, a tab or the end, so `uses : x` and `-\tuses:\tx` are still checked for the pin.
- **Permissions.** A `permissions:` at indent 0 is required, and every `permissions:` (top and jobs) is exactly `contents: read`, as before. With flow style refused, a job either has no block (and gets the top one) or a block equal to `contents: read`.

Test changed after its commit: `a_secret_or_the_token_fails` (from the mission's tests commit `c8f10f1`), its needle `names \`secrets.\`` becomes `names the \`secrets\` context`, the new message. The case it checks is unchanged.

## Checks

- `cargo fmt --all`: no diff.
- `cargo clippy -p xtask --all-targets --locked -- -D warnings`: clean.
- `cargo test -p xtask --test corpus --test corpus_manifests --test corpus_workflow`: 4 + 8 + 10 passed.
- The full workspace suite is left to CI.

## Mission Log

One line added: the Stop-when deviation (fd false hits diagnosed as an overlay fault, fixed with `CARGO_INCREMENTAL=0`, mission not set `blocked`; the review confirmed it is not a cache bug). Status stays `review`. The notebook candidates N1 to N6 are left to the orchestrator.
