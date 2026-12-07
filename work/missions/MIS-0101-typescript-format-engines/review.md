+++
mission = "MIS-0101"
verdict = "valid"
triggers = ["contract"]
round = 1
+++

## Invariant attacked
The same settings give the same formatting decisions in both engines' rendered configs (width, indent, quotes, line endings), so a swap changes no setting silently.

## Attempts
- Ran on the reviewed commit: `cargo nextest run -p codebase --test engine_ts_format --test registry --test layers_rules` (32 passed), then `-p codebase-diagnostic -p codebase-contract` (237 passed). The whole workspace was not run.
- Read the renderers in `crates/codebase-contract/src/render.rs`. `oxfmt-json` and `prettier-json` share one key map and one value map (`prettier_key`, `prettier_value`):
  - `line_width` becomes `printWidth`.
  - `indent.style` becomes `useTabs` (`tab` is true, `space` is false).
  - `indent.width` becomes `tabWidth`.
  - `quotes` becomes `singleQuote` (`single` is true, `double` is false).
  - `line_endings` becomes `endOfLine` (`lf` and `crlf`).
  The two renderers differ only on `auto`: Prettier accepts it, oxfmt returns `UntranslatableValue`, which is CBK-0666. Its accepted words are listed in the error. The oxfmt side matches the vendor's own message, kept in the `oxfmt-0.82.0-bad-config.stderr.txt` fixture. So no setting can be rendered with a different meaning in one engine. A value with no equivalent is an error, not a silent change.
- Compared the two goldens, `tests/golden/ts-format/oxfmtrc.json` and `prettierrc.json`. Both are `{printWidth: 80, singleQuote: false}`. `the_two_goldens_say_the_same_thing` compares them, and `the_rendered_config_of_each_engine_is_its_golden` checks the real rendered digest and path from `explain`. Passes.
- Checked the swap through the CLI. For both engines, `codebase plan format` exits 0. The `explain` output gives the same project, the same `printWidth` and `singleQuote` keys and rendered values, the right pin, and a command with `--list-different` and `.codebase/engines/`. Passes.
- Checked the new regex-adapter options (`line` optional, `message` option). The check in `check_options` and the one in `parse_counted` now share `missing_group`, so they cannot drift apart. A pattern without `path` or `message` is still refused.
- Checked the two engine files. Both are write-free (`--list-different`), both have a one-version certified range, and both use the same parse pattern and message.

## Blocking
None. I found no input or state that gives a wrong result, and every test I ran passes on the reviewed commit.

## Judgement of the three points
1. Fragment in `layers/ts/rules/versions-exact/rule.toml`: acceptable, not a defect.
   - Only `rules/*/rule.toml` files are merged in a layer, and `layers_rules` demands pass and fail fixtures for each rule directory. A fragment is no rule and has no finding.
   - The rust layer already does the same (`layers/rust/rules/rust-toolchain-file/rule.toml` carries `[capabilities.format] engine = "rustfmt"`), so this follows an existing precedent.
   - No accepted decision forbids it. The coder documented it in the CHANGELOG and in a triage ticket (`MIS-0101-ts-layer-fragment-needs-a-rule.md`).
   - It is untidy but not wrong. The cost is a rule whose name says nothing about format.
2. Files outside `touches` and the modified test: acceptable.
   - Files outside `touches`: the renderers in `crates/codebase-contract/` (JSON syntax, `UntranslatableValue`), the adapter in `codebase-diagnostic/src`, the fixtures and goldens, `crates/codebase/tests/support`, the real-tool tests and the registry README. All are needed for the goal (the renderers, the parser, the fixtures, the real-tool tests). The report lists them. None touches a decision or another mission's files.
   - `crates/codebase-diagnostic/tests/parsers_text.rs`: the removed pattern `^(?P<path>\S+): (?P<message>.+)$` is no longer an error, because `line` is now optional. This follows from the intended contract change, not from a test bent to fit code. The report names it as the rule requires. The remaining refused patterns (no `path`, not a regex, no `message`) still fail. A new test covers a pattern that leaves out `line` and `message`.
3. "Two contracts differ by one line" and equal path/severity sets: partly real, partly weaker than the acceptance wording.
   - Equal path and severity sets are tested on the committed captured outputs of the two tools, field by field, for the two defects. This is real. It is not run against the live tools (see non-blocking).
   - "One line" is asserted on two strings built by the test helper `contract(...)`. That comparison cannot fail unless the helper changes. What actually backs the claim is that both contracts plan and explain to the same project, the same settings keys and the same rendered values. That check is real.

## Non-blocking
- When a setting is omitted, the swap changes behaviour. The renderers write nothing for it, and the engines' own defaults differ: oxfmt `printWidth` is 100 and Prettier's is 80 (registry README, from the vendor docs). A repository that sets no `line_width` changes width silently when it switches engine. This is outside the contract's "same settings" wording, and the swap fixture sets 80. It is worth a ticket (a default in the layer, or a documented warning).
- The "differ by one line" test compares two strings made by the test itself. A stronger test would diff real `codebase.toml` files, or the real `explain` outputs of the two repositories with the engine key removed.
- The equal path/severity test uses captured outputs, not a run of both tools on the fixture project. `oxfmt_real` and `prettier_real` did not run locally (NB-0050, TLS through the session proxy). The report says so, and CI job `oxfmt-prettier` of `tools-real.yml` will run them. The invariant has not been confirmed on a real run of both tools, so check that job's result before closing.
- The goldens carry only `printWidth` and `singleQuote`. `indent` and `line_endings` are not in a golden. They are covered only by the shared mapping code and by the `auto` test. A golden with `indent` and `line_endings = "crlf"` would pin the whole invariant.
- The `oxfmt` command finds its binary by a PATH glob `oxfmt-*` in `sh`. It works only on Linux and macOS, and the first match wins if two versions are on the PATH. The report records the no-Windows limit.
- Neither tool publishes a checksum, so install is trust on first use. The report records it.
- The `run_checks_github` interrupt test is flaky, and is unrelated to this diff. The report records it.
