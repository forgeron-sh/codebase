+++
id = "MIS-0023"
title = "`codebase exec` with a PATH built by Codebase, the toolchain identity, and `doctor`"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0022"]
decided = ["DEC-0018", "DEC-0019", "DEC-0020", "DEC-0039"]
touches = ["crates/codebase/", "crates/codebase-store/", "crates/codebase-tools/", "Cargo.toml", "Cargo.lock", "tests/fixtures/exec/", "tests/expect/exec/", "docs/exec.md", "docs/store.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A command runs with the tools of the contract on its PATH, and the toolchain that is actually on that PATH can be named exactly (the input the task engine will put in cache keys). `codebase doctor` says what in the machine would make an install or an exec fail or differ from the lock. This closes the toolchain half of INI-0003.

## Why

`design/05` §6 and DEC-0020: `codebase exec` is the primary activation, PATH is built by Codebase and never only inherited, and the toolchain identity in a cache key is the toolchain actually on PATH. `design/05` §9 lists what `doctor` checks. The engine half of the initiative is cut after this mission and depends on how the environment is built here.

## Constraints

- `codebase exec [--strict] [--platform <id>] -- <command> [args...]`, in `crates/codebase`:
  - Resolves each tool of `[toolchain.tools]` with `codebase_store::locate` for the current platform. A tool that is not installed is an error naming the tool and saying to run `codebase setup`; nothing is downloaded.
  - PATH of the child: the `bin` directories of the tools in the order of the contract, then the inherited PATH. With `--strict`, then only the system directories of a fixed list per platform (the list is data in the code and in `docs/exec.md`; Unix: `/usr/bin`, `/bin`; Windows: the `System32` directory read from the `SystemRoot` variable), and the environment of the child is reduced to a fixed allowlist (`HOME` or `USERPROFILE`, `TMPDIR` or `TEMP`, `LANG`, `TERM`, `CI`, proxy variables, `CODEBASE_*`), the same list in `docs/exec.md`.
  - The child's exit code is the command's exit code; a signal is reported in the way the existing commands report it; a command not found is its own error naming the PATH it searched.
  - `GOTOOLCHAIN=local` is set for the child when the contract has a `go` entry (`design/05` §9); `RUSTUP_TOOLCHAIN` is not set (rustup reads `rust-toolchain.toml`). No other variable is added.
- Identity: `identity(contract, home, platform) -> Identity`, a pure read in `codebase-store` or `codebase-tools`: for each tool of the contract installed in the store, `name`, `version`, `platform` and the sha256 of its archive (from the install marker of MIS-0021, checked against the lock entry); for an entry with `from`, the file read and its relevant value (the `channel` of `rust-toolchain.toml`, the `toolchain` or `go` line of `go.mod`) with the sha256 of the file's bytes; nothing is executed. Output is a stable, sorted, byte-for-byte reproducible text (`tests/expect/exec/identity-*.txt`) and a stable hash of it. `codebase exec --print-identity` prints it without running anything.
- `codebase doctor`, read-only, one finding per line with a severity (`ok`, `info`, `warning`, `error`) and the exit code of the existing `check` convention:
  - `$CODEBASE_HOME` exists or can be created, is writable, and its free space is not zero;
  - for each tool of the contract: installed or not for the current platform, the marker's hash equals the lock entry's, the `bin_path` files exist;
  - the lock covers the current platform for every tool (`frozen` of MIS-0019);
  - `cargo` resolves to a rustup proxy when the contract has a `rust` entry: the path found on PATH is under the rustup home (`RUSTUP_HOME` or `~/.rustup`'s sibling `.cargo/bin`), not another location such as a Homebrew prefix (`design/05` §9); no process is run for this check;
  - a `go` entry: `GOTOOLCHAIN`, `GOSUMDB` and `GOFLAGS` as seen, with the explanation of `design/05` §9 when `GOSUMDB=off` (toolchain downloads fail) and nothing worked around;
  - a `bun` tool on an x86-64 machine: whether the CPU has SSE4.2 (`design/05` §9; read from the CPU feature flags through `std`, not a process); on other architectures, nothing is said;
  - the network settings as seen: `HTTPS_PROXY`, `NO_PROXY`, `CODEBASE_OFFLINE`, with values shown only as present or absent and the host part of a proxy URL without userinfo.
- No secret in any output or fixture. No new third-party dependency. Rust rules of `AGENTS.md`; `std::process::Command` is used only in the binary's `exec` to run the user's command and in tests.
- Error codes from the first free `CBK-` number after MIS-0022's (grep the crates and `docs/*.md` at launch), each described once in `docs/exec.md`.

## Spikes

None.

## Out of scope

`doctor --network` (testing each host), custom CA bundles, shims and the shell hook (`codebase activate`), `codebase run`, the task graph and the cache key (engine half), delegated toolchains' installation (rustup, uv, Go download themselves), `uv` identity, Java, Windows `.cmd` shims. Setting `JAVA_HOME`.

## Context

`design/05` §6, §9, §10; DEC-0020; MIS-0021 and MIS-0022 and their docs; `docs/tools.md`, `docs/store.md`, `crates/codebase/src/main.rs`; DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | `exec` runs with the PATH built by Codebase | `cargo nextest run -p codebase --test exec`: with two fixture tools installed in a temporary home (a small script or binary that prints its own name and `PATH`), `exec -- acme` finds the tool first on PATH; `--strict` shows the reduced PATH and environment of `docs/exec.md` and nothing inherited beyond the allowlist; the exit code and the not-installed and not-found errors are as stated; `GOTOOLCHAIN=local` appears with a `go` entry and not without |
| J2 | the identity is exact and stable | `cargo nextest run -p codebase --test identity`: the identity of a fixture repository equals `tests/expect/exec/identity-*.txt` byte for byte on the three systems; changing one byte of a tool's archive marker, the version or `rust-toolchain.toml` changes the hash, and changing nothing does not; `exec --print-identity` runs no process (the test's tool script leaves a file if it runs) |
| J3 | `doctor` names what is wrong | `cargo nextest run -p codebase --test doctor`: one test per check above with the exact output (`tests/expect/exec/doctor-*.txt`), including a tool whose marker differs from the lock, a cargo found outside the rustup home, `GOSUMDB=off`, an unwritable home (skipped where the platform cannot make one), and a clean repository that gives only `ok` lines; the full `cargo nextest run --workspace --locked`, clippy, `cargo deny check` and `cargo xtask shop --check` are clean |

## Stop when

Building a strict environment needs a variable that is not in the allowlist for a fixture tool to run on one of the three systems: record which and ask. A check of `doctor` needs a process to be run. The identity needs a field that MIS-0021's marker does not hold.

## Log
- 2026-11-28, coder (Opus), `claude/mis-0023-exec-and-doctor`: J1 to J3 tests first then code (6eba164, d335610, fd4bfeb, 6327d64, c478fa4, 6788f0a, f77176c). `codebase exec` (`--strict`, `--platform`, `--print-identity`), the toolchain identity (`codebase_store::identity`, format `codebase-identity/1`), `codebase doctor`; codes CBK-0507 to CBK-0516 in `codebase_store::exec_codes`, described in `docs/exec.md`. fmt, clippy, nextest (899 passed, 9 skipped), deny and `xtask shop --check` pass on Linux. Not run: macOS, Windows. No file outside `touches`, no new dependency.
- Where the contract left room, the coder chose (confirmed by the orchestrator, most conservative): the identity lives in `codebase-store` and takes the contract's parts as values so the store does not depend on `codebase-contract`; first line `codebase-identity/1`, sorted `tool` lines then `from` lines, last line the hash of the text; a tool not installed, not matching the lock or not in the lock is an error, not left out; `exec` also checks that the tree's marker equals the lock entry (CBK-0507); the file order of `[toolchain.tools]` is the PATH order; one strict allowlist on every system (HOME, USERPROFILE, TMPDIR, TEMP, LANG, TERM, CI, proxy variables, `CODEBASE_*`); strict system directories `/usr/bin` and `/bin`, `%SystemRoot%\System32` on Windows; the command is looked up by Codebase in the PATH it built (PATHEXT on Windows); `--print-identity` runs nothing; the single write of `doctor` is a probe file in the home, removed at once; line format `ok|info: ...` and `warning|error[code]: ...; fix: ...`.
- 2026-11-28, reviewer (fresh, Opus, light lane, `work/runs/MIS-0023/review.md`): not valid, one blocking finding. B1: `doctor` printed the userinfo of a URL in `GOSUMDB` or `GOFLAGS` when the password held `/`, `#`, `?`, `,` or a space (reproduced on the binary with four values); same root in `proxy_host` (printed the user name). Everything else held: J1 to J3 replayed on the commits before the code, 210-style attacks on `exec` (odd command names, a store path with `:`, a symlinked binary, empty PATH entries, a non-UTF-8 environment name) and on the identity (stable across HOME, TMPDIR and cwd, no absolute path, a 100 MB `go.mod`) found nothing else.
- 2026-11-28, coder, fix round 1 (dd9bc20 tests, 16415f7 code, 904 passed): any word of a Go variable holding `@` or `://` is shown as `<redacted>` as a whole (stricter than the review's suggestion, because splitting on the comma still leaked `https://user:tok`; a public GOSUMDB URL now shows as redacted too, confirmed by the orchestrator as the conservative choice); `GOFLAGS` shows flag names only; the proxy host is read after the last `@`, with a warning `set (not readable)` when none; `go.mod` accepts tab separators and a trailing comment, a native file that is not UTF-8 is CBK-0508; CRLF is turned into LF before the native files are parsed and hashed, so a Windows `autocrlf` checkout gives the identity of the Linux one. Not re-reviewed by a fresh session: the eight new tests fail on the previous head.
- Open question left to CI: `exec --strict` on Windows runs the child without `SystemRoot` and `WINDIR`, which the contract's allowlist does not hold; if the Windows job fails there, that is the contract's Stop-when case and the decision (add `SystemRoot`) is the owner's, taken by the orchestrator as the conservative one. Residual risks: notebook NB-0032 and NB-0033.

