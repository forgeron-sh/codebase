# Fixtures of the corpus harness (MIS-0057 J2)

Three tiny repositories that `xtask/tests/corpus.rs` makes into git repositories, one commit per
directory of `commits/`, in order, and replays with `cargo xtask corpus`. Each has the part of its
`corpus.toml` that does not depend on the commit ids (the test adds `url`, `start`, `replay` and
`commits`) and its `overlay/`.

- `honest`: the inputs of every task are what it reads; a declared non-reproducible file
  (`dist/stamp.txt`). The report is clean, with hits.
- `undeclared`: `build` reads `config/extra.txt`, which is not one of its inputs. The commit that
  changes only that file is a hit whose restored `dist/out.txt` is stale: a false hit.
- `narrow`: `bundle` is not cached and its inputs name `src/a.txt` while it reads `src/b.txt` too.
  The commit that changes `src/b.txt` changes its output, and `--affected` does not report it.
