# MIS-0057 fix round 2 (coder)

Finding B2 and the non-blocking O1 to O3 of `work/runs/MIS-0057/review-2.md` (reviewed head `37b91d7`). Commits on `claude/project-thread-dao92l`, from `1c1c9d6`:

| Commit | What |
| --- | --- |
| `e2890e7` | test: six new tests in `xtask/tests/corpus_workflow.rs` (all fail on the old checker) |
| `1a10f13` | fix: the line checks of `problems()` |
| this commit | this file and one Log line in the mission |

## The new cases (`e2890e7`)

Each is an edited copy of the committed `corpus.yml` fed to `problems()`. The committed file still passes (`the_committed_workflow_passes`). Every case that should parse was checked with PyYAML 6.0.3: it gives a step with `uses: actions/checkout@v4` (or the escape, alias or tag the case names).

| Test | Cases | Old checker (`1c1c9d6`) |
| --- | --- | --- |
| `a_block_scalar_opened_by_a_step_does_not_hide_its_keys` (B2) | `- name: >-`, `- run: \|`, `- if: >-`, a 35-line `run: \|` with deeper lines (a heredoc holding `deeper: \|`), and an empty `- run: \|`, each followed by `uses: actions/checkout@v4` at the step's indent | passed, each |
| `a_block_scalar_ends_where_yaml_ends_it` (own adversarial pass) | `\|2`, `>-2`, `\|+` with trailing empty lines, empty lines shorter and longer than the content, a comment less indented than the content | passed, each |
| `a_quoted_scalar_over_more_than_one_line_fails` (own pass) | `- name: "a` / `  b: \|` / `"` (and with `'`): PyYAML reads one step `{name: 'a b: \| ', uses: actions/checkout@v4}`, the checker saw a block scalar opened at indent 2 that hid the step's keys | passed, each |
| `an_anchor_a_tag_or_an_alias_fails` (O1) | `- &a uses: …@v4`, `- !!str uses: …@v4`, `!!str permissions: write-all`, `*k : write-all` with `KEY: &k permissions` in `env` | passed, each |
| `an_escape_in_a_double_quoted_scalar_fails` (O2) | `"${{ \x73ecrets.SOME }}"`, `"${{ \x67ithub.token }}"`, `"${{ secr\` continued on the next line | passed, each |
| `a_line_break_other_than_a_line_feed_fails` (O3) | `- run: echo hi<BRK>      - uses: actions/checkout@v4` for CR, NEL, LS, PS | passed, each |

At `e2890e7` the run is 10 passed, 6 failed (the six new tests). Since a test stops at its first failing case, every case was also run through the old `problems()` in a scratch copy of the test file (not committed): none was refused with its message; the B2 and scalar cases got no "not pinned" problem at all.

## The fix (`1a10f13`)

- **Block scalars (B2).** The scalar's parent indent is the column of its key (the line's indent plus each `- `), not the line's indent. Its content indent is at least that column plus the indentation indicator (or plus 1), at least the spaces of the empty lines before its first line (as PyYAML), and is fixed by its first line. It ends at the first line that is not blank and has fewer leading spaces (tabs do not count), a comment included. Taking the first line's indent even with an indicator only ends the scalar earlier than YAML, so the checks see more lines, never fewer.
- **Quoted scalars.** A quoted scalar must close on its line (read with its comment, so a `#` inside quotes is not cut); a double-quoted one must hold no backslash (O2).
- **O1.** A node (after `- `) or a value that starts with `&`, `*` or `!` is refused.
- **O3.** Any control character other than a line feed and a tab, and U+2028 and U+2029, is refused anywhere in the text (CR and NEL are control characters).
- A tab anywhere in the prefix (indent and `- `) is now refused, not only in the indent.

The committed file uses none of these: its `*` (cron) is inside a double-quoted scalar and its `\` inside a `run: |` block.

Adversarial check beyond the tests: 6000 random steps (key `name`/`run`/`if`, `|` or `>` with indicators 1 to 5 and any chomping in either order, then up to five lines of blank lines of 0 to 16 spaces, comments at 4 to 14, `x: |` at 8 to 14, text at 7 to 16, then `uses: actions/checkout@v4` at 8 to 12), each parsed with PyYAML; of the 1505 that parse to a step with the unpinned action, the new checker refuses all 1505.

No existing test changed.

## Checks

- `cargo fmt --all`: no diff.
- `cargo clippy -p xtask --all-targets --locked -- -D warnings`: clean.
- `cargo test -p xtask --test corpus --test corpus_manifests --test corpus_workflow`: 4 + 8 + 16 passed.
- The full workspace suite is left to CI.

## Notebook candidate

N7 of the review stands: a parse with a pinned YAML dev-dependency next to the line checks would end this class; it is a contract change (J3, "no YAML dependency"), for the owner.
