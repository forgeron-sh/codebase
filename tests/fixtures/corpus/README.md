# Fixtures of the corpus harness (MIS-0057 J2)

Five tiny repositories that `xtask/tests/corpus.rs` makes into git repositories, one commit per
directory of `commits/`, in order, and replays with `cargo xtask corpus`. Each has the part of its
`corpus.toml` that does not depend on the commit ids (the test adds `url`, `start`, `replay` and
`commits`) and its `overlay/`.

- `honest`: the inputs of every task are what it reads; a declared non-reproducible file
  (`dist/stamp.txt`). The report is clean, with hits.
- `undeclared`: `build` reads `config/extra.txt`, which is not one of its inputs. The commit that
  changes only that file is a hit whose restored `dist/out.txt` is stale: a false hit.
- `narrow`: `bundle` is not cached and its inputs name `src/a.txt` while it reads `src/b.txt` too.
  The commit that changes `src/b.txt` changes its output, and `--affected` does not report it.
- `blind` (MIS-0058): the only output of `build` is declared non-reproducible, so nothing of the
  task is compared: every commit is `blind`, the last one a hit (only the README changes), and
  the week does not count.
- `late` (MIS-0058): `build` is reproducible at the first commit and writes random bytes at the
  last one: the rerun at the last commit finds it (`non-reproducible-late`), and the week does not
  count.
