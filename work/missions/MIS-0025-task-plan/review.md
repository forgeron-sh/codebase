# MIS-0025 review, round 1 (light lane, head e44c06e)

Written by the orchestrator from the reviewer's message (the session cannot write files).

Verdict: not valid, one blocking finding, fixed in round 1 of the coder (9bc3a2a). J1 to J3 held as written; tests replayed on the commits before the code (5 of 5, 9 of 9 and 7 of 7 failed there). fmt, clippy, nextest (953 passed, 9 skipped), the new tests 3 times, deny, lint-selftest and `xtask shop --check` clean on Linux.

B1 (blocking, reproduced): a layer and the repository both writing `[project."packages/a".tasks.t]`, the layer with `script` and the repository with `run`, gave `{"script":"from-layer"}` with no `run`: `Fields::apply` applied `run` then `script`, each clearing the other, so a merged table holding both always ended with `script`. The repository is merged last, so its command must win. Fixed: the last stating text wins, in both directions and for a stand-alone override.

Held: semantics checked by hand on scratch repositories (instantiation by `for`, a task without `for` standing alone through an override, scalars replaced, `inputs` concatenation and `!replace`, lists and tables replaced whole, glob override keys, orphan keys CBK-0524, the four `needs` forms, `^` one level through `Workspace.edges`, collected errors); determinism (byte-identical JSON across 3 runs with `env -i`, other HOME and TMPDIR, locale C or tr_TR; no HashMap in the new code; byte order sort); the CLI writes nothing; JSON validates against the committed schema; no stack overflow in the closure, the BFS, the topological order or the JSON writer.

Measured (release build): chain of `needs` 1 000 tasks 0.12 s, 10 000 7.79 s, 50 000 401.6 s (a parallel cargo replay overlapped part of it); deep `^` chain of 50 000 projects 22.1 s; cycle among 5 000 tasks 12.66 s; 5 000 `project#name` overrides 25.75 s (`check` alone 11.30 s on main). The plan's own cost was quadratic (callgrind: 90% in `Locator::line` through `Fields::of`), fixed in part in the fix round.

Notebook: the recursive selector parser (`Parser::not` in `codebase-rules`) overflows the stack on 50 000 `!` (exit 134), also from `codebase check` on main; control characters printed raw (fixed); misplaced `!replace` markers kept as literal inputs without a warning (documented); a project directory containing `#` gives an ambiguous id; clap usage errors and "not a repository" exit 2; the quadratic `cycles`; a test for an override's `script` clearing an inherited `run` was missing (added).

Not run: macOS and Windows, a 100 000-task chain, an unreadable system clock.
