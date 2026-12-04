# MIS-0049 review (reviewer, light lane)

**Verdict: valid.** No blocking finding.

Reviewed: 54f9b02 (test), 8bea8f3 (fix), 2cc035d (report), on `claude/optimistic-ptolemy-frzxhv`, head 2cc035d.

## Commands

| Command | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1450 run, 1450 passed, 10 skipped |
| the new test alone, `--no-capture` | passed, no `skipped:` line (it ran for real on this toolchain, 1.93.0) |
| the new test on the tree of 54f9b02 (old scripts) | **fails**: `crates/core#test \| error: could not execute process 'rustc -vV'`, the macOS symptom |
| `cargo xtask shop --check` | exit 0 |
| `codebase lock` | "Pinned 2 layer(s)", `git status` empty: no diff |
| CI on 2cc035d, Linux job `check (blacksmith-4vcpu-ubuntu-2404)` | success, https://github.com/forgeron-sh/codebase/actions/runs/47230059343/job/144694629205 (also `gate`, `scope`, `node`, `bun`, `observe check` success) |

## Milestones

| # | Line | Covering check |
|---|---|---|
| 1 | Homebrew-shaped `run check` gives `ok` for fmt, clippy, test | `run_check_works_with_a_plain_toolchain_as_homebrew_installs_it` (`crates/codebase/tests/rust_layer_tasks.rs:1272`): sysroot `bin` linked as `$CARGO_HOME/bin` and, second variant, as `~/.cargo/bin`; env cleared, PATH `/usr/bin:/bin`; asserts exit 0 and `ok` for the three tasks of both crates. Fails on the old scripts (above), so it can fail. Skips with `skipped:` when the sysroot lacks a tool, as the contract asks. |
| 2 | Broken formatting fails only that crate's `fmt` | same test, second half: exit 1, `failed crates/core#fmt`, and no `failed` line for `crates/utils#fmt/clippy/test`. Holds, but weak: see notebook candidate 1. |
| 3 | Existing `rust_layer_tasks` checks still pass | `run_check_passes_then_names_the_fmt_of_the_crate_whose_formatting_broke` (rustup cargo), `a_task_says_where_it_looked_when_there_is_no_cargo` (no cargo, exit 127), `deny_skips_with_a_line_when_cargo_deny_is_not_installed`: all pass in nextest and in CI. |

## What I tried to break (outside the repository)

Fixture: a copy of `examples/shop-rust` (3 crates) and `layers/`, git-initialised, in the scratchpad. A plain toolchain dir `ch/bin` (symlinks to the sysroot's rustc, cargo-fmt, rustfmt, cargo-clippy, clippy-driver, rustdoc, and a `cargo` wrapper that logs its `$PATH` then execs the real cargo). A poison dir `evil/` holding `rustc`, `cargo`, `cargo-fmt`, `cargo-clippy`, `cargo-deny`, `rustfmt` that print `EVIL-*` and exit 99, put **first** in the inherited PATH. Every run: `env -i`, `PATH=evil:/usr/bin:/bin`, the built `target/debug/codebase`.

1. **Strict PATH stays strict besides cargo's own dir.** `run check` with `CARGO_HOME=ch`: exit 0, `ok` for the 9 tasks. The only PATH cargo ever saw (every invocation logged): `<ch>/bin:/usr/bin:/bin`. No `EVIL` anywhere in the output. Holds.
2. **Missing cargo fails clearly.** Empty `CARGO_HOME` and `HOME`, poison still on the inherited PATH: exit 1, each started task prints `cargo not found in $CARGO_HOME/bin, ~/.cargo/bin, the PATH, /opt/homebrew/bin or /usr/local/bin: install Rust with rustup` and fails `exit 127`; the poison `cargo` was not found. Holds.
3. **deny with no cargo-deny.** `run deny`: `deny skipped: cargo-deny is not installed (...)`, task `ok`, exit 0. Holds.
4. **deny with cargo-deny and cargo in different dirs** (`~/.cargo/bin/cargo-deny` fake that logs, cargo in `$CARGO_HOME/bin`): cargo-deny saw `PATH=<ch>/bin:<home>/.cargo/bin:/usr/bin:/bin` and `CARGO=<ch>/bin/cargo`. Same reach as the old `exec env PATH="$(dirname "$cargo"):$PATH"` plus cargo-deny's own dir, nothing inherited. Holds.
5. **cargo-deny present, no cargo anywhere:** `.#deny` fails `exit 127`, cargo-deny not run. Holds.

## Rules

- Tests before code: 54f9b02 holds only the test (and the new mission file); the fix is 8bea8f3. No test changed after its commit.
- Touched files: `crates/codebase/tests/`, `layers/rust/`, `examples/`, `codebase.lock`, all in `touches`; the mission file got only its `status` and Log (allowed by FLOW); `work/runs/MIS-0049/report.md`. No decision edited.
- `examples/` and `codebase.lock`: only tree hashes of the rust layer and the rendered scripts change (`shop`, `shop-rust`); `cargo xtask shop --check` and `codebase lock` leave no diff.
- No dependency added, no secret, rust layer stays 1.2.0 with a CHANGELOG entry.

## Notebook candidates

1. `crates/codebase/tests/rust_layer_tasks.rs:1305-1322`: the "fails only fmt" half asserts the *absence* of `failed crates/utils#...`. Without `--continue`, `codebase run` does not start new tasks after the first failure (seen here: `skipped crates/pricing#fmt not started: crates/checkout#fmt failed`), so a `utils` task that is skipped passes the assertion vacuously, and `crates/core#clippy`/`#test` are not checked at all. Stronger: run with `--continue` and assert `ok` for every task but `crates/core#fmt`. The MIS-0047 test at line 796 has the same pattern.
2. `layers/rust/files/codebase.toml.j2:22` (and the three other loops): `PATH="$dir:$PATH"` splits a `$CARGO_HOME` or `$HOME` containing `:`. Pathological, and the old deny line had the same shape; a one-line guard or a note would close it.
3. With rustup, the dir put first is `~/.cargo/bin`, so every `cargo install`ed binary there becomes visible to the task. This is the contract's "toolchain's own directory" and is what rustup users expect; worth a sentence in the layer docs if the strict PATH is advertised as hermetic.
