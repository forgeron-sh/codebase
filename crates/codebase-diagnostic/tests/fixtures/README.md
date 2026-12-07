# Fixtures of the parsers

Each file was captured by running the real tool, in a scratch directory outside the repository, on a tiny sample (`src/a.js`, `src/b.ts` for the JavaScript tools, `tests/fixtures/diagnostic-rust` for the Rust ones). The tool and its version are in the file name. The tests read the committed bytes: no tool is run in CI. A `*.golden.json` next to a fixture is the list of diagnostics expected from it, stamped with the capability, engine and version of the tool.

| Fixture | Tool and command | Edits made after the capture |
| --- | --- | --- |
| `rustfmt/rustfmt-1.8.0-check.diff` | `rustfmt 1.8.0 --check --color never --edition 2024 src/lib.rs` (toolchain 1.93.0) | the path printed as `src/../src/fmt.rs` is written `src/fmt.rs` |
| `clippy/clippy-0.1.93.jsonl` | `cargo clippy --message-format=json` (clippy 0.1.93) | the absolute path of the crate is written `/work/diagnostic-rust` |
| `oxlint/oxlint-1.96.0.json` | `npx oxlint@1.96.0 --format json src` | `start_time` is set to `0.0` |
| `sarif/oxlint-1.96.0.sarif` | `npx oxlint@1.96.0 --format sarif src` | none |
| `biome/biome-2.6.10.json` | `npx @biomejs/biome@2.6.10 lint --reporter=json src` (recommended rules) | none |
| `eslint/eslint-10.16.0.json` | `npx eslint@10.16.0 -f json src` (four rules, flat config) | the absolute path of the sample is written `/work/sample/` |
| `sarif/codebase-check-0.0.0.sarif` | `codebase check --format sarif` on this repository | none |
| `oxfmt/oxfmt-0.82.0-list-different.txt` | `npx oxfmt@0.82.0 -c oxfmtrc.json --list-different "**/*.{ts,tsx,mts,cts,js,jsx,mjs,cjs}"` in `tests/fixtures/ts-format` (`oxfmtrc.json`: `printWidth` 80, `singleQuote` false) | none |
| `oxfmt/oxfmt-0.82.0-bad-config.stderr.txt` | the same command with `endOfLine` set to `auto` in the config, standard error | none |
| `prettier/prettier-3.10.2-list-different.txt` | `npx prettier@3.10.2 --config prettierrc.json --list-different "**/*.{ts,tsx,mts,cts,js,jsx,mjs,cjs}"` in `tests/fixtures/ts-format` (same settings) | none |

The goldens were derived from the fixtures by a script written independently of the parsers, then read by hand.
