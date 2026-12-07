+++
mission = "MIS-0100"
verdict = "valid"
triggers = ["fs", "concurrency", "contract"]
round = 1
+++

Review by a fresh agent, committed by the orchestrator from the reviewer's reply: the reviewer's Write tool refuses review files in a sub-agent.

## CI cited

Head `936dcb7e4ee74ab6ec179e13f0a45d93d56213f8`, read with `gh api repos/forgeron-sh/codebase/commits/<sha>/check-runs`. All 13 runs have finished:
- `scope`, `work`, `action`, `action-remote`, `check (ubuntu-24.04)`, `checks-report`, `check / checks`, `check / fan-a`, `fan-b` and `fan-c`, and `check / per-project (packages/a)` and `(packages/b)`: success.
- `check / never`: skipped.
- Nothing failed.

## Invariant attacked

Any change to the bytes of a rendered config changes the task's key, and a task whose engine has no renderer keeps exactly the key it had.

## Attempts

1. **Key of an engine without a renderer, against `origin/main`.**
   - Both binaries were built: main at `2ee93a8` and the branch.
   - A scratch repository used the fixture engine `fmt-ok`, which has no `[config]`, with `[capabilities.format]` carrying `settings` and `native`.
   - `explain hash packages/a#format --format json` was run with each binary.
   - Result: the same key `c88fe07147f5dbacbdcab595185e94ff1ad52a628c8f39ea2f2ee278c3b4417a` and the same engine digest. The invariant holds byte for byte.
   - Code reading agrees: `Writer` adds the digest only when `Some`, and `Reader` decodes `None` when no bytes remain, so old cache preimages still decode.
2. **Key against rendered bytes.** The `engine` component holds the SHA-256 of the exact `Rendering.bytes`. The file written is `config.bytes`, and its path carries the same digest. `render` is deterministic: it uses `BTreeMap` only, and a unit test pins it. Changing a setting, `native` or the bytes of `native_file` changes the key (the `engine_key` tests pass). Changing the rendering code changes the digest, so the key follows.
3. **Concurrency stress** (scratch test, run and then deleted). Twelve `codebase run format --no-cache` processes at once, four rounds, on two crates with different digests, in one repository. Every run exited 0 or 1, never an environment error. Afterwards there were exactly 2 rendered files and no `.tmp-*`. `write_atomic` uses `create_new` with a name made of the pid and a counter, so two processes that both have pid 1 in containers retry with the next name.
4. **Cache hit with `.codebase/engines` deleted.** The second `run --cache` was a hit and passed. `cache verify` runs again through `codebase run`, and so through `write_configs`. There is no second path: `write_configs` is called from `run::go` only, and elsewhere the plan builder is used only by `explain`.
5. **Reading `write_config`.**
   - Every directory component of the path is checked with `symlink_metadata`; a link or a non-directory is refused.
   - The engine name is restricted by `is_name`, so the path cannot contain `..`.
   - A leaf that is a link is replaced by the rename, never written through.
   - Races on `create_dir` are handled.
   - A regular file with the same digest and the same content is not rewritten.
6. **Reading `read_native_file`.** It rejects an empty path, an absolute path, any non-Normal component (`..`, drive, root), a canonical path outside the root (links), a non-file, more than 1 MiB, and non-UTF-8. The check-then-read race is declared and not closed. It does not break the invariant: the key holds the digest of the bytes actually rendered.
7. **Dogfood.**
   - `codebase run format --no-cache` on this repository gives 23 ok with `rustfmt.toml` deleted, and `git status` is clean afterwards.
   - `codebase check --strict` exits 0.
   - `cargo test -p codebase --test engine_config --test engine_key --test explain_engine` passes (14, 9 and 10 tests), and so does `cargo test -p codebase-cache`.

No attempt produced a failing test.

## Blocking

None.

## Non-blocking

- **Declared deviation: `codebase-key/1` is unchanged.** The config digest is visible in the `summary` string of the engine component. `components[].digest` changes with it, and the text of `explain hash` prints it. The wire shape is unchanged, so no schema or golden had to move. K2 said "schema and golden updated". This is left to the owner: accept it as is, or ask for a structured field.
- **Goldens under `tests/golden/update/`** moved by layer versions only (`shop-v2` goes from base 1.7.0 to 1.8.0, because the tree is now at 1.7.0), as the stop condition allows. Accepted.
- **Silent behaviour change for existing repositories.** A repository on rust layer 1.5.0 that keeps a `rustfmt.toml` and declares no `[capabilities.format]` settings gets a rendered config with only a header. `--config-path` then makes rustfmt ignore the repository's own file and use its defaults. The change is in the CHANGELOG, and `explain engine` lists the file as `ignored`, but `codebase run` gives no warning. The triage ticket `MIS-0100-stray-tool-config-rule` covers it.
- **`native_file` can name any file in the repository.** `explain engine` prints its parsed content, and it is written under the ignored `.codebase/engines/`. Worth a note in the docs.
- **TOCTOU on `native_file`**: acknowledged, and harmless to the key. A temporary file left after a crash is never read.
- **Not verified**: the Windows checks of `native_file`, remote execution of a task whose rendered config is absent on the remote machine, and cargo-nextest (not installed).
- **Missing test**: no CLI-level test changes the renderer's output alone with the same settings. The digest of the bytes and the unit tests of `codebase-cache` cover it.
