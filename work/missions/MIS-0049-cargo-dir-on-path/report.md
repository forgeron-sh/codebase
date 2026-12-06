# MIS-0049 report (coder, condensed by the orchestrator)

Commits 54f9b02 (test) and 8bea8f3 (fix). Light lane, T1.

- The `fmt`, `clippy`, `test` and `deny` scripts of the rust layer put the directory where they found cargo (or cargo-deny) first on the PATH. This covers every place searched.
- `deny` runs `exec env CARGO="$cargo" "$deny" check`.
- Test `run_check_works_with_a_plain_toolchain_as_homebrew_installs_it` uses the real sysroot `bin` (no rustup proxies), env cleared, PATH `/usr/bin:/bin`, in two variants (CARGO_HOME/bin link, HOME/.cargo/bin link). On the old code it failed with `could not execute process 'rustc -vV'`, the macOS symptom.
- Gate: nextest 1450 passed, 10 skipped; fmt, clippy, `xtask shop --check`, `codebase check` clean.
- No test changed after its commit. Nothing for the notebook.
