# MIS-0055 review, round 5 (reviewer, focused)

Reviewed sha: `e31931e` (fix round 4: tests `3728c5b`, code `e3b8a1d`, report `e31931e`). Every finding below was run by me with the real binary (`target/debug/codebase` of this sha) on real git repositories created outside the repository, with sentinel files (untracked and git-ignored `ignored.txt` and `secret.js`) planted in the project, in `dist`, in the sibling `packages/xxa` and `packages/xxa/dist`, at the root and in `other`. Each case ran three times (miss, hit, hit). No CI run is cited.

## Verdict: VALID

No blocking finding. B8 is fixed for the class.

## B8 and the class around it

`refusal` is the single judge: it refuses first on the project directory (any component with `*`, `?`, `[`, `]`, `{`, `}`, `\`, or a leading `!`, `^`, `@`), then on the resolved repository-relative pattern. Project directory names tried (workspace `packages/*`, sibling `packages/xxa/dist` holds the sentinels), each against seven pattern spellings (`dist/**`, `/packages/xxa/dist/**`, `../xxa/dist/**`, `dist/**` plus `!dist/keep`, `./dist/**`, `dist/`, `dist`):

| Name | Result |
| --- | --- |
| `x*a`, `x?a`, `*`, `[x]xa`, `x{x,y}a`, `!xa`, `^xa`, `@xa`, `x\a` | uncacheable on every run, exact reason "the directory of the project has glob characters in its name", no file lost anywhere, no record stored |
| `x a` (space), `xé a` (unicode) | cached (miss, hit, hit); only the paths the pattern names are removed |

In the cached rows, the only files that disappear are those the pattern's meaning covers: the project's own `dist`, and, for `/packages/xxa/dist/**` and `../xxa/dist/**`, the sibling directory the pattern names literally (documented in `docs/cache.md`, N22). Nothing else (project root files, `other`, root, `packages/xxa/src`) was ever touched.

Further attacks, all held:
- Repository checked out under an absolute path with glob characters (`g[l]*x/sub{a,b}/repo`): cached normally, sibling sentinels intact (the check is on the repository-relative directory only).
- Symlinked project output directory (`packages/a/dist` is a link to a directory outside the repository holding sentinels): the clean start removes the link itself, the target and its files are untouched, miss then hit.
- Outputs `/**`, `/*/dist/**`, `../**`, `dist/../../**`, `/.git/**`: uncacheable with the specific reasons; `.git` intact.
- Corrupt blob of the right size plus a stale file: one CBK-0606 on the first run, the stale file gone, later runs clean hits.

I did not re-run the 2,200-case generated attack of round 4; the code that changed (`resolve` shared, glob check before the other rules) does not alter the walk, and the targeted rows above cover the new surface. Not attacked in this round: a project nested below a glob-named ancestor directory (`has_glob` splits every component, so it is covered by reading the code only).

## Gate

`codebase check --strict --delegates` (with `/tmp/gl` on PATH: 0 errors, 0 warnings, 16 rules; without gitleaks on PATH the `no-secrets` rule errors, which is the environment), `cargo nextest run --workspace` (1817 passed, 11 skipped), `cargo clippy --workspace --all-targets -D warnings`, `cargo fmt --check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `/tmp/gl/gitleaks detect` (no leaks): all clean.

## Non-blocking notes

- N28: the glob check only runs when the pattern resolves (an unreadable pattern is `continue`d), which is fine because an unreadable pattern is uncacheable elsewhere; a short comment saying so would help the next reader.
- N29: a project directory with `!`, `^`, `@` first is refused although the walk would be safe; a deliberate over-refusal, consistent with the matcher.
