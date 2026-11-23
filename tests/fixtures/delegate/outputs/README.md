# Canned tool output

`depcruise-violations.json` is the output of `depcruise --output-type json` (dependency-cruiser
18.9.0) on a six-file tree, reduced to `summary` and with `optionsUsed` and `environment`
removed. The first three violations are the tool's own (a dependency, a cycle, an orphan); the
last two (severity `info` and `ignore`) were added by hand to cover every severity the tool has.
It is the input of the parser tests of `crates/codebase-rules/tests/delegate.rs`.
