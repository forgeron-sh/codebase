# MIS-0021 review, round 1 (full lane, head 641d470)

Written by the orchestrator from the reviewer's message (the session cannot write files).

Verdict: one blocking finding, fixed in round 1 of the coder (518adce). J1 to J4 held as written; every command of the contract was clean on Linux (822 passed, 9 skipped; store tests 5 times in a row green).

B1 (blocking, reproduced): `locate` returned a path outside the home, and `install` on an installed tree returned it as installed, when `bin_path` held `..` (a manifest built in code; `codebase_tools::parse` refuses it, the store did not). Reproduced from a scratch crate with an in-memory transport. Fixed: one validation function and a component-wise, link-free check of the binary.

Attacks that held: 210 `kill -9` runs at random times (download, kept archive, staging with and without marker, before and after the rename) never left an incomplete directory under its final name and the next install always succeeded; four tools with the same sha downloading at once gave one `.downloads/<sha>`; a relative home and an unset `HOME` are refused; a symlink in the path to `bin_path` is refused by extract.

Notebook items: N1 stale age of a temporary download (fixed in round 1 as newest mtime, a download silent for longer than `stale_after` remains exposed), N2 `gc_downloads` racing an install (fixed by a lock), N3 no fsync of extracted files and directories (documented), N4 Windows reserved names and trailing dots (fixed), N5 `Options::test_hook` public and hidden, N6 relative home in `install` (fixed), N7 two tests pass before their feature (guards), N8 `cargo deny` warns `unused-wrapper` for `codebase` on `codebase-fetch`.

Not run: macOS and Windows (lock release of a killed process, `try_lock_shared`, rename onto an open file, removal of read-only trees, 260-character paths).
