+++
id = "MIS-0021"
title = "The tool store: atomic install, per-tool lock, kept downloads, offline"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0020"]
decided = ["DEC-0018", "DEC-0019", "DEC-0039"]
touches = ["crates/codebase-store/", "Cargo.toml", "Cargo.lock", "xtask/", "design/11-architecture-and-codebase.md", "tests/fixtures/store/", "tests/expect/store/", "docs/store.md"]
risk = "T2"
needs_owner = []
+++

## Objective

A new crate, `codebase-store`, installs a tool that the lock describes into `$CODEBASE_HOME/tools` (`design/05` §7) and says where its binaries are. Install is atomic, safe against two processes installing the same tool, and works offline from the downloads it kept. It builds on `codebase-fetch` (MIS-0020) and `codebase-tools` (MIS-0018, MIS-0019). It adds no command (MIS-0022).

## Why

The store is what `codebase exec` (MIS-0023) puts on PATH. A half-installed tool, or two worktrees corrupting each other, is a failure no check can see afterwards. `design/05` §7 gives the layout and the rules; they have to be tested with real concurrent processes and with crashes, not only with one good install.

## Constraints

- Crate `crates/codebase-store`, depending on `codebase-fetch`, `codebase-tools` and `std` only; no new third-party dependency. The per-tool lock uses the file locking of `std` (`File::lock`, stable in the pinned Rust 1.93.0); if it cannot do what the tests below need on one of the three systems, stop and ask. No `std::process::Command` in the library; the concurrency test spawns processes from the test code.
- Layout, exactly as `design/05` §7: `$CODEBASE_HOME` (default `~/.local/share/codebase`, `%LOCALAPPDATA%\codebase` on Windows, overridden by the environment variable and by an argument); `tools/<name>/<version>/<platform>/` for an installed tool; `tools/.downloads/<sha256>` for verified archives; temporary names start with `tmp-` or `.tmp-`. The home is a value passed in: the library reads no environment variable except through one function `home_from_env`.
- `install(home, entry, manifest, version, platform, transport, options) -> Installed`, where `entry` is the lock entry of the platform and `options` holds `offline` and the `Limits` of MIS-0020. Steps: take the per-tool lock (`tools/.locks/<name>.lock`); if the target directory exists and is complete, return it without any network access; otherwise find the archive in `.downloads/<sha256>` (verified again against the lock entry) or, when not offline, download to `.downloads/tmp-*`, verify against the lock (`verify_against_lock`), rename to `.downloads/<sha256>`; extract into `tools/<name>/<version>/.tmp-<rand>/` with the extractor of MIS-0020; check that every `bin_path` of the manifest exists and is a regular file; write a marker file `.codebase-installed` last, holding the sha256 of the archive; make the tree read-only; rename to `<platform>`. A directory without the marker is incomplete and is replaced.
- A hash mismatch, a hostile archive or a missing `bin_path` leaves nothing but temporary directories, which the next call of `install` or `clean_temporary(home)` removes (only names with the temporary prefix, only when older than a stale limit given in the options, default 1 hour, so a live install of another process is never touched).
- `--offline` (`options.offline`, also `CODEBASE_OFFLINE=1` through `home_from_env`'s sibling `offline_from_env`): no network; an archive absent from `.downloads` is an error naming the tool, the platform and the hash, saying which command fetches it when online.
- The per-tool lock: a second process waits, then finds the tool installed and reuses it; a wait longer than the option (default 10 minutes) is an error naming the lock file. A lock left by a killed process does not block (the operating system releases it).
- `locate(home, name, version, platform, manifest) -> Vec<BinPath>`: the absolute path of each binary, or an error saying the tool is not installed. Pure reads.
- `gc_downloads(home, keep: &[Sha256])`: removes the downloads not in `keep`, never one being written (temporary names). Returns what it removed. Not called by anything yet.
- Error codes from the first free `CBK-` number after the registry of `codebase-fetch` (check `docs/tools.md` and `docs/fetch.md` at launch; do not reuse a number), each described once in `docs/store.md`, DEC-0039 messages.
- Paths in diagnostics are relative to the home or named by the tool, never an absolute path of the machine in a stable output.
- Rust rules of `AGENTS.md`. The crate is added to `design/11` §2 in one line.

## Spikes

None.

## Out of scope

Commands (MIS-0022), PATH, `exec`, shims (MIS-0023 and later). Mirrors, proxies beyond what MIS-0020 does, `auth` for private tools, `doctor --network`. Delegated toolchains (rustup, uv, Go). Garbage collection policy (only the function exists). Real manifests of real tools.

## Context

`design/05` §5, §7, §8; `design/07` §6; MIS-0020 and `docs/fetch.md`; MIS-0018 and MIS-0019 with `docs/tools.md`; DEC-0018, DEC-0019, DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | a tool installs, reinstalls for free and is located | `cargo nextest run -p codebase-store --test install`: with the local test server of MIS-0020 serving a fixture `tar.gz` and a fixture `zip` tool, `install` gives the layout above (tree, marker, read-only, `.downloads/<sha256>`), a second `install` makes no request (the server counts them), `locate` returns the binaries, a tool with a missing `bin_path` is refused and leaves only temporary directories |
| J2 | two processes install the same tool once | `cargo nextest run -p codebase-store --test concurrent`: two child processes (the test binary re-run on itself) install the same tool at the same time; the server saw one download, both succeed, the tree is complete; a third process started while the lock is held waits and then reuses; a lock holder killed mid-install does not block the next one |
| J3 | offline works from kept downloads only | `cargo nextest run -p codebase-store --test offline`: after one online install and removing the tool tree, `install` with `offline` succeeds from `.downloads` with the server stopped; with nothing in `.downloads` it fails with the named error; a corrupted file in `.downloads` is detected by the hash and refused |
| J4 | a crash leaves only temporary directories | `cargo nextest run -p codebase-store --test crash`: a failure injected after the download, after the extraction and before the final rename (through a test-only hook in the transport and the options, not in production paths) leaves no directory without the marker under its final name; the next `install` succeeds; `clean_temporary` removes stale temporary names and keeps a fresh one; `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`, `cargo deny check` and `cargo xtask shop --check` are clean |

## Stop when

`File::lock` cannot give the behaviour of J2 on one of the three systems. A rename of a directory cannot be made atomic on Windows for the layout above (record what was measured and ask). A change of `codebase-fetch`'s public API is needed beyond a new constructor or an option (record it and ask).

## Log
