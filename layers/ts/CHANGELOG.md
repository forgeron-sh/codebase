# Changelog of the layer ts

## Unreleased

- Two engines of the capability `format` (MIS-0101, `engines/oxfmt.toml` and `engines/prettier.toml`), each with a renderer of the settings of `format` (`oxfmt-json`, `prettier-json`), a check that writes nothing (`--list-different`, one diagnostic per unformatted file at line 1) and a certified range of one version (oxfmt 0.82.0, Prettier 3.10.2). `codebase run` writes an `oxfmtrc.json` or a `prettierrc.json` under `.codebase/engines/<engine>/<digest>/` from `[capabilities.format] settings` (`line_width` becomes `printWidth`, `indent` becomes `useTabs` and `tabWidth`, `quotes` becomes `singleQuote`, `line_endings` becomes `endOfLine`), then `native`, then `native_file` (JSON), and the tool reads that file in place of the config of the tree. `line_endings = "auto"` is Prettier's alone: for oxfmt it is CBK-0666.
- The layer sets `oxfmt` as the engine of `format` (a fragment, `rules/format-engine/rule.toml`). A repository switches to Prettier with `engine = "prettier"` in its own `[capabilities.format]`, and needs the tools in `[toolchain.tools]` (`oxfmt` or `prettier` with `node`; the manifests are `registry/tools/oxfmt.toml` and `registry/tools/prettier.toml`). The command of each engine is for Linux and macOS: it runs through `sh`.
- No kind of the layer requires `format` yet: a repository opts in with `requires_capabilities`. The requirement comes with the lint and test engines.
- No migration. `codebase update` adds the engine files and the fragment.
